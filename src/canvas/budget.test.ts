// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { inView, stale } from './budget'

const size = { width: 1000, height: 800 }
const box = { x: 0, y: 0, w: 1440, h: 900 }

describe('what the canvas paints', () => {
  it('keeps frames on screen and drops the ones well outside it', () => {
    expect(inView(box, { zoom: 1, panX: 0, panY: 0 }, size)).toBe(true)
    expect(inView(box, { zoom: 1, panX: 1100, panY: 0 }, size)).toBe(true) // inside the margin
    expect(inView(box, { zoom: 1, panX: 1200, panY: 0 }, size)).toBe(false)
    expect(inView(box, { zoom: 0.1, panX: -400, panY: 0 }, size)).toBe(false)
    expect(inView(box, { zoom: 0.1, panX: 0, panY: -300 }, size)).toBe(false)
  })
  it('hides nothing before the canvas has a size', () => {
    expect(inView(box, { zoom: 1, panX: 9999, panY: 0 }, { width: 0, height: 0 })).toBe(true)
  })
  it('repaints once a zoom has tripled or halved', () => {
    expect(stale(2.9, 1)).toBe(false)
    expect(stale(3.1, 1)).toBe(true)
    expect(stale(0.55, 1)).toBe(false)
    expect(stale(0.45, 1)).toBe(true)
  })
})
