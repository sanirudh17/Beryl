// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Canvas gestures: select, move, resize, marquee, draw. Each previews live (frame boxes in the
 * live store, element styles through the frame runtime) and commits once on release, as one
 * engine call, so one gesture is one undo step.
 */

import { commands } from '../bindings'
import { frameBox, useDoc } from '../doc/store'
import { type Op, styleOf } from '../doc/types'
import { useUi } from '../state/ui'
import { addPresetFrame } from './commands'
import { sendToFrame } from './FrameView'
import { fromPoints, intersects, type Rect, settle, snap, union } from './geometry'
import { endGesture, useLive } from './live'
import type { Handle } from './Overlay'
import { deeper, hitPath, pick, rootOf, useSel, worldRect } from './selection'

export interface Pt {
  x: number
  y: number
}

const DRAG = 3
const SNAP_PX = 6

type Gesture =
  | { kind: 'marquee'; start: Pt; scope: string | null; base: string[] }
  | { kind: 'frames'; start: Pt; orig: Map<string, Rect> }
  | { kind: 'abs'; start: Pt; id: string; frame: string; orig: Rect; left: number; top: number }
  | { kind: 'reorder'; start: Pt; id: string; frame: string; target: { before?: string; after?: string } | null }
  | { kind: 'resize'; start: Pt; handle: Handle; orig: Rect; ids: string[]; el: string | null; scale: boolean }
  | { kind: 'draw'; start: Pt; tool: 'frame' | 'rect' | 'ellipse' | 'text'; frame: string | null }

let g: Gesture | null = null
let pending: { start: Pt; screen: Pt; make: () => Gesture | null; clickOnly?: () => void } | null = null

const px = (v: number) => `${Math.round(v * 100) / 100}px`
const num = (v: string | undefined) => (v && /^-?[\d.]+px$/.test(v) ? Number.parseFloat(v) : null)

function isAbsolute(id: string) {
  const st = styleOf(useDoc.getState().nodes.get(id))
  return st.position === 'absolute' || st.position === 'fixed'
}

function otherFrames(exclude: string[]): Rect[] {
  const { nodes, children } = useDoc.getState()
  return (children.get('') ?? [])
    .filter((id) => !exclude.includes(id) && !nodes.get(id)?.hidden)
    .map((id) => frameBox(nodes.get(id)))
}

function siblingsRects(id: string): Rect[] {
  const { nodes, children } = useDoc.getState()
  const parent = nodes.get(id)?.parent
  if (!parent) return []
  const out: Rect[] = []
  const pr = worldRect(parent)
  if (pr) out.push(pr)
  for (const s of children.get(parent) ?? []) {
    if (s === id) continue
    const r = worldRect(s)
    if (r) out.push(r)
  }
  return out
}

/** The grid layers and frames keep to, when Snap to grid is on: frames to the canvas's dots,
 * layers to 8 px steps from their parent's corner. */
const FRAME_STEP = 20
const LAYER_STEP = 8
function gridFor(id: string | null) {
  if (!useUi.getState().snapGrid) return null
  if (!id) return { step: FRAME_STEP, from: { x: 0, y: 0 } }
  const parent = useDoc.getState().nodes.get(id)?.parent
  const r = parent ? worldRect(parent) : null
  return r && { step: LAYER_STEP, from: { x: r.x, y: r.y } }
}

function threshold() {
  return SNAP_PX / useUi.getState().zoom
}

// ---- Starting gestures --------------------------------------------------------------------

/**
 * Pointer down on the canvas (not on a handle or a frame label), move tool. In design mode
 * (BUILD §6, Gui's pattern) nothing moves: a click picks the innermost layer under the pointer
 * and a drag boxes layers in; the canvas then hands the selection to the dock as picks.
 */
