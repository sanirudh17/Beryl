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

export const useMeasure = create<MeasureState>((set) => ({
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
  set: (frame, rects, height) =>
    set((s) => {
      const frames = new Map(s.frames)
      frames.set(frame, new Map(rects.map(([id, x, y, w, h]) => [id, { x, y, w, h }])))
      const heights = new Map(s.heights)
      heights.set(frame, height)
      return { frames, heights, v: s.v + 1 }
    }),
  drop: (frame) =>
    set((s) => {
      const frames = new Map(s.frames)
      frames.delete(frame)
      return { frames, v: s.v + 1 }
    }),
}))

/** A layer's rect in frame-local px, or null before its frame has measured. */
export const localRect = (frame: string, id: string): Rect | null =>
  useMeasure.getState().frames.get(frame)?.get(id) ?? null
