// SPDX-License-Identifier: AGPL-3.0-only
/** Pure canvas geometry: rects, snapping, ruler ticks. No DOM, so it is unit-tested directly. */

export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

export const contains = (r: Rect, x: number, y: number) => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h

/** How far right a group moves so its copy lands beside it and on none of the others. */
export function clearRight(group: Rect[], others: Rect[], gap: number): number {
  const left = Math.min(...group.map((b) => b.x))
  let dx = Math.max(...group.map((b) => b.x + b.w)) - left + gap
  for (;;) {
    let next = dx
    for (const b of group)
      for (const o of others) if (intersects({ ...b, x: b.x + dx }, o)) next = Math.max(next, o.x + o.w + gap - b.x)
    if (next === dx) return dx
    dx = next
  }
}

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

type Axis = 'x' | 'y'
const flip = (r: Rect): Rect => ({ x: r.y, y: r.x, w: r.h, h: r.w })

/** Where one axis lands so its gaps match (`x`; `y` is the same on its side): between two
 * neighbours, or as far from one as others in the row stand apart. */
function evenGap(r: Rect, others: Rect[], threshold: number): { d: number; gaps: Gap[] } | null {
  const row = others
    .filter((o) => o.y < r.y + r.h && r.y < o.y + o.h && !(o.x <= r.x && o.x + o.w >= r.x + r.w))
    .sort((a, b) => a.x - b.x)
  const left = row.filter((o) => o.x + o.w <= r.x + threshold).sort((a, b) => b.x + b.w - (a.x + a.w))[0]
  const right = row.find((o) => o.x >= r.x + r.w - threshold)
  const line = (a: Rect, b: Rect): Gap => {
    const y = (Math.max(a.y, b.y) + Math.min(a.y + a.h, b.y + b.h)) / 2
    const x1 = a.x + a.w
    return { axis: 'x', x1, y1: y, x2: b.x, y2: y, length: Math.round((b.x - x1) * 100) / 100 }
  }
  const at = (x: number) => ({ ...r, x })
  const tries: { x: number; show: Gap[] }[] = []
  if (left && right) {
    const free = right.x - (left.x + left.w) - r.w
    if (free > 0) {
      const me = at(left.x + left.w + free / 2)
      tries.push({ x: me.x, show: [line(left, me), line(me, right)] })
    }
  }
  for (let i = 1; i < row.length; i++) {
    const a = row[i - 1] as Rect
    const b = row[i] as Rect
    const g = b.x - (a.x + a.w)
    if (g <= 0 || a.y >= b.y + b.h || b.y >= a.y + a.h) continue
    if (left) {
      const me = at(left.x + left.w + g)
      if (!right || me.x + me.w <= right.x) tries.push({ x: me.x, show: [line(a, b), line(left, me)] })
    }
    if (right) {
      const me = at(right.x - g - r.w)
      if (!left || me.x >= left.x + left.w) tries.push({ x: me.x, show: [line(a, b), line(me, right)] })
    }
  }
  tries.sort((a, b) => Math.abs(a.x - r.x) - Math.abs(b.x - r.x))
  const best = tries[0]
  return best && Math.abs(best.x - r.x) <= threshold ? { d: best.x - r.x, gaps: best.show } : null
}

/**
 * Where a moved rect lands: on an edge or centre (`snap`); where nothing lines up, at equal gaps
 * to its neighbours; and else, when it is on, on the grid (`from` is where the grid starts).
 */
export function settle(
  r: Rect,
  others: Rect[],
  threshold: number,
  grid?: { step: number; from: { x: number; y: number } } | null,
): SnapResult & { spacing: Gap[] } {
  const s = snap(r, others, threshold)
  const out = { ...s, spacing: [] as Gap[] }
  for (const axis of ['x', 'y'] as Axis[]) {
    if (s.guides.some((g) => g.axis === axis)) continue
    const now = { ...r, x: r.x + out.dx, y: r.y + out.dy }
    const even = axis === 'x' ? evenGap(now, others, threshold) : evenGap(flip(now), others.map(flip), threshold)
    if (even) {
      if (axis === 'x') out.dx = even.d
      else out.dy = even.d
      for (const g of even.gaps)
        out.spacing.push(axis === 'x' ? g : { ...g, axis: 'y', x1: g.y1, y1: g.x1, x2: g.y2, y2: g.x2 })
      continue
    }
    if (!grid) continue
    const from = grid.from[axis]
    const to = Math.round((r[axis] - from) / grid.step) * grid.step + from
    if (axis === 'x') out.dx = to - r.x
    else out.dy = to - r.y
  }
  return out
}
