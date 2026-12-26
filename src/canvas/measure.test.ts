// SPDX-License-Identifier: AGPL-3.0-only
import { afterEach, describe, expect, it, vi } from 'vitest'
import { flushMeasure, localRect, useMeasure } from './measure'

describe('useMeasure batching', () => {
  afterEach(() => {
    flushMeasure()
    useMeasure.setState({ frames: new Map(), heights: new Map(), computed: new Map(), v: 0 })
    vi.restoreAllMocks()
  })

  it('coalesces multiple frame reports in the same animation frame into one store update', () => {
    const callbacks: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      callbacks.push(cb)
      return callbacks.length
    })
    vi.stubGlobal('cancelAnimationFrame', () => {})

    let updates = 0
    const off = useMeasure.subscribe(() => {
      updates += 1
    })

    useMeasure.getState().set('f1', [['a', 1, 2, 30, 40]], 400)
    useMeasure.getState().set('f2', [['b', 5, 6, 70, 80]], 500)
    useMeasure.getState().set('f3', [['c', 9, 10, 11, 12]], 600)
    // Latest report for the same frame wins within the batch.
    useMeasure.getState().set('f1', [['a', 2, 3, 35, 45]], 420)

    expect(updates).toBe(0)
    expect(callbacks.length).toBe(1)

    callbacks[0]?.(16)
    off()

    expect(updates).toBe(1)
    expect(useMeasure.getState().v).toBe(1)
    expect(localRect('f1', 'a')).toEqual({ x: 2, y: 3, w: 35, h: 45 })
    expect(localRect('f2', 'b')).toEqual({ x: 5, y: 6, w: 70, h: 80 })
    expect(useMeasure.getState().heights.get('f1')).toBe(420)
    expect(useMeasure.getState().heights.get('f3')).toBe(600)
  })

  it('cancels a queued report when the frame is dropped before flush', () => {
    const callbacks: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      callbacks.push(cb)
      return callbacks.length
    })
    vi.stubGlobal('cancelAnimationFrame', () => {})

    useMeasure.getState().set('f1', [['a', 0, 0, 10, 10]], 100)
    useMeasure.getState().set('f2', [['b', 0, 0, 20, 20]], 200)
    useMeasure.getState().drop('f1')
    callbacks[0]?.(16)

    expect(localRect('f1', 'a')).toBeNull()
    expect(localRect('f2', 'b')).toEqual({ x: 0, y: 0, w: 20, h: 20 })
  })
})
