// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Selection and hit-testing. Hits are resolved against the measurement cache, never the frames'
 * DOM. Clicking picks at the depth of the current selection (Figma's rule): a frame's direct
 * child first, a sibling of what is selected next, Ctrl for the deepest layer, double-click (or
 * Enter) to go one level in and Shift+Enter to come back out. Wrappers that fill their parent are
 * passed through, and a click on a selected container goes one level in.
 */

import { create } from 'zustand'
import { frameBox, useDoc } from '../doc/store'
import type { NodeData } from '../doc/types'
import { contains, type Rect } from './geometry'
import { useMeasure } from './measure'

interface SelState {
  ids: string[]
  hover: string | null
  editing: string | null
  set: (ids: string[]) => void
  toggle: (id: string) => void
  setHover: (id: string | null) => void
  setEditing: (id: string | null) => void
}

export const useSel = create<SelState>((set) => ({
  ids: [],
  hover: null,
  editing: null,
  set: (ids) => set({ ids: [...new Set(ids)] }),
  toggle: (id) => set((s) => ({ ids: s.ids.includes(id) ? s.ids.filter((x) => x !== id) : [...s.ids, id] })),
  setHover: (hover) => set({ hover }),
  setEditing: (editing) => set({ editing }),
}))

/** Drops selected ids that no longer exist (after a delete, an undo or a remote change). */
useDoc.subscribe((s, prev) => {
  if (s.nodes === prev.nodes) return
  const sel = useSel.getState()
  const ids = sel.ids.filter((id) => s.nodes.has(id))
  if (ids.length !== sel.ids.length) useSel.setState({ ids })
  if (sel.hover && !s.nodes.has(sel.hover)) useSel.setState({ hover: null })
  if (sel.editing && !s.nodes.has(sel.editing)) useSel.setState({ editing: null })
})

export function rootOf(nodes: Map<string, NodeData>, id: string): string | null {
  let n = nodes.get(id)
  while (n?.parent) n = nodes.get(n.parent)
  return n?.kind === 'frame' ? n.id : null
}

/** A layer's rect in world units: frames from their box, the rest from measurement. */
export function worldRect(id: string): Rect | null {
  const { nodes } = useDoc.getState()
  const n = nodes.get(id)
  if (!n) return null
  if (n.kind === 'frame' && !n.parent) return frameBox(n)
  const f = rootOf(nodes, id)
  if (!f) return null
  const fb = frameBox(nodes.get(f))
  const r = useMeasure.getState().frames.get(f)?.get(id)
  return r ? { x: fb.x + r.x, y: fb.y + r.y, w: r.w, h: r.h } : null
}

/** The chain of layers under a world point, from its frame to the deepest layer. */
export function hitPath(wx: number, wy: number): string[] {
  const { nodes, children } = useDoc.getState()
  const measured = useMeasure.getState().frames
  const top = children.get('') ?? []
  for (let i = top.length - 1; i >= 0; i--) {
    const fid = top[i] as string
    const f = nodes.get(fid)
    if (!f || f.hidden || f.locked) continue
    const fb = frameBox(f)
    if (!contains(fb, wx, wy)) continue
    const path = [fid]
    const rects = measured.get(fid)
    const lx = wx - fb.x
    const ly = wy - fb.y
    let cur = fid
    for (;;) {
      const kids = children.get(cur) ?? []
      let next: string | null = null
      for (let k = kids.length - 1; k >= 0; k--) {
        const id = kids[k] as string
        const n = nodes.get(id)
        const r = rects?.get(id)
        if (!n || !r || n.hidden || n.locked) continue
        if (contains(r, lx, ly)) {
          next = id
          break
        }
      }
      if (!next) break
      path.push(next)
      cur = next
    }
    return path
  }
  return []
}

/** Which layer of a hit path a click selects, given what is selected now. */
export function pick(path: string[], selected: string[], deep: boolean): string | null {
  if (!path.length) return null
  if (deep) return path.at(-1) ?? null
  const { nodes } = useDoc.getState()
  let best = -1
  for (const s of selected) {
    const i = path.indexOf(s)
    // A selected frame is a way in, not a wall: clicking inside it picks its child.
    const isTopFrame = i === 0 && !nodes.get(s)?.parent
    if (i >= 0) best = Math.max(best, isTopFrame && path.length > 1 ? 1 : i)
    const parent = nodes.get(s)?.parent
    const j = parent ? path.indexOf(parent) : -1
    if (j >= 0 && j + 1 < path.length) best = Math.max(best, j + 1)
  }
  return passThrough(path, best >= 0 ? best : path.length > 1 ? 1 : 0)
}

/** Style that makes a layer visible by itself: a fill, a border, a shadow, an outline. */
const PAINT =
  /^(background|background-color|background-image|border|border-(top|right|bottom|left)|border-width|box-shadow|outline|backdrop-filter)$/
const PAINT_CLASS = /(^|\s)(bg-|border|shadow|ring|outline-|backdrop-)/

/** A layout-only wrapper: no text of its own and nothing painted, so nothing to point at. */
function plainWrapper(id: string): boolean {
  const n = useDoc.getState().nodes.get(id)
  if (n?.kind !== 'el') return false
  if (n.text.some((r) => r.text.trim())) return false
  if (n.svg || ['img', 'svg', 'video', 'canvas', 'input', 'button', 'a', 'textarea', 'select'].includes(n.tag))
    return false
  for (const [k, v] of n.style) {
    if (PAINT.test(k) && v && !/^(none|0|0px|transparent)$/.test(v.trim())) return false
  }
  const cls = n.attrs.find(([k]) => k === 'class')?.[1] ?? ''
  return !PAINT_CLASS.test(cls)
}

/**
 * Wrappers are no place to stop: a layer that fills its parent (a full-size <main>), or one that
 * only lays things out (padding, flex, grid) without painting anything, passes the click on to
 * what is inside it, so the text or card under the pointer is one click away however it is wrapped.
 */
function passThrough(path: string[], k: number): string | null {
  let i = k
  while (i >= 1 && i + 1 < path.length) {
    const id = path[i] as string
    const me = worldRect(id)
    const parent = worldRect(path[i - 1] as string)
    const fills = !!me && !!parent && me.w * me.h >= 0.92 * parent.w * parent.h
    if (!fills && !plainWrapper(id)) break
    i++
  }
  return path[i] ?? null
}

/** Double-click: one level deeper along the path than the current pick. */
export function deeper(path: string[], current: string | null): string | null {
  if (!current) return path[1] ?? path[0] ?? null
  const i = path.indexOf(current)
  return i >= 0 && i + 1 < path.length ? (path[i + 1] ?? null) : null
}
