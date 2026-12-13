// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { targetIndex } from './useTabDrag'

// Four 90px tabs, 10px apart: edges 5-95, 105-195, 205-295, 305-395.
describe('targetIndex', () => {
  const centers = [50, 150, 250, 350]
  const at = (from: number, dx: number) => targetIndex(centers, from, 5 + from * 100 + dx, 95 + from * 100 + dx)
  it('stays put until its leading edge reaches a neighbour’s middle', () => expect(at(1, 50)).toBe(1))
  it('half over the next tab is enough to take its place', () => expect(at(1, 55)).toBe(2))
  it('half over the previous tab is enough to take its place', () => expect(at(2, -55)).toBe(1))
  it('passes several tabs at once', () => expect(at(0, 260)).toBe(3))
  it('clamps to the ends', () => {
    expect(at(0, 9999)).toBe(3)
    expect(at(3, -9999)).toBe(0)
  })
})