export function downMove(p: Pt, screen: Pt, mods: { shift: boolean; ctrl: boolean; design?: boolean }) {
  const sel = useSel.getState()
  const { nodes } = useDoc.getState()
  const path = hitPath(p.x, p.y)
  if (mods.design) {
    const frame = (path[0] as string | undefined) ?? null
    const inner = (path[path.length - 1] as string | undefined) ?? null
    pending = {
      start: p,
      screen,
      make: () => ({ kind: 'marquee', start: p, scope: frame, base: mods.shift ? sel.ids : [] }),
      clickOnly: () => (inner ? (mods.shift ? sel.toggle(inner) : sel.set([inner])) : sel.set([])),
    }
    return
  }
  if (!path.length) {
    pending = {
      start: p,
      screen,
      make: () => ({ kind: 'marquee', start: p, scope: null, base: mods.shift ? sel.ids : [] }),
      clickOnly: () => !mods.shift && sel.set([]),
    }
    return
  }
  const target = pick(path, sel.ids, mods.ctrl)
  if (!target) return
  const frame = path[0] as string
  const onFrameBackground = target === frame && path.length === 1

  if (onFrameBackground && !sel.ids.includes(frame)) {
    // Dragging a frame's empty area selects its children; a click selects the frame.
    pending = {
      start: p,
      screen,
      make: () => ({ kind: 'marquee', start: p, scope: frame, base: mods.shift ? sel.ids : [] }),
      clickOnly: () => (mods.shift ? sel.toggle(frame) : sel.set([frame])),
    }
    return
  }

  const wasSelected = sel.ids.includes(target)
  if (mods.shift) sel.toggle(target)
  else if (!wasSelected) sel.set([target])
  const ids = useSel.getState().ids
  if (!ids.includes(target) || nodes.get(target)?.locked) return

  pending = {
    start: p,
    screen,
    make: () => startMove(p, useSel.getState().ids, target),
    clickOnly: () => {
      if (mods.shift || !wasSelected) return
      if (ids.length > 1) return sel.set([target])
      // A second click on a selected container picks what is under the pointer inside it.
      const inner = deeper(path, target)
      if (inner && !nodes.get(inner)?.locked) sel.set([inner])
    },
  }
}

function startMove(start: Pt, ids: string[], grabbed: string): Gesture | null {
  const { nodes } = useDoc.getState()
  const frames = ids.filter((id) => nodes.get(id)?.kind === 'frame' && !nodes.get(id)?.parent)
  if (frames.length === ids.length) {
    return { kind: 'frames', start, orig: new Map(frames.map((id) => [id, frameBox(nodes.get(id))])) }
  }
  const frame = rootOf(nodes, grabbed)
  const orig = worldRect(grabbed)
  if (!frame || !orig) return null
  if (isAbsolute(grabbed)) {
    const st = styleOf(nodes.get(grabbed))
    const fb = frameBox(nodes.get(frame))
    const parentRect = worldRect(nodes.get(grabbed)?.parent ?? frame) ?? fb
    return {
      kind: 'abs',
      start,
      id: grabbed,
      frame,
      orig,
      left: num(st.left) ?? orig.x - parentRect.x,
      top: num(st.top) ?? orig.y - parentRect.y,
    }
  }
  return { kind: 'reorder', start, id: grabbed, frame, target: null }
}

export function downHandle(p: Pt, screen: Pt, handle: Handle) {
  const { nodes } = useDoc.getState()
  const ids = useSel.getState().ids
  const rects = ids.map((id) => worldRect(id)).filter((r): r is Rect => !!r)
  const orig = union(rects)
  if (!orig) return
  const allFrames = ids.every((id) => nodes.get(id)?.kind === 'frame' && !nodes.get(id)?.parent)
  const el = !allFrames && ids.length === 1 ? (ids[0] ?? null) : null
  if (!allFrames && !el) return
  g = { kind: 'resize', start: p, handle, orig, ids, el, scale: useUi.getState().tool === 'scale' }
  void screen
}

export function downFrameLabel(p: Pt, id: string, shift: boolean) {
  const sel = useSel.getState()
  if (shift) sel.toggle(id)
  else if (!sel.ids.includes(id)) sel.set([id])
  const ids = useSel.getState().ids.filter((x) => useDoc.getState().nodes.get(x)?.kind === 'frame')
  const { nodes } = useDoc.getState()
  g = { kind: 'frames', start: p, orig: new Map(ids.map((x) => [x, frameBox(nodes.get(x))])) }
}

export function downDraw(p: Pt, screen: Pt, tool: 'frame' | 'rect' | 'ellipse' | 'text') {
  const path = hitPath(p.x, p.y)
  const frame = path[0] ?? null
  pending = {
    start: p,
    screen,
    make: () => ({ kind: 'draw', start: p, tool, frame }),
    clickOnly: () => {
      g = { kind: 'draw', start: p, tool, frame }
      void finishDraw(p, true)
      g = null
    },
  }
}

// ---- Moving -------------------------------------------------------------------------------

