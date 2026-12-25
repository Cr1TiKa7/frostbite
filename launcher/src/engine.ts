import { hustlerStatus, removeHustler } from './api/hustler'
import { confirmAction } from './confirm'
import { icons } from './controls'
import { setNotice } from './feedback'
import { t } from './i18n'
import { saveConfig } from './persistence'
import { el, isBusyProcess, tx } from './render'
import { state } from './state'
import type { Engine } from './types'
import { esc } from './ui'
import { views } from './views'
import './engine.css'

/** Hustler exists for Windows only. */
export function hasEngines(): boolean {
  return !!state.boot?.platform?.engines?.includes('hustler')
}

export function usesHustler(): boolean {
  return hasEngines() && state.config.engine === 'hustler'
}

/** Whether Play can start with the chosen engine. */
export function engineReady(): boolean {
  return !usesHustler() || state.hustler?.state === 'ready'
}

/** Why Play waits for Hustler. */
export function engineHint(): string {
  return state.hustler?.state === 'missing' ? t('Hustler is not installed') : t('Set up Hustler')
}

let request = 0

export async function refreshHustler(): Promise<void> {
  if (!hasEngines() || !state.config.paths.larpExe) return
  const current = ++request
  try {
    const status = await hustlerStatus(state.config)
    if (current === request) state.hustler = status
  } catch {
    // Without a core there is no folder to look in. Play names that problem.
    if (current === request) state.hustler = undefined
  }
  if (current === request) redraw()
}

function redraw(): void {
  views.updateChrome()
  views.renderPane('System')
}

export async function chooseEngine(engine: Engine): Promise<void> {
  if (!hasEngines() || state.config.engine === engine || engineLocked()) return
  state.config.engine = engine
  views.updateChrome()
  views.renderPane('Benchmark')
  views.drawSettingsTabContent()
  await saveConfig(t('Engine'))
}

function engineLocked(): boolean {
  return isBusyProcess() || state.starting || state.updateInstalling || !!state.editingProfile
}

export async function confirmHustlerSetup(): Promise<boolean> {
  return confirmAction(t('Set up Hustler'), `
    <p>${tx('Hustler prepares your own copy of the game on this PC. This takes about 11 minutes and 1.1 GB. You can stop at any time and continue later.')}</p>
    <p>${tx('Needs Windows 11 24H2, Resizable BAR and an RTX 30, RX 7000 or newer card. Only GeForce has been tested.')}</p>
    <p>${tx('Your saves are backed up before the first start.')}</p>`, t('Set up Hustler'))
}

export async function askToRemoveHustler(): Promise<void> {
  if (engineLocked() || !await confirmAction(t('Remove Hustler'),
    `<p>${tx('This deletes Hustler, its shaders and its cache. Your saves and VODKA stay.')}</p>`, t('Remove'))) return
  state.hustler = await removeHustler(state.config)
  await chooseEngine('vodka')
  setNotice(t('Hustler was removed.'))
  redraw()
}

function engineText(): { text: string; action: string } {
  const status = state.hustler
  const button = (attribute: string, icon: string, label: string) =>
    `<button type="button" class="btn sm" ${attribute}>${icon}${esc(label)}</button>`
  if (!status) return { text: t('Checking…'), action: '' }
  if (status.state === 'missing') {
    return {
      text: t('Hustler is not installed. Unpack vodka-continued-hustler-win64.zip into the folder of the launcher.'),
      action: button('data-open-runtime-folder=""', icons.folder, t('Open folder')),
    }
  }
  if (status.state === 'needsSetup') {
    return {
      text: status.changed
        ? t('Hustler or the game has changed. Set up Hustler again. Finished parts are kept.')
        : t('Hustler is not set up yet. This takes about 11 minutes and 1.1 GB.'),
      action: button('data-action="engine-setup"', icons.download, t('Set up Hustler')),
    }
  }
  return {
    text: t('No effect in Hustler: FSR, XeSS, Ray Reconstruction, HDR, Neural Rendering, Frame Warp, sharpening and mods. On its first start the game closes once and opens again.'),
    action: '',
  }
}

/** The choice under the view on Play. */
export function engineBar(): string {
  if (!hasEngines()) return ''
  const hustler = usesHustler(), locked = engineLocked()
  const choice = (id: Engine, label: string) => `
    <button type="button" class="seg-btn" role="radio" data-engine="${id}" aria-checked="${state.config.engine === id || (id === 'vodka' && !hustler)}"
      tabindex="${(id === 'hustler') === hustler ? 0 : -1}"${locked ? ' disabled' : ''}>${label}</button>`
  const running = state.process?.active && state.process.kind === 'engine'
  const { text, action } = hustler && !running ? engineText() : { text: '', action: '' }
  return `<span class="engine-label" id="engine-label">${tx('Engine')}</span>
    <div class="segmented" role="radiogroup" aria-labelledby="engine-label">
      ${choice('vodka', 'VODKA')}
      ${choice('hustler', `Hustler <small>${tx('Experimental')}</small>`)}
    </div>
    ${text ? `<p class="engine-note" role="status">${esc(text)}</p>` : ''}
    ${locked ? '' : action}`
}

let lastBar = ''

export function updateEngineBar(): void {
  const host = el('engine-bar')
  if (!host) return
  const html = engineBar()
  host.hidden = !html
  if (host.childElementCount && html === lastBar) return
  lastBar = html
  // A click on a choice redraws it. The keyboard has to stay on it.
  const focused = host.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.engine : undefined
  host.innerHTML = html
  if (focused) host.querySelector<HTMLElement>(`[data-engine="${focused}"]`)?.focus()
}

/** Hustler among the components, to remove it again. */
export function hustlerRow(): string {
  const status = state.hustler
  if (!hasEngines() || !status || status.state === 'missing') return ''
  const ready = status.state === 'ready'
  return `<section aria-labelledby="engine-heading">
      <div class="card-head"><h2 class="card-title" id="engine-heading">${tx('Engine')}</h2></div>
      <article class="runtime-row">
        <div class="runtime-info">
          <div class="runtime-title-line"><span class="dot ${ready ? 'ok' : 'warn'}"></span><h3 class="runtime-title">Hustler</h3></div>
          <p class="runtime-detail">${tx('The second engine, from the CoinTosser project.')}</p>
        </div>
        <div class="runtime-actions">
          <span class="component-status">${ready ? tx('Ready') : tx('Set up Hustler')}</span>
          <button type="button" class="btn sm" data-action="engine-remove"${engineLocked() ? ' disabled' : ''}>${icons.trash}${tx('Remove')}</button>
        </div>
      </article>
    </section>`
}
