// SPDX-License-Identifier: AGPL-3.0-only
/** Pure canvas geometry: rects, snapping, ruler ticks. No DOM, so it is unit-tested directly. */

export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

export const contains = (r: Rect, x: number, y: number) => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h

export const intersects = (a: Rect, b: Rect) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h

export function union(rs: Rect[]): Rect | null {
  if (!rs.length) return null
  let x0 = Number.POSITIVE_INFINITY
  let y0 = Number.POSITIVE_INFINITY
  let x1 = Number.NEGATIVE_INFINITY
  let y1 = Number.NEGATIVE_INFINITY
  for (const r of rs) {
    x0 = Math.min(x0, r.x)
    y0 = Math.min(y0, r.y)
    x1 = Math.max(x1, r.x + r.w)
    y1 = Math.max(y1, r.y + r.h)
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

export const fromPoints = (ax: number, ay: number, bx: number, by: number): Rect => ({
  x: Math.min(ax, bx),
  y: Math.min(ay, by),
  w: Math.abs(bx - ax),
  h: Math.abs(by - ay),
})

export interface Guide {
  axis: 'x' | 'y'
  /** World coordinate of the line. */
  at: number
  from: number
  to: number
}

export interface SnapResult {
  dx: number
  dy: number
  guides: Guide[]
}

/**
 * Snaps a moving rect's edges and centre to the nearest candidate lines within `threshold`
 * (world units), and returns the guides to draw between the rect and what it snapped to.
 * `edges` limits which of the rect's lines may snap (a resize moves only some).
 */
export function snap(
  r: Rect,
  others: Rect[],
  threshold: number,
  edges: { x: ('start' | 'mid' | 'end')[]; y: ('start' | 'mid' | 'end')[] } = {
    x: ['start', 'mid', 'end'],
    y: ['start', 'mid', 'end'],
  },
): SnapResult {
  const lines = (q: Rect, axis: 'x' | 'y') =>
    axis === 'x'
      ? { start: q.x, mid: q.x + q.w / 2, end: q.x + q.w }
      : { start: q.y, mid: q.y + q.h / 2, end: q.y + q.h }
  const best = (axis: 'x' | 'y') => {
    let delta = 0
    let dist = threshold + 1e-9
    const mine = lines(r, axis)
    for (const o of others) {
      const theirs = lines(o, axis)
      for (const k of edges[axis]) {
        for (const t of Object.values(theirs)) {
          const d = t - mine[k]
          if (Math.abs(d) < dist) {
            dist = Math.abs(d)
            delta = d
          }
        }
      }
    }
    return dist <= threshold ? delta : 0
  }
  const dx = best('x')
  const dy = best('y')
  const moved = { ...r, x: r.x + dx, y: r.y + dy }
  const guides: Guide[] = []
  for (const axis of ['x', 'y'] as const) {
    const mine = lines(moved, axis)
    for (const o of others) {
      const theirs = lines(o, axis)
      for (const k of edges[axis]) {
        for (const t of Object.values(theirs)) {
          if (Math.abs(t - mine[k]) > 0.01) continue
          const [a0, a1, b0, b1] =
            axis === 'x' ? [moved.y, moved.y + moved.h, o.y, o.y + o.h] : [moved.x, moved.x + moved.w, o.x, o.x + o.w]
          guides.push({ axis, at: t, from: Math.min(a0, b0), to: Math.max(a1, b1) })
        }
      }
    }
  }
  return { dx, dy, guides }
}

/** Ruler tick spacing in world units: the smallest nice step at least `minPx` apart on screen. */
export function rulerStep(zoom: number, minPx = 64): number {
  const steps = [1, 2, 5]
  for (let p = 1; p < 1e7; p *= 10) {
    for (const s of steps) if (s * p * zoom >= minPx || s * p >= 1e6) return s * p
  }
  return 1e6
}

export interface Gap {
  axis: 'x' | 'y'
  /** Line from (x1,y1) to (x2,y2) in world units, and its length. */
  x1: number
  y1: number
  x2: number
  y2: number
  length: number
}

/** Distances between two rects as shown while holding Alt (inside → to the container's edges). */
export function gaps(a: Rect, b: Rect): Gap[] {
  const out: Gap[] = []
  const inside = a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h
  const cy = a.y + a.h / 2
  const cx = a.x + a.w / 2
  const push = (axis: 'x' | 'y', x1: number, y1: number, x2: number, y2: number) => {
    const length = Math.round((axis === 'x' ? x2 - x1 : y2 - y1) * 100) / 100
    if (length > 0) out.push({ axis, x1, y1, x2, y2, length })
  }
  if (inside) {
    push('x', b.x, cy, a.x, cy)
    push('x', a.x + a.w, cy, b.x + b.w, cy)
    push('y', cx, b.y, cx, a.y)
    push('y', cx, a.y + a.h, cx, b.y + b.h)
    return out
  }
  if (b.x >= a.x + a.w) push('x', a.x + a.w, cy, b.x, cy)
  else if (a.x >= b.x + b.w) push('x', b.x + b.w, cy, a.x, cy)
  if (b.y >= a.y + a.h) push('y', cx, a.y + a.h, cx, b.y)
  else if (a.y >= b.y + b.h) push('y', cx, b.y + b.h, cx, a.y)
  return out
}
