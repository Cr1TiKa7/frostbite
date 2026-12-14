import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { setNotice } from '../feedback'
import { t } from '../i18n'
import { flushPendingWrites } from './settings'
import { tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { views } from '../views'

type Entry = { id: string; name: string; description: string; defaultOn: boolean }
type RunView = { id: string; name: string; status: 'pending' | 'running' | 'done'; secs: number; samples: number }
type BenchView = { phase: 'idle' | 'ready' | 'running' | 'done'; catalog: Entry[]; runs: RunView[]; zip: string | null }

let bench: BenchView | undefined
const chosen = new Set<string>()
let seeded = false

function apply(view: BenchView): void {
  bench = view
  if (!seeded) {
    seeded = true
    for (const entry of view.catalog) if (entry.defaultOn) chosen.add(entry.id)
  }
  if (state.tab === 'System') views.renderPane()
}

/** Loads the session and keeps it current. Call once at startup. */
export async function initTestRun(): Promise<void> {
  try {
    apply(await invoke<BenchView>('bench_state'))
    await listen<BenchView>('bench-state', ({ payload }) => apply(payload))
  } catch {
    // An older runtime without the test routine: the card stays hidden.
  }
}

function minutes(secs: number): string {
  return t('{0} min', Math.max(1, Math.round(secs / 60)))
}

function runRow(run: RunView, index: number): string {
  const label = run.status === 'done' ? t('Done, {0}', minutes(run.secs))
    : run.status === 'running' ? t('Running') : t('Waiting')
  return `<li class="runtime-detail"><b>${index + 1}.</b> ${esc(t(run.name))} <span>(${esc(label)})</span></li>`
}

export function renderTestRun(): string {
  if (!bench) return ''
  const view = bench
  let body = ''
  if (view.phase === 'idle') {
    body = `<p class="runtime-detail">${tx('Choose what to compare. Each choice is one run of the game. Play the same route for about 15 minutes in every run and close the game afterwards. During a test, the CPU tuning and memory saving settings are replaced by the choice of the run.')}</p>
      <ul class="testrun-choices">${view.catalog.map(entry => `
        <li><label><input type="checkbox" data-bench-choice="${esc(entry.id)}"${chosen.has(entry.id) ? ' checked' : ''}>
          <span>${esc(t(entry.name))}</span> <span class="runtime-detail">${esc(t(entry.description))}</span></label></li>`).join('')}</ul>
      <button type="button" class="btn sm primary" data-bench="start">${tx('Start test session')}</button>`
  } else if (view.phase === 'done') {
    body = `<p class="runtime-detail">${tx('The test is finished. Send this file:')}</p>
      <p><code>${esc(view.zip ?? '')}</code></p>
      <ol class="testrun-runs">${view.runs.map(runRow).join('')}</ol>
      <button type="button" class="btn sm" data-bench="folder">${tx('Show in folder')}</button>
      <button type="button" class="btn sm ghost" data-bench="reset">${tx('New test session')}</button>`
  } else {
    const next = view.runs.find(run => run.status === 'pending')
    const running = view.phase === 'running'
    body = `<ol class="testrun-runs">${view.runs.map(runRow).join('')}</ol>
      <p class="runtime-detail">${running
        ? tx('A run is going. Play, then close the game to finish the run.')
        : next ? tx('Next: {0}. Start it, play the same route, then close the game.', t(next.name)) : ''}</p>
      ${running || !next ? '' : `<button type="button" class="btn sm primary" data-bench="next">${tx('Start run {0}', view.runs.indexOf(next) + 1)}</button>`}
      ${running ? '' : `<button type="button" class="btn sm" data-bench="finish">${tx('Finish and create zip')}</button>
      <button type="button" class="btn sm ghost" data-bench="reset">${tx('Cancel session')}</button>`}`
  }
  return `<section id="testrun" aria-labelledby="testrun-heading">
    <div class="card-head"><h2 class="card-title" id="testrun-heading">${tx('Test routine')}</h2></div>
    ${body}
  </section>`
}

async function act(action: string): Promise<void> {
  try {
    switch (action) {
      case 'start':
        apply(await invoke<BenchView>('bench_start', { ids: [...chosen] }))
        break
      case 'next':
        await flushPendingWrites()
        await invoke<void>('bench_run_next', { config: state.config })
        break
      case 'finish':
        apply(await invoke<BenchView>('bench_finish'))
        break
      case 'reset':
        apply(await invoke<BenchView>('bench_reset'))
        break
      case 'folder':
        await invoke<void>('bench_open_folder')
        break
    }
  } catch (error) {
    setNotice(error, true)
  }
}

export function wireTestRun(): void {
  const card = document.getElementById('testrun')
  if (!card) return
  for (const box of card.querySelectorAll<HTMLInputElement>('[data-bench-choice]')) {
    box.onchange = () => {
      const id = box.dataset.benchChoice ?? ''
      if (box.checked) chosen.add(id)
      else chosen.delete(id)
    }
  }
  for (const button of card.querySelectorAll<HTMLButtonElement>('[data-bench]')) {
    button.onclick = () => { void act(button.dataset.bench ?? '') }
  }
}
