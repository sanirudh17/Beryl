// SPDX-License-Identifier: AGPL-3.0-only
/** Floating extras: zoom control, minimap, task board and activity feed (BUILD §9, §12). */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { useEffect, useMemo, useReducer, useRef } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { VIEWPORT_EVENT, viewport, zoomAt, zoomIn, zoomOut, zoomToFit, zoomToSelection } from '../canvas/commands'
import { intersects, type Rect, union } from '../canvas/geometry'
import { useSel } from '../canvas/selection'
import { frameBox, useDoc } from '../doc/store'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { IconButton, Kbd } from '../ui/kit'
import { ActivityPanel, TaskBoardPanel } from './BoardPanels'

const MAP_W = 160
const MAP_H = 96
const MAP_PAD = 6

/** `b` lies wholly inside `a`. */
const inside = (a: Rect, b: Rect) => b.x >= a.x && b.y >= a.y && b.x + b.w <= a.x + a.w && b.y + b.h <= a.y + a.h

/** The page in miniature: its frames, and the part on screen as a rectangle you can drag. */
function Minimap() {
  const { panX, panY, zoom } = useUi(useShallow((s) => ({ panX: s.panX, panY: s.panY, zoom: s.zoom })))
  const showGrid = useUi((s) => s.showGrid)
  const ids = useDoc((d) => d.children.get(''))
  const nodes = useDoc((d) => d.nodes)
  const frames = useMemo(() => (ids ?? []).map((id) => ({ id, ...frameBox(nodes.get(id)) })), [ids, nodes])
  // While dragging, the map holds still (otherwise it would rescale under the pointer).
  const held = useRef<Rect | null>(null)
  const drag = useRef<{ x: number; y: number } | null>(null)
  // The screen's size lives outside React: draw again when the canvas is resized.
  const [, redraw] = useReducer((n: number) => n + 1, 0)
  useEffect(() => {
    window.addEventListener(VIEWPORT_EVENT, redraw)
    return () => window.removeEventListener(VIEWPORT_EVENT, redraw)
  }, [])

  // What is on screen, in canvas units.
  const view: Rect = {
    x: (viewport.left - panX) / zoom,
    y: (viewport.top - panY) / zoom,
    w: Math.max(1, viewport.width - viewport.left - viewport.right) / zoom,
    h: Math.max(1, viewport.height - viewport.top - viewport.bottom) / zoom,
  }
  // While dragging the map holds still, so it does not rescale under the pointer; once the
  // rectangle is dragged past its edge it grows to take it in, so the map follows (D-204).
  if (held.current && !inside(held.current, view)) held.current = union([held.current, view])
  // The map is about the frames: it fits them, and takes in the screen only once the screen has
  // left them entirely, so you can still see where you are (D-204).
  const content = union(frames.filter((f) => f.w > 0 && f.h > 0))
  const pad = content ? Math.max(content.w, content.h) * 0.06 : 0
  const around = content && { x: content.x - pad, y: content.y - pad, w: content.w + pad * 2, h: content.h + pad * 2 }
  const bounds =
    held.current ?? (around && intersects(around, view) ? around : (union(around ? [around, view] : [view]) ?? view))
  const s = Math.min((MAP_W - MAP_PAD * 2) / bounds.w, (MAP_H - MAP_PAD * 2) / bounds.h)
  const ox = (MAP_W - bounds.w * s) / 2 - bounds.x * s
  const oy = (MAP_H - bounds.h * s) / 2 - bounds.y * s
  const rect = { left: ox + view.x * s, top: oy + view.y * s, width: view.w * s, height: view.h * s }
  // Drawn inside the map: zoomed out past the frames, the rectangle is the map's edge.
  const inset = 3
  const dx0 = Math.max(inset, rect.left)
  const dy0 = Math.max(inset, rect.top)
  const drawn = {
    left: dx0,
    top: dy0,
    width: Math.max(4, Math.min(MAP_W - inset, rect.left + rect.width) - dx0),
    height: Math.max(4, Math.min(MAP_H - inset, rect.top + rect.height) - dy0),
  }

  /** Puts the middle of the screen on this map point. */
  const centreOn = (mx: number, my: number) => {
    const wx = (mx - ox) / s
    const wy = (my - oy) / s
    const ui = useUi.getState()
    ui.setView({
      panX: viewport.left + (viewport.width - viewport.left - viewport.right) / 2 - wx * ui.zoom,
      panY: viewport.top + (viewport.height - viewport.top - viewport.bottom) / 2 - wy * ui.zoom,
    })
  }
  const local = (e: React.PointerEvent) => {
    const r = e.currentTarget.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }

  return (
    <div
      aria-label="Minimap: drag the rectangle to move around the page"
      role="img"
      className="island relative h-[96px] w-[160px] cursor-pointer touch-none overflow-hidden select-none"
      onPointerDown={(e) => {
        if (e.button !== 0) return
        e.currentTarget.setPointerCapture(e.pointerId)
        held.current = bounds
        const p = local(e)
        const inside =
          p.x >= rect.left && p.x <= rect.left + rect.width && p.y >= rect.top && p.y <= rect.top + rect.height
        // Grabbing the rectangle keeps the grab point; anywhere else jumps there first.
        if (!inside) centreOn(p.x, p.y)
        drag.current = p
      }}
      onPointerMove={(e) => {
        if (!drag.current) return
        const p = local(e)
        const ui = useUi.getState()
        ui.setView({
          panX: ui.panX - ((p.x - drag.current.x) / s) * ui.zoom,
          panY: ui.panY - ((p.y - drag.current.y) / s) * ui.zoom,
        })
        drag.current = p
      }}
      onPointerUp={() => {
        drag.current = null
        held.current = null
      }}
      onPointerCancel={() => {
        drag.current = null
        held.current = null
      }}
    >
      {/* Dots only when the page shows them (Grid: Dots), as on the canvas (D-204). */}
      {showGrid && <div className="minimap-grid absolute inset-0" aria-hidden />}
      {frames.map((f) => (
        <div
          key={f.id}
          aria-hidden
          className="absolute rounded-[1.5px] bg-[color-mix(in_oklab,var(--text)_22%,transparent)]"
          style={{ left: ox + f.x * s, top: oy + f.y * s, width: Math.max(1, f.w * s), height: Math.max(1, f.h * s) }}
        />
      ))}
      <div
        aria-hidden
        className="absolute cursor-grab rounded-[3px] active:cursor-grabbing"
        style={{
          ...drawn,
          boxShadow: '0 0 0 1.5px var(--selection)',
          background: 'color-mix(in oklab, var(--selection) 10%, transparent)',
        }}
      />
    </div>
  )
}

