import { describe, expect, it } from 'vitest'
import { targetIndex } from './useTabDrag'

describe('targetIndex', () => {
  const centers = [50, 150, 250, 350]
  it('stays put until it passes a neighbour', () => expect(targetIndex(centers, 1, 160)).toBe(1))
  it('moves right past the next centre', () => expect(targetIndex(centers, 1, 260)).toBe(2))
  it('moves left past the previous centre', () => expect(targetIndex(centers, 2, 40)).toBe(0))
  it('reaching the last centre is enough (the strip holds the tab in)', () =>
    expect(targetIndex(centers, 0, 350)).toBe(3))
  it('clamps to the ends', () => {
    expect(targetIndex(centers, 0, 9999)).toBe(3)
    expect(targetIndex(centers, 3, -9999)).toBe(0)
  })
})
