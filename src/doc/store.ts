// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The webview's read-only mirror of the open page. It is filled by the engine's patches and never
 * written directly: every change goes out as ops (or frame commands) and comes back as a patch.
 */

import { create } from 'zustand'
import { backend, type OpenProject } from './backend'
import { type Box, type DocPatch, type NodeData, type Op, type PageInfo, toBox } from './types'

export type Toast = { id: number; text: string; tone: 'info' | 'error' }

interface DocState {
  project: OpenProject | null
  pages: PageInfo[]
  pageId: string | null
  nodes: Map<string, NodeData>
  /** Children in order, keyed by parent id; top-level frames under ''. */
  children: Map<string, string[]>
  revs: Map<string, number>
  /** Bumped on every patch, for consumers that index nodes themselves. */
  version: number
  sub: number | null
  toast: Toast | null
  /** Writes sent to the engine and not yet answered (the action row's save state). */
  pending: number
  /** The last write failed; cleared by the next one that succeeds. */
  saveError: boolean
  /** Bumped by every write that succeeds, for autosave versions and thumbnails. */
  edits: number

  /** Shows a project's page (its first page when none is given), leaving the previous one. */
  show: (project: OpenProject, pageId?: string | null) => Promise<void>
  /** Leaves the open page: the home screen shows nothing. */
  hide: () => Promise<void>
  switchPage: (id: string) => Promise<void>
  addPage: () => Promise<void>
  renamePage: (id: string, name: string) => Promise<void>
  /** Deletes a page and its frames; the view moves to the first page left. */
  deletePage: (id: string) => Promise<void>
  /** Re-reads the page list (an agent added, renamed or removed a page); leaves a removed page. */
  refreshPages: () => Promise<void>
  applyPatch: (p: DocPatch) => void
  /** Sends ops for one frame; reports refusals as a toast. Returns null when refused. */
  ops: (frame: string, ops: Op[]) => Promise<import('./types').OpsResult | null>
  createFrame: (box: Box, name?: string | null) => Promise<string | null>
  updateFrame: (id: string, box: Box) => Promise<void>
  deleteFrames: (ids: string[]) => Promise<void>
  /** Moves frames to another page, or to a new one (null). The view stays where it is. */
  moveFrames: (ids: string[], to: string | null) => Promise<void>
  undo: () => Promise<void>
  redo: () => Promise<void>
  say: (text: string, tone?: Toast['tone']) => void
}

function index(nodes: Map<string, NodeData>): Map<string, string[]> {
  const children = new Map<string, NodeData[]>()
  for (const n of nodes.values()) {
    const k = n.parent ?? ''
    let list = children.get(k)
    if (!list) {
      list = []
      children.set(k, list)
    }
    list.push(n)
  }
  const out = new Map<string, string[]>()
  for (const [k, list] of children) {
    list.sort((a, b) => (a.order < b.order ? -1 : a.order > b.order ? 1 : a.id < b.id ? -1 : 1))
    out.set(
      k,
      list.map((n) => n.id),
    )
  }
  return out
}

let toastSeq = 0

const patchListeners = new Set<(p: DocPatch) => void>()
/** Every patch as it lands, for views that update incrementally (the frames). */
export function onPatch(fn: (p: DocPatch) => void): () => void {
  patchListeners.add(fn)
  return () => patchListeners.delete(fn)
}

