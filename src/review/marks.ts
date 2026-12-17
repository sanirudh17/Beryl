// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Marks on a comment (D-220): boxes, ellipses, arrows, pen strokes and words drawn on the design
 * while writing a comment. Each is kept in frame coordinates with the layers under it, so the
 * agent reads exactly where it is; until the comment is saved each can be moved, recoloured,
 * resized in stroke, deleted, undone and redone.
 *
 * This module holds the drawing state and the pure geometry (tested in marks.test.ts); the
 * canvas layer and the mark bar are in MarkLayer.tsx.
 */

import { create } from 'zustand'

export type MarkTool = 'box' | 'ellipse' | 'arrow' | 'text' | 'pen'
/** A mark as the canvas works with it (the stored form, `Comment['marks']`, allows nulls). */
export interface Mark {
  id: string
  tool: MarkTool
  points: [number, number][]
  color: string
  width: number
  text: string | null
  layers: string[]
}

/** A stored comment's marks, with any null coordinates read as 0. */
export function marksOf(c: {
  marks?:
    | {
        id: string
        tool: string
        points: [number | null, number | null][]
        color: string
        width: number | null
        text?: string | null
        layers?: string[]
      }[]
    | null
}): Mark[] {
  return (c.marks ?? []).map((m) => ({
    id: m.id,
    tool: m.tool as MarkTool,
    points: m.points.map(([x, y]) => [x ?? 0, y ?? 0] as [number, number]),
    color: m.color,
    width: m.width ?? 3,
    text: m.text ?? null,
    layers: m.layers ?? [],
  }))
}
type P = { x: number; y: number }

/** The swatches, in the order the bar shows them. Red first: it reads on almost any design. */
export const MARK_COLORS = [
  { hex: '#e5484d', name: 'Red' },
  { hex: '#f76b15', name: 'Orange' },
  { hex: '#ffc53d', name: 'Yellow' },
  { hex: '#30a46c', name: 'Green' },
  { hex: '#2f6feb', name: 'Blue' },
  { hex: '#8e4ec6', name: 'Violet' },
  { hex: '#111111', name: 'Black' },
  { hex: '#ffffff', name: 'White' },
] as const

export const STROKES = [1.5, 2, 3, 4, 6, 8, 12] as const
export const TEXT_SIZES = [12, 14, 16, 20, 24, 32, 48] as const
const MAX_MARKS = 40

/** The drawing state (the tool itself is the review tool, `useReview().tool`). */
interface MarkState {
  color: string
  stroke: number
  size: number
  sel: string | null
  past: Mark[][]
  future: Mark[][]
  set: (p: Partial<Pick<MarkState, 'color' | 'stroke' | 'size' | 'sel'>>) => void
  reset: () => void
}

export const useMarks = create<MarkState>((set) => ({
  color: MARK_COLORS[0].hex,
  stroke: 3,
  size: 20,
  sel: null,
  past: [],
  future: [],
  set: (p) => set(p),
  reset: () => set({ sel: null, past: [], future: [] }),
}))

let seq = 0
export const newMarkId = () => `m${Date.now().toString(36)}${(seq++).toString(36)}`

/** A mark's bounds in frame coordinates. */
export function bounds(m: Pick<Mark, 'points'>): { x: number; y: number; w: number; h: number } {
  if (!m.points.length) return { x: 0, y: 0, w: 0, h: 0 }
  const xs = m.points.map((p) => p[0])
  const ys = m.points.map((p) => p[1])
  const x = Math.min(...xs)
  const y = Math.min(...ys)
  return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y }
}

/** A text mark's box, from its size and words (an estimate: the agent gets the point). */
export function textBox(m: Mark): { x: number; y: number; w: number; h: number } {
  const [x, y] = m.points[0] ?? [0, 0]
  const lines = (m.text ?? '').split('\n')
  const longest = Math.max(1, ...lines.map((l) => l.length))
  return { x, y, w: longest * m.width * 0.56, h: lines.length * m.width * 1.25 }
}

export function markBox(m: Mark) {
  return m.tool === 'text' ? textBox(m) : bounds(m)
}

