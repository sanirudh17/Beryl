// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Hold Z to zoom (D-251): click zooms in at the pointer, Alt click zooms out, and a drag zooms to
 * the area it draws. A sheet over the canvas takes the pointer while Z is down, so nothing under
 * it is selected or moved.
 */

import { useEffect, useRef, useState } from 'react'
import { useUi } from '../state/ui'
import { onHome } from '../state/workspace'
import { zoomAt, zoomToRect } from './commands'
import { useSel } from './selection'

type Box = { x: number; y: number; w: number; h: number }

export function ZoomKey() {
  const [held, setHeld] = useState(false)
  const [out, setOut] = useState(false)
  const [area, setArea] = useState<Box | null>(null)
  const from = useRef<{ x: number; y: number } | null>(null)
  useEffect(() => {
    const drop = () => {
      from.current = null
      setHeld(false)
      setArea(null)
    }
    const down = (e: KeyboardEvent) => {
      if (e.key === 'Alt') setOut(true)
      if (e.code !== 'KeyZ' && e.key.toLowerCase() !== 'z') return
      if (e.ctrlKey || e.metaKey || e.shiftKey || e.repeat) return
      const t = e.target as HTMLElement | null
      const ui = useUi.getState()
      if (t && (/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || t.isContentEditable)) return
      if (ui.settingsOpen || ui.paletteOpen || useSel.getState().editing || onHome()) return
      setOut(e.altKey)
      setHeld(true)
    }
    const up = (e: KeyboardEvent) => {
      if (e.key === 'Alt') setOut(false)
      // A drag under way finishes with the pointer.
      if ((e.code === 'KeyZ' || e.key.toLowerCase() === 'z') && !from.current) drop()
      else if (e.code === 'KeyZ') released.current = true
    }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', up)
    window.addEventListener('blur', drop)
    return () => {
      window.removeEventListener('keydown', down)
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', drop)
    }
  }, [])
  const released = useRef(false)
  if (!held) return null

  const at = (e: React.PointerEvent) => {
    const r = e.currentTarget.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }
  const box = (a: { x: number; y: number }, b: { x: number; y: number }): Box => ({
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    w: Math.abs(a.x - b.x),
    h: Math.abs(a.y - b.y),
  })
  return (
    <div
      data-zoom-key
      className="absolute inset-0 z-30"
      style={{ cursor: out ? 'zoom-out' : 'zoom-in' }}
      onPointerDown={(e) => {
        e.stopPropagation()
        if (e.button !== 0) return
        e.preventDefault()
        e.currentTarget.setPointerCapture(e.pointerId)
        released.current = false
        from.current = at(e)
      }}
      onPointerMove={(e) => {
        e.stopPropagation()
        if (!from.current) return
        const b = box(from.current, at(e))
        setArea(Math.hypot(b.w, b.h) < 4 ? null : b)
      }}
      onPointerUp={(e) => {
        e.stopPropagation()
        const a = from.current
        from.current = null
        setArea(null)
        if (!a) return
        const p = at(e)
        const b = box(a, p)
        const { zoom, panX, panY } = useUi.getState()
        if (Math.hypot(b.w, b.h) < 4) zoomAt(zoom * (e.altKey ? 0.5 : 2), p.x, p.y)
        // A line-thin drag still names a place: give it some height or width.
        else
          zoomToRect(
            {
              x: (b.x - panX) / zoom,
              y: (b.y - panY) / zoom,
              w: Math.max(b.w, 8) / zoom,
              h: Math.max(b.h, 8) / zoom,
            },
            64,
          )
        if (released.current) setHeld(false)
      }}
    >
      {area && (
        <div className="marquee absolute" style={{ left: area.x, top: area.y, width: area.w, height: area.h }} />
      )}
    </div>
  )
}