export function move(p: Pt, screen: Pt, mods: { shift: boolean; alt: boolean }) {
  if (pending && !g) {
    if (Math.hypot(screen.x - pending.screen.x, screen.y - pending.screen.y) < DRAG) return
    g = pending.make()
    pending = null
  }
  if (!g) return
  const live = useLive.getState()
  const dx = p.x - g.start.x
  const dy = p.y - g.start.y

  switch (g.kind) {
    case 'marquee': {
      const m = fromPoints(g.start.x, g.start.y, p.x, p.y)
      live.set({ marquee: m })
      const { nodes, children } = useDoc.getState()
      const pool = g.scope ? (children.get(g.scope) ?? []) : (children.get('') ?? [])
      const hit = pool.filter((id) => {
        const n = nodes.get(id)
        if (!n || n.hidden || n.locked) return false
        const r = worldRect(id)
        return !!r && intersects(r, m)
      })
      useSel.getState().set([...g.base, ...hit])
      break
    }
    case 'frames': {
      const all = union([...g.orig.values()])
      if (!all) return
      const s = settle(
        { ...all, x: all.x + dx, y: all.y + dy },
        otherFrames([...g.orig.keys()]),
        threshold(),
        gridFor(null),
      )
      const boxes = new Map<string, Rect>()
      for (const [id, r] of g.orig)
        boxes.set(id, { ...r, x: Math.round(r.x + dx + s.dx), y: Math.round(r.y + dy + s.dy) })
      live.set({ boxes, guides: s.guides, spacing: s.spacing })
      break
    }
    case 'abs': {
      const s = settle(
        { ...g.orig, x: g.orig.x + dx, y: g.orig.y + dy },
        siblingsRects(g.id),
        threshold(),
        gridFor(g.id),
      )
      const left = Math.round(g.left + dx + s.dx)
      const top = Math.round(g.top + dy + s.dy)
      sendToFrame(g.frame, {
        t: 'preview',
        id: g.id,
        style: [
          ['left', px(left)],
          ['top', px(top)],
        ],
      })
      live.set({ guides: s.guides, spacing: s.spacing })
      break
    }
    case 'reorder': {
      const { nodes, children } = useDoc.getState()
      const n = nodes.get(g.id)
      if (!n?.parent) return
      const parentStyle = styleOf(nodes.get(n.parent))
      const display = parentStyle.display ?? ''
      const dir = parentStyle['flex-direction'] ?? 'row'
      const horizontal = (display.includes('flex') && dir.startsWith('row')) || display.includes('grid')
      const dragged = g.id
      const sibs = (children.get(n.parent) ?? []).filter((id) => id !== dragged && !nodes.get(id)?.hidden)
      const rects = sibs.map((id) => worldRect(id))
      let index = 0
      rects.forEach((r) => {
        if (!r) return
        const c = horizontal ? r.x + r.w / 2 : r.y + r.h / 2
        if ((horizontal ? p.x : p.y) > c) index++
      })
      const pr = worldRect(n.parent)
      const ref = rects[Math.min(index, rects.length - 1)]
      if (!pr || !ref) {
        g.target = null
        live.set({ drop: null })
        return
      }
      const at = index < rects.length ? (horizontal ? ref.x : ref.y) : horizontal ? ref.x + ref.w : ref.y + ref.h
      g.target = index < sibs.length ? { before: sibs[index] } : { after: sibs[sibs.length - 1] }
      live.set({
        drop: horizontal
          ? { x1: at, y1: ref.y, x2: at, y2: ref.y + ref.h }
          : { x1: ref.x, y1: at, x2: ref.x + ref.w, y2: at },
      })
      break
    }
    case 'resize': {
      if (g.scale) {
        const out = scaled(g.orig, g.handle, dx, dy)
        const k = out.w / Math.max(1, g.orig.w)
        const doc = useDoc.getState()
        if (g.el) {
          const frame = rootOf(doc.nodes, g.el)
          // `zoom` lays out exactly like the scaled layer will. It counts for left and top too.
          const at = placeStyle(g, out).map(([p, v]): [string, string] => [p, px((num(v) ?? 0) / k)])
          if (frame) sendToFrame(frame, { t: 'preview', id: g.el, style: [['zoom', String(k)], ...at] })
        } else {
          for (const id of g.ids) sendToFrame(id, { t: 'preview', id, style: [['zoom', String(k)]] })
          live.set({ boxes: scaleBoxes(g, out) })
        }
        live.set({ scale: k })
        ;(g as { last?: Rect }).last = out
        break
      }
      const r = resized(g.orig, g.handle, dx, dy, mods.shift)
      let out = r
      let guides: ReturnType<typeof snap>['guides'] = []
      const h = g.handle
      const edges = {
        x: (h.includes('w') ? ['start'] : h.includes('e') ? ['end'] : []) as ('start' | 'end')[],
        y: (h.includes('n') ? ['start'] : h.includes('s') ? ['end'] : []) as ('start' | 'end')[],
      }
      const others = g.el ? siblingsRects(g.el) : otherFrames(g.ids)
      const s = snap(r, others, threshold(), edges)
      out = {
        x: h.includes('w') ? r.x + s.dx : r.x,
        y: h.includes('n') ? r.y + s.dy : r.y,
        w: Math.max(1, r.w + (h.includes('w') ? -s.dx : h.includes('e') ? s.dx : 0)),
        h: Math.max(1, r.h + (h.includes('n') ? -s.dy : h.includes('s') ? s.dy : 0)),
      }
      out = { x: Math.round(out.x), y: Math.round(out.y), w: Math.round(out.w), h: Math.round(out.h) }
      guides = s.guides
      if (g.el) {
        const frame = rootOf(useDoc.getState().nodes, g.el)
        if (frame) sendToFrame(frame, { t: 'preview', id: g.el, style: elementResizeStyle(g, out) })
      } else {
        live.set({ boxes: scaleBoxes(g, out) })
      }
      live.set({ guides })
      ;(g as { last?: Rect }).last = out
      break
    }
    case 'draw':
      live.set({ draft: fromPoints(g.start.x, g.start.y, p.x, p.y) })
      break
  }
}

