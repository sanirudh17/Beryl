// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Reorders tabs with pointer events. HTML5 drag-and-drop never reaches the page on Windows:
 * Tauri's file-drop handler takes the drag first, so `draggable` tabs could not move (D-193).
 *
 * The dragged tab follows the pointer; the tabs it passes slide aside by its width. Releasing
 * commits the new place, Escape puts it back.
 */

import { type RefObject, useRef, useState } from 'react'

/**
 * The index the dragged tab takes when its centre is at `x`, given every tab's resting centre.
 * Reaching a centre counts: the dragged tab is held inside the strip, so with equal widths its
 * centre can only just reach the last tab's.
 */
export function targetIndex(centers: number[], from: number, x: number): number {
  let to = from
  for (let i = from + 1; i < centers.length; i++) if (x >= (centers[i] ?? Infinity)) to = i
  for (let i = from - 1; i >= 0; i--) if (x <= (centers[i] ?? -Infinity)) to = i
  return to
}

/** How far the pointer moves before a press becomes a drag. */
const SLOP = 4

interface DragState {
  from: number
  to: number
  offset: number
  /** The dragged tab's width plus the gap, which is how far the others slide. */
  step: number
}

export function useTabDrag(
  list: RefObject<HTMLElement | null>,
  count: number,
  onMove: (from: number, to: number) => void,
) {
  const [state, setState] = useState<DragState | null>(null)
  const cleanup = useRef<(() => void) | null>(null)

  const onPointerDown = (i: number, e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0 || count < 2) return
    cleanup.current?.()
    const tabs = [...(list.current?.querySelectorAll<HTMLElement>('[role="tab"]') ?? [])]
    const rects = tabs.map((t) => t.getBoundingClientRect())
    const mine = rects[i]
    if (!mine) return
    const centers = rects.map((r) => r.left + r.width / 2)
    const gap = rects.length > 1 ? Math.max(0, (rects[1]?.left ?? 0) - (rects[0]?.right ?? 0)) : 0
    // The dragged tab stays within the strip.
    const minDx = (rects[0]?.left ?? mine.left) - mine.left
    const maxDx = (rects[rects.length - 1]?.right ?? mine.right) - mine.right
    const el = e.currentTarget
    const pointer = e.pointerId
    const x0 = e.clientX
    let live: DragState | null = null

    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== pointer) return
      const dx = Math.min(maxDx, Math.max(minDx, ev.clientX - x0))
      if (!live && Math.abs(ev.clientX - x0) < SLOP) return
      if (!live) {
        try {
          el.setPointerCapture(pointer)
        } catch {
          // The pointer may already be gone; the window listeners still follow it.
        }
      }
      live = { from: i, to: targetIndex(centers, i, (centers[i] ?? 0) + dx), offset: dx, step: mine.width + gap }
      setState(live)
    }
    const finish = (commit: boolean) => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', cancel)
      window.removeEventListener('keydown', esc, true)
      cleanup.current = null
      if (live) {
        if (commit && live.to !== live.from) onMove(live.from, live.to)
        // A drag is not a click: swallow the click the release produces.
        const swallow = (c: MouseEvent) => c.stopPropagation()
        el.addEventListener('click', swallow, { capture: true, once: true })
        setTimeout(() => el.removeEventListener('click', swallow, { capture: true }), 0)
      }
      live = null
      setState(null)
    }
    const up = (ev: PointerEvent) => ev.pointerId === pointer && finish(true)
    const cancel = (ev: PointerEvent) => ev.pointerId === pointer && finish(false)
    const esc = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape' && live) {
        ev.preventDefault()
        ev.stopPropagation()
        finish(false)
      }
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', cancel)
    window.addEventListener('keydown', esc, true)
    cleanup.current = () => finish(false)
  }

  /** How far tab `i` sits from its resting place: the pointer for the dragged tab, a step aside for the rest. */
  const shift = (i: number) => {
    if (!state) return 0
    if (i === state.from) return state.offset
    if (state.from < i && i <= state.to) return -state.step
    if (state.to <= i && i < state.from) return state.step
    return 0
  }

  return { onPointerDown, dragging: state?.from ?? null, shift }
}
