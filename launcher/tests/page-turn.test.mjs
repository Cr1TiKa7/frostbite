import assert from 'node:assert/strict'
import test from 'node:test'
import { PageTurn, canScroll, slide } from '../src/page-turn.ts'

/** Feed [time, delta, scrolls] steps and return what each one did. */
const feed = steps => { const turn = new PageTurn(); return steps.map(([at, delta, scrolls = false]) => turn.wheel(delta, at, scrolls)) }

test('one notch turns a page that has nothing to scroll, in either direction', () => {
  assert.deepEqual(feed([[1000, 100]]), [1])
  assert.deepEqual(feed([[1000, -120]]), [-1])
})

test('the rest of a quick roll neither turns again nor scrolls the new page', () => {
  assert.deepEqual(feed([[1000, 100], [1040, 100], [1080, 100, true], [1250, 100, true], [1500, 100, true]]),
    [1, 'hold', 'hold', 'hold', 0])
})

test('a steady roll goes on through short pages', () => {
  const turns = feed(Array.from({ length: 40 }, (_, at) => [1000 + at * 50, 100])).filter(step => step === 1)
  assert.equal(turns.length, 4)
})

test('reaching the end of a long page takes a moment before the page turns', () => {
  assert.deepEqual(feed([[1000, 100, true], [1050, 100, true], [1100, 100], [1200, 100], [1300, 100]]), [0, 0, 0, 0, 1])
})

test('a touchpad adds up small steps, and its glide never turns two pages', () => {
  const drag = Array.from({ length: 8 }, (_, at) => [1000 + at * 16, 12])
  const glide = Array.from({ length: 60 }, (_, at) => [1128 + at * 16, 10 - at / 8])
  const steps = feed([...drag, ...glide])
  assert.equal(steps.filter(step => step === 1).length, 1)
  assert.ok(steps.slice(steps.indexOf(1) + 1).every(step => step === 'hold'))
})

test('a glide that ends a long page does not turn it', () => {
  const glide = Array.from({ length: 80 }, (_, at) => [1000 + at * 16, 20, at < 10])
  assert.ok(feed(glide).every(step => step === 0))
})

test('small steps back and forth or far apart do not add up', () => {
  assert.deepEqual(feed([[1000, 50], [1200, -50], [1400, 50], [1900, 50]]), [0, 0, 0, 0])
})

test('a list under the pointer scrolls before the page turns', () => {
  const styles = new Map()
  globalThis.getComputedStyle = node => ({ overflowY: styles.get(node) })
  const box = (parentElement, overflowY, scrollTop, scrollHeight) => {
    const node = { parentElement, scrollTop, scrollHeight, clientHeight: 100 }
    styles.set(node, overflowY)
    return node
  }
  const root = box(null, 'hidden', 0, 900)
  root.contains = () => true
  const page = box(root, 'auto', 200, 300), list = box(page, 'auto', 0, 150), text = box(list, 'visible', 0, 400)
  assert.equal(canScroll(text, root, 100), true)
  assert.equal(canScroll(text, root, -100), true)
  list.scrollTop = 50
  assert.equal(canScroll(text, root, 100), false)
  page.scrollTop = 0
  assert.equal(canScroll(page, root, -100), false)
  assert.equal(canScroll(null, root, 100), false)
  delete globalThis.getComputedStyle
})

test('a page slides the way the reader goes, and a newer change takes over', async () => {
  const root = { dataset: {} }, turns = []
  const page = { documentElement: root, hidden: false }
  Object.assign(globalThis, { document: page, window: { matchMedia: () => ({ matches: page.still }) } })
  const log = []
  // Without the browser's support, in a hidden window or with less motion the page changes at once.
  slide(true, () => log.push('plain'))
  page.startViewTransition = change => {
    change()
    const turn = { skipped: false, skipTransition() { this.skipped = true }, ready: Promise.resolve(), ...Promise.withResolvers() }
    turn.finished = turn.promise
    turns.push(turn)
    return turn
  }
  for (const key of ['hidden', 'still']) {
    page[key] = true
    slide(true, () => log.push(key))
    page[key] = false
  }
  assert.deepEqual([log, turns.length, root.dataset.turn], [['plain', 'hidden', 'still'], 0, undefined])
  slide(true, () => log.push(root.dataset.turn))
  slide(false, () => log.push(root.dataset.turn))
  assert.deepEqual(log.slice(3), ['down', 'up'])
  assert.deepEqual(turns.map(turn => turn.skipped), [true, false])
  const settle = async turn => { turn.resolve(); await turn.finished; await new Promise(done => setImmediate(done)) }
  await settle(turns[0])
  assert.equal(root.dataset.turn, 'up')
  await settle(turns[1])
  assert.equal(root.dataset.turn, undefined)
  delete globalThis.document
  delete globalThis.window
})
