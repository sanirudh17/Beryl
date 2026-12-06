// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The canvas ground: pan (wheel, Space-drag, middle-drag, Hand tool) and zoom (Ctrl+wheel,
 * pinch). While it moves, `data-canvas-moving` is set on the root so glass islands drop their
 * blur and scrolling holds 60 fps (BUILD §12). Frames arrive in step 3.
 */

import { useEffect, useRef } from 'react'
import { useUi } from '../state/ui'

const GRID = 20

function markMoving() {
  const root = document.documentElement
  root.dataset.canvasMoving = ''
  clearTimeout((markMoving as { t?: number }).t)
  ;(markMoving as { t?: number }).t = window.setTimeout(() => {
    delete root.dataset.canvasMoving
  }, 160)
}

/** `inset` pulls the canvas in between the side panels (Glass: panels sit on the window's Acrylic). */
export function Canvas({ inset }: { inset?: { left: number; right: number } }) {
  const ref = useRef<HTMLDivElement>(null)
  const { zoom, panX, panY, tool, setView, showGrid } = useUi()
  const space = useRef(false)
  const drag = useRef<{ x: number; y: number; px: number; py: number } | null>(null)

  useEffect(() => {
    const el = ref.current
    if (!el) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      markMoving()
      const s = useUi.getState()
      if (e.ctrlKey || e.metaKey) {
        const rect = el.getBoundingClientRect()
        const cx = e.clientX - rect.left
        const cy = e.clientY - rect.top
        const next = Math.min(64, Math.max(0.02, s.zoom * Math.exp(-e.deltaY * 0.0025)))
        const k = next / s.zoom
        s.setView({ zoom: next, panX: cx - (cx - s.panX) * k, panY: cy - (cy - s.panY) * k })
      } else {
        const dx = e.shiftKey && e.deltaX === 0 ? e.deltaY : e.deltaX
        const dy = e.shiftKey && e.deltaX === 0 ? 0 : e.deltaY
        s.setView({ panX: s.panX - dx, panY: s.panY - dy })
      }
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    const down = (e: KeyboardEvent) => {
      if (e.code === 'Space' && !(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement))
        space.current = true
    }
    const up = (e: KeyboardEvent) => {
      if (e.code === 'Space') space.current = false
    }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', up)
    return () => {
      el.removeEventListener('wheel', onWheel)
      window.removeEventListener('keydown', down)
      window.removeEventListener('keyup', up)
    }
  }, [])

  // Dots fade in with zoom: invisible below 30%, full from 100%; the step doubles when they crowd.
  let step = GRID * zoom
  while (step < 10) step *= 4
  const dotOpacity = showGrid ? Math.min(1, Math.max(0, (zoom - 0.3) / 0.7)) : 0

  return (
    <div
      ref={ref}
      role="application"
      aria-label="Canvas"
      className="canvas-ground canvas-sheet absolute inset-0 overflow-hidden"
      style={{
        cursor: tool === 'hand' ? 'grab' : 'default',
        backgroundImage: 'none',
        ...(inset ? { left: inset.left, right: inset.right } : null),
      }}
      onPointerDown={(e) => {
        if (e.button === 1 || (e.button === 0 && (space.current || tool === 'hand'))) {
          e.currentTarget.setPointerCapture(e.pointerId)
          drag.current = { x: e.clientX, y: e.clientY, px: panX, py: panY }
          e.preventDefault()
        }
      }}
      onPointerMove={(e) => {
        const d = drag.current
        if (!d) return
        markMoving()
        setView({ panX: d.px + e.clientX - d.x, panY: d.py + e.clientY - d.y })
      }}
      onPointerUp={() => {
        drag.current = null
      }}
    >
      <div
        aria-hidden
        className="canvas-ground pointer-events-none absolute inset-0"
        style={
          {
            opacity: dotOpacity,
            transition: 'opacity var(--dur) var(--ease)',
            '--grid': `${step}px`,
            '--grid-x': `${panX % step}px`,
            '--grid-y': `${panY % step}px`,
          } as React.CSSProperties
        }
      />
    </div>
  )
}
