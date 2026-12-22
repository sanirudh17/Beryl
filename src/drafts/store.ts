// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Agent drafts as the views see them (D-247): a draft is a copy of a page an agent works on. The
 * user compares it with the page, then applies or discards it.
 */

import { create } from 'zustand'
import { type Applied, type Comparison, commands, type Draft } from '../bindings'
import { draftPages } from '../doc/preview'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { previewDrafts } from './preview'

export type { Comparison, Draft }

const api = {
  list: async (project: string): Promise<Draft[]> => (inTauri ? commands.draftList(project) : previewDrafts.list()),
  compare: async (project: string, id: string): Promise<Comparison> =>
    inTauri ? commands.draftCompare(project, id) : previewDrafts.compare(id),
  apply: async (project: string, id: string, take: string[], keep: string[]): Promise<Applied> =>
    inTauri ? commands.draftApply(project, id, take, keep) : previewDrafts.apply(id, take, keep),
  discard: async (project: string, id: string): Promise<unknown> =>
    inTauri ? commands.draftDiscard(project, id) : previewDrafts.discard(id),
}

/** A frame on any page as a picture (materials included), or null when it is not there. */
export async function framePicture(project: string, page: string, frame: string, w: number): Promise<string | null> {
  if (!inTauri) return draftPages.picture(page, frame)
  const png = await commands.exportPreview(project, page, frame, Math.min(2, Math.max(1, 2400 / w)))
  return URL.createObjectURL(new Blob([new Uint8Array(png)], { type: 'image/png' }))
}

interface DraftsState {
  project: string | null
  drafts: Draft[]
  /** The draft being compared, by id. */
  comparing: string | null
  load: (project: string) => Promise<void>
  compare: (id: string | null) => void
}

export const useDrafts = create<DraftsState>((set, get) => ({
  project: null,
  drafts: [],
  comparing: null,
  async load(project) {
    const drafts = await api.list(project).catch(() => [])
    const { comparing } = get()
    set({ project, drafts, comparing: drafts.some((d) => d.id === comparing) ? comparing : null })
  },
  compare: (comparing) => set({ comparing }),
}))

export const compareDraft = (project: string, id: string) => api.compare(project, id)

/** Who made it, as people read it: `agent:claude-code` is Claude Code. */
export function draftAuthor(d: Draft): string {
  const id = d.by.replace(/^(agent|user):/, '')
  if (d.by === 'user:local') return 'You'
  return id.replace(/[-_]/g, ' ').replace(/\b\w/g, (m) => m.toUpperCase())
}

/** The page is where the user looks once its draft is gone. */
async function leave(project: string, d: Draft) {
  const doc = useDoc.getState()
  if (doc.project?.id === project) {
    if (doc.pageId === d.page) await doc.switchPage(d.of)
    await doc.refreshPages()
  }
  await useDrafts.getState().load(project)
}

export async function applyDraft(project: string, d: Draft, take: string[] = [], keep: string[] = []) {
  const { say } = useDoc.getState()
  try {
    // The page first: when the draft's own page goes, there is nothing left to show there.
    const r = await api.apply(project, d.id, take, keep)
    useDrafts.getState().compare(null)
    await leave(project, d)
    say(`Draft applied: ${r.changed} ${r.changed === 1 ? 'layer' : 'layers'} changed`)
  } catch (e) {
    say(String(e instanceof Error ? e.message : e), 'error')
  }
}

/** Applies at once when nothing clashes; otherwise opens the comparison, where the user chooses. */
export async function applyOrCompare(project: string, d: Draft) {
  try {
    const c = await api.compare(project, d.id)
    if (c.conflicts.length) useDrafts.getState().compare(d.id)
    else await applyDraft(project, d)
  } catch (e) {
    useDoc.getState().say(String(e instanceof Error ? e.message : e), 'error')
  }
}

export async function discardDraft(project: string, d: Draft) {
  try {
    await api.discard(project, d.id)
    useDrafts.getState().compare(null)
    await leave(project, d)
    useDoc.getState().say('Draft discarded')
  } catch (e) {
    useDoc.getState().say(String(e instanceof Error ? e.message : e), 'error')
  }
}

let listening = false
/** Loads the open project's drafts and follows changes from agents. */
export async function listenDrafts() {
  if (listening) return
  listening = true
  const load = (id: string) => void useDrafts.getState().load(id)
  useDoc.subscribe((d, p) => {
    if (d.project?.id && d.project.id !== p.project?.id) load(d.project.id)
  })
  const id = useDoc.getState().project?.id
  if (id) load(id)
  if (!inTauri) return
  const { listen } = await import('@tauri-apps/api/event')
  await listen<{ project: string; what: string }>('design-changed', (e) => {
    if (e.payload.what !== 'drafts' || e.payload.project !== useDoc.getState().project?.id) return
    load(e.payload.project)
    void useDoc.getState().refreshPages()
  })
}
