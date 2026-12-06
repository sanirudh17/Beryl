// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { gaps, rulerStep, snap, union } from './geometry'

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
