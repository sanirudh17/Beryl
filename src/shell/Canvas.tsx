// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The canvas: zoom (two-finger swipe, wheel, pinch), pan (sideways swipe, Space-drag, middle-drag,
 * Hand tool), the
 * frames of the open page, and the editing gestures over them. While the view moves,
 * `data-canvas-moving` is set on the root so glass islands drop their blur and scrolling holds
 * 60 fps (BUILD §12).
 */

import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { stopAllTurns, useAgentSession } from '../agents/session'
import { AskLayer, toggleAsk, togglePoint } from '../canvas/AskBox'
import { stale } from '../canvas/budget'
import { installClipboard } from '../canvas/clipboard'
import {
  deleteSelection,
  duplicateSelection,
  nudge,
  selectAll,
  selectChildren,
  selectParents,
  VIEWPORT_EVENT,
  viewport,
  zoomAt,
  zoomIn,
  zoomOut,
  zoomTo100,
  zoomToFit,
  zoomToSelection,
} from '../canvas/commands'
import { DeviceFrame } from '../canvas/DeviceFrame'
import { DialsPanel } from '../canvas/Dials'
import { EditBars } from '../canvas/EditBars'
import { FrameView, Mirrors, sendToFrame } from '../canvas/FrameView'
import {
  cancelGesture,
  doubleClick,
  downDraw,
  downFrameLabel,
  downHandle,
  downMove,
  hoverAt,
  move,
  type Pt,
  up,
} from '../canvas/gestures'
import { pickSelection } from '../canvas/grab'
import { ImageJobs } from '../canvas/ImageJobs'
import { designFiles, importDesignFiles, pictureFiles } from '../canvas/importing'
import { openLayerMenu } from '../canvas/LayerMenu'
import { useLive } from '../canvas/live'
import { Overlay } from '../canvas/Overlay'
import { PathEditor, PenLayer } from '../canvas/Pen'
import { PresenceLayer } from '../canvas/PresenceLayer'
import { Rulers } from '../canvas/Rulers'
import { hitPath, useSel } from '../canvas/selection'
import { useAgentReveal } from '../canvas/useAgentReveal'
import { VersionBar } from '../canvas/VersionBar'
import { ZoomKey } from '../canvas/ZoomKey'
import { reportLocalCursor, useCollab } from '../collab/store'
import { useDoc } from '../doc/store'
import { toggleTimeline } from '../motion/Timeline'
import { placeComponent } from '../panels/ComponentPanel'
import { ReviewLayer } from '../review/ReviewLayer'
import { ReviewPanel } from '../review/ReviewPanel'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { firstVisit, onHome } from '../state/workspace'
import { openFind } from './FindBar'
import { canDropTaste, TasteDropCard, tasteSource, useTasteDrop } from './TasteDrop'

const NONE: string[] = []
const GRID = 20

function markMoving() {
  const root = document.documentElement
  root.dataset.canvasMoving = ''
  clearTimeout((markMoving as { t?: number }).t)
  ;(markMoving as { t?: number }).t = window.setTimeout(() => {
    delete root.dataset.canvasMoving
  }, 160)
}

function isTyping(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null
  return !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)
}

let lastEsc = 0

function useCanvasKeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Alt') useLive.getState().set({ alt: true })
      const ui = useUi.getState()
      if (isTyping(e) || ui.settingsOpen || ui.paletteOpen || onHome()) return
      const doc = useDoc.getState()
      const sel = useSel.getState()
      const ctrl = e.ctrlKey || e.metaKey
      const k = e.key
      const run = (f: () => unknown) => {
        e.preventDefault()
        void f()
      }
      if (ctrl && !e.altKey) {
        const key = k.toLowerCase()
        if (key === 'z' && !e.shiftKey) run(doc.undo)
        else if ((key === 'z' && e.shiftKey) || key === 'y') run(doc.redo)
        else if (key === 'd') run(duplicateSelection)
        else if (key === 'a') run(selectAll)
        else if (key === 'f' && !e.shiftKey) run(openFind)
        else if (key === 'l' && !e.shiftKey) run(toggleAsk)
        // Zoom from the keyboard, toward the middle of the view (the browser's own zoom never runs).
        else if (key === '=' || key === '+') run(zoomIn)
        else if (key === '-' || key === '_') run(zoomOut)
        else if (key === '0') run(zoomTo100)
        return
      }
      if (e.altKey) return
      if (k === 'Delete' || k === 'Backspace') {
        if (sel.ids.length) run(deleteSelection)
      } else if (k === 'Escape') {
        // A menu or box took this Esc; the pen ends its own path.
        if (e.defaultPrevented || ui.tool === 'pen') return
        // Out of any tool first, back to the pointer; the selection stays.
        if (ui.tool !== 'move') {
          lastEsc = 0
          run(() => {
            cancelGesture()
            ui.setTool('move')
          })
          return
        }
        // With nothing selected, Esc lets go of what was pointed at, and Esc twice stops every
        // agent at work in this window (presses that climb the selection never count).
        if (sel.ids.length) {
          lastEsc = 0
          run(selectParents)
          return
        }
        const now = Date.now()
        const twice = now - lastEsc < 450
        lastEsc = twice ? 0 : now
        if (twice && stopAllTurns() > 0) e.preventDefault()
        else if (useAgentSession.getState().mentions.length) run(() => useAgentSession.setState({ mentions: [] }))
      } else if (k === 'Enter') {
        if (sel.ids.length) run(e.shiftKey ? selectParents : selectChildren)
      } else if (k.startsWith('Arrow') && sel.ids.length) {
        const d = e.shiftKey ? 10 : 1
        const [dx, dy] = k === 'ArrowLeft' ? [-d, 0] : k === 'ArrowRight' ? [d, 0] : k === 'ArrowUp' ? [0, -d] : [0, d]
        run(() => nudge(dx, dy))
      } else if (k === '=' || k === '+') run(zoomIn)
      else if (k === '-' || k === '_') run(zoomOut)
      else if (e.shiftKey && (k === ')' || e.code === 'Digit0')) run(zoomTo100)
      // F fits the page, Shift F the selection (D-207). Shift 1 / Shift 2 still work, matched by
      // the physical key, so keyboards whose Shift 1 is not "!" reach them too.
      else if (e.code === 'KeyF' && !e.shiftKey) run(zoomToFit)
      else if (e.code === 'KeyF' && e.shiftKey) run(zoomToSelection)
      else if (e.code === 'KeyT' && e.shiftKey) run(toggleTimeline)
      else if (e.shiftKey && (e.code === 'Digit1' || k === '!')) run(zoomToFit)
      else if (e.shiftKey && (e.code === 'Digit2' || k === '@')) run(zoomToSelection)
      else if (e.shiftKey && (k === 'R' || k === 'r')) run(ui.toggleRulers)
    }
    const onUp = (e: KeyboardEvent) => {
      if (e.key === 'Alt') useLive.getState().set({ alt: false })
    }
    const onBlur = () => useLive.getState().set({ alt: false })
    const stopClipboard = installClipboard()
    window.addEventListener('keydown', onKey)
    window.addEventListener('keyup', onUp)
    window.addEventListener('blur', onBlur)
    return () => {
      stopClipboard()
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('keyup', onUp)
      window.removeEventListener('blur', onBlur)
    }
  }, [])
}

/** Starts and ends inline text editing in the frame that holds the text. */
function useEditing() {
  useEffect(
    () =>
      useSel.subscribe((s, prev) => {
        if (s.editing === prev.editing) return
        const nodes = useDoc.getState().nodes
        if (prev.editing) {
          const f = nodes.get(prev.editing)?.root
          if (f) sendToFrame(f, { t: 'endEdit' })
        }
        if (s.editing) {
          const f = nodes.get(s.editing)?.root
          if (f) sendToFrame(f, { t: 'edit', id: s.editing })
        }
      }),
    [],
  )
}

