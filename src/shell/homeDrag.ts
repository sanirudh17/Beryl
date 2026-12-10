// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Filing projects on the home screen by dragging (D-195). Pointer events, as with tabs: HTML5
 * drag-and-drop never reaches the page under Tauri on Windows (D-193).
 *
 * A card becomes a drag after a few pixels; a small copy of it follows the pointer. What is under
 * the pointer is found by `data-drop`:
 * - `folder:<id>` a folder card or row: the project is filed there.
 * - `root` the "Projects" crumb inside a folder: the project comes out of its folder.
 * - `project:<path>` another top-level project: the two become a new folder.
 * Escape cancels; the click a drag's release produces is swallowed.
 */

import { useRef, useState } from 'react'

export type DropTarget = { kind: 'folder'; id: string } | { kind: 'root' } | { kind: 'project'; path: string }

/** Reads a `data-drop` value; null for anything else. */
export function parseDrop(v: string | undefined | null): DropTarget | null {
  if (!v) return null
  if (v === 'root') return { kind: 'root' }
  if (v.startsWith('folder:') && v.length > 7) return { kind: 'folder', id: v.slice(7) }
  if (v.startsWith('project:') && v.length > 8) return { kind: 'project', path: v.slice(8) }
  return null
}

export const sameDrop = (a: DropTarget | null, b: DropTarget | null) => JSON.stringify(a) === JSON.stringify(b)

export interface ProjectDrag {
  path: string
  name: string
  thumb: string | null
  x: number
  y: number
  over: DropTarget | null
}

const SLOP = 5

/**
 * `accepts` says whether a target takes this project (a project is not dropped on itself or on
 * the folder it is already in); `onDrop` files it.
 */
export function useProjectDrag(
  accepts: (path: string, t: DropTarget) => boolean,
  onDrop: (path: string, t: DropTarget) => void,
) {
  const [drag, setDrag] = useState<ProjectDrag | null>(null)
  const cleanup = useRef<(() => void) | null>(null)

  const onPointerDown = (
    p: { path: string; name: string; thumb: string | null },
    e: React.PointerEvent<HTMLElement>,
  ) => {
    if (e.button !== 0) return
    cleanup.current?.()
    const pointer = e.pointerId
    const x0 = e.clientX
    const y0 = e.clientY
    let live: ProjectDrag | null = null

    const under = (x: number, y: number): DropTarget | null => {
      for (const el of document.elementsFromPoint(x, y)) {
        const t = parseDrop((el as HTMLElement).closest<HTMLElement>('[data-drop]')?.dataset.drop)
        if (t) return accepts(p.path, t) ? t : null
      }
      return null
    }
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== pointer) return
      if (!live && Math.hypot(ev.clientX - x0, ev.clientY - y0) < SLOP) return
      live = { ...p, x: ev.clientX, y: ev.clientY, over: under(ev.clientX, ev.clientY) }
      setDrag(live)
    }
    const swallowNextClick = () => {
      const swallow = (c: MouseEvent) => {
        c.stopPropagation()
        c.preventDefault()
      }
      window.addEventListener('click', swallow, { capture: true, once: true })
      setTimeout(() => window.removeEventListener('click', swallow, { capture: true }), 0)
    }
    const finish = (commit: boolean, released = true) => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', cancel)
      window.removeEventListener('keydown', esc, true)
      cleanup.current = null
      if (live) {
        if (commit && live.over) onDrop(p.path, live.over)
        if (released) swallowNextClick()
        else {
          const later = (ev: PointerEvent) => {
            if (ev.pointerId !== pointer) return
            window.removeEventListener('pointerup', later, true)
            swallowNextClick()
          }
          window.addEventListener('pointerup', later, true)
        }
      }
      live = null
      setDrag(null)
    }
    const up = (ev: PointerEvent) => ev.pointerId === pointer && finish(true)
    const cancel = (ev: PointerEvent) => ev.pointerId === pointer && finish(false)
    const esc = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape' && live) {
        ev.preventDefault()
        ev.stopPropagation()
        finish(false, false)
      }
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', cancel)
    window.addEventListener('keydown', esc, true)
    cleanup.current = () => finish(false)
  }

  return { drag, onPointerDown }
}
