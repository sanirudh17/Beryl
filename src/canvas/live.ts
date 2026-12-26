// SPDX-License-Identifier: AGPL-3.0-only
/**
 * What a gesture shows before it commits: frame boxes being dragged or resized, guides, the
 * marquee, the drop indicator. A drag commits once, on release (ARCHITECTURE §1).
 */

import { create } from 'zustand'
import { useDoc } from '../doc/store'
import type { Gap, Guide, Rect } from './geometry'

interface LiveState {
  boxes: Map<string, Rect>
  guides: Guide[]
  /** Equal gaps the moved layer snapped to. */
  spacing: Gap[]
  marquee: Rect | null
  /** Insertion line for a reorder, in world units. */
  drop: { x1: number; y1: number; x2: number; y2: number } | null
  /** A frame being drawn with the frame tool, or a shape with the rectangle tools. */
  draft: Rect | null
  alt: boolean
  /** How much the scale tool has grown the selection so far; null when it is not scaling. */
  scale: number | null
  set: (p: Partial<Omit<LiveState, 'set' | 'reset'>>) => void
  reset: () => void
}

export const useLive = create<LiveState>((set) => ({
  boxes: new Map(),
  guides: [],
  spacing: [],
  marquee: null,
  drop: null,
  draft: null,
  alt: false,
  scale: null,
  set: (p) => set(p),
  reset: () => set({ guides: [], spacing: [], marquee: null, drop: null, draft: null, scale: null }),
}))

/**
 * A dragged frame keeps its live box until the engine's patch puts the frame there, so a drag
 * never snaps back for a frame between release and commit. A refused commit clears it in 1 s.
 */
useDoc.subscribe((d) => {
  const { boxes } = useLive.getState()
  if (!boxes.size) return
  let next: Map<string, Rect> | null = null
  for (const [id, b] of boxes) {
    const f = d.nodes.get(id)?.frame
    if (!f || (f.x === b.x && f.y === b.y && f.w === b.w && f.h === b.h)) {
      next ??= new Map(boxes)
      next.delete(id)
    }
  }
  if (next) useLive.setState({ boxes: next })
})

/** Ends a gesture's preview; dragged boxes clear when their commit lands (or after 1 s). */
export function endGesture() {
  useLive.getState().reset()
  const pending = useLive.getState().boxes
  if (pending.size)
    setTimeout(() => {
      if (useLive.getState().boxes === pending) useLive.setState({ boxes: new Map() })
    }, 1000)
}
