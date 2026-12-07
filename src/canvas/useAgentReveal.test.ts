// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { AGENT_REVEAL_MIN_VISIBLE_SHARE, visibleShare } from './useAgentReveal'

describe('visibleShare', () => {
  const bounds = { left: 260, right: 280, top: 52, bottom: 64, width: 1440, height: 900 }
  const view = { zoom: 1, panX: 300, panY: 100 }

  it('returns 1 when the frame is fully inside the unobstructed canvas', () => {
    const share = visibleShare({ x: 0, y: 0, w: 400, h: 300 }, view, bounds)
    expect(share).toBe(1)
  })

  it('returns 0 when the frame is completely off screen to the right', () => {
    const share = visibleShare({ x: 2000, y: 0, w: 400, h: 300 }, view, bounds)
    expect(share).toBe(0)
    expect(share).toBeLessThan(AGENT_REVEAL_MIN_VISIBLE_SHARE)
  })

  it('computes partial overlap against the free area between side panels', () => {
    // Free right edge is 1440 - 280 = 1160. Frame at x=760 -> sx=1060..1460 (100px of 400px visible = 0.25).
    const share = visibleShare({ x: 760, y: 0, w: 400, h: 300 }, view, bounds)
    expect(share).toBeCloseTo(0.25, 5)
  })
})
