// SPDX-License-Identifier: AGPL-3.0-only
/** Floating extras: zoom control, minimap, task board and activity feed (BUILD §9, §12). */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { VIEWPORT_EVENT, viewport, zoomAt, zoomIn, zoomOut, zoomToFit, zoomToSelection } from '../canvas/commands'
import { type Rect, union } from '../canvas/geometry'
import {
  closeRects,
  easeRect,
  fitMinimap,
  isLight,
  minimapSize,
  minimapTarget,
  onMap,
  thumbSize,
  toWorld,
} from '../canvas/minimap'
import { useSel } from '../canvas/selection'
import { frameBox, useDoc } from '../doc/store'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { IconButton, Kbd } from '../ui/kit'
import { chromeVars, resolveTheme } from '../ui/theme'
import { ActivityPanel, TaskBoardPanel } from './BoardPanels'
import { useMinimapThumbs } from './minimapThumbs'

/**
 * The page in miniature (D-207, after OpenPencil's minimap): small pictures of its frames on the
 * page's own colour, and the part on screen as a rectangle. The map takes the frames' shape; it
 * only grows while the view moves and fits again once the view is still. Press to go there, drag
 * to move, wheel to zoom at that point, double-click to fit, right-click to hide.
 */
/** `b` lies wholly inside `a`. */
const within = (a: Rect, b: Rect) => b.x >= a.x && b.y >= a.y && b.x + b.w <= a.x + a.w && b.y + b.h <= a.y + a.h

