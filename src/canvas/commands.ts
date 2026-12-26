// SPDX-License-Identifier: AGPL-3.0-only
/** Canvas commands shared by shortcuts, menus and the palette. */

import { backend } from '../doc/backend'
import { frameBox, useDoc } from '../doc/store'
import type { Box, NodeData, Op } from '../doc/types'
import { styleOf } from '../doc/types'
import { useUi } from '../state/ui'
import { clearRight, type Rect, union } from './geometry'
import { useMeasure } from './measure'
import { rootOf, useSel, worldRect } from './selection'

/** The canvas area not covered by islands, in canvas px; set by the canvas. */
export const viewport = { left: 0, right: 0, top: 52, bottom: 64, width: 0, height: 0 }
/** Sent on `window` when the canvas's size changes, for views that read `viewport` (the minimap). */
export const VIEWPORT_EVENT = 'beryl:viewport'

export const ZOOM_MIN = 0.02
export const ZOOM_MAX = 64

/** Zooms to `next`, keeping the canvas point under (cx, cy) still; default: the visible centre. */
export function zoomAt(next: number, cx?: number, cy?: number) {
  const s = useUi.getState()
  const zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, next))
  const x = cx ?? viewport.left + (viewport.width - viewport.left - viewport.right) / 2
  const y = cy ?? viewport.top + (viewport.height - viewport.top - viewport.bottom) / 2
  const k = zoom / s.zoom
  s.setView({ zoom, panX: x - (x - s.panX) * k, panY: y - (y - s.panY) * k })
}
export const zoomIn = () => zoomAt(useUi.getState().zoom * 1.25)
export const zoomOut = () => zoomAt(useUi.getState().zoom / 1.25)
export const zoomTo100 = () => zoomAt(1)

export function zoomToRect(r: Rect | null, max = 1) {
  if (!r || r.w <= 0 || r.h <= 0) return
  const w = viewport.width - viewport.left - viewport.right - 64
  const h = viewport.height - viewport.top - viewport.bottom - 64
  if (w <= 0 || h <= 0) return
  const zoom = Math.min(max, w / r.w, h / r.h)
  useUi.getState().setView({
    zoom,
    panX: viewport.left + 32 + (w - r.w * zoom) / 2 - r.x * zoom,
    panY: viewport.top + 32 + (h - r.h * zoom) / 2 - r.y * zoom,
  })
}

export function zoomToFit() {
  const { nodes, children } = useDoc.getState()
  zoomToRect(union((children.get('') ?? []).map((id) => frameBox(nodes.get(id)))))
}

/**
 * Brings a rect into view: nothing moves while it is wholly in view (unless `force`); otherwise
 * the view jumps at once to centre it, at the current zoom (or `zoom`, if given), zooming out only
 * as far as it needs to fit.
 */
export function revealRect(r: Rect | null, opts: { force?: boolean; zoom?: number } = {}) {
  if (!r || r.w <= 0 || r.h <= 0) return
  const s = useUi.getState()
  const w = viewport.width - viewport.left - viewport.right
  const h = viewport.height - viewport.top - viewport.bottom
  if (w <= 0 || h <= 0) return
  const x = r.x * s.zoom + s.panX
  const y = r.y * s.zoom + s.panY
  const inView =
    x >= viewport.left &&
    y >= viewport.top &&
    x + r.w * s.zoom <= viewport.left + w &&
    y + r.h * s.zoom <= viewport.top + h
  if (inView && !opts.force) return
  const zoom = Math.min(opts.zoom ?? s.zoom, (w - 64) / r.w, (h - 64) / r.h)
  s.setView({
    zoom,
    panX: viewport.left + (w - r.w * zoom) / 2 - r.x * zoom,
    panY: viewport.top + (h - r.h * zoom) / 2 - r.y * zoom,
  })
}

/** Where to look for a layer now: its own box, else the nearest parent's that has one, else its frame's. */
function revealBox(id: string): { r: Rect | null; own: boolean } {
  const { nodes } = useDoc.getState()
  for (let cur: string | undefined = id; cur; cur = nodes.get(cur)?.parent ?? undefined) {
    const r = worldRect(cur)
    if (r && r.w > 0 && r.h > 0) return { r, own: cur === id }
  }
  return { r: null, own: false }
}

/** Stops the last pick from settling, once another pick or your own pan or zoom takes over. */
let settling: (() => void) | null = null

/**
 * Shows a layer picked in Layers (D-237): nothing moves while it is wholly in view, unless `force`
 * (a layer in another frame than the one you were in); otherwise the view jumps to it at once.
 * Chromium pauses a frame while it is off screen, so the frame may not have measured the layer
 * yet, or may have measured it before it last changed. So this shows what it can at once (the
 * layer, else its nearest measured parent, else its frame), and, as the frame measures on screen,
 * settles on the layer itself at the zoom you had. Your own pan or zoom, or another pick, ends it.
 */
