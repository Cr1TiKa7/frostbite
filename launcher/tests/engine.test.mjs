import assert from 'node:assert/strict'
import test from 'node:test'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { pathsReady } from '../src/controls.ts'
import { launcherScript, statements } from './launcher-source.mjs'

const names = ['hasEngines', 'usesHustler', 'engineReady', 'engineHint', 'refreshHustler', 'redraw', 'chooseEngine',
  'engineLocked', 'askToRemoveHustler', 'engineText', 'engineBar', 'hustlerRow']
const parts = statements.filter(node => node.getSourceFile().fileName === 'engine.ts' && ts.isFunctionDeclaration(node) && names.includes(node.name?.text))
assert.equal(parts.length, names.length)
const script = launcherScript('let request = 0\n' + parts.map(node => node.getText().replace(/^export /, '')).join('\n'))

function fixture(state = 'ready', engine = 'hustler') {
  const s = {
    writes: [], drawn: 0, answer: true, hustler: { state, changed: false, folder: 'x' },
    boot: { platform: { engines: ['vodka', 'hustler'] } },
    config: { engine, paths: { larpExe: 'core.exe' } },
    icons: new Proxy({}, { get: () => '' }), esc: String,
    t: key => key, tx: key => key,
    isBusyProcess: () => !!s.process?.active,
    saveConfig: async () => { s.writes.push(s.config.engine) },
    updateChrome() { s.drawn++ }, renderPane() {}, drawSettingsTabContent() {}, setNotice(text) { s.notice = text },
    confirmAction: async () => s.answer,
    hustlerStatus: async () => ({ state: s.found, changed: false, folder: 'x' }),
    removeHustler: async () => { s.removed = true; return { state: 'missing', changed: false, folder: 'x' } },
  }
  runInNewContext(script, s)
  return s
}

test('Play waits for Hustler only while Hustler is chosen', () => {
  for (const [state, ready] of [['missing', false], ['needsSetup', false], ['ready', true]]) {
    assert.equal(fixture(state).engineReady(), ready, state)
    assert.equal(fixture(state, 'vodka').engineReady(), true, state)
  }
  const unknown = fixture()
  unknown.hustler = undefined
  assert.equal(unknown.engineReady(), false)
})

test('without Hustler on this system there is no choice and a saved one starts VODKA', () => {
  const s = fixture('ready')
  s.boot.platform.engines = ['vodka']
  assert.equal(s.engineBar(), '')
  assert.equal(s.hustlerRow(), '')
  assert.equal(s.usesHustler(), false)
  assert.equal(s.engineReady(), true)
})

test('the choice explains what is missing and offers one next step', () => {
  assert.match(fixture('missing').engineBar(), /vodka-continued-hustler-win64\.zip[^]*data-open-runtime-folder=""/)
  assert.match(fixture('needsSetup').engineBar(), /not set up yet[^]*data-action="engine-setup"/)
  const changed = fixture('needsSetup')
  changed.hustler.changed = true
  assert.match(changed.engineBar(), /has changed/)
  assert.match(fixture('ready').engineBar(), /No effect in Hustler/)
  assert.doesNotMatch(fixture('ready').engineBar(), /data-action/)
  assert.doesNotMatch(fixture('missing', 'vodka').engineBar(), /engine-note/)
})

test('choosing an engine is saved once and refused while something runs', async () => {
  const s = fixture('ready', 'vodka')
  await s.chooseEngine('hustler')
  await s.chooseEngine('hustler')
  assert.deepEqual(s.writes, ['hustler'])
  s.process = { active: true, kind: 'play' }
  await s.chooseEngine('vodka')
  assert.equal(s.config.engine, 'hustler')
  assert.match(s.engineBar(), /disabled/)
})

test('removal asks first, then goes back to VODKA', async () => {
  const s = fixture()
  s.answer = false
  await s.askToRemoveHustler()
  assert.equal(s.removed, undefined)
  s.answer = true
  await s.askToRemoveHustler()
  assert.equal(s.removed, true)
  assert.deepEqual(s.writes, ['vodka'])
  assert.equal(s.hustlerRow(), '')
})

test('setting up Hustler needs no data folder', () => {
  const ok = { state: 'ok' }, states = { gameDir: ok, larpExe: ok, cacheDir: ok, dataDir: { state: 'missing' }, shaderDir: ok }
  assert.equal(pathsReady('engine', states), true)
  assert.equal(pathsReady('play', states), false)
})
