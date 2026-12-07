// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Puts small text controls on the device-pixel grid (D-146). At fractional display scales a control
 * laid out at a whole CSS pixel can start a quarter or half device pixel in, and then its box and
 * its glyphs round differently: the same label sits centred in one place and a pixel low in
 * another. Each registered control is nudged by less than a device pixel so its top-left corner
 * lands on a whole one, which makes its text centring the same everywhere.
 *
 * Reads all rects first, then writes all nudges, once per frame; runs again after resizes, scale
 * changes and the open animations of popovers and dialogs.
 */

const els = new Set<HTMLElement>()
let raf = 0

function flush() {
  raf = 0
  const dpr = window.devicePixelRatio || 1
  const moves: [HTMLElement, number, number][] = []
  for (const el of els) {
    if (!el.isConnected) {
      els.delete(el)
      continue
    }
    const x0 = Number(el.dataset.snapX ?? 0)
    const y0 = Number(el.dataset.snapY ?? 0)
    const r = el.getBoundingClientRect()
    const x = (r.left - x0) * dpr
    const y = (r.top - y0) * dpr
    moves.push([el, (Math.round(x) - x) / dpr, (Math.round(y) - y) / dpr])
  }
  for (const [el, dx, dy] of moves) {
    const ex = Math.abs(dx) < 0.001 ? 0 : Number(dx.toFixed(3))
    const ey = Math.abs(dy) < 0.001 ? 0 : Number(dy.toFixed(3))
    if (String(ex) === (el.dataset.snapX ?? '0') && String(ey) === (el.dataset.snapY ?? '0')) continue
    el.dataset.snapX = String(ex)
    el.dataset.snapY = String(ey)
    el.style.translate = ex || ey ? `${ex}px ${ey}px` : ''
  }
}

function schedule() {
  if (!raf) raf = requestAnimationFrame(flush)
}

let started = false
function start() {
  if (started || typeof window === 'undefined') return
  started = true
  window.addEventListener('resize', schedule)
  // Popovers and dialogs measure mid-animation when they open; settle once they land.
  document.addEventListener('animationend', schedule, true)
  document.addEventListener('transitionend', schedule, true)
  const watchScale = () => {
    const mq = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`)
    mq.addEventListener(
      'change',
      () => {
        schedule()
        watchScale()
      },
      { once: true },
    )
  }
  watchScale()
}

/** Keeps `el` on the device-pixel grid until it unmounts; returns the cleanup. */
export function snapToPixels(el: HTMLElement): () => void {
  start()
  els.add(el)
  schedule()
  return () => {
    els.delete(el)
  }
}