function Minimap({ onHide }: { onHide: () => void }) {
  const { panX, panY, zoom } = useUi(useShallow((s) => ({ panX: s.panX, panY: s.panY, zoom: s.zoom })))
  const showGrid = useUi((s) => s.showGrid)
  const ids = useDoc((d) => d.children.get(''))
  const nodes = useDoc((d) => d.nodes)
  const revs = useDoc((d) => d.revs)
  const pageColor = useSettings(
    (s) => chromeVars(s.settings, resolveTheme(s.settings, s.env))['--canvas-page'] ?? '#f0f1f3',
  )
  const frames = useMemo(
    () => (ids ?? []).map((id) => ({ id, ...frameBox(nodes.get(id)) })).filter((f) => f.w > 0 && f.h > 0),
    [ids, nodes],
  )
  const content = useMemo(() => union(frames), [frames])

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

  // The map eases toward what it should show (the frames, and the view within a reach around
  // them) instead of jumping to it, so it changes gradually as the view moves (D-207).
  const drag = useRef<{ dx: number; dy: number } | null>(null)
  const held = useRef<{ size: { w: number; h: number }; world: Rect } | null>(null)
  const target = minimapTarget(content, view)
  const world = useRef<Rect | null>(null)
  if (!world.current) world.current = target
  const [, tick] = useReducer((n: number) => n + 1, 0)
  const frame = useRef(0)
  const last = useRef(0)
  const goal = useRef(target)
  goal.current = target
  useEffect(() => {
    const cur = world.current
    if (!cur || held.current || frame.current) return
    const k = fitMinimap(cur, minimapSize(content)).scale
    if (closeRects(cur, goal.current, k)) return
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      world.current = goal.current
      tick()
      return
    }
    last.current = performance.now()
    const step = (now: number) => {
      const from = world.current ?? goal.current
      const next = easeRect(from, goal.current, Math.min(64, now - last.current))
      last.current = now
      const done = closeRects(next, goal.current, k)
      world.current = done ? goal.current : next
      tick()
      frame.current = done || held.current ? 0 : requestAnimationFrame(step)
    }
    frame.current = requestAnimationFrame(step)
  })
  useEffect(() => () => cancelAnimationFrame(frame.current), [])
  // A drag holds the map still under the pointer, except that once the rectangle is dragged past
  // its edge the map grows to take it in, so it keeps following (D-204).
  if (held.current && !within(held.current.world, view)) held.current.world = union([held.current.world, view]) ?? view
  const size = held.current?.size ?? minimapSize(content)
  const shown = held.current?.world ?? world.current ?? target
  const t = fitMinimap(shown, size)
  const rect = onMap(t, view)
  // The view as a window (D-208): its true rectangle, clipped by the map, with the page outside
  // it dimmed. Zoomed out past everything there is nothing to dim and no edge to draw, so the map
  // stays clean instead of wearing a selection frame. Never smaller than 6 px, kept centred.
  const minSide = 6
  const drawn = {
    left: rect.w < minSide ? rect.x + rect.w / 2 - minSide / 2 : rect.x,
    top: rect.h < minSide ? rect.y + rect.h / 2 - minSide / 2 : rect.y,
    width: Math.max(minSide, rect.w),
    height: Math.max(minSide, rect.h),
    // Corners in proportion, so a small window stays a rectangle rather than a pill.
    borderRadius: Math.min(4, Math.max(1.5, Math.min(rect.w, rect.h) / 4)),
  }
  const covers = rect.x <= 0 && rect.y <= 0 && rect.x + rect.w >= size.w && rect.y + rect.h >= size.h

  // Pictures sized for the frames fitted alone, the largest the map shows them, so moving the
  // view, which only widens the map, never draws them again.
  const ratio = typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1
  const requests = useMemo(() => {
    if (!content) return []
    const { scale } = fitMinimap(content, minimapSize(content))
    return frames.flatMap((f) => {
      const s = thumbSize(Math.max(f.w, f.h), scale, ratio)
      return s ? [{ id: f.id, rev: revs.get(f.id) ?? 0, size: s, w: f.w, h: f.h }] : []
    })
  }, [content, frames, revs, ratio])
  const thumbs = useMinimapThumbs(requests)

  const canvas = useRef<HTMLCanvasElement>(null)
  // Drawn again only when something in it changed, not at every step of a pan (D-258).
  const light = isLight(pageColor)
  const shape = JSON.stringify([t, size, ratio, light])
  // biome-ignore lint/correctness/useExhaustiveDependencies: `shape` stands for the map's fit, size and tone
  useLayoutEffect(() => {
    const c = canvas.current
    if (!c) return
    const w = Math.round(size.w * ratio)
    const h = Math.round(size.h * ratio)
    if (c.width !== w) c.width = w
    if (c.height !== h) c.height = h
    const g = c.getContext('2d')
    if (!g) return
    g.setTransform(ratio, 0, 0, ratio, 0, 0)
    g.clearRect(0, 0, size.w, size.h)
    g.imageSmoothingQuality = 'high'
    const box = getComputedStyle(c).getPropertyValue('--minimap-box').trim() || 'rgb(128 128 128 / 0.35)'
    for (const f of frames) {
      const r = onMap(t, f)
      const bitmap = thumbs.get(f.id)
      if (bitmap) g.drawImage(bitmap, r.x, r.y, Math.max(1, r.w), Math.max(1, r.h))
      else {
        g.fillStyle = box
        g.fillRect(r.x, r.y, Math.max(1, r.w), Math.max(1, r.h))
      }
    }
  }, [shape, frames, thumbs])

  const local = (e: { clientX: number; clientY: number; currentTarget: Element }) => {
    const r = e.currentTarget.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }
  /** Puts the middle of the screen on this world point. */
  const centreOn = (wx: number, wy: number) => {
    const ui = useUi.getState()
    ui.setView({
      panX: viewport.left + (viewport.width - viewport.left - viewport.right) / 2 - wx * ui.zoom,
      panY: viewport.top + (viewport.height - viewport.top - viewport.bottom) / 2 - wy * ui.zoom,
    })
  }
  const end = () => {
    if (held.current) world.current = held.current.world
    drag.current = null
    held.current = null
    tick()
  }

  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)

  return (
    <Menu.Root open={!!menu} onOpenChange={(o) => !o && setMenu(null)}>
      <div
        aria-label="Minimap: press to go there, drag to move, wheel to zoom, double-click to fit"
        role="img"
        data-light={light || undefined}
        className="minimap relative cursor-pointer touch-none overflow-hidden rounded-[10px] select-none"
        style={{ width: size.w, height: size.h, background: pageColor }}
        onPointerDown={(e) => {
          if (e.button !== 0) return
          e.currentTarget.setPointerCapture(e.pointerId)
          held.current = { size, world: shown }
          const l = local(e)
          const p = toWorld(t, l.x, l.y)
          const cx = view.x + view.w / 2
          const cy = view.y + view.h / 2
          const onRect = p.x >= view.x && p.x <= view.x + view.w && p.y >= view.y && p.y <= view.y + view.h
          // Grabbing the rectangle keeps the grab point; anywhere else jumps there first.
          drag.current = onRect ? { dx: p.x - cx, dy: p.y - cy } : { dx: 0, dy: 0 }
          if (!onRect) centreOn(p.x, p.y)
        }}
        onPointerMove={(e) => {
          if (!drag.current || !held.current) return
          const ht = fitMinimap(held.current.world, held.current.size)
          const l = local(e)
          const p = toWorld(ht, l.x, l.y)
          centreOn(p.x - drag.current.dx, p.y - drag.current.dy)
        }}
        onPointerUp={end}
        onPointerCancel={end}
        onLostPointerCapture={end}
        onWheel={(e) => {
          const l = local(e)
          const p = toWorld(t, l.x, l.y)
          const ui = useUi.getState()
          const unit = e.deltaMode === 1 ? 40 : e.deltaMode === 2 ? 800 : 1
          const step = Math.max(-120, Math.min(120, e.deltaY * unit))
          // Zooms at the point under the pointer on the map: it stays put on the canvas.
          zoomAt(ui.zoom * Math.exp(-step * 0.002), p.x * ui.zoom + ui.panX, p.y * ui.zoom + ui.panY)
        }}
        onDoubleClick={() => zoomToFit()}
        onContextMenu={(e) => {
          e.preventDefault()
          setMenu(local(e))
        }}
      >
        {/* Dots only when the page shows them (Grid: Dots), as on the canvas (D-204). */}
        {showGrid && <div className="minimap-grid absolute inset-0" aria-hidden />}
        <canvas ref={canvas} aria-hidden className="absolute inset-0 size-full" />
        <div
          aria-hidden
          data-covers={covers || undefined}
          className="minimap-view pointer-events-none absolute"
          style={drawn}
        />
        <Menu.Trigger asChild>
          <span
            aria-hidden
            className="pointer-events-none absolute size-0"
            style={{ left: menu?.x ?? 0, top: menu?.y ?? 0 }}
          />
        </Menu.Trigger>
      </div>
      <Menu.Portal>
        <Menu.Content side="top" align="end" sideOffset={4} className="pop glass-pop z-50 w-52 p-1.5">
          <Menu.Item onSelect={() => zoomToFit()} className="menu-row">
            <span className="flex-1">Zoom to fit</span>
            <Kbd>F</Kbd>
          </Menu.Item>
          <Menu.Item onSelect={onHide} className="menu-row">
            Hide minimap
          </Menu.Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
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
          <Minimap onHide={() => update((s) => ({ ...s, panels: { ...s.panels, minimap: false } }))} />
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
                  <Kbd>F</Kbd>
                </Menu.Item>
                <Menu.Item disabled={!hasSelection} onSelect={zoomToSelection} className="menu-row">
                  <span className="flex-1">Zoom to selection</span>
                  <Kbd>Shift F</Kbd>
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
