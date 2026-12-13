// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import {
  closeRects,
  easeRect,
  fitMinimap,
  isLight,
  MINIMAP_MAX_H,
  MINIMAP_MAX_W,
  MINIMAP_MIN_SIDE,
  minimapSize,
  minimapTarget,
  onMap,
  thumbSize,
  toWorld,
} from './minimap'

const content = { x: 0, y: 0, w: 2000, h: 1000 }

describe('minimap geometry (ported from OpenPencil, D-207)', () => {
  it('aims for the frames while the view is inside them', () => {
    expect(minimapTarget(content, { x: 100, y: 100, w: 500, h: 300 })).toEqual(content)
  })

  it('takes in the view progressively as it leaves the frames, up to a reach around them', () => {
    const near = minimapTarget(content, { x: 1900, y: 0, w: 500, h: 300 })
    expect(near).toEqual({ x: 0, y: 0, w: 2400, h: 1000 })
    const nearer = minimapTarget(content, { x: 1800, y: 0, w: 500, h: 300 })
    expect(nearer.w).toBeLessThan(near.w)
    // Far away, the map stops at the reach (0.6 × 2000 = 1200 past the frames) instead of shrinking them to dots.
    expect(minimapTarget(content, { x: 9000, y: 0, w: 500, h: 300 })).toEqual({ x: 0, y: 0, w: 3200, h: 1000 })
  })

  it('zoomed far out, it stops at the reach on every side', () => {
    expect(minimapTarget(content, { x: -50000, y: -50000, w: 100000, h: 100000 })).toEqual({
      x: -1200,
      y: -1200,
      w: 4400,
      h: 3400,
    })
  })

  it('eases toward the target and knows when it has arrived', () => {
    const a = { x: 0, y: 0, w: 100, h: 100 }
    const b = { x: 100, y: 0, w: 100, h: 100 }
    const step = easeRect(a, b, 16)
    expect(step.x).toBeGreaterThan(0)
    expect(step.x).toBeLessThan(100)
    expect(closeRects(a, b, 1)).toBe(false)
    expect(closeRects(b, { ...b, x: 100.05 }, 1)).toBe(true)
  })

  it('stays landscape: full width, shorter for a wide page, a tall page centred inside', () => {
    expect(minimapSize(content)).toEqual({ w: MINIMAP_MAX_W, h: 88 })
    const tall = minimapSize({ x: 0, y: 0, w: 10, h: 5000 })
    expect(tall).toEqual({ w: MINIMAP_MAX_W, h: MINIMAP_MAX_H })
    expect(tall.w).toBeGreaterThan(tall.h)
    expect(minimapSize({ x: 0, y: 0, w: 9000, h: 10 }).h).toBe(MINIMAP_MIN_SIDE)
    expect(minimapSize(null)).toEqual({ w: MINIMAP_MAX_W, h: MINIMAP_MAX_H })
  })

  it('maps world and map points both ways', () => {
    const t = fitMinimap(content, minimapSize(content))
    const r = onMap(t, content)
    expect(r.x).toBeCloseTo(8)
    expect(r.w).toBeCloseTo(144)
    const p = toWorld(t, r.x + r.w, r.y + r.h)
    expect(p.x).toBeCloseTo(2000)
    expect(p.y).toBeCloseTo(1000)
  })

  it('sizes thumbnails to powers of two, none when too small', () => {
    expect(thumbSize(1000, 0.072, 1.25)).toBe(128)
    expect(thumbSize(1, 0.01, 1)).toBeNull()
    expect(thumbSize(1e6, 1, 2)).toBe(1024)
  })

  it('tells light pages from dark ones', () => {
    expect(isLight('#F0F1F3')).toBe(true)
    expect(isLight('#0E0E0E')).toBe(false)
  })
})
