// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Hold Z to zoom (D-251): click zooms in at the pointer, Shift click zooms out, and a drag zooms to the area it draws. A sheet over the canvas takes the pointer while Z is down, so nothing under
 * it is selected or moved. A line above the tools says what the pointer does, since holding Z
 * alone only changes the cursor.
 */

import { useEffect, useRef, useState } from 'react'
import { useUi } from '../state/ui'
import { onHome } from '../state/workspace'
import { I, type IconType } from '../ui/icons'
import { zoomAt, zoomIn, zoomOut, zoomToRect } from './commands'
import { useSel } from './selection'

type Box = { x: number; y: number; w: number; h: number }

export function ZoomKey({ left, right }: { left: number; right: number }) {
  const [held, setHeld] = useState(false)
  const [out, setOut] = useState(false)
  const [area, setArea] = useState<Box | null>(null)
  const heldNow = useRef(false)
  const from = useRef<{ x: number; y: number } | null>(null)
  useEffect(() => {
    // The window lost focus with Z down: a held key only repeats, so its repeats bring zooming back.
    let lost = false
    const drop = () => {
      from.current = null
      setHeld(false)
      setArea(null)
    }
    const down = (e: KeyboardEvent) => {
      if (e.key === 'Alt' || e.key === 'Shift') setOut(true)
      if (e.code !== 'KeyZ' && e.key.toLowerCase() !== 'z') return
      if (e.ctrlKey || e.metaKey || (e.repeat && !lost)) return
      const t = e.target as HTMLElement | null
      const ui = useUi.getState()
      if (t && (/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || t.isContentEditable)) return
      if (ui.settingsOpen || ui.paletteOpen || useSel.getState().editing || onHome()) return
      lost = false
      setOut(e.altKey || e.shiftKey)
      setHeld(true)
    }
    const up = (e: KeyboardEvent) => {
      if (e.key === 'Alt' || e.key === 'Shift') setOut(false)
      if (e.code === 'KeyZ') lost = false
      // A drag under way finishes with the pointer.
      if ((e.code === 'KeyZ' || e.key.toLowerCase() === 'z') && !from.current) drop()
      else if (e.code === 'KeyZ') released.current = true
    }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', up)
    const onBlur = () => {
      lost = heldNow.current
      // A press under way still finishes; zooming ends with it.
      if (from.current) released.current = true
      else drop()
    }
    window.addEventListener('blur', onBlur)
    return () => {
      window.removeEventListener('keydown', down)
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', onBlur)
    }
  }, [])
  const released = useRef(false)
  heldNow.current = held
  if (!held) return null

  const at = (e: React.MouseEvent) => {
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
      role="application"
      aria-label="Zoom"
      data-zoom-key
      className="absolute inset-0 z-30"
      style={{ cursor: out ? 'zoom-out' : 'zoom-in' }}
      // Right-click zooms out too, but is not what the bar says: Windows drops a touchpad's
      // two-finger tap while a key is held.
      onContextMenu={(e) => {
        e.preventDefault()
        e.stopPropagation()
        const p = at(e)
        zoomAt(useUi.getState().zoom * 0.5, p.x, p.y)
      }}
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
        if (Math.hypot(b.w, b.h) < 4) zoomAt(zoom * (out || e.altKey || e.shiftKey ? 0.5 : 2), p.x, p.y)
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
      {!area && (
        <div
          data-zoom-hint
          role="status"
          className="zoom-hint pointer-events-none absolute bottom-[72px] flex justify-center"
          style={{ left, right }}
        >
          <div className="pop glass-pop flex items-center rounded-full! p-1 whitespace-nowrap">
            <Way icon={I.zoomIn} does="Zoom in" how="Click" on={!out} run={zoomIn} />
            <Way icon={I.zoomOut} does="Zoom out" how="Shift click" on={out} run={zoomOut} />
            <Way icon={I.zoomArea} does="Zoom to area" how="Drag" />
          </div>
        </div>
      )}
      {area && (
        <div className="marquee absolute" style={{ left: area.x, top: area.y, width: area.w, height: area.h }} />
      )}
    </div>
  )
}

/** One thing the pointer can do; the one a click would do now is lit. With `run` it is a button too. */
function Way({
  icon: Icon,
  does,
  how,
  on,
  run,
}: {
  icon: IconType
  does: string
  how: string
  on?: boolean
  run?: () => void
}) {
  const body = (
    <>
      <Icon size={14} />
      <span className="font-medium">{does}</span>
      <span className="text-ink-3">{how}</span>
    </>
  )
  const look =
    'flex h-7 items-center gap-1.5 rounded-full px-2.5 text-[12px] text-ink-2 transition-colors motion data-on:bg-[var(--hover)] data-on:text-ink'
  if (!run) return <span className={look}>{body}</span>
  return (
    <button
      type="button"
      tabIndex={-1}
      data-on={on || undefined}
      className={`${look} pointer-events-auto cursor-default hover:bg-[var(--hover)] hover:text-ink active:bg-[var(--press)]`}
      // Not a press on the canvas, and the keyboard stays where it is.
      onPointerDown={(e) => {
        e.stopPropagation()
        e.preventDefault()
      }}
      onMouseDown={(e) => e.preventDefault()}
      onClick={run}
    >
      {body}
    </button>
  )
}