/** Moves a mark by dx, dy in frame pixels. */
export function moved(m: Mark, dx: number, dy: number): Mark {
  return { ...m, points: m.points.map(([x, y]) => [x + dx, y + dy] as [number, number]) }
}

/** Distance from p to the segment a–b. */
function toSegment(p: P, a: P, b: P): number {
  const dx = b.x - a.x
  const dy = b.y - a.y
  const len = dx * dx + dy * dy
  const t = len ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / len)) : 0
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy))
}

/**
 * Whether frame point p is on the mark, within `slop` frame pixels: on the stroke of a box,
 * ellipse, arrow or pen line (an open shape is not filled, so what is inside it stays clickable),
 * or inside a text mark's box.
 */
export function hits(m: Mark, p: P, slop: number): boolean {
  const pts = m.points.map(([x, y]) => ({ x, y }))
  const reach = slop + m.width / 2
  if (m.tool === 'text') {
    const b = textBox(m)
    return p.x >= b.x - slop && p.x <= b.x + b.w + slop && p.y >= b.y - slop && p.y <= b.y + b.h + slop
  }
  if (m.tool === 'box') {
    const b = bounds(m)
    const c = [
      { x: b.x, y: b.y },
      { x: b.x + b.w, y: b.y },
      { x: b.x + b.w, y: b.y + b.h },
      { x: b.x, y: b.y + b.h },
    ]
    return c.some((a, i) => toSegment(p, a, c[(i + 1) % 4] as P) <= reach)
  }
  const a0 = pts[0]
  const z0 = pts[pts.length - 1]
  if (a0 && z0 && (m.tool === 'ellipse' || m.tool === 'arrow')) {
    // On the line as it is drawn: the loop, or the curve.
    const line = m.tool === 'ellipse' ? loopPoints(a0, z0, 48) : arrowPoints(a0, z0)
    for (let i = 1; i < line.length; i++) if (toSegment(p, line[i - 1] as P, line[i] as P) <= reach) return true
    return false
  }
  for (let i = 1; i < pts.length; i++) if (toSegment(p, pts[i - 1] as P, pts[i] as P) <= reach) return true
  return pts.length === 1 && Math.hypot(p.x - (pts[0] as P).x, p.y - (pts[0] as P).y) <= reach
}

/** The top mark under p (the last drawn wins). */
export function markAt(marks: Mark[], p: P, slop: number): Mark | null {
  for (let i = marks.length - 1; i >= 0; i--) if (hits(marks[i] as Mark, p, slop)) return marks[i] as Mark
  return null
}

/** Drops points closer than `min` to the last kept one: a pen stroke stays light. */
export function thin(points: [number, number][], min = 1.5): [number, number][] {
  const out: [number, number][] = []
  for (const p of points) {
    const last = out[out.length - 1]
    if (!last || Math.hypot(p[0] - last[0], p[1] - last[1]) >= min) out.push(p)
  }
  const end = points[points.length - 1]
  if (end && out[out.length - 1] !== end && out.length > 1) out[out.length - 1] = end
  return out.slice(0, 4000)
}

/** A smooth SVG path through screen points (quadratic curves through the midpoints). */
export function smoothPath(pts: P[]): string {
  if (!pts.length) return ''
  const [a] = pts as [P]
  if (pts.length < 3) return `M${a.x},${a.y} ${pts.map((p) => `L${p.x},${p.y}`).join(' ')}`
  let d = `M${a.x},${a.y}`
  for (let i = 1; i < pts.length - 1; i++) {
    const p = pts[i] as P
    const n = pts[i + 1] as P
    d += ` Q${p.x},${p.y} ${(p.x + n.x) / 2},${(p.y + n.y) / 2}`
  }
  const z = pts[pts.length - 1] as P
  return `${d} L${z.x},${z.y}`
}

/** The two barbs of an arrowhead at b, pointing from a, sized for the stroke width. */
export function arrowHead(a: P, b: P, width: number): [P, P] {
  const ang = Math.atan2(b.y - a.y, b.x - a.x)
  const len = Math.min(Math.max(10, width * 3.6), Math.hypot(b.x - a.x, b.y - a.y) * 0.6)
  const at = (s: number) => ({ x: b.x - len * Math.cos(ang + s), y: b.y - len * Math.sin(ang + s) })
  return [at(0.48), at(-0.48)]
}