/** `inset` pulls the canvas in between the side panels (Glass: panels sit on the window's Acrylic). */
export function Canvas({
  inset,
  free,
}: {
  inset?: { left: number; right: number; y: number }
  free: { left: number; right: number }
}) {
  const ref = useRef<HTMLDivElement>(null)
  const { zoom, panX, panY, tool, setView, showGrid, showRulers } = useUi(
    useShallow((s) => ({
      zoom: s.zoom,
      panX: s.panX,
      panY: s.panY,
      tool: s.tool,
      setView: s.setView,
      showGrid: s.showGrid,
      showRulers: s.showRulers,
    })),
  )
  const frames = useDoc((s) => s.children.get('') ?? NONE)
  const pageId = useDoc((s) => s.pageId)
  const editing = useSel((s) => s.editing)
  const space = useRef(false)
  const pan = useRef<{ x: number; y: number; px: number; py: number } | null>(null)
  const altPoint = useRef<{ x: number; y: number; p: { x: number; y: number } } | null>(null)
  const [size, setSize] = useState({ w: 0, h: 0 })
  useCanvasKeys()
  useEditing()
  useAgentReveal(ref)

  // When the canvas's own corner moves (Glass to Solid, a panel opening in Glass), move the camera
  // the other way, so the design stays where it was on screen rather than jumping (D-203).
  const corner = useRef<{ x: number; y: number } | null>(null)
  useLayoutEffect(() => {
    const now = { x: inset?.left ?? 0, y: inset?.y ?? 0 }
    const was = corner.current
    corner.current = now
    if (!was || (was.x === now.x && was.y === now.y)) return
    const s = useUi.getState()
    s.setView({ panX: s.panX + was.x - now.x, panY: s.panY + was.y - now.y })
  }, [inset?.left, inset?.y])

  // Islands overlap the canvas; the free area between them is what fitting and rulers use.
  const offset = inset?.left ?? 0
  viewport.left = free.left - offset
  viewport.right = free.right - (inset?.right ?? 0)
  viewport.top = 52 - (inset?.y ?? 0)
  viewport.width = size.w
  viewport.height = size.h
  // The minimap reads the viewport: tell it when the canvas's size changes (D-204).
  useEffect(() => {
    if (size.w) window.dispatchEvent(new Event(VIEWPORT_EVENT))
  }, [size])

  useEffect(() => {
    const el = ref.current
    if (!el) return
    // While the dock slides the canvas edge moves every frame: take the size once it settles
    // rather than re-rendering the canvas each frame (D-203).
    let later = 0
    const take = () =>
      // Hidden under the projects screen (D-204) it measures 0 × 0: keep the size it shows at.
      el.clientWidth &&
      el.clientHeight &&
      setSize((s) =>
        s.w === el.clientWidth && s.h === el.clientHeight ? s : { w: el.clientWidth, h: el.clientHeight },
      )
    const ro = new ResizeObserver(() => {
      clearTimeout(later)
      if (el.closest('[data-dock-moving]')) later = window.setTimeout(take, 280)
      else take()
    })
    ro.observe(el)
    return () => {
      clearTimeout(later)
      ro.disconnect()
    }
  }, [])

  // Fit a page the first time a tab shows it; afterwards the tab keeps its own camera.
  const fitted = useRef<string | null>(null)
  useEffect(() => {
    if (!pageId || fitted.current === pageId || !size.w) return
    fitted.current = pageId
    if (firstVisit() && frames.length) zoomToFit()
  }, [pageId, size.w, frames.length])

  useEffect(() => {
    const el = ref.current
    if (!el) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      markMoving()
      useCollab.getState().stopFollow()
      const s = useUi.getState()
      // A pinch arrives as Ctrl + wheel and zooms toward the fingers. A two-finger swipe up or
      // down (or a mouse wheel) zooms at the pointer, so what is under it stays put: swipe up to
      // zoom out, down to zoom in. A sideways swipe pans sideways; Shift + wheel pans sideways,
      // Alt + wheel pans up and down. With "Two-finger scroll: Pan" in Settings, swipes pan and
      // only a mouse wheel's whole notches zoom.
      const unit = e.deltaMode === 1 ? 40 : e.deltaMode === 2 ? 800 : 1
      const dx = e.deltaX * unit
      const dy = e.deltaY * unit
      const rect = el.getBoundingClientRect()
      const px = e.clientX - rect.left
      const py = e.clientY - rect.top
      const notch = e.deltaMode === 1 || (e.deltaX === 0 && Math.abs(e.deltaY) >= 50 && Number.isInteger(e.deltaY))
      // One event never jumps more than a notch, however fast the flick.
      const step = (d: number) => Math.max(-120, Math.min(120, d))
      if (e.ctrlKey || e.metaKey) {
        zoomAt(s.zoom * Math.exp(-step(dy) * (notch ? 0.002 : 0.01)), px, py)
        return
      }
      if (e.shiftKey) {
        s.setView({ panX: s.panX - (dx !== 0 ? dx : dy) })
        return
      }
      if (e.altKey) {
        s.setView({ panY: s.panY - dy })
        return
      }
      const zooms = useSettings.getState().settings?.scrollZooms ?? true
      if (zooms) {
        if (Math.abs(dx) > Math.abs(dy) * 1.2) s.setView({ panX: s.panX - dx })
        else zoomAt(s.zoom * Math.exp(-step(dy) * (notch ? 0.002 : 0.004)), px, py)
      } else if (notch) {
        zoomAt(s.zoom * Math.exp(-step(dy) * 0.002), px, py)
      } else {
        s.setView({ panX: s.panX - dx, panY: s.panY - dy })
      }
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    // Touch: one finger pans, two fingers pinch to zoom around the point between them.
    const touches = new Map<number, { x: number; y: number }>()
    let pinch: { d: number; mx: number; my: number } | null = null
    const mid = () => {
      const [a, b] = [...touches.values()] as [{ x: number; y: number }, { x: number; y: number }]
      return { d: Math.hypot(a.x - b.x, a.y - b.y), mx: (a.x + b.x) / 2, my: (a.y + b.y) / 2 }
    }
    const tDown = (e: PointerEvent) => {
      if (e.pointerType !== 'touch') return
      // The first finger down starts a new gesture: forget any finger whose lift was missed.
      if (e.isPrimary) touches.clear()
      el.setPointerCapture(e.pointerId)
      const r = el.getBoundingClientRect()
      touches.set(e.pointerId, { x: e.clientX - r.left, y: e.clientY - r.top })
      pinch = touches.size === 2 ? mid() : null
    }
    const tMove = (e: PointerEvent) => {
      const t = touches.get(e.pointerId)
      if (e.pointerType !== 'touch' || !t) return
      const r = el.getBoundingClientRect()
      const x = e.clientX - r.left
      const y = e.clientY - r.top
      const s = useUi.getState()
      markMoving()
      if (touches.size === 1) s.setView({ panX: s.panX + x - t.x, panY: s.panY + y - t.y })
      touches.set(e.pointerId, { x, y })
      if (touches.size === 2 && pinch) {
        const now = mid()
        if (pinch.d > 0) zoomAt(s.zoom * (now.d / pinch.d), pinch.mx, pinch.my)
        const v = useUi.getState()
        v.setView({ panX: v.panX + now.mx - pinch.mx, panY: v.panY + now.my - pinch.my })
        pinch = now
      }
    }
    const tUp = (e: PointerEvent) => {
      if (e.pointerType !== 'touch') return
      touches.delete(e.pointerId)
      pinch = touches.size === 2 ? mid() : null
    }
    el.addEventListener('pointerdown', tDown)
    el.addEventListener('pointermove', tMove)
    el.addEventListener('pointerup', tUp)
    el.addEventListener('pointercancel', tUp)
    const down = (e: KeyboardEvent) => {
      if (e.code === 'Space' && !isTyping(e) && !onHome()) space.current = true
    }
    const keyUp = (e: KeyboardEvent) => {
      if (e.code === 'Space') space.current = false
    }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', keyUp)
    return () => {
      el.removeEventListener('wheel', onWheel)
      el.removeEventListener('pointerdown', tDown)
      el.removeEventListener('pointermove', tMove)
      el.removeEventListener('pointerup', tUp)
      el.removeEventListener('pointercancel', tUp)
      window.removeEventListener('keydown', down)
      window.removeEventListener('keyup', keyUp)
    }
  }, [])

  type Queued = { clientX: number; clientY: number; buttons: number; shift: boolean; alt: boolean; ctrl: boolean }
  const queued = useRef<Queued | null>(null)
  const raf = useRef(0)
  const flush = () => {
    cancelAnimationFrame(raf.current)
    raf.current = 0
    const e = queued.current
    queued.current = null
    if (!e) return
    const d = pan.current
    if (d) {
      markMoving()
      useCollab.getState().stopFollow()
      setView({ panX: d.px + e.clientX - d.x, panY: d.py + e.clientY - d.y })
      return
    }
    const p = world(e)
    reportLocalCursor(p)
    const t = useUi.getState().tool
    if (e.buttons & 1) move(p, local(e), { shift: e.shift, alt: e.alt })
    else if (t === 'move' || t === 'scale' || t === 'design') hoverAt(p, e.ctrl)
  }

  const local = (e: { clientX: number; clientY: number }): Pt => {
    const r = ref.current?.getBoundingClientRect()
    return { x: e.clientX - (r?.left ?? 0), y: e.clientY - (r?.top ?? 0) }
  }
  const world = (e: { clientX: number; clientY: number }): Pt => {
    const s = useUi.getState()
    const l = local(e)
    return { x: (l.x - s.panX) / s.zoom, y: (l.y - s.panY) / s.zoom }
  }

  // The world is its own layer only while it moves: held as one, the browser keeps every frame
  // painted at full size however small it looks, and runs out of room for the panels (D-256).
  // A long zoom lets go for a moment each time the size has doubled or halved.
  const worldRef = useRef<HTMLDivElement>(null)
  const painted = useRef(zoom)
  useLayoutEffect(() => {
    const el = worldRef.current
    if (!el) return
    if (!('canvasMoving' in document.documentElement.dataset)) painted.current = zoom
    else if (stale(zoom, painted.current)) {
      painted.current = zoom
      el.style.willChange = 'auto'
      requestAnimationFrame(() => requestAnimationFrame(() => el.style.removeProperty('will-change')))
    }
  }, [zoom])

  // Dots strengthen with zoom (from about half at 30% and below to full at 100%); the step grows
  // fourfold whenever they crowd, so a far-out canvas still shows a sparse grid when Dots is on.
  let step = GRID * zoom
  while (step < 10) step *= 4
  const dotOpacity = showGrid ? 0.55 + 0.45 * Math.min(1, Math.max(0, (zoom - 0.3) / 0.7)) : 0
  const drawing = tool === 'frame' || tool === 'rect' || tool === 'ellipse' || tool === 'text'
  const cursor = tool === 'hand' ? 'grab' : tool === 'text' ? 'text' : drawing ? 'crosshair' : 'default'

  return (
    <div
      ref={ref}
      role="application"
      aria-label="Canvas"
      className="canvas-ground canvas-sheet absolute inset-0 touch-none overflow-hidden select-none"
      style={{
        cursor,
        backgroundImage: 'none',
        ...(inset ? { left: inset.left, right: inset.right, top: inset.y, bottom: inset.y } : null),
      }}
      onDragOver={(e) => {
        if (
          e.dataTransfer.types.includes('application/x-beryl-component') ||
          e.dataTransfer.types.includes('Files') ||
          canDropTaste(e.dataTransfer)
        ) {
          e.preventDefault()
          e.dataTransfer.dropEffect = 'copy'
        }
      }}
      onDrop={(e) => {
        const cid = e.dataTransfer.getData('application/x-beryl-component')
        if (!cid) {
          // Dropped .fig, .pen or .sketch design files import directly with an honest report (D-176, D-178).
          const designs = designFiles(e.dataTransfer.files)
          if (designs.length) {
            e.preventDefault()
            void importDesignFiles(designs)
            return
          }
          // A picture, a video or a link: offer to extract its taste (D-160), or place pictures (D-174).
          const source = tasteSource(e.dataTransfer)
          if (!source) return
          e.preventDefault()
          const l = local(e)
          const r = ref.current?.getBoundingClientRect()
          const pics = pictureFiles(e.dataTransfer.files)
          // The card is 280 px wide, 320 px with "Place on canvas"; it stays inside the canvas.
          const cardW = pics.length ? 336 : 296
          useTasteDrop
            .getState()
            .offer(
              { x: Math.min(l.x, (r?.width ?? 1e4) - cardW), y: Math.min(l.y, (r?.height ?? 1e4) - 200) },
              source,
              pics.length ? { files: pics, world: world(e) } : null,
            )
          return
        }
        e.preventDefault()
        // The deepest layer under the drop that can hold it (D-158).
        const w = world(e)
        const path = hitPath(w.x, w.y)
        void placeComponent(cid, path[path.length - 1] ?? null)
      }}
      onPointerDown={(e) => {
        // Clicking the canvas ends a live try-out (D-158).
        if (useUi.getState().liveFrame) useUi.getState().setLiveFrame(null)
        // Fingers pan and pinch (handled with the wheel above); they never select.
        if (e.pointerType === 'touch') return
        if (e.button === 1 || (e.button === 0 && (space.current || tool === 'hand'))) {
          e.currentTarget.setPointerCapture(e.pointerId)
          pan.current = { x: e.clientX, y: e.clientY, px: panX, py: panY }
          e.preventDefault()
          return
        }
        if (e.button !== 0) return
        if (editing) useSel.getState().setEditing(null)
        e.currentTarget.setPointerCapture(e.pointerId)
        const p = world(e)
        // Alt-click points: the layer under the pointer joins the agent request (again lets it go).
        if (e.altKey && (tool === 'move' || tool === 'scale' || tool === 'design')) {
          altPoint.current = { x: e.clientX, y: e.clientY, p }
          return
        }
        if (tool === 'move' || tool === 'scale' || tool === 'design')
          downMove(p, local(e), { shift: e.shiftKey, ctrl: e.ctrlKey || e.metaKey, design: tool === 'design' })
        else if (drawing) downDraw(p, local(e), tool)
      }}
      onPointerMove={(e) => {
        // Pointer events can outpace the display; handle at most one per frame.
        const ev = {
          clientX: e.clientX,
          clientY: e.clientY,
          buttons: e.buttons,
          shift: e.shiftKey,
          alt: e.altKey,
          ctrl: e.ctrlKey || e.metaKey,
        }
        queued.current = ev
        if (!raf.current) raf.current = requestAnimationFrame(flush)
      }}
      onPointerUp={(e) => {
        flush()
        if (pan.current) {
          pan.current = null
          return
        }
        const ap = altPoint.current
        if (ap) {
          altPoint.current = null
          if (Math.hypot(e.clientX - ap.x, e.clientY - ap.y) < 4) togglePoint(ap.p)
          return
        }
        void up(world(e)).then(() => {
          // Design mode: what was just picked goes to the dock as numbered picks.
          if (tool === 'design') void pickSelection()
        })
      }}
      onContextMenu={(e) => {
        e.preventDefault()
        if (tool !== 'move' && tool !== 'design') return
        openLayerMenu(world(e), { x: e.clientX, y: e.clientY })
      }}
      onPointerLeave={() => {
        useSel.getState().setHover(null)
        reportLocalCursor(null)
      }}
      onDoubleClick={(e) => {
        if (tool === 'move' || tool === 'scale' || tool === 'design') doubleClick(world(e))
      }}
    >
      <div
        aria-hidden
        data-grid={showGrid ? 'dots' : 'none'}
        className="canvas-dots pointer-events-none absolute inset-0"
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
      <div
        ref={worldRef}
        className="canvas-world absolute top-0 left-0 origin-top-left"
        style={{ transform: `translate3d(${panX}px, ${panY}px, 0) scale(${zoom})` }}
      >
        {frames.map((id) => (
          <DeviceFrame key={`${pageId}:${id}:body`} id={id} part="body" />
        ))}
        {frames.map((id) => (
          <FrameView key={`${pageId}:${id}`} id={id} />
        ))}
        {frames.map((id) => (
          <DeviceFrame key={`${pageId}:${id}:front`} id={id} part="front" />
        ))}
        {frames.map((id) => (
          <Mirrors key={`${pageId}:${id}:mirrors`} id={id} />
        ))}
      </div>
      <Overlay
        onFrameLabelDown={(id, e) => {
          if (e.button !== 0 || (tool !== 'move' && tool !== 'design')) return
          e.stopPropagation()
          ref.current?.setPointerCapture(e.pointerId)
          downFrameLabel(world(e), id, e.shiftKey)
        }}
        onHandleDown={(h, e) => {
          if (e.button !== 0) return
          e.stopPropagation()
          ref.current?.setPointerCapture(e.pointerId)
          downHandle(world(e), local(e), h)
        }}
      />
      <EditBars />
      <VersionBar />
      <PenLayer />
      <PathEditor />
      <PresenceLayer />
      <AskLayer />
      <TasteDropCard />
      <DialsPanel />
      <ImageJobs />
      <ReviewLayer />
      <ReviewPanel right={viewport.right} />
      <ZoomKey left={viewport.left} right={viewport.right} />
      {showRulers && (
        <Rulers left={viewport.left} right={viewport.right} top={viewport.top} width={size.w} height={size.h} />
      )}
    </div>
  )
}