function resized(o: Rect, h: Handle, dx: number, dy: number, keepRatio: boolean): Rect {
  let x0 = o.x
  let y0 = o.y
  let x1 = o.x + o.w
  let y1 = o.y + o.h
  if (h.includes('w')) x0 += dx
  if (h.includes('e')) x1 += dx
  if (h.includes('n')) y0 += dy
  if (h.includes('s')) y1 += dy
  let w = Math.max(1, x1 - x0)
  let hh = Math.max(1, y1 - y0)
  if (keepRatio && o.w > 0 && o.h > 0) {
    const k = Math.max(w / o.w, hh / o.h)
    w = o.w * k
    hh = o.h * k
    if (h.includes('w')) x0 = x1 - w
    if (h.includes('n')) y0 = y1 - hh
  }
  return { x: Math.min(x0, x1), y: Math.min(y0, y1), w, h: hh }
}

/** Like `resized`, always in proportion; a side handle scales by its own side. */
function scaled(o: Rect, h: Handle, dx: number, dy: number): Rect {
  const kx = h.includes('e') ? (o.w + dx) / o.w : h.includes('w') ? (o.w - dx) / o.w : null
  const ky = h.includes('s') ? (o.h + dy) / o.h : h.includes('n') ? (o.h - dy) / o.h : null
  const raw = kx !== null && ky !== null ? (Math.abs(kx - 1) > Math.abs(ky - 1) ? kx : ky) : (kx ?? ky ?? 1)
  const k = Math.min(20, Math.max(0.05, raw))
  const [w, hh] = [o.w * k, o.h * k]
  return { x: h.includes('w') ? o.x + o.w - w : o.x, y: h.includes('n') ? o.y + o.h - hh : o.y, w, h: hh }
}

/** Where an absolute layer stands after a drag from its left or top side. */
function placeStyle(gs: Extract<Gesture, { kind: 'resize' }>, out: Rect): [string, string][] {
  if (!gs.el || !isAbsolute(gs.el)) return []
  const st = styleOf(useDoc.getState().nodes.get(gs.el))
  const at: [string, string][] = []
  if (st.left !== undefined) at.push(['left', px((num(st.left) ?? 0) + (out.x - gs.orig.x))])
  if (st.top !== undefined) at.push(['top', px((num(st.top) ?? 0) + (out.y - gs.orig.y))])
  return at
}

