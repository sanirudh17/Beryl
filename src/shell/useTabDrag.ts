// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Reorders tabs with pointer events. HTML5 drag-and-drop never reaches the page on Windows:
 * Tauri's file-drop handler takes the drag first, so `draggable` tabs could not move (D-193).
 *
 * The dragged tab follows the pointer; the tabs it passes slide aside by its width. Releasing
 * commits the new place, Escape puts it back.
 */

import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from 'react'

/**
 * The index the dragged tab takes when its edges are at `left` and `right`, given every tab's
 * resting centre. As in browsers, a neighbour gives way once the dragged tab's leading edge
 * reaches its middle: half over a tab is enough, so a tab lands where it is let go instead of
 * sliding back to its old place.
 */
export function targetIndex(centers: number[], from: number, left: number, right: number): number {
  let to = from
  for (let i = from + 1; i < centers.length; i++) if (right >= (centers[i] ?? Infinity)) to = i
  for (let i = from - 1; i >= 0; i--) if (left <= (centers[i] ?? -Infinity)) to = i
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
      live = {
        from: i,
        to: targetIndex(centers, i, mine.left + dx, mine.right + dx),
        offset: dx,
        step: mine.width + gap,
      }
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

/** How long a reordered tab takes to glide into its place (the `--dur-slide` token). */
const SETTLE_MS = 280

/**
 * Tabs glide into their new places when the order changes (a drop, or Ctrl+Shift+PageUp), from
 * wherever they were last drawn: a dropped tab from where it was let go, a moved one from its old
 * slot. Without this, a drop put every tab in its new slot and then replayed its drag offset from
 * there, so tabs slid in from the wrong side across each other's labels.
 *
 * Returns true while they settle; the strip's sliding highlight waits for that, so it never
 * sits on a tab's old place.
 */
export function useTabSettle(list: RefObject<HTMLElement | null>, order: string) {
  const lefts = useRef(new Map<string, number>())
  const shown = useRef(order)
  const [settling, setSettling] = useState(false)
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current)
    },
    [],
  )
  // Every render: after a reorder, start each tab from where it was drawn, then note where tabs are.
  useLayoutEffect(() => {
    const tabs = [...(list.current?.querySelectorAll<HTMLElement>('[role="tab"]') ?? [])]
    if (shown.current !== order) {
      shown.current = order
      const moved: HTMLElement[] = []
      for (const t of tabs) {
        const before = lefts.current.get(t.dataset.tab ?? '')
        if (before === undefined) continue
        const d = before - t.getBoundingClientRect().left
        if (Math.abs(d) < 0.5) continue
        t.style.transition = 'none'
        t.style.transform = `translateX(${d}px)`
        moved.push(t)
      }
      if (moved.length) {
        void list.current?.offsetWidth
        for (const t of moved) {
          t.style.transition = ''
          t.style.transform = ''
        }
        setSettling(true)
        if (timer.current) clearTimeout(timer.current)
        timer.current = setTimeout(() => setSettling(false), SETTLE_MS)
      }
    }
    lefts.current = new Map(tabs.map((t) => [t.dataset.tab ?? '', t.getBoundingClientRect().left]))
  })
  return settling
}
