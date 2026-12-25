// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The measurement cache: every layer's laid-out rect, per frame, as the frame runtime last
 * reported it (frame-local CSS px). Hit-testing, selection boxes, snapping and the inspector's
 * W/H read from here, so the canvas never reaches into a frame's DOM.
 */

import { create } from 'zustand'
import type { Rect } from './geometry'
import type { RectEntry } from './runtime'

interface MeasureState {
  frames: Map<string, Map<string, Rect>>
  heights: Map<string, number>
  /** Computed styles the inspector asked for, by layer. */
  computed: Map<string, Record<string, string>>
  v: number
  setComputed: (id: string, values: Record<string, string>) => void
  set: (frame: string, rects: RectEntry[], height: number) => void
  drop: (frame: string) => void
}

type PendingReport = { rects: RectEntry[]; height: number }
const pending = new Map<string, PendingReport>()
let rafId = 0

function commitPending(set: (fn: (s: MeasureState) => Partial<MeasureState>) => void) {
  rafId = 0
  if (!pending.size) return
  const batch = [...pending.entries()]
  pending.clear()
  set((s) => {
    const frames = new Map(s.frames)
    const heights = new Map(s.heights)
    for (const [frame, { rects, height }] of batch) {
      frames.set(frame, new Map(rects.map(([id, x, y, w, h]) => [id, { x, y, w, h }])))
      heights.set(frame, height)
    }
    return { frames, heights, v: s.v + 1 }
  })
}

let flushRef: (() => void) | null = null

/** Commits any queued frame measurements immediately (used by tests and synchronous flushes). */
export function flushMeasure() {
  if (rafId && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(rafId)
    rafId = 0
  }
  flushRef?.()
}

export const useMeasure = create<MeasureState>((set) => {
  const flush = () => commitPending(set)
  flushRef = flush
  return {
    frames: new Map(),
    heights: new Map(),
    computed: new Map(),
    v: 0,
    setComputed: (id, values) =>
      set((s) => {
        const computed = new Map(s.computed)
        computed.set(id, { ...computed.get(id), ...values })
        return { computed }
      }),
    set: (frame, rects, height) => {
      pending.set(frame, { rects, height })
      if (typeof requestAnimationFrame !== 'function') {
        flush()
        return
      }
      if (!rafId) rafId = requestAnimationFrame(flush)
    },
    drop: (frame) => {
      pending.delete(frame)
      set((s) => {
        if (!s.frames.has(frame) && !s.heights.has(frame)) return s
        const frames = new Map(s.frames)
        frames.delete(frame)
        const heights = new Map(s.heights)
        heights.delete(frame)
        return { frames, heights, v: s.v + 1 }
      })
    },
  }
})

/** A layer's rect in frame-local px, or null before its frame has measured. */
export const localRect = (frame: string, id: string): Rect | null =>
  useMeasure.getState().frames.get(frame)?.get(id) ?? null
