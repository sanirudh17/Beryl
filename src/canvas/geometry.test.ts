// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { clearRight, gaps, rulerStep, settle, snap, union } from './geometry'

describe('snap', () => {
  it('pulls the nearest edge within the threshold and draws its guide', () => {
    const r = snap({ x: 103, y: 0, w: 50, h: 50 }, [{ x: 0, y: 200, w: 100, h: 50 }], 5)
    expect(r.dx).toBe(-3)
    expect(r.dy).toBe(0)
    expect(r.guides.some((g) => g.axis === 'x' && g.at === 100)).toBe(true)
  })

  it('leaves a rect alone when nothing is close', () => {
    expect(snap({ x: 300, y: 300, w: 10, h: 10 }, [{ x: 0, y: 0, w: 100, h: 100 }], 5)).toEqual({
      dx: 0,
      dy: 0,
      guides: [],
    })
  })

  it('snaps only the edges a resize moves', () => {
    const r = snap({ x: 2, y: 0, w: 96, h: 10 }, [{ x: 0, y: 50, w: 100, h: 10 }], 5, { x: ['end'], y: [] })
    expect(r.dx).toBe(2)
  })
})

describe('rulerStep', () => {
  it('keeps ticks at least 64 px apart on a 1-2-5 scale', () => {
    expect(rulerStep(1)).toBe(100)
    expect(rulerStep(0.1)).toBe(1000)
    expect(rulerStep(10)).toBe(10)
  })
})

describe('gaps', () => {
  it('measures to a container from inside it', () => {
    const g = gaps({ x: 10, y: 20, w: 30, h: 30 }, { x: 0, y: 0, w: 100, h: 100 })
    expect(g.map((x) => x.length).sort((a, b) => a - b)).toEqual([10, 20, 50, 60])
  })

  it('measures the gap between neighbours', () => {
    expect(gaps({ x: 0, y: 0, w: 10, h: 10 }, { x: 30, y: 0, w: 10, h: 10 }).map((x) => x.length)).toEqual([20])
  })
})

describe('union', () => {
  it('covers every rect', () => {
    expect(
      union([
        { x: 0, y: 0, w: 10, h: 10 },
        { x: 20, y: 5, w: 5, h: 20 },
      ]),
    ).toEqual({ x: 0, y: 0, w: 25, h: 25 })
  })
})

describe('settle', () => {
  const a = { x: 0, y: 0, w: 100, h: 50 }
  const b = { x: 120, y: 0, w: 100, h: 50 }
  it('keeps the same gap as the others in the row', () => {
    const r = settle({ x: 243, y: 0, w: 60, h: 30 }, [a, b], 5)
    expect(r.dx).toBe(-3)
    expect(r.spacing.map((g) => g.length)).toEqual([20, 20])
  })
  it('centres between two neighbours', () => {
    const r = settle({ x: 138, y: 7, w: 30, h: 30 }, [a, { x: 200, y: 0, w: 100, h: 50 }], 5)
    expect(r.dx).toBe(-3)
    expect(r.spacing.map((g) => g.length)).toEqual([35, 35])
  })
  it('works down a column too', () => {
    const col = [
      { x: 0, y: 0, w: 50, h: 100 },
      { x: 0, y: 120, w: 50, h: 100 },
    ]
    const r = settle({ x: 7, y: 243, w: 20, h: 60 }, col, 4)
    expect(r.dy).toBe(-3)
    expect(r.spacing[0]).toMatchObject({ axis: 'y', y1: 100, y2: 120, length: 20 })
  })
  it('an edge that lines up wins, and the grid comes last', () => {
    expect(settle({ x: 98, y: 200, w: 20, h: 7 }, [a], 5).dx).toBe(2)
    const grid = { step: 8, from: { x: 3, y: 0 } }
    expect(settle({ x: 500, y: 501, w: 7, h: 7 }, [a], 5, grid)).toMatchObject({ dx: -1, dy: 3 })
    expect(settle({ x: 500, y: 501, w: 7, h: 7 }, [a], 5)).toMatchObject({ dx: 0, dy: 0, spacing: [] })
  })
  it('takes nothing from what holds it or stands elsewhere', () => {
    const parent = { x: -500, y: -500, w: 2000, h: 2000 }
    expect(settle({ x: 243, y: 300, w: 60, h: 30 }, [parent, a, b], 5).spacing).toEqual([])
  })
})

describe('where copies land', () => {
  const f = (x: number, y = 0) => ({ x, y, w: 100, h: 100 })
  it('sets one copy beside its frame', () => expect(clearRight([f(0)], [f(0), f(0, 300)], 80)).toBe(180))
  it('steps past the frames in the way', () => expect(clearRight([f(0)], [f(0), f(180), f(360)], 80)).toBe(540))
  it('moves a group as one', () => {
    const row = [f(0), f(180), f(0, 180)]
    expect(clearRight(row, row, 80)).toBe(360)
  })
})
