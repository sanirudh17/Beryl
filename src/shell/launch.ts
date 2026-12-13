// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The launch gate (after Ember): the window shows once, when the app is whole. Settings are
 * applied, the open tabs restored and the visible frames painted, so the first thing on screen is
 * the finished app rather than a white window, an empty shell and frames filling in. A cap keeps
 * a slow frame from holding the window back. Until it shows, nothing animates in.
 */

const pending = new Set<string>()
let launching = true
let waiters: (() => void)[] = []

const settle = () => {
  if (pending.size) return
  const w = waiters
  waiters = []
  for (const f of w) f()
}

/** A frame on the canvas at launch: call the returned function once it has painted. */
export function frameAtLaunch(key: string): () => void {
  if (!launching) return () => {}
  pending.add(key)
  return () => {
    if (pending.delete(key)) settle()
  }
}

/** Resolves when every frame mounted so far has painted, or after `capMs`. */
export function framesPainted(capMs: number): Promise<void> {
  return new Promise((resolve) => {
    const t = setTimeout(resolve, capMs)
    waiters.push(() => {
      clearTimeout(t)
      resolve()
    })
    // Frames mount a frame after the page does: look once more before trusting an empty set.
    requestAnimationFrame(() => requestAnimationFrame(settle))
  })
}

/** The window is on screen: frames from now on are not waited for. */
export function launched() {
  launching = false
  pending.clear()
  settle()
}