const ZOOMS = [0.25, 0.5, 1, 2, 4]

export function CanvasExtras() {
  const zoom = useUi((s) => s.zoom)
  const minimap = useSettings((s) => s.settings.panels.minimap)
  const update = useSettings((s) => s.update)
  const zoomTo = (z: number) => zoomAt(z)
  const hasSelection = useSel((s) => s.ids.length > 0)
  return (
    <div className="pointer-events-none flex flex-col items-end gap-2">
      {minimap && (
        <div className="minimap-reveal pointer-events-auto">
          <Minimap />
        </div>
      )}
      <div className="pointer-events-auto flex items-center gap-2">
        <div className="island flex h-10 items-center gap-0.5 px-1">
          <TaskBoardPanel />
          <ActivityPanel />
          <IconButton
            icon={I.minimap}
            label={minimap ? 'Hide minimap' : 'Show minimap'}
            active={minimap}
            tipSide="top"
            onClick={() => update((s) => ({ ...s, panels: { ...s.panels, minimap: !s.panels.minimap } }))}
          />
        </div>
        <div className="island flex h-10 items-center gap-0.5 px-1">
          <IconButton icon={I.minus} label="Zoom out" keys="Ctrl -" tipSide="top" onClick={zoomOut} />
          <Menu.Root>
            <Menu.Trigger asChild>
              <button
                type="button"
                aria-label={`Zoom ${Math.round(zoom * 100)}%`}
                className="t-num h-8 w-[60px] pt-[0.5px] rounded-control text-[12px] font-medium text-ink transition-colors motion hover:bg-[var(--hover)] data-[state=open]:bg-[var(--press)]"
              >
                {Math.round(zoom * 100)}%
              </button>
            </Menu.Trigger>
            <Menu.Portal>
              <Menu.Content side="top" align="end" sideOffset={10} className="pop glass-pop z-50 w-56 p-1.5">
                {/* The fits first, as Doop and Straye put them: the quickest way back to the work. */}
                <Menu.Item onSelect={zoomToFit} className="menu-row">
                  <span className="flex-1">Zoom to fit</span>
                  <Kbd>Shift 1</Kbd>
                </Menu.Item>
                <Menu.Item disabled={!hasSelection} onSelect={zoomToSelection} className="menu-row">
                  <span className="flex-1">Zoom to selection</span>
                  <Kbd>Shift 2</Kbd>
                </Menu.Item>
                <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
                {ZOOMS.map((z) => (
                  <Menu.Item key={z} onSelect={() => zoomTo(z)} className="menu-row">
                    <span className="t-num flex-1">{z * 100}%</span>
                    {z === 1 && <Kbd>Ctrl 0</Kbd>}
                  </Menu.Item>
                ))}
              </Menu.Content>
            </Menu.Portal>
          </Menu.Root>
          <IconButton icon={I.plus} label="Zoom in" keys="Ctrl +" tipSide="top" onClick={zoomIn} />
        </div>
      </div>
    </div>
  )
}