/** Writes a finished scale: the selection and everything in it, one step of undo. */
async function finishScale(cur: Extract<Gesture, { kind: 'resize' }>, out: Rect, boxes: Map<string, Rect>) {
  const { project, pageId, nodes, say } = useDoc.getState()
  if (!project || !pageId) return
  const k = out.w / Math.max(1, cur.orig.w)
  const extra: Op[] = []
  if (cur.el) {
    const n = nodes.get(cur.el)
    const styles = Object.fromEntries(placeStyle(cur, out))
    // A layer as wide as its column keeps the width it was scaled to.
    if (n?.kind === 'el' && !isAbsolute(cur.el) && num(styleOf(n).width) === null) styles.width = px(Math.round(out.w))
    if (Object.keys(styles).length) extra.push({ op: 'set_styles', id: cur.el, styles })
  }
  const at = [...boxes].map(([id, b]): [string, number, number] => [id, b.x, b.y])
  await commands
    .scaleLayers(project.id, pageId, cur.ids, Math.round(k * 1000) / 1000, at, extra)
    .catch((e) => say(String(e), 'error'))
  for (const id of cur.ids) {
    const frame = cur.el ? rootOf(nodes, id) : id
    if (frame) sendToFrame(frame, { t: 'preview', id, style: null })
  }
}

function scaleBoxes(gs: Extract<Gesture, { kind: 'resize' }>, out: Rect): Map<string, Rect> {
  const { nodes } = useDoc.getState()
  const boxes = new Map<string, Rect>()
  const o = gs.orig
  for (const id of gs.ids) {
    const b = frameBox(nodes.get(id))
    const kx = out.w / Math.max(1, o.w)
    const ky = out.h / Math.max(1, o.h)
    boxes.set(id, {
      x: Math.round(out.x + (b.x - o.x) * kx),
      y: Math.round(out.y + (b.y - o.y) * ky),
      w: Math.max(1, Math.round(b.w * kx)),
      h: Math.max(1, Math.round(b.h * ky)),
    })
  }
  return boxes
}

function elementResizeStyle(gs: Extract<Gesture, { kind: 'resize' }>, out: Rect): [string, string][] {
  const h = gs.handle
  const style: [string, string][] = []
  if (h.includes('e') || h.includes('w')) style.push(['width', px(out.w)])
  if (h.includes('n') || h.includes('s')) style.push(['height', px(out.h)])
  if (gs.el && isAbsolute(gs.el)) {
    const st = styleOf(useDoc.getState().nodes.get(gs.el))
    if (h.includes('w')) style.push(['left', px((num(st.left) ?? 0) + (out.x - gs.orig.x))])
    if (h.includes('n')) style.push(['top', px((num(st.top) ?? 0) + (out.y - gs.orig.y))])
  }
  return style
}

// ---- Finishing ----------------------------------------------------------------------------

export async function up(p: Pt) {
  const doc = useDoc.getState()
  const live = useLive.getState()
  if (pending && !g) {
    pending.clickOnly?.()
    pending = null
    return
  }
  const cur = g
  g = null
  pending = null
  if (!cur) return
  try {
    switch (cur.kind) {
      case 'frames':
        for (const [id, b] of live.boxes) await doc.updateFrame(id, b)
        break
      case 'abs': {
        const dx = p.x - cur.start.x
        const dy = p.y - cur.start.y
        const s = settle(
          { ...cur.orig, x: cur.orig.x + dx, y: cur.orig.y + dy },
          siblingsRects(cur.id),
          threshold(),
          gridFor(cur.id),
        )
        const r = await doc.ops(cur.frame, [
          {
            op: 'set_styles',
            id: cur.id,
            styles: { left: px(Math.round(cur.left + dx + s.dx)), top: px(Math.round(cur.top + dy + s.dy)) },
          },
        ])
        if (!r) sendToFrame(cur.frame, { t: 'preview', id: cur.id, style: null })
        break
      }
      case 'reorder':
        if (cur.target) await doc.ops(cur.frame, [{ op: 'move', id: cur.id, position: cur.target as never }])
        break
      case 'resize': {
        const out = (cur as { last?: Rect }).last
        if (!out) break
        if (cur.scale) {
          await finishScale(cur, out, live.boxes)
          break
        }
        if (cur.el) {
          const frame = rootOf(doc.nodes, cur.el)
          if (frame) {
            const styles = Object.fromEntries(elementResizeStyle(cur, out))
            const r = await doc.ops(frame, [{ op: 'set_styles', id: cur.el, styles }])
            if (!r) sendToFrame(frame, { t: 'preview', id: cur.el, style: null })
          }
        } else {
          for (const [id, b] of live.boxes) await doc.updateFrame(id, b)
        }
        break
      }
      case 'draw':
        await finishDraw(p, false, cur)
        break
      case 'marquee':
        break
    }
  } finally {
    endGesture()
  }
}

