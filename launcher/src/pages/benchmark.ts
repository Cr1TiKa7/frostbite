import { invoke } from '@tauri-apps/api/core'
import { setNotice } from '../feedback'
import { t } from '../i18n'
import { flushPendingWrites } from './settings'
import { tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { views } from '../views'

type Row = { file: string; avgFps: number; low1Fps: number; hitches: number; counts: boolean }
type BenchmarkView = { save: boolean; route: boolean; startPoint: string | null; results: Row[] }

let view: BenchmarkView | undefined

async function load(): Promise<void> {
  try {
    view = await invoke<BenchmarkView>('benchmark_state')
    if (state.tab === 'System') views.renderPane()
  } catch {
    // An older runtime without the benchmark: the card stays hidden.
  }
}

/** Loads the route and the results, and again whenever the window comes back (after a run). */
export async function initBenchmark(): Promise<void> {
  await load()
  window.addEventListener('focus', () => { void load() })
}

function resultRow(row: Row): string {
  const line = t('{0} fps average, {1} fps 1 % low, {2} hitches', row.avgFps.toFixed(1), row.low1Fps.toFixed(1), row.hitches)
  const note = row.counts ? '' : ` <span>${esc(t('Not counted: the run was cut short or shaders were still being built.'))}</span>`
  return `<li class="runtime-detail">${esc(line)}${note}</li>`
}

export function renderBenchmark(): string {
  if (!view?.route) return ''
  const start = view.startPoint
    ? `<p class="runtime-detail">${esc(t('Start point: {0}', view.startPoint))}</p>` : ''
  const save = view.save
    ? `<p class="runtime-detail">${esc(t('Every run starts from the saved game that comes with the benchmark. Your own saves are not touched.'))}</p>` : ''
  return `<section id="benchmark" aria-labelledby="benchmark-heading">
    <div class="card-head"><h2 class="card-title" id="benchmark-heading">${tx('Benchmark')}</h2></div>
    <p class="runtime-detail">${tx('Plays a recorded route through the capital. Load your save, walk to the start point, then press F11. The game closes by itself when the route ends.')}</p>
    ${save}
    ${start}
    <button type="button" class="btn sm primary" data-benchmark="start">${tx('Start benchmark')}</button>
    <ol class="testrun-runs">${view.results.slice(0, 5).map(resultRow).join('')}</ol>
  </section>`
}

export function wireBenchmark(): void {
  const button = document.querySelector<HTMLButtonElement>('#benchmark [data-benchmark="start"]')
  if (!button) return
  button.onclick = async () => {
    try {
      await flushPendingWrites()
      await invoke<void>('benchmark_start', { config: state.config })
    } catch (error) {
      setNotice(error, true)
    }
  }
}
