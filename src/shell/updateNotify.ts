// SPDX-License-Identifier: AGPL-3.0-only
/**
 * When the update popup appears (after Glint): only for a release newer than the running one
 * that the user has not dismissed. Dismissing remembers that version, so the popup stays away
 * until the next release.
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
