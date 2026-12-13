// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The minimap's geometry (D-207), ported from OpenPencil's
 * `src/app/editor/canvas/minimap/geometry.ts` (MIT, Copyright (c) 2026 Danila Poyarkov and
 * OpenPencil contributors; see NOTICE), in Beryl's `Rect` terms.
 *
 * Beryl's map stays landscape, takes in the view progressively within a reach around the frames,
 * and eases to each new fit instead of jumping (D-207).
 */

import { type Rect, union } from './geometry'

/** The most room the minimap takes, in CSS pixels; it shrinks to the content's shape inside it. */
export const MINIMAP_MAX_W = 160
export const MINIMAP_MAX_H = 100
/** The shortest side it keeps, so a long thin page still has room to press. */
export const MINIMAP_MIN_SIDE = 56
/** Space between the fitted content and the map's edge, in CSS pixels. */
export const MINIMAP_INSET = 8

const MIN_THUMB = 8
const MAX_THUMB = 1024

export interface MinimapTransform {
  /** A world point lands at `world * scale + offset`. */
  scale: number
  ox: number
  oy: number
}

/** How far around the frames the map will reach to take in the view, as a share of their longest side. */
export const MINIMAP_REACH = 0.6

/**
 * The world the map aims for (D-207): the frames and the view together, so the view is taken in
 * progressively as it leaves the frames or zooms out, but never further than `MINIMAP_REACH`
 * around the frames; past that the view's rectangle meets the map's edge instead of the frames
 * shrinking to dots. The map eases toward this rather than jumping to it.
 */
export function minimapTarget(content: Rect | null, view: Rect): Rect {
  if (!content) return view
  const r = Math.max(content.w, content.h) * MINIMAP_REACH
  const limit = { x: content.x - r, y: content.y - r, w: content.w + r * 2, h: content.h + r * 2 }
  const both = union([content, view]) ?? content
  const x0 = Math.max(both.x, limit.x)
  const y0 = Math.max(both.y, limit.y)
  const x1 = Math.min(both.x + both.w, limit.x + limit.w)
  const y1 = Math.min(both.y + both.h, limit.y + limit.h)
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/** One step of easing from `a` toward `b` over `dt` ms (a time constant of `tau` ms). */
export function easeRect(a: Rect, b: Rect, dt: number, tau = 90): Rect {
  const k = 1 - Math.exp(-dt / tau)
  return { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k, w: a.w + (b.w - a.w) * k, h: a.h + (b.h - a.h) * k }
}

/** Whether two worlds are close enough to stop easing (under a tenth of a map pixel apart). */
export function closeRects(a: Rect, b: Rect, scale: number): boolean {
  const d = Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y), Math.abs(a.w - b.w), Math.abs(a.h - b.h))
  return d * scale < 0.1
}

/**
 * The map's size: always landscape (D-207: Beryl keeps it wide, unlike OpenPencil's, which turns
 * tall for a tall page). Full width; a wide page makes it shorter, down to its shortest side, and
 * a tall page sits centred in it.
 */
export function minimapSize(content: Rect | null): { w: number; h: number } {
  if (!content) return { w: MINIMAP_MAX_W, h: MINIMAP_MAX_H }
  const w = Math.max(content.w, 1)
  const h = Math.max(content.h, 1)
  const s = Math.min((MINIMAP_MAX_W - MINIMAP_INSET * 2) / w, (MINIMAP_MAX_H - MINIMAP_INSET * 2) / h)
  return {
    w: MINIMAP_MAX_W,
    h: Math.min(MINIMAP_MAX_H, Math.max(MINIMAP_MIN_SIDE, Math.round(h * s + MINIMAP_INSET * 2))),
  }
}

/** Fits `world` inside a map of `size`, centred, keeping its proportions. */
export function fitMinimap(world: Rect, size: { w: number; h: number }): MinimapTransform {
  const w = Math.max(world.w, 1)
  const h = Math.max(world.h, 1)
  const scale = Math.min((size.w - MINIMAP_INSET * 2) / w, (size.h - MINIMAP_INSET * 2) / h)
  return { scale, ox: (size.w - w * scale) / 2 - world.x * scale, oy: (size.h - h * scale) / 2 - world.y * scale }
}

export const toWorld = (t: MinimapTransform, x: number, y: number) => ({
  x: (x - t.ox) / t.scale,
  y: (y - t.oy) / t.scale,
})

/** `r` on the map, in CSS pixels. */
export const onMap = (t: MinimapTransform, r: Rect): Rect => ({
  x: r.x * t.scale + t.ox,
  y: r.y * t.scale + t.oy,
  w: r.w * t.scale,
  h: r.h * t.scale,
})

/**
 * The thumbnail size in device pixels for a frame whose longest side is `longest` on a map at
 * `scale`: the next power of two, so small changes of scale reuse what was drawn. Null when too
 * small to see.
 */
export function thumbSize(longest: number, scale: number, ratio: number): number | null {
  const px = longest * scale * ratio
  if (!(px >= 1)) return null
  return Math.min(MAX_THUMB, Math.max(MIN_THUMB, 2 ** Math.ceil(Math.log2(px))))
}

/** Whether a page colour is light (a dark shadow would spread into a grey halo on it). */
export function isLight(color: string): boolean {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(color.trim())
  if (!m) return false
  const [r, g, b] = [m[1], m[2], m[3]].map((h) => {
    const c = Number.parseInt(h ?? '0', 16) / 255
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0) > 0.18
}
