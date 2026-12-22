// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The review layer's state (D-166): the project's comments (from Rust, or an in-memory copy in
 * the browser preview), the open thread, the draft being written, the drawing tool, and whether
 * the annotation layer and the review panel are shown.
 */

import { create } from 'zustand'
import { type Comment_Serialize as Comment, commands } from '../bindings'
import { inTauri } from '../state/settings'
import type { Mark } from './marks'

export type { Comment }
/**
 * The review tool: null pins a comment (or drags an area); a mark tool draws on the design and
 * starts a comment with that mark (D-220); `move` picks marks up; `sticky` places a sticky note.
 */
export type DrawTool = 'move' | 'pen' | 'arrow' | 'box' | 'ellipse' | 'text' | 'sticky'
export type Filter = 'open' | 'all' | 'mine' | 'agents' | 'handoff'

/** A comment being written: where it points and what it may carry. */
export interface Draft {
  anchor: Comment['anchor']
  page: string
  kind: 'comment' | 'annotation' | 'sticky'
  drawing?: Comment['drawing']
  color?: string
  /** Marks drawn with it, in frame coordinates (D-220): editable until it is saved. */
  marks?: Mark[]
}

interface ReviewState {
  project: string | null
  comments: Comment[]
  active: string | null
  draft: Draft | null
  tool: DrawTool | null
  /** Shift+C: drawn annotations and sticky notes on or off. */
  layer: boolean
  panel: boolean
  filter: Filter
  /** A word about the last send (no agent connected), shown in the thread that opened. */
  notice: string | null
  load: (project: string) => Promise<void>
  put: (c: Comment) => Promise<Comment | null>
  remove: (id: string) => Promise<void>
  answer: (id: string, answer: string) => Promise<void>
  set: (p: Partial<Pick<ReviewState, 'active' | 'draft' | 'tool' | 'layer' | 'panel' | 'filter' | 'notice'>>) => void
}

/** The preview's comments, by project (Rust keeps them in the app). */
const memory = new Map<string, Map<string, Comment>>()

export const useReview = create<ReviewState>((set, get) => ({
  project: null,
  comments: [],
  active: null,
  draft: null,
  tool: null,
  layer: true,
  panel: false,
  filter: 'open',
  notice: null,
  async load(project) {
    const list = inTauri ? await commands.commentList(project) : [...(memory.get(project)?.values() ?? [])]
    set({ project, comments: [...list].sort((a, b) => a.number - b.number) })
  },
  async put(c) {
    const project = get().project
    if (!project) return null
    // Shown at once; the stored copy (with its number) replaces it when Rust answers.
    if (get().comments.some((x) => x.id === c.id))
      set({ comments: get().comments.map((x) => (x.id === c.id ? { ...c, number: x.number } : x)) })
    let out: Comment
    if (inTauri) out = await commands.commentPut(project, c)
    else {
      const m = memory.get(project) ?? new Map<string, Comment>()
      memory.set(project, m)
      const was = m.get(c.id)
      const number = was?.number ?? Math.max(0, ...[...m.values()].map((x) => x.number)) + 1
      out = { ...c, number, created: was?.created ?? (c.created || Date.now()), updated: Date.now() }
      m.set(c.id, out)
    }
    await get().load(project)
    return out
  },
  async remove(id) {
    const project = get().project
    if (!project) return
    if (inTauri) await commands.commentRemove(project, id)
    else memory.get(project)?.delete(id)
    if (get().active === id) set({ active: null })
    await get().load(project)
  },
  async answer(id, answer) {
    const project = get().project
    if (!project) return
    if (inTauri) await commands.commentAnswer(project, id, answer)
    else {
      const c = memory.get(project)?.get(id)
      if (c)
        await get().put({
          ...c,
          answer,
          status: 'resolved',
          replies: [...c.replies, { author: 'user:local', text: answer, at: Date.now() }],
        })
    }
    await get().load(project)
  },
  set: (p) => set(p),
}))

let id = 0
export const newCommentId = () => `c${Date.now().toString(36)}${(id++).toString(36)}`

export function blankComment(d: Draft, text: string): Comment {
  return {
    id: newCommentId(),
    page: d.page,
    anchor: d.anchor,
    kind: d.kind,
    text,
    author: 'user:local',
    status: 'open',
    replies: [],
    created: Date.now(),
    updated: Date.now(),
    number: 0,
    agent: null,
    to: null,
    thread: null,
    before: null,
    after: null,
    crop: null,
    afterCrop: null,
    context: null,
    handoff: false,
    drawing: d.drawing ?? null,
    choices: [],
    answer: null,
    color: d.color ?? null,
    removed: false,
    marks: d.marks ?? [],
  }
}

/** Follows comment changes made elsewhere (agents, collaborators). */
let listening = false
export async function listenReview() {
  if (!inTauri || listening) return
  listening = true
  const { listen } = await import('@tauri-apps/api/event')
  await listen<{ project: string; what: string }>('design-changed', (e) => {
    if (e.payload.what === 'comments' && e.payload.project === useReview.getState().project)
      void useReview.getState().load(e.payload.project)
  })
}

export const STATUS_LABEL: Record<string, string> = {
  open: 'Open',
  queued: 'Queued',
  working: 'Working',
  review: 'Needs review',
  resolved: 'Resolved',
  reopened: 'Reopened',
}
