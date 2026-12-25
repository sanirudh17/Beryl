// SPDX-License-Identifier: AGPL-3.0-only
/**
 * When the update popup appears (after Glint): only for a release newer than the running one
 * that the user has not dismissed. Dismissing remembers that version, so the popup stays away
 * until the next release.
 *
 * And when Beryl looks (D-240, D-259): at launch, then every two hours while it runs, and again
 * when the window comes back. A failed check is tried again within seconds, then every minute. A
 * release once found is remembered, so the next launch shows it before GitHub answers. Settings ›
 * About reports what it finds here too, so the card and About always agree.
 */

export const DISMISS_KEY = 'beryl.dismissedUpdate'

/** "v0.2.0-rc.1" → [0, 2, 0]: a leading v and any suffix are ignored. */
export function parseVersion(raw: string): number[] {
  const core = raw.trim().replace(/^v/i, '').split(/[-+]/, 1)[0] ?? ''
  return core.split('.').map((p) => {
    const n = Number.parseInt(p, 10)
    return Number.isFinite(n) ? n : 0
  })
}

/** >0 when a is newer than b, <0 when older, 0 when equal ("0.1" equals "0.1.0"). */
export function compareVersions(a: string, b: string): number {
  const pa = parseVersion(a)
  const pb = parseVersion(b)
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0)
    if (d) return d < 0 ? -1 : 1
  }
  return 0
}

/** Whether to show the popup for `latest`, given the running version and the dismissed one. */
export function shouldNotify(latest: string, current: string, dismissed: string | null): boolean {
  if (compareVersions(latest, current) <= 0) return false
  return !dismissed || compareVersions(latest, dismissed) > 0
}

export type UpdateFound = { current: string; available: string | null }

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
const KNOWN_KEY = 'beryl.knownUpdate'

/** Keeps the release a check found for the next launch, or forgets it when there is none. */
export function rememberUpdate(r: UpdateFound, store: Store = localStorage) {
  try {
    if (r.available) store.setItem(KNOWN_KEY, r.available)
    else store.removeItem(KNOWN_KEY)
  } catch {}
}

/** The release an earlier check found, while it is still newer than the running Beryl. */
export function knownUpdate(current: string, store: Store = localStorage): UpdateFound | null {
  try {
    const v = store.getItem(KNOWN_KEY)
    return v && compareVersions(v, current) > 0 ? { current, available: v } : null
  } catch {
    return null
  }
}

/** Where About's check reports, so the popup hears of a release About found first. */
const listeners = new Set<(r: UpdateFound) => void>()
export function reportUpdate(r: UpdateFound) {
  for (const l of listeners) l(r)
}
export function onUpdateReport(l: (r: UpdateFound) => void): () => void {
  listeners.add(l)
  return () => {
    listeners.delete(l)
  }
}

export const EVERY_MS = 2 * 60 * 60_000
/** After a failed check: twice soon, for a network still waking up, then every minute. */
export const RETRY_MS = [3_000, 10_000, 60_000] as const
/** Coming back to the window checks again only when the last check is at least this old. */
export const STALE_MS = 60_000

type Clock = {
  now: () => number
  setTimeout: (f: () => void, ms: number) => unknown
  clearTimeout: (t: unknown) => void
}
const realClock: Clock = {
  now: () => Date.now(),
  setTimeout: (f, ms) => globalThis.setTimeout(f, ms),
  clearTimeout: (t) => globalThis.clearTimeout(t as ReturnType<typeof setTimeout>),
}

/**
 * Checks at once and on the schedule above, and calls `found` with every answer.
 * `wake()` is for the window coming back; `stop()` ends it. One check runs at a time.
 */
export function watchUpdates(
  check: () => Promise<UpdateFound>,
  found: (r: UpdateFound) => void,
  clock: Clock = realClock,
): { wake: () => void; stop: () => void } {
  let timer: unknown = null
  let last = 0
  let failed = 0
  let busy = false
  let stopped = false
  const schedule = (ms: number) => {
    if (stopped) return
    if (timer !== null) clock.clearTimeout(timer)
    timer = clock.setTimeout(run, ms)
  }
  async function run() {
    timer = null
    if (busy || stopped) return
    busy = true
    try {
      const r = await check()
      last = clock.now()
      failed = 0
      if (!stopped) found(r)
      schedule(EVERY_MS)
    } catch {
      schedule(RETRY_MS[Math.min(failed++, RETRY_MS.length - 1)] ?? 60_000)
    } finally {
      busy = false
    }
  }
  schedule(0)
  return {
    wake() {
      if (!busy && (failed || (last && clock.now() - last >= STALE_MS))) schedule(0)
    },
    stop() {
      stopped = true
      if (timer !== null) clock.clearTimeout(timer)
      timer = null
    },
  }
}
