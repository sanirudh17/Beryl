// SPDX-License-Identifier: AGPL-3.0-only
/**
 * How the home screen lays out projects (0.4.0): the sort, grid or list, and whether All projects
 * greets by the time of day. Kept on this computer (localStorage): a view preference, not a
 * setting that travels with projects.
 */

import { create } from 'zustand'

export type HomeSort = 'edited' | 'opened' | 'name'
export type HomeLayout = 'grid' | 'list'
export interface HomePrefs {
  sort: HomeSort
  layout: HomeLayout
  greeting: boolean
}

const KEY = 'beryl.home'
const DEFAULTS: HomePrefs = { sort: 'opened', layout: 'grid', greeting: true }

function load(): HomePrefs {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<HomePrefs> | null
    return {
      sort: v?.sort === 'edited' || v?.sort === 'name' ? v.sort : DEFAULTS.sort,
      layout: v?.layout === 'list' ? 'list' : 'grid',
      greeting: v?.greeting !== false,
    }
  } catch {
    return DEFAULTS
  }
}

export const useHomePrefs = create<HomePrefs & { set: (p: Partial<HomePrefs>) => void }>((set, get) => ({
  ...load(),
  set: (p) => {
    set(p)
    const { sort, layout, greeting } = get()
    try {
      localStorage.setItem(KEY, JSON.stringify({ sort, layout, greeting }))
    } catch {}
  },
}))

export const SORT_LABEL: Record<HomeSort, string> = { edited: 'Last edited', opened: 'Last opened', name: 'Name' }

/** "Good morning" before noon, "Good afternoon" until six, then "Good evening". */
export function greeting(hour = new Date().getHours()): string {
  return hour < 5 ? 'Good evening' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening'
}

/** Newest edit first (a project never edited counts from when it was opened), newest open first, or A to Z. */
export function sortProjects<T extends { name: string; openedAt: number; editedAt?: number | null }>(
  list: T[],
  sort: HomeSort,
): T[] {
  const out = [...list]
  if (sort === 'name')
    out.sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' }))
  else if (sort === 'edited') out.sort((a, b) => (b.editedAt ?? b.openedAt) - (a.editedAt ?? a.openedAt))
  else out.sort((a, b) => b.openedAt - a.openedAt)
  return out
}
