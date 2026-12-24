// The wheel moves through the main pages as if they were one long page, and
// the items of a page fade in when it opens.

/** A short stop at the end of a long page, so that it does not turn unnoticed. */
const REST_MS = 220
/** How long a page that has nothing to scroll stays at least. */
const STAY_MS = 650
/** One notch of a mouse wheel. Touchpads add up smaller steps. */
const NOTCH = 80

/** Until the new page is in place, the rest of the roll does not scroll it. */
const HOLD_MS = 340

/** Decides when wheel movement at the end of a page turns to the next one. */
export class PageTurn {
  private sum = 0
  private last = -Infinity
  private busy = -Infinity
  private turned = -Infinity
  private gliding = false

  /**
   * -1 or 1 turns the page, 'hold' drops the movement and 0 leaves it to the page.
   * `scrolls`: the page itself can still move that way.
   */
  wheel(delta: number, now: number, scrolls: boolean): -1 | 0 | 1 | 'hold' {
    const pause = now - this.last
    this.last = now
    // A touchpad keeps sending small steps after the fingers are gone.
    if (pause > 120 || Math.abs(delta) >= NOTCH) this.gliding = false
    if (now - this.turned < HOLD_MS || (this.gliding && now - this.turned < 1200)) {
      this.gliding = true
      return 'hold'
    }
    if (scrolls) {
      this.sum = 0
      this.busy = now
      this.gliding = true
      return 0
    }
    if (this.gliding || now - this.busy < REST_MS || now - this.turned < STAY_MS) return 0
    if (pause > 300 || Math.sign(this.sum) !== Math.sign(delta)) this.sum = 0
    this.sum += delta
    if (Math.abs(this.sum) < NOTCH) return 0
    const turn = this.sum > 0 ? 1 : -1
    this.sum = 0
    this.turned = now
    this.gliding = true
    return turn
  }
}

/** Whether anything from `target` up to `root` can still scroll that way. */
export function canScroll(target: Element | null, root: Element, delta: number): boolean {
  for (let node = target; node && root.contains(node); node = node.parentElement) {
    const room = delta > 0 ? node.scrollHeight - node.clientHeight - node.scrollTop : node.scrollTop
    if (room > 1 && /auto|scroll/.test(getComputedStyle(node).overflowY)) return true
  }
  return false
}

let sliding: ViewTransition | undefined

/**
 * Change the page while the old one moves out of the way and the new one follows,
 * as if both were parts of one long page. `down` is the way the reader goes.
 * The movement itself is in redesign.css.
 */
export function slide(down: boolean, change: () => void): void {
  if (!document.startViewTransition || document.hidden ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches) return change()
  sliding?.skipTransition()
  const root = document.documentElement
  root.dataset.turn = down ? 'down' : 'up'
  const turn = sliding = document.startViewTransition(change)
  // Skipped by a newer one, or by a window that is no longer visible.
  turn.ready.catch(() => {})
  void turn.finished.finally(() => {
    if (sliding !== turn) return
    sliding = undefined
    delete root.dataset.turn
  })
}

const FADE_MS = 180
const STEP_MS = 12
let stopFade: (() => void) | undefined

/** The smallest blocks worth moving on their own: rows, cards, headings, buttons. */
function visibleItems(root: Element, found: HTMLElement[] = []): HTMLElement[] {
  for (const node of root.children) {
    if (!(node instanceof HTMLElement)) continue
    const { width, height, bottom, top } = node.getBoundingClientRect()
    if (!width || !height || bottom < 0 || top > innerHeight) continue
    if (height > 130 && node.childElementCount) visibleItems(node, found)
    else found.push(node)
  }
  return found
}

/** Fade the items of `roots` in, one shortly after the other. `from` is the side they come from. */
export function fadeIn(roots: (Element | null)[], from: -1 | 0 | 1): void {
  stopFade?.()
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
  const start = performance.now()
  const seen = new Set<Element>()
  const run = () => {
    const items = roots.flatMap(root => root?.isConnected ? visibleItems(root) : []).filter(item => !seen.has(item))
    const order = items.map(item => ({ item, top: item.getBoundingClientRect().top })).sort((a, b) => a.top - b.top)
    for (const [at, { item }] of (from < 0 ? order.reverse() : order).entries()) {
      seen.add(item)
      // A page that draws itself again meanwhile carries on where the fade was.
      item.animate([{ opacity: 0, translate: `0 ${from * 14}px` }, {}], {
        duration: FADE_MS, delay: Math.min(at, 8) * STEP_MS, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)', fill: 'backwards',
      }).currentTime = performance.now() - start
    }
  }
  run()
  const redraws = new MutationObserver(run)
  for (const root of roots) if (root) redraws.observe(root, { childList: true, subtree: true })
  const timer = setTimeout(() => stopFade?.(), FADE_MS + 8 * STEP_MS)
  stopFade = () => {
    clearTimeout(timer)
    redraws.disconnect()
    stopFade = undefined
  }
}
