// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Vectors (D-161): path data as anchors, the pen tool's output, and boolean operations.
 *
 * Booleans are real geometry: each layer (a vector, a rectangle with its radius, an ellipse) is
 * drawn into an off-screen SVG, its outlines sampled into rings in world coordinates, combined
 * with polygon-clipping (MIT, NOTICE) and written back as one path. Curves come back as short
 * segments, fine at design sizes; the result edits like any path.
 */

import polygonClipping, { type MultiPolygon, type Polygon, type Ring } from 'polygon-clipping'
import type { NodeData } from '../doc/types'
import type { Rect } from './geometry'

export type Pt = { x: number; y: number }

/** An anchor with optional control points (absolute, same space as the anchor). */
export interface Anchor {
  x: number
  y: number
  in?: Pt
  out?: Pt
}

/** One subpath: anchors in order, closed or open. */
export interface SubPath {
  anchors: Anchor[]
  closed: boolean
}

const n = (v: number) => String(Math.round(v * 100) / 100)

/** Anchors back to path data: straight segments where neither side has a control point. */
export function toD(paths: SubPath[]): string {
  const out: string[] = []
  for (const p of paths) {
    const a = p.anchors
    if (!a.length) continue
    out.push(`M${n(a[0]?.x ?? 0)} ${n(a[0]?.y ?? 0)}`)
    const seg = (from: Anchor, to: Anchor) => {
      if (!from.out && !to.in) out.push(`L${n(to.x)} ${n(to.y)}`)
      else {
        const c1 = from.out ?? from
        const c2 = to.in ?? to
        out.push(`C${n(c1.x)} ${n(c1.y)} ${n(c2.x)} ${n(c2.y)} ${n(to.x)} ${n(to.y)}`)
      }
    }
    for (let i = 1; i < a.length; i++) seg(a[i - 1] as Anchor, a[i] as Anchor)
    if (p.closed && a.length > 2) {
      const last = a[a.length - 1] as Anchor
      const first = a[0] as Anchor
      if (last.out || first.in) seg(last, first)
      out.push('Z')
    }
  }
  return out.join(' ')
}

/** Path data to anchors: M L H V C S Q T Z (absolute and relative); arcs become lines to their end. */
export function parseD(d: string): SubPath[] {
  const tokens = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/g) ?? []
  const paths: SubPath[] = []
  let cur: SubPath | null = null
  let x = 0
  let y = 0
  let sx = 0
  let sy = 0
  let cmd = ''
  let lastC: Pt | null = null
  let lastQ: Pt | null = null
  let i = 0
  const num = () => Number(tokens[i++])
  const anchor = (p: Anchor) => cur?.anchors.push(p)
  while (i < tokens.length) {
    const t = tokens[i] as string
    if (/[a-zA-Z]/.test(t)) {
      cmd = t
      i++
      if (cmd === 'Z' || cmd === 'z') {
        if (cur) {
          cur.closed = true
          const first = cur.anchors[0]
          const last = cur.anchors[cur.anchors.length - 1]
          // A closing segment that lands on the start merges into it.
          if (first && last && cur.anchors.length > 1 && Math.hypot(first.x - last.x, first.y - last.y) < 0.01) {
            first.in = last.in
            cur.anchors.pop()
          }
        }
        x = sx
        y = sy
        cur = null
        lastC = lastQ = null
        continue
      }
    }
    const rel = cmd === cmd.toLowerCase()
    const ox = rel ? x : 0
    const oy = rel ? y : 0
    const C = cmd.toUpperCase()
    if (C === 'M') {
      x = ox + num()
      y = oy + num()
      sx = x
      sy = y
      cur = { anchors: [{ x, y }], closed: false }
      paths.push(cur)
      cmd = rel ? 'l' : 'L'
      lastC = lastQ = null
      continue
    }
    if (!cur) {
      cur = { anchors: [{ x, y }], closed: false }
      paths.push(cur)
    }
    const prev = cur.anchors[cur.anchors.length - 1] as Anchor
    if (C === 'L' || C === 'H' || C === 'V' || C === 'A') {
      if (C === 'L') {
        x = ox + num()
        y = oy + num()
      } else if (C === 'H') x = (rel ? x : 0) + num()
      else if (C === 'V') y = (rel ? y : 0) + num()
      else {
        i += 5
        x = ox + num()
        y = oy + num()
      }
      anchor({ x, y })
      lastC = lastQ = null
    } else if (C === 'C' || C === 'S') {
      let c1: Pt
      if (C === 'C') c1 = { x: ox + num(), y: oy + num() }
      else c1 = lastC ? { x: 2 * x - lastC.x, y: 2 * y - lastC.y } : { x, y }
      const c2 = { x: ox + num(), y: oy + num() }
      x = ox + num()
      y = oy + num()
      prev.out = c1
      anchor({ x, y, in: c2 })
      lastC = c2
      lastQ = null
    } else if (C === 'Q' || C === 'T') {
      const q: Pt =
        C === 'Q' ? { x: ox + num(), y: oy + num() } : lastQ ? { x: 2 * x - lastQ.x, y: 2 * y - lastQ.y } : { x, y }
      const ex = ox + num()
      const ey = oy + num()
      // A quadratic as a cubic.
      prev.out = { x: x + ((q.x - x) * 2) / 3, y: y + ((q.y - y) * 2) / 3 }
      anchor({ x: ex, y: ey, in: { x: ex + ((q.x - ex) * 2) / 3, y: ey + ((q.y - ey) * 2) / 3 } })
      x = ex
      y = ey
      lastQ = q
      lastC = null
    } else i++
  }
  return paths.filter((p) => p.anchors.length > 0)
}