/**
 * An ellipse as a marker draws one (D-220): a loop that starts just inside the shape and runs a
 * little past its start, ending just outside, so the two ends overlap like a pen's.
 */
export function loopPoints(a: P, z: P, n = 72): P[] {
  const cx = (a.x + z.x) / 2
  const cy = (a.y + z.y) / 2
  const rx = Math.abs(z.x - a.x) / 2
  const ry = Math.abs(z.y - a.y) / 2
  const t0 = -2.35
  const span = Math.PI * 2 + 0.5
  return Array.from({ length: n + 1 }, (_, i) => {
    const f = i / n
    const k = 0.955 + 0.09 * f
    const t = t0 + span * f
    return { x: cx + rx * k * Math.cos(t), y: cy + ry * k * Math.sin(t) }
  })
}

/** An arrow's bend: the control point of a gentle curve that bows upward, as a hand draws one. */
export function arrowControl(a: P, z: P): P {
  const dx = z.x - a.x
  const dy = z.y - a.y
  const len = Math.hypot(dx, dy)
  if (len < 1) return a
  let nx = -dy / len
  let ny = dx / len
  if (ny > 0) {
    nx = -nx
    ny = -ny
  }
  const bend = Math.min(len * 0.12, 48)
  return { x: (a.x + z.x) / 2 + nx * bend, y: (a.y + z.y) / 2 + ny * bend }
}

/** Points along an arrow's curve, for hit-testing. */
function arrowPoints(a: P, z: P, n = 24): P[] {
  const c = arrowControl(a, z)
  return Array.from({ length: n + 1 }, (_, i) => {
    const t = i / n
    const u = 1 - t
    return { x: u * u * a.x + 2 * u * t * c.x + t * t * z.x, y: u * u * a.y + 2 * u * t * c.y + t * t * z.y }
  })
}

/**
 * A mark's outline as one SVG path in mapped (screen or image) coordinates: what the canvas draws
 * and what the crop sent to the agent paints, so the two always match. Text marks have none.
 */
export function markPath(m: Mark, map: (p: P) => P, scale: number): string {
  const pts = m.points.map(([x, y]) => ({ x, y }))
  const a = pts[0]
  const z = pts[pts.length - 1]
  if (!a || !z || m.tool === 'text') return ''
  const f = (n: number) => Math.round(n * 100) / 100
  if (m.tool === 'box') {
    const p = map({ x: Math.min(a.x, z.x), y: Math.min(a.y, z.y) })
    const q = map({ x: Math.max(a.x, z.x), y: Math.max(a.y, z.y) })
    const w = q.x - p.x
    const h = q.y - p.y
    const r = Math.max(0, Math.min(4 * scale, w / 2, h / 2))
    return `M${f(p.x + r)},${f(p.y)} H${f(q.x - r)} A${f(r)},${f(r)} 0 0 1 ${f(q.x)},${f(p.y + r)} V${f(q.y - r)} A${f(r)},${f(r)} 0 0 1 ${f(q.x - r)},${f(q.y)} H${f(p.x + r)} A${f(r)},${f(r)} 0 0 1 ${f(p.x)},${f(q.y - r)} V${f(p.y + r)} A${f(r)},${f(r)} 0 0 1 ${f(p.x + r)},${f(p.y)} Z`
  }
  if (m.tool === 'ellipse') return smoothPath(loopPoints(a, z).map(map))
  if (m.tool === 'arrow') {
    const A = map(a)
    const Z = map(z)
    const C = map(arrowControl(a, z))
    // The head follows the curve's last direction and is sized by the whole arrow.
    const t = Math.hypot(Z.x - C.x, Z.y - C.y) || 1
    const L = Math.hypot(Z.x - A.x, Z.y - A.y)
    const from = { x: Z.x - ((Z.x - C.x) / t) * L, y: Z.y - ((Z.y - C.y) / t) * L }
    const [h1, h2] = arrowHead(from, Z, m.width * scale)
    return `M${f(A.x)},${f(A.y)} Q${f(C.x)},${f(C.y)} ${f(Z.x)},${f(Z.y)} M${f(h1.x)},${f(h1.y)} L${f(Z.x)},${f(Z.y)} L${f(h2.x)},${f(h2.y)}`
  }
  return smoothPath(pts.map(map))
}