async function finishDraw(p: Pt, click: boolean, cur?: Gesture) {
  const gs = (cur ?? g) as Extract<Gesture, { kind: 'draw' }> | null
  if (!gs) return
  const doc = useDoc.getState()
  const ui = useUi.getState()
  const sel = useSel.getState()
  let r = fromPoints(gs.start.x, gs.start.y, p.x, p.y)
  if (gs.tool === 'frame' && gs.frame && (click || r.w < 2 || r.h < 2)) {
    // A click inside a design never drops a page on top of it: the new frame goes beside the others.
    await addPresetFrame({ name: `Frame ${(doc.children.get('') ?? []).length + 1}`, w: 800, h: 600 })
    ui.setTool('move')
    return
  }
  // Drawn inside a frame, it is a box in that frame (below); on the open canvas, a new frame.
  if (gs.tool === 'frame' && !gs.frame) {
    if (click || r.w < 2 || r.h < 2) r = { x: Math.round(p.x), y: Math.round(p.y), w: 800, h: 600 }
    const n = (doc.children.get('') ?? []).length + 1
    const id = await doc.createFrame(
      { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.w), h: Math.round(r.h) },
      `Frame ${n}`,
    )
    if (id) sel.set([id])
    ui.setTool('move')
    return
  }
  if (!gs.frame) {
    doc.say('Draw inside a frame. Make one with the frame tool (A) first.')
    return
  }
  const fb = frameBox(doc.nodes.get(gs.frame))
  if (click || r.w < 2 || r.h < 2) r = { x: p.x, y: p.y, w: 100, h: 100 }
  const x = Math.round(r.x - fb.x)
  const y = Math.round(r.y - fb.y)
  let html: string
  if (gs.tool === 'text') {
    html = `<p data-b-name="Text" style="position: absolute; left: ${x}px; top: ${y}px; margin: 0; font-family: Inter, sans-serif; font-size: 16px; line-height: 1.4; color: #111111; white-space: nowrap">Text</p>`
  } else {
    const radius = gs.tool === 'ellipse' ? '; border-radius: 50%' : ''
    const name = gs.tool === 'ellipse' ? 'Ellipse' : gs.tool === 'frame' ? 'Frame' : 'Rectangle'
    const fill = gs.tool === 'frame' ? '#ffffff' : '#d9d9d9'
    html = `<div data-b-name="${name}" style="position: absolute; left: ${x}px; top: ${y}px; width: ${Math.round(r.w)}px; height: ${Math.round(r.h)}px; background: ${fill}${radius}"></div>`
  }
  const res = await doc.ops(gs.frame, [{ op: 'insert_html', parent: gs.frame, html, position: 'last' }])
  const created = res?.created[0]
  ui.setTool('move')
  if (!created) return
  sel.set([created])
  if (gs.tool === 'text') sel.setEditing(created)
}

/** Double-click: one level deeper, or into a text to edit it. */
export function doubleClick(p: Pt) {
  const sel = useSel.getState()
  const { nodes } = useDoc.getState()
  const path = hitPath(p.x, p.y)
  if (!path.length) return
  const current = sel.ids.find((id) => path.includes(id)) ?? null
  // A selected vector opens its anchors (D-161).
  if (current && nodes.get(current)?.kind === 'svg' && !nodes.get(current)?.locked) {
    useUi.getState().setPathEditing(current)
    return
  }
  const next = current && nodes.get(current)?.kind === 'text' ? current : (deeper(path, current) ?? current)
  if (!next) return
  sel.set([next])
  if (nodes.get(next)?.kind === 'text' && !nodes.get(next)?.locked) sel.setEditing(next)
}

/** Hover target under the pointer at the selection's depth. */
export function hoverAt(p: Pt, ctrl: boolean) {
  if (g) return
  const path = hitPath(p.x, p.y)
  const id = pick(path, useSel.getState().ids, ctrl)
  if (useSel.getState().hover !== id) useSel.getState().setHover(id)
}

/** Esc while drawing: what was being drawn is dropped. */
export function cancelGesture() {
  pending = null
  g = null
  endGesture()
}

export const gestureActive = () => !!g