export function revealLayer(id: string, force = false) {
  settling?.()
  const { nodes } = useDoc.getState()
  const frame = rootOf(nodes, id)
  const zoom = useUi.getState().zoom
  const first = revealBox(id)
  revealRect(first.r, { force })
  if (!frame || frame === id) return
  let own = first.own
  let ours = false
  const stop = () => {
    offMeasure()
    offView()
    clearTimeout(timer)
    if (settling === stop) settling = null
  }
  const offView = useUi.subscribe((s, prev) => {
    if (!ours && (s.zoom !== prev.zoom || s.panX !== prev.panX || s.panY !== prev.panY)) stop()
  })
  const offMeasure = useMeasure.subscribe((s, prev) => {
    if (s.frames.get(frame) === prev.frames.get(frame)) return
    const r = worldRect(id)
    if (!r || r.w <= 0 || r.h <= 0) return
    ours = true
    // First time the layer itself is known: land on it, at your zoom; after that, only follow it
    // if a late layout change (a font, an image) moves it out of view.
    revealRect(r, own ? { zoom } : { force: true, zoom })
    ours = false
    if (!own) {
      own = true
      clearTimeout(timer)
      timer = setTimeout(stop, 2000)
    }
  })
  // A frame that is still loading (a cold start, a big page) can take seconds to measure: wait up
  // to 10 s for the layer itself, then follow it for 2 s more.
  let timer = setTimeout(stop, own ? 2000 : 10_000)
  settling = stop
}

/** Brings these frames or layers into view (an agent's `zoom_to`); none fits the page. */
export function zoomToIds(ids: string[]) {
  const rects = ids.map((id) => worldRect(id)).filter((r): r is Rect => !!r)
  if (rects.length) zoomToRect(union(rects), 8)
  else zoomToFit()
}

export function zoomToSelection() {
  zoomToRect(
    union(
      useSel
        .getState()
        .ids.map((id) => worldRect(id))
        .filter((r): r is Rect => !!r),
    ),
    8,
  )
}

/** Groups element ops by the frame they belong to; frames themselves go through frame commands. */
export function byFrame(ids: string[]) {
  const { nodes } = useDoc.getState()
  const frames: string[] = []
  const els = new Map<string, string[]>()
  for (const id of ids) {
    const n = nodes.get(id)
    if (!n || n.locked) continue
    if (n.kind === 'frame' && !n.parent) {
      frames.push(id)
      continue
    }
    const f = rootOf(nodes, id)
    if (!f) continue
    els.set(f, [...(els.get(f) ?? []), id])
  }
  return { frames, els }
}

export async function deleteSelection() {
  const doc = useDoc.getState()
  const sel = useSel.getState()
  const { frames, els } = byFrame(sel.ids)
  // A layer inside a frame that is also being deleted goes with it.
  for (const [f, ids] of els) if (!frames.includes(f)) await doc.ops(f, [{ op: 'delete', ids }])
  if (frames.length) await doc.deleteFrames(frames)
  sel.set([])
}

export async function duplicateSelection() {
  const doc = useDoc.getState()
  const sel = useSel.getState()
  const { frames, els } = byFrame(sel.ids)
  const made: string[] = []
  for (const [f, ids] of els) {
    const r = await doc.ops(
      f,
      ids.map((id) => ({ op: 'duplicate', id }) as Op),
    )
    for (const id of ids) {
      const copy = r?.idMap.find(([a]) => a === id)?.[1]
      if (copy) made.push(copy)
    }
  }
  // Frame copies land to the right together, keeping their arrangement, clear of other frames.
  const boxOf = (f: string) => frameBox(doc.nodes.get(f))
  const all = (doc.children.get('') ?? []).filter((f) => doc.nodes.get(f)?.frame)
  const dx = frames.length ? clearRight(frames.map(boxOf), all.map(boxOf), 80) : 0
  for (const f of frames) {
    const n = doc.nodes.get(f)
    if (!n) continue
    const b = boxOf(f)
    const id = await cloneFrame(
      { name: `${n.name ?? 'Frame'} copy`, style: n.style, html: await copyChildrenHtml(f), ...frameLinks(n) },
      { ...b, x: b.x + dx },
    )
    if (id) made.push(id)
  }
  if (made.length) sel.set(made)
}

/** A frame's contents, for copies. */
export interface FrameCopy {
  name: string
  style: [string, string][]
  html: string
  /** Its theme, style and breakpoint links, and the project they belong to. */
  link?: [string, string][]
  from?: string
}

/** What a copy needs to look the same: without its theme, a dark frame's copy came out light. */
export const frameLinks = (n: NodeData): Pick<FrameCopy, 'link' | 'from'> => ({
  link: (n.link ?? []).filter(([k]) => ['theme', 'taste', 'screen'].includes(k) || k.startsWith('bp-')),
  from: useDoc.getState().project?.id,
})