/** The shadow under every mark: a little below it and soft, so it reads on light and dark designs. */
export const MARK_SHADOW = { dy: 1, blur: 2.5, color: 'rgb(0 0 0 / 0.28)' }

/** Where a mark points: an arrow's head, the middle of anything else. */
export function focus(m: Mark): P {
  if (m.tool === 'arrow') {
    const [x, y] = m.points[m.points.length - 1] ?? [0, 0]
    return { x, y }
  }
  const b = markBox(m)
  return { x: b.x + b.w / 2, y: b.y + b.h / 2 }
}

/** A plain colour name for a hex colour (matches the Rust side's names). */
export function colorName(hex: string): string {
  const named = MARK_COLORS.find((c) => c.hex.toLowerCase() === hex.toLowerCase())
  if (named) return named.name.toLowerCase()
  return 'coloured'
}

/**
 * One line per mark for the agent's brief: what it is, where (frame pixels) and what it sits on.
 * `name` turns a layer id into its name.
 */
export function describeMarks(marks: Mark[], name: (id: string) => string | null): string[] {
  const r = Math.round
  return marks.map((m, i) => {
    const b = bounds(m)
    let what: string
    if (m.tool === 'arrow') {
      const [a = [0, 0], z = [0, 0]] = [m.points[0], m.points[m.points.length - 1]]
      what = `arrow from ${r(a[0])}, ${r(a[1])} to ${r(z[0])}, ${r(z[1])} (it points at the end)`
    } else if (m.tool === 'text') what = `text “${(m.text ?? '').replace(/\n/g, ' ')}” at ${r(b.x)}, ${r(b.y)}`
    else if (m.tool === 'pen') what = `freehand stroke over ${r(b.x)}, ${r(b.y)}, ${r(b.w)} × ${r(b.h)}`
    else what = `${m.tool} around ${r(b.x)}, ${r(b.y)}, ${r(b.w)} × ${r(b.h)}`
    const on = m.layers.slice(0, 3).map((id) => {
      const n = name(id)
      return n ? `${n} (${id})` : id
    })
    return `${i + 1}. ${colorName(m.color)} ${what}${on.length ? `, on ${on.join(' › ')}` : ''}`
  })
}

/** Pushes the marks as they were onto the undo stack. */
export function remember(before: Mark[]) {
  const s = useMarks.getState()
  useMarks.setState({ past: [...s.past, before].slice(-100), future: [] })
}

export function canAdd(marks: Mark[]) {
  return marks.length < MAX_MARKS
}

/** Draws marks onto a 2D canvas: `map` turns frame points into canvas pixels, `scale` sizes strokes. */
export function paintMarks(
  g: CanvasRenderingContext2D,
  marks: Mark[],
  map: (x: number, y: number) => P,
  scale: number,
) {
  g.save()
  g.lineCap = 'round'
  g.lineJoin = 'round'
  g.shadowColor = MARK_SHADOW.color
  g.shadowOffsetY = MARK_SHADOW.dy * scale
  g.shadowBlur = MARK_SHADOW.blur * scale
  for (const m of marks) {
    const pts = m.points.map(([x, y]) => map(x, y))
    g.strokeStyle = m.color
    g.fillStyle = m.color
    g.lineWidth = m.width * scale
    const a = pts[0]
    const z = pts[pts.length - 1]
    if (!a || !z) continue
    if (m.tool === 'text') {
      g.font = `600 ${m.width * scale}px "Inter Variable", "Inter", system-ui, sans-serif`
      g.textBaseline = 'top'
      ;(m.text ?? '').split('\n').forEach((line, i) => {
        g.fillText(line, a.x, a.y + i * m.width * scale * 1.25)
      })
      continue
    }
    g.stroke(new Path2D(markPath(m, (p) => map(p.x, p.y), scale)))
  }
  g.restore()
}
