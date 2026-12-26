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
 * While moving, the painted picture is stretched; past this it is painted again at its real size.
 * Zooming in only blurs it, so it can wait (D-281). Zooming out brings more frames into view, each
 * still held at the larger size: that is what fills the graphics card, so it cannot.
 */
export const stale = (zoom: number, painted: number) => zoom > painted * 3 || zoom < painted / 2