/** Makes a new frame at `box` from a copy; returns its id. */
export async function cloneFrame(src: FrameCopy, box: Box): Promise<string | null> {
  const doc = useDoc.getState()
  const id = await doc.createFrame(box, src.name)
  if (!id) return null
  if (src.html) await doc.ops(id, [{ op: 'insert_html', parent: id, html: src.html, position: 'last' }])
  const style = src.style.filter(([k]) => k !== 'background')
  const bg = src.style.find(([k]) => k === 'background')?.[1] ?? '#ffffff'
  // Another project knows light and dark, not this one's own modes and styles.
  const home = src.from === doc.project?.id
  const link = (src.link ?? []).filter(
    ([k, v]) => home || k.startsWith('bp-') || (k === 'theme' && ['light', 'dark'].includes(v)),
  )
  await doc.ops(id, [
    { op: 'set_styles', id, styles: Object.fromEntries([...style, ['background', bg]]) },
    ...(link.length ? [{ op: 'set_link', ids: [id], link: Object.fromEntries(link) } as Op] : []),
  ])
  return id
}

export async function copyChildrenHtml(frame: string): Promise<string> {
  const { project, pageId, children } = useDoc.getState()
  if (!project || !pageId) return ''
  const parts = await Promise.all((children.get(frame) ?? []).map((c) => backend.html(project.id, pageId, c, true)))
  return parts.join('')
}

/** Arrow keys: 1 px, or 10 px with Shift. Frames move their box; absolute layers their offsets. */
export async function nudge(dx: number, dy: number) {
  const doc = useDoc.getState()
  const { frames, els } = byFrame(useSel.getState().ids)
  for (const f of frames) {
    const b = frameBox(doc.nodes.get(f))
    await doc.updateFrame(f, { ...b, x: b.x + dx, y: b.y + dy })
  }
  for (const [f, ids] of els) {
    const ops: Op[] = []
    for (const id of ids) {
      const st = styleOf(doc.nodes.get(id))
      if (st.position !== 'absolute') continue
      const l = Number.parseFloat(st.left ?? '0') || 0
      const t = Number.parseFloat(st.top ?? '0') || 0
      ops.push({ op: 'set_styles', id, styles: { left: `${l + dx}px`, top: `${t + dy}px` } })
    }
    if (ops.length) await doc.ops(f, ops)
  }
}

export function selectChildren() {
  const { children, nodes } = useDoc.getState()
  const sel = useSel.getState()
  const first = sel.ids[0]
  if (sel.ids.length === 1 && first && nodes.get(first)?.kind === 'text') {
    sel.setEditing(first)
    return
  }
  const kids = sel.ids.flatMap((id) => children.get(id) ?? []).filter((id) => !nodes.get(id)?.locked)
  if (kids.length) sel.set(kids)
}

export function selectParents() {
  const { nodes } = useDoc.getState()
  const sel = useSel.getState()
  const parents = sel.ids.map((id) => nodes.get(id)?.parent).filter((p): p is string => !!p)
  sel.set(parents)
}

export function selectAll() {
  const { nodes, children } = useDoc.getState()
  const sel = useSel.getState()
  const parent = sel.ids.length ? (nodes.get(sel.ids[0] as string)?.parent ?? '') : ''
  sel.set((children.get(parent) ?? []).filter((id) => !nodes.get(id)?.locked && !nodes.get(id)?.hidden))
}

/**
 * A new frame at a preset's size (0.4.0): beside the rightmost frame, top-aligned with it, or in
 * the middle of the view on an empty page. It is selected and brought into view.
 */
export async function addPresetFrame(p: { name: string; w: number; h: number }) {
  const doc = useDoc.getState()
  const ui = useUi.getState()
  const tops = (doc.children.get('') ?? []).map((id) => frameBox(doc.nodes.get(id)))
  let x: number
  let y: number
  if (tops.length) {
    const right = tops.reduce((a, b) => (b.x + b.w > a.x + a.w ? b : a))
    x = right.x + right.w + 80
    y = right.y
  } else {
    const cx = viewport.left + (viewport.width - viewport.left - viewport.right) / 2
    const cy = viewport.top + (viewport.height - viewport.top - viewport.bottom) / 2
    x = (cx - ui.panX) / ui.zoom - p.w / 2
    y = (cy - ui.panY) / ui.zoom - p.h / 2
  }
  const id = await doc.createFrame({ x: Math.round(x), y: Math.round(y), w: p.w, h: p.h }, p.name)
  if (!id) return
  useSel.getState().set([id])
  ui.setTool('move')
  revealRect({ x: Math.round(x), y: Math.round(y), w: p.w, h: p.h })
}