export const useDoc = create<DocState>((set, get) => {
  const ctx = () => {
    const { project, pageId } = get()
    if (!project || !pageId) throw new Error('no page open')
    return { project: project.id, page: pageId }
  }
  const guard = async <T>(f: () => Promise<T>): Promise<T | null> => {
    set((s) => ({ pending: s.pending + 1 }))
    try {
      const out = await f()
      set((s) => ({ pending: s.pending - 1, saveError: false, edits: s.edits + 1 }))
      return out
    } catch (e) {
      set((s) => ({ pending: s.pending - 1, saveError: true }))
      get().say(String((e as Error)?.message ?? e), 'error')
      return null
    }
  }
  /** Only the latest show/load wins when tabs switch quickly. */
  let loadSeq = 0
  const leave = async () => {
    const { project, sub } = get()
    if (project && sub != null) {
      set({ sub: null })
      await backend.unsubscribe(project.id, sub).catch(() => {})
    }
  }
  const load = async (pageId: string) => {
    const seqNow = ++loadSeq
    await leave()
    const { project } = get()
    if (!project) return
    const s = await backend.subscribe(project.id, pageId, (p) => {
      if (p.page === get().pageId) get().applyPatch(p)
    })
    if (seqNow !== loadSeq || get().project?.id !== project.id) {
      await backend.unsubscribe(project.id, s.id).catch(() => {})
      return
    }
    const nodes = new Map(s.nodes.map((n) => [n.id, n]))
    set((st) => ({ pageId, sub: s.id, nodes, children: index(nodes), revs: new Map(), version: st.version + 1 }))
  }

  return {
    project: null,
    pages: [],
    pageId: null,
    nodes: new Map(),
    children: new Map(),
    revs: new Map(),
    version: 0,
    sub: null,
    toast: null,

    pending: 0,
    saveError: false,
    edits: 0,

    async show(project, pageId) {
      if (get().project?.id === project.id && pageId && get().pageId === pageId && get().sub != null) return
      // Everything for the new page is fetched first and swapped in at once (D-203): emptying the
      // canvas before loading tore every frame down and drew the canvas twice per tab switch.
      const seqNow = ++loadSeq
      await leave()
      const pages = await backend.pages(project.id)
      const target = pages.find((p) => p.id === pageId) ?? pages[0]
      if (!target) {
        if (seqNow === loadSeq)
          set((st) => ({
            project,
            pages,
            pageId: null,
            nodes: new Map(),
            children: new Map(),
            version: st.version + 1,
          }))
        return
      }
      const s = await backend.subscribe(project.id, target.id, (p) => {
        if (get().project?.id === project.id && p.page === get().pageId) get().applyPatch(p)
      })
      if (seqNow !== loadSeq) {
        await backend.unsubscribe(project.id, s.id).catch(() => {})
        return
      }
      const nodes = new Map(s.nodes.map((n) => [n.id, n]))
      set((st) => ({
        project,
        pages,
        pageId: target.id,
        sub: s.id,
        nodes,
        children: index(nodes),
        revs: new Map(),
        version: st.version + 1,
      }))
    },
    async hide() {
      ++loadSeq
      await leave()
      set((st) => ({
        project: null,
        pages: [],
        pageId: null,
        nodes: new Map(),
        children: new Map(),
        version: st.version + 1,
      }))
    },
    async switchPage(id) {
      // Without a subscription another page is on its way in: going back must still win.
      if (id !== get().pageId || get().sub == null) await load(id)
    },
    async addPage() {
      const { project, pages } = get()
      if (!project) return
      const p = await backend.createPage(project.id, `Page ${pages.length + 1}`)
      set({ pages: [...pages, p] })
      await load(p.id)
    },
    async renamePage(id, name) {
      const { project } = get()
      if (!project || !name.trim()) return
      await backend.renamePage(project.id, id, name.trim())
      set((s) => ({ pages: s.pages.map((p) => (p.id === id ? { ...p, name: name.trim() } : p)) }))
    },
    async deletePage(id) {
      const { project, pages } = get()
      if (!project || pages.length <= 1) return
      await backend.deletePage(project.id, id)
      await get().refreshPages()
    },
    async refreshPages() {
      const { project, pageId } = get()
      if (!project) return
      const pages = await backend.pages(project.id)
      if (get().project?.id !== project.id) return
      set({ pages })
      const first = pages[0]
      if (pageId && !pages.some((p) => p.id === pageId) && first) await load(first.id)
    },
    applyPatch(p) {
      set((s) => {
        const nodes = new Map(s.nodes)
        // Only parents whose children came, went or moved are updated; a style or text change
        // (most of an agent's stream) leaves the tree index as it is. Track added/removed ids
        // per touched parent so we never scan every node on the page.
        const touched = new Set<string>()
        const added = new Map<string, string[]>()
        const removed = new Map<string, Set<string>>()
        const addTo = (parent: string, id: string) => {
          let list = added.get(parent)
          if (!list) {
            list = []
            added.set(parent, list)
          }
          list.push(id)
        }
        const removeFrom = (parent: string, id: string) => {
          let set = removed.get(parent)
          if (!set) {
            set = new Set()
            removed.set(parent, set)
          }
          set.add(id)
        }
        for (const id of p.del) {
          const prev = nodes.get(id)
          if (prev) {
            const pk = prev.parent ?? ''
            touched.add(pk)
            removeFrom(pk, id)
          }
          nodes.delete(id)
        }
        for (const n of p.put) {
          const prev = nodes.get(n.id)
          const nextParent = n.parent ?? ''
          if (!prev) {
            touched.add(nextParent)
            addTo(nextParent, n.id)
          } else {
            const prevParent = prev.parent ?? ''
            if (prevParent !== nextParent) {
              touched.add(prevParent)
              touched.add(nextParent)
              removeFrom(prevParent, n.id)
              addTo(nextParent, n.id)
            } else if (prev.order !== n.order) {
              touched.add(nextParent)
            }
          }
          nodes.set(n.id, n)
        }
        let children = s.children
        if (touched.size > 64) children = index(nodes)
        else if (touched.size) {
          children = new Map(s.children)
          for (const parent of touched) {
            const rem = removed.get(parent)
            const add = added.get(parent)
            const cur = s.children.get(parent)
            const ids: string[] = []
            const seen = new Set<string>()
            if (cur) {
              for (const id of cur) {
                if (rem?.has(id)) continue
                const n = nodes.get(id)
                if (!n || (n.parent ?? '') !== parent) continue
                ids.push(id)
                seen.add(id)
              }
            }
            if (add) {
              for (const id of add) {
                if (seen.has(id)) continue
                const n = nodes.get(id)
                if (!n || (n.parent ?? '') !== parent) continue
                ids.push(id)
                seen.add(id)
              }
            }
            if (!ids.length) {
              children.delete(parent)
              continue
            }
            ids.sort((aId, bId) => {
              const a = nodes.get(aId)
              const b = nodes.get(bId)
              if (!a || !b) return aId < bId ? -1 : 1
              return a.order < b.order ? -1 : a.order > b.order ? 1 : a.id < b.id ? -1 : 1
            })
            children.set(parent, ids)
          }
          // A deleted container's own list goes with it.
          for (const id of p.del) if (!nodes.has(id)) children.delete(id)
        }
        const revs = new Map(s.revs)
        for (const f of p.frames) revs.set(f.frame, f.rev)
        return { nodes, children, revs, version: s.version + 1 }
      })
      for (const fn of patchListeners) fn(p)
    },
    ops: (frame, ops) =>
      guard(async () => {
        const c = ctx()
        const r = await backend.applyOps(c.project, c.page, frame, ops)
        if (!r.applied && r.conflicts.length) get().say(r.conflicts[0]?.reason ?? 'That change conflicted', 'error')
        else if (r.dropped.length) get().say(r.dropped.join('; '), 'info')
        return r
      }),
    createFrame: (box, name = null) =>
      guard(async () => {
        const c = ctx()
        return backend.createFrame(c.project, c.page, name, box)
      }),
    updateFrame: async (id, box) => {
      await guard(async () => {
        const c = ctx()
        await backend.updateFrame(c.project, c.page, id, box)
      })
    },
    deleteFrames: async (ids) => {
      await guard(async () => {
        const c = ctx()
        await backend.deleteFrames(c.project, c.page, ids)
      })
    },
    moveFrames: async (ids, to) => {
      await guard(async () => {
        const c = ctx()
        let target = get().pages.find((p) => p.id === to)
        if (!target) {
          target = await backend.createPage(c.project, `Page ${get().pages.length + 1}`)
          await get().refreshPages()
        }
        const { links } = await backend.moveFrames(c.project, c.page, target.id, ids)
        const what = ids.length === 1 ? 'Frame' : `${ids.length} frames`
        const cut = links ? `. ${links} prototype ${links === 1 ? 'link leads' : 'links lead'} to another page now` : ''
        get().say(`${what} moved to ${target.name}${cut}`)
      })
    },
    undo: async () => {
      await guard(async () => {
        const c = ctx()
        await backend.undo(c.project, c.page)
      })
    },
    redo: async () => {
      await guard(async () => {
        const c = ctx()
        await backend.redo(c.project, c.page)
      })
    },
    say(text, tone = 'info') {
      const id = ++toastSeq
      set({ toast: { id, text, tone } })
      setTimeout(() => {
        if (get().toast?.id === id) set({ toast: null })
      }, 4000)
    },
  }
})

// ---- Tree helpers ---------------------------------------------------------------------------

export const frameBox = (n: NodeData | undefined): Box => toBox(n?.frame)

export function ancestors(nodes: Map<string, NodeData>, id: string): string[] {
  const out: string[] = []
  let cur = nodes.get(id)?.parent
  while (cur) {
    out.push(cur)
    cur = nodes.get(cur)?.parent
  }
  return out
}

export function frameOf(nodes: Map<string, NodeData>, id: string): string | null {
  const n = nodes.get(id)
  if (!n) return null
  if (n.kind === 'frame') return n.id
  return n.root ?? ancestors(nodes, id).at(-1) ?? null
}