/** Moves and scales anchors. */
export function mapAnchors(paths: SubPath[], f: (p: Pt) => Pt): SubPath[] {
  return paths.map((p) => ({
    closed: p.closed,
    anchors: p.anchors.map((a) => ({ ...f(a), in: a.in && f(a.in), out: a.out && f(a.out) })),
  }))
}

export function boundsOf(paths: SubPath[]): Rect {
  let x0 = Number.POSITIVE_INFINITY
  let y0 = Number.POSITIVE_INFINITY
  let x1 = Number.NEGATIVE_INFINITY
  let y1 = Number.NEGATIVE_INFINITY
  for (const p of paths)
    for (const a of p.anchors)
      for (const q of [a, a.in, a.out]) {
        if (!q) continue
        x0 = Math.min(x0, q.x)
        y0 = Math.min(y0, q.y)
        x1 = Math.max(x1, q.x)
        y1 = Math.max(y1, q.y)
      }
  if (!Number.isFinite(x0)) return { x: 0, y: 0, w: 0, h: 0 }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/** An SVG layer for paths given in frame coordinates. */
export function vectorHtml(
  paths: SubPath[],
  opts: { fill?: string; stroke?: string; strokeWidth?: number; evenOdd?: boolean } = {},
): string {
  const pad = opts.stroke ? (opts.strokeWidth ?? 2) / 2 : 0
  const b = boundsOf(paths)
  const w = Math.max(1, b.w + pad * 2)
  const h = Math.max(1, b.h + pad * 2)
  const local = mapAnchors(paths, (p) => ({ x: p.x - b.x + pad, y: p.y - b.y + pad }))
  const attrs = [
    `viewBox="0 0 ${n(w)} ${n(h)}"`,
    `fill="${opts.fill ?? 'none'}"`,
    opts.stroke
      ? `stroke="${opts.stroke}" stroke-width="${opts.strokeWidth ?? 2}" stroke-linecap="round" stroke-linejoin="round"`
      : '',
    `style="position: absolute; left: ${n(b.x - pad)}px; top: ${n(b.y - pad)}px; width: ${n(w)}px; height: ${n(h)}px; overflow: visible"`,
  ]
    .filter(Boolean)
    .join(' ')
  return `<svg ${attrs}><path${opts.evenOdd ? ' fill-rule="evenodd"' : ''} d="${toD(local)}"></path></svg>`
}

// ---------- booleans ----------

export type BoolOp = 'union' | 'subtract' | 'intersect' | 'exclude'

/** A layer's outline as SVG markup in world coordinates. */
export function layerShape(node: NodeData, r: Rect, style: Record<string, string>): string | null {
  if (node.kind === 'svg' && node.svg) {
    const tpl = document.createElement('template')
    tpl.innerHTML = node.svg
    const svg = tpl.content.querySelector('svg')
    if (!svg) return null
    const vb = (svg.getAttribute('viewBox') ?? `0 0 ${r.w} ${r.h}`).split(/[\s,]+/).map(Number)
    const [vx = 0, vy = 0, vw = r.w, vh = r.h] = vb
    const sx = r.w / (vw || 1)
    const sy = r.h / (vh || 1)
    return `<g transform="translate(${r.x} ${r.y}) scale(${sx} ${sy}) translate(${-vx} ${-vy})">${svg.innerHTML}</g>`
  }
  if (node.kind === 'el' || node.kind === 'frame') {
    const radius = style['border-radius'] ?? ''
    if (/50%|9999|999px/.test(radius))
      return `<ellipse cx="${r.x + r.w / 2}" cy="${r.y + r.h / 2}" rx="${r.w / 2}" ry="${r.h / 2}"/>`
    const rr = Math.min(Number.parseFloat(radius) || 0, r.w / 2, r.h / 2)
    return `<rect x="${r.x}" y="${r.y}" width="${r.w}" height="${r.h}" rx="${rr}"/>`
  }
  return null
}

/** Samples every outline in `markup` into rings (world coordinates); jumps start a new ring. */
export function ringsOf(markup: string): Ring[][] {
  const NS = 'http://www.w3.org/2000/svg'
  const host = document.createElementNS(NS, 'svg')
  host.setAttribute('style', 'position:absolute;left:-99999px;top:0;width:1px;height:1px;overflow:hidden')
  host.innerHTML = markup
  document.body.appendChild(host)
  const shapes: Ring[][] = []
  try {
    for (const el of host.querySelectorAll('path,rect,circle,ellipse,polygon,polyline,line')) {
      const g = el as SVGGeometryElement
      const m = g.getCTM()
      if (!m) continue
      const total = g.getTotalLength()
      if (!(total > 0)) continue
      const steps = Math.min(2000, Math.max(24, Math.ceil(total / 1.5)))
      const step = total / steps
      const rings: Ring[] = []
      let ring: [number, number][] = []
      let last: DOMPoint | null = null
      for (let k = 0; k <= steps; k++) {
        const p = g.getPointAtLength(Math.min(total, k * step))
        if (last && Math.hypot(p.x - last.x, p.y - last.y) > step * 3) {
          if (ring.length > 2) rings.push(ring)
          ring = []
        }
        const w = p.matrixTransform(m)
        ring.push([w.x, w.y])
        last = p
      }
      if (ring.length > 2) rings.push(ring)
      // Rings of one shape combine by even-odd (holes cut out).
      if (rings.length) shapes.push(rings)
    }
  } finally {
    host.remove()
  }
  return shapes
}

function shapeGeometry(rings: Ring[][]): MultiPolygon {
  let out: MultiPolygon = []
  for (const shape of rings) {
    let g: MultiPolygon = []
    for (const r of shape) g = g.length ? polygonClipping.xor(g, [[r]] as Polygon[]) : [[r]]
    out = out.length ? polygonClipping.union(out, g) : g
  }
  return out
}

export function booleanOf(op: BoolOp, layers: Ring[][][]): MultiPolygon {
  const geoms = layers.map(shapeGeometry).filter((g) => g.length)
  if (!geoms.length) return []
  const [first, ...rest] = geoms as [MultiPolygon, ...MultiPolygon[]]
  if (!rest.length) return first
  if (op === 'union') return polygonClipping.union(first, ...rest)
  if (op === 'subtract') return polygonClipping.difference(first, ...rest)
  if (op === 'intersect') return polygonClipping.intersection(first, ...rest)
  return polygonClipping.xor(first, ...rest)
}

/** A multipolygon as subpaths (straight segments), dropping duplicate closing points. */
export function polygonsToPaths(mp: MultiPolygon): SubPath[] {
  const out: SubPath[] = []
  for (const poly of mp)
    for (const ring of poly) {
      const pts = ring.slice(0, -1).map(([x, y]) => ({ x, y }))
      if (pts.length > 2) out.push({ anchors: simplify(pts, 0.15), closed: true })
    }
  return out
}

/** Drops points closer than `tol` to the line through their neighbours. */
function simplify(pts: Pt[], tol: number): Anchor[] {
  if (pts.length < 4) return pts
  const keep: Pt[] = [pts[0] as Pt]
  for (let i = 1; i < pts.length - 1; i++) {
    const a = keep[keep.length - 1] as Pt
    const b = pts[i] as Pt
    const c = pts[i + 1] as Pt
    const len = Math.hypot(c.x - a.x, c.y - a.y) || 1
    const dist = Math.abs((c.x - a.x) * (a.y - b.y) - (a.x - b.x) * (c.y - a.y)) / len
    if (dist > tol) keep.push(b)
  }
  keep.push(pts[pts.length - 1] as Pt)
  return keep
}
