// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { covered, inView, stale } from './budget'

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
  it('drops a frame whose visible part is behind a solid one', () => {
    const view = { zoom: 1, panX: 0, panY: 0 }
    expect(covered(box, [box], view, size)).toBe(true)
    expect(covered(box, undefined, view, size)).toBe(false)
    // An edge shows, now or within the margin.
    expect(covered(box, [{ ...box, x: 1 }], view, size)).toBe(false)
    expect(covered(box, [{ ...box, w: 1100 }], view, size)).toBe(false)
    // Only the part on screen has to be covered.
    expect(covered(box, [{ ...box, w: 1200 }], view, size)).toBe(true)
    expect(covered(box, [{ ...box, w: 1200 }], { ...view, zoom: 0.5 }, size)).toBe(false)
  })
  it('repaints once a zoom has doubled or halved', () => {
    expect(stale(1.9, 1)).toBe(false)
    expect(stale(2.1, 1)).toBe(true)
    expect(stale(0.45, 1)).toBe(true)
  })
})
