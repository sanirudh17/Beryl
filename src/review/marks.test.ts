// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { arrowHead, bounds, describeMarks, focus, hits, type Mark, markAt, moved, smoothPath, thin } from './marks'

const mark = (tool: Mark['tool'], points: [number, number][], extra: Partial<Mark> = {}): Mark => ({
  id: `m-${tool}`,
  tool,
  points,
  color: '#e5484d',
  width: 3,
  text: null,
  layers: [],
  ...extra,
})

describe('marks', () => {
  it('a box is hit on its outline, not inside, so what it frames stays clickable', () => {
    const b = mark('box', [
      [10, 10],
      [110, 60],
    ])
    expect(hits(b, { x: 10, y: 30 }, 4)).toBe(true)
    expect(hits(b, { x: 60, y: 61 }, 4)).toBe(true)
    expect(hits(b, { x: 60, y: 35 }, 4)).toBe(false)
  })

  it('an ellipse is hit near its outline', () => {
    const e = mark('ellipse', [
      [0, 0],
      [100, 50],
    ])
    expect(hits(e, { x: 0, y: 25 }, 4)).toBe(true)
    expect(hits(e, { x: 50, y: 1 }, 4)).toBe(true)
    expect(hits(e, { x: 50, y: 25 }, 4)).toBe(false)
  })

  it('a text mark is hit anywhere in its box; the last drawn wins', () => {
    const t = mark('text', [[20, 20]], { text: 'Hear it', width: 20 })
    const under = mark('box', [
      [0, 0],
      [200, 200],
    ])
    expect(hits(t, { x: 40, y: 30 }, 2)).toBe(true)
    expect(markAt([under, t], { x: 40, y: 30 }, 2)?.id).toBe('m-text')
    expect(markAt([under, t], { x: 150, y: 150 }, 2)).toBe(null)
  })

  it('moves keep the shape', () => {
    const a = moved(
      mark('arrow', [
        [0, 0],
        [30, 40],
      ]),
      5,
      -5,
    )
    expect(a.points).toEqual([
      [5, -5],
      [35, 35],
    ])
    expect(bounds(a)).toEqual({ x: 5, y: -5, w: 30, h: 40 })
  })

  it('an arrow points at its head; other marks at their middle', () => {
    expect(
      focus(
        mark('arrow', [
          [0, 0],
          [30, 40],
        ]),
      ),
    ).toEqual({ x: 30, y: 40 })
    expect(
      focus(
        mark('ellipse', [
          [0, 0],
          [100, 50],
        ]),
      ),
    ).toEqual({ x: 50, y: 25 })
  })

  it('pen strokes drop points that add nothing but keep their end', () => {
    const t = thin([
      [0, 0],
      [0.2, 0.2],
      [3, 0],
      [3.4, 0.1],
      [6, 0],
      [6.5, 0],
    ])
    expect(t[0]).toEqual([0, 0])
    expect(t[t.length - 1]).toEqual([6.5, 0])
    expect(t.length).toBeLessThan(6)
  })

  it('describes marks for the agent with colour, place and the layers under them', () => {
    const lines = describeMarks(
      [
        mark(
          'ellipse',
          [
            [10.4, 20],
            [110, 60],
          ],
          { layers: ['btn', 'row'] },
        ),
        mark(
          'arrow',
          [
            [0, 100],
            [50, 70],
          ],
          { color: '#2f6feb' },
        ),
        mark('text', [[12, 8]], { color: '#111111', text: 'Hear it' }),
      ],
      (id) => (id === 'btn' ? 'Buy button' : null),
    )
    // The same words the Rust side writes (beryl_core::review::describe_marks).
    expect(lines).toEqual([
      '1. red ellipse around 10, 20, 100 × 40, on Buy button (btn) › row',
      '2. blue arrow from 0, 100 to 50, 70 (it points at the end)',
      '3. black text “Hear it” at 12, 8',
    ])
  })

  it('draws smooth paths and arrowheads that fit short arrows', () => {
    expect(
      smoothPath([
        { x: 0, y: 0 },
        { x: 10, y: 0 },
        { x: 20, y: 10 },
      ]),
    ).toBe('M0,0 Q10,0 15,5 L20,10')
    const [h1] = arrowHead({ x: 0, y: 0 }, { x: 10, y: 0 }, 3)
    expect(Math.hypot(h1.x - 10, h1.y)).toBeLessThanOrEqual(6.01)
  })
})
