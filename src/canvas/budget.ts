// SPDX-License-Identifier: AGPL-3.0-only
/**
 * What the canvas may ask the graphics card to hold (D-256). Every frame is painted by the same
 * compositor as Beryl's own panels, from one shared budget. When frames spend it all, the browser
 * leaves panels, the title bar and other frames blank. So a frame off screen paints nothing, and
 * the world is repainted at the size it is seen, never held at full size while it looks tiny.
 */

import type { Rect } from './geometry'

/** Screen px kept painted around the view, so a frame is ready before it slides in. */
const MARGIN = 160

/** Whether any of this world box can be seen (with the margin). An unmeasured view sees all. */
export function inView(
  box: Rect,
  view: { zoom: number; panX: number; panY: number },
  size: { width: number; height: number },
): boolean {
  if (!size.width || !size.height) return true
  const x = box.x * view.zoom + view.panX
  const y = box.y * view.zoom + view.panY
  return (
    x < size.width + MARGIN &&
    y < size.height + MARGIN &&
    x + box.w * view.zoom > -MARGIN &&
    y + box.h * view.zoom > -MARGIN
  )
}

/**
 * Whether one of these solid boxes lies over all of this box that can be seen (with the margin,
 * so the frame is painted again before it shows).
 */
export function covered(
  box: Rect,
  over: Rect[] | undefined,
  view: { zoom: number; panX: number; panY: number },
  size: { width: number; height: number },
): boolean {
  if (!over?.length || !size.width || !size.height) return false
  const left = Math.max(box.x, (-MARGIN - view.panX) / view.zoom)
  const top = Math.max(box.y, (-MARGIN - view.panY) / view.zoom)
  const right = Math.min(box.x + box.w, (size.width + MARGIN - view.panX) / view.zoom)
  const bottom = Math.min(box.y + box.h, (size.height + MARGIN - view.panY) / view.zoom)
  return over.some((o) => o.x <= left && o.y <= top && o.x + o.w >= right && o.y + o.h >= bottom)
}

/** While moving, the painted picture is stretched; past this it is painted again at its real size. */
export const stale = (zoom: number, painted: number) => zoom > painted * 2 || zoom < painted / 2
