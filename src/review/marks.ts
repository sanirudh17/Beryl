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
  if (m.tool === 'ellipse') {
    const b = bounds(m)
    const rx = b.w / 2
    const ry = b.h / 2
    if (rx < 1 || ry < 1) return toSegment(p, pts[0] as P, pts[pts.length - 1] as P) <= reach
    const nx = (p.x - (b.x + rx)) / rx
    const ny = (p.y - (b.y + ry)) / ry
    // Distance from the outline, roughly, in frame pixels.
    return Math.abs(Math.hypot(nx, ny) - 1) * Math.min(rx, ry) <= reach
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
  const len = Math.min(Math.max(10, width * 4), Math.hypot(b.x - a.x, b.y - a.y) * 0.6)
  const at = (s: number) => ({ x: b.x - len * Math.cos(ang + s), y: b.y - len * Math.sin(ang + s) })
  return [at(0.5), at(-0.5)]
}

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
    g.beginPath()
    if (m.tool === 'box') {
      const x = Math.min(a.x, z.x)
      const y = Math.min(a.y, z.y)
      g.roundRect(x, y, Math.abs(z.x - a.x), Math.abs(z.y - a.y), 4 * scale)
    } else if (m.tool === 'ellipse') {
      g.ellipse((a.x + z.x) / 2, (a.y + z.y) / 2, Math.abs(z.x - a.x) / 2, Math.abs(z.y - a.y) / 2, 0, 0, Math.PI * 2)
    } else if (m.tool === 'arrow') {
      g.moveTo(a.x, a.y)
      g.lineTo(z.x, z.y)
      const [h1, h2] = arrowHead(a, z, m.width * scale)
      g.moveTo(h1.x, h1.y)
      g.lineTo(z.x, z.y)
      g.lineTo(h2.x, h2.y)
    } else {
      g.moveTo(a.x, a.y)
      for (let i = 1; i < pts.length - 1; i++) {
        const p = pts[i] as P
        const n = pts[i + 1] as P
        g.quadraticCurveTo(p.x, p.y, (p.x + n.x) / 2, (p.y + n.y) / 2)
      }
      g.lineTo(z.x, z.y)
    }
    g.stroke()
  }
  g.restore()
}
