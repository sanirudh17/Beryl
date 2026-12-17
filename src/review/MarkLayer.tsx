// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Drawing on the design while writing a comment (D-220). A mark tool (box, ellipse, arrow, text,
 * pen) draws on the canvas; the first mark starts a comment around it, later ones join it. Until
 * the comment is saved every mark can be picked up and moved, recoloured, re-stroked, deleted,
 * undone and redone. Marks are kept in frame coordinates with the layers under them, so the
 * agent reads exactly where each one is.
 *
 * The mark bar sits above what the comment points at, the way a text-format bar sits over a
 * selection: one compact island, the tools, one colour, one stroke, undo and redo.
 */

import * as Popover from '@radix-ui/react-popover'
import { useEffect, useRef, useState } from 'react'
import { hitPath, worldRect } from '../canvas/selection'
import { frameBox, useDoc } from '../doc/store'
import { I } from '../ui/icons'
import {
  arrowHead,
  bounds,
  canAdd,
  focus,
  MARK_COLORS,
  type Mark,
  markAt,
  markBox,
  moved,
  newMarkId,
  remember,
  STROKES,
  smoothPath,
  TEXT_SIZES,
  thin,
  useMarks,
} from './marks'
import { anchorBox } from './send'
import { type Draft, type DrawTool, useReview } from './store'

type P = { x: number; y: number }
export const MARK_TOOLS: { id: Exclude<DrawTool, 'sticky'>; label: string; icon: keyof typeof I; key: string }[] = [
  { id: 'move', label: 'Move marks', icon: 'move', key: 'V' },
  { id: 'box', label: 'Box', icon: 'rect', key: 'R' },
  { id: 'ellipse', label: 'Ellipse', icon: 'ellipse', key: 'O' },
  { id: 'arrow', label: 'Arrow', icon: 'arrow', key: 'A' },
  { id: 'text', label: 'Text', icon: 'text', key: 'T' },
  { id: 'pen', label: 'Pen', icon: 'pen', key: 'P' },
]

export const isMarkTool = (t: DrawTool | null): t is 'box' | 'ellipse' | 'arrow' | 'text' | 'pen' =>
  t === 'box' || t === 'ellipse' || t === 'arrow' || t === 'text' || t === 'pen'

/** The layers under a world point, deepest first, without the frame. */
function layersUnder(p: P): string[] {
  const path = hitPath(p.x, p.y)
  return path.slice(1).reverse().slice(0, 4)
}

/** One mark as SVG, in screen space. */
export function MarkShape({ m, toScreen, zoom }: { m: Mark; toScreen: (p: P) => P; zoom: number }) {
  const pts = m.points.map(([x, y]) => toScreen({ x, y }))
  const a = pts[0]
  const z = pts[pts.length - 1]
  if (!a || !z) return null
  const w = Math.max(1, m.width * zoom)
  const stroke = { stroke: m.color, strokeWidth: w, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const }
  if (m.tool === 'text')
    return (
      <text
        x={a.x}
        y={a.y}
        fill={m.color}
        fontSize={m.width * zoom}
        fontWeight={600}
        dominantBaseline="hanging"
        style={{ fontFamily: '"Inter Variable", Inter, system-ui, sans-serif' }}
      >
        {(m.text ?? '').split('\n').map((line, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: lines of one text, in a fixed order
          <tspan key={i} x={a.x} dy={i ? m.width * zoom * 1.25 : 0}>
            {line}
          </tspan>
        ))}
      </text>
    )
  if (m.tool === 'box')
    return (
      <rect
        x={Math.min(a.x, z.x)}
        y={Math.min(a.y, z.y)}
        width={Math.abs(z.x - a.x)}
        height={Math.abs(z.y - a.y)}
        rx={4 * zoom}
        fill="none"
        {...stroke}
      />
    )
  if (m.tool === 'ellipse')
    return (
      <ellipse
        cx={(a.x + z.x) / 2}
        cy={(a.y + z.y) / 2}
        rx={Math.abs(z.x - a.x) / 2}
        ry={Math.abs(z.y - a.y) / 2}
        fill="none"
        {...stroke}
      />
    )
  if (m.tool === 'arrow') {
    const [h1, h2] = arrowHead(a, z, w)
    return (
      <g fill="none" {...stroke}>
        <line x1={a.x} y1={a.y} x2={z.x} y2={z.y} />
        <polyline points={`${h1.x},${h1.y} ${z.x},${z.y} ${h2.x},${h2.y}`} />
      </g>
    )
  }
  return <path d={smoothPath(pts)} fill="none" {...stroke} />
}

/** The marks of the comment being written: drawn, picked, moved. */
export function DraftMarks({ draft, toScreen, zoom }: { draft: Draft; toScreen: (p: P) => P; zoom: number }) {
  const sel = useMarks((s) => s.sel)
  const marks = draft.marks ?? []
  const fb = frameBox(useDoc.getState().nodes.get(draft.anchor.frame))
  const at = (p: P) => toScreen({ x: fb.x + p.x, y: fb.y + p.y })
  const atXY = ({ x, y }: P) => at({ x, y })
  const picked = marks.find((m) => m.id === sel)
  const box = picked ? markBox(picked) : null
  const tl = box ? atXY({ x: box.x, y: box.y }) : null
  const br = box ? atXY({ x: box.x + box.w, y: box.y + box.h }) : null
  return (
    <svg className="absolute inset-0 h-full w-full overflow-visible" aria-hidden data-draft-marks>
      {marks.map((m) => (
        <MarkShape key={m.id} m={m} toScreen={(p) => at(p)} zoom={zoom} />
      ))}
      {tl && br && (
        <rect
          className="mark-picked"
          x={tl.x - 5}
          y={tl.y - 5}
          width={br.x - tl.x + 10}
          height={br.y - tl.y + 10}
          rx={6}
          fill="none"
        />
      )}
    </svg>
  )
}

/** A mark being drawn, before it is kept. */
type Drawing = { tool: 'box' | 'ellipse' | 'arrow' | 'pen'; pts: P[] } | { tool: 'move'; id: string; from: P; last: P }

/**
 * The pointer surface for marks. With no comment open, the first mark starts one around itself;
 * with one open, marks join it. `toWorld` maps a pointer event to canvas world coordinates.
 */
export function MarkSurface({
  draft,
  toScreen,
  zoom,
  pageId,
}: {
  draft: Draft | null
  toScreen: (p: P) => P
  zoom: number
  pageId: string | null
}) {
  const tool = useReview((s) => s.tool)
  const surface = useRef<HTMLDivElement>(null)
  const [drawing, setDrawing] = useState<Drawing | null>(null)
  const [typing, setTyping] = useState<{ world: P; text: string } | null>(null)
  // Text opens on release: the press itself would move focus away from the new field.
  const textAt = useRef<P | null>(null)
  const typeField = useRef<HTMLTextAreaElement>(null)
  // Focus once, when the field opens; typing into it must not refocus.
  const open = typing !== null
  useEffect(() => {
    if (!open) return
    const id = requestAnimationFrame(() => typeField.current?.focus())
    return () => cancelAnimationFrame(id)
  }, [open])
  const { panX, panY } = { panX: toScreen({ x: 0, y: 0 }).x, panY: toScreen({ x: 0, y: 0 }).y }
  const toWorld = (e: { clientX: number; clientY: number }): P => {
    const r = surface.current?.getBoundingClientRect()
    return { x: (e.clientX - (r?.left ?? 0) - panX) / zoom, y: (e.clientY - (r?.top ?? 0) - panY) / zoom }
  }

  /** The frame a mark belongs to: the open comment's, else the frame under the point. */
  const frameFor = (w: P): string | null => draft?.anchor.frame ?? hitPath(w.x, w.y)[0] ?? null

  const keep = (m: Omit<Mark, 'id' | 'layers'>, frame: string) => {
    const fb = frameBox(useDoc.getState().nodes.get(frame))
    const local: Mark = { ...m, id: newMarkId(), layers: [] }
    const f = focus(local)
    local.layers = layersUnder({ x: fb.x + f.x, y: fb.y + f.y })
    const r = useReview.getState()
    const cur = r.draft
    if (cur && cur.kind !== 'sticky') {
      const marks = cur.marks ?? []
      if (!canAdd(marks)) return
      remember(marks)
      r.set({ draft: { ...cur, marks: [...marks, local] } })
      useMarks.getState().set({ sel: null })
      return
    }
    if (!pageId) return
    // The first mark starts a comment on the area it covers.
    const b = markBox(local)
    const pad = 12
    useMarks.getState().reset()
    r.set({
      active: null,
      draft: {
        page: pageId,
        kind: 'comment',
        anchor: {
          kind: 'region',
          frame,
          node: null,
          x: b.x - pad,
          y: b.y - pad,
          w: b.w + pad * 2,
          h: b.h + pad * 2,
        },
        marks: [local],
      },
    })
  }

  const commitText = (t: { world: P; text: string }) => {
    setTyping(null)
    const text = t.text.trim()
    if (!text) return
    const frame = frameFor(t.world)
    if (!frame) return
    const fb = frameBox(useDoc.getState().nodes.get(frame))
    const { color, size } = useMarks.getState()
    keep({ tool: 'text', points: [[t.world.x - fb.x, t.world.y - fb.y]], color, width: size, text }, frame)
  }

  const marks = draft?.marks ?? []
  const fb = draft ? frameBox(useDoc.getState().nodes.get(draft.anchor.frame)) : { x: 0, y: 0 }
  const local = (w: P): P => ({ x: w.x - fb.x, y: w.y - fb.y })

  const down = (e: React.PointerEvent) => {
    if (e.button !== 0) return
    e.stopPropagation()
    const w = toWorld(e)
    if (typing) {
      commitText(typing)
      return
    }
    // Pick a mark up: always with Move, and with any tool when the press lands on one.
    const hit = draft ? markAt(marks, local(w), 6 / zoom) : null
    if (hit && (tool === 'move' || tool === null)) {
      useMarks.getState().set({ sel: hit.id })
      e.currentTarget.setPointerCapture(e.pointerId)
      setDrawing({ tool: 'move', id: hit.id, from: w, last: w })
      return
    }
    if (tool === 'move' || tool === null) {
      useMarks.getState().set({ sel: null })
      return
    }
    if (tool === 'text') {
      if (frameFor(w)) textAt.current = w
      return
    }
    if (!isMarkTool(tool) || !frameFor(w)) return
    e.currentTarget.setPointerCapture(e.pointerId)
    setDrawing({ tool, pts: [w] })
  }

  const move = (e: React.PointerEvent) => {
    if (!drawing) return
    const w = toWorld(e)
    if (drawing.tool === 'move') {
      const r = useReview.getState()
      const cur = r.draft
      if (!cur?.marks) return
      if (drawing.last === drawing.from) remember(cur.marks)
      const dx = w.x - drawing.last.x
      const dy = w.y - drawing.last.y
      r.set({ draft: { ...cur, marks: cur.marks.map((m) => (m.id === drawing.id ? moved(m, dx, dy) : m)) } })
      setDrawing({ ...drawing, last: w })
      return
    }
    setDrawing({ tool: drawing.tool, pts: drawing.tool === 'pen' ? [...drawing.pts, w] : [drawing.pts[0] as P, w] })
  }

  const up = () => {
    if (textAt.current) {
      setTyping({ world: textAt.current, text: '' })
      textAt.current = null
      return
    }
    const d = drawing
    setDrawing(null)
    if (!d || d.tool === 'move') return
    const start = d.pts[0]
    const end = d.pts[d.pts.length - 1]
    if (!start || !end) return
    const frame = frameFor(start)
    if (!frame) return
    const f = frameBox(useDoc.getState().nodes.get(frame))
    const { color, stroke } = useMarks.getState()
    const pts = d.pts.map((p) => [p.x - f.x, p.y - f.y] as [number, number])
    if (d.tool === 'pen') {
      const t = thin(pts, 1.5 / zoom)
      if (t.length < 2) return
      keep({ tool: 'pen', points: t, color, width: stroke, text: null }, frame)
      return
    }
    // A click is not a shape: boxes, ellipses and arrows need some size.
    if (Math.hypot(end.x - start.x, end.y - start.y) * zoom < 6) return
    keep(
      {
        tool: d.tool,
        points: [pts[0] as [number, number], pts[pts.length - 1] as [number, number]],
        color,
        width: stroke,
        text: null,
      },
      frame,
    )
  }

  // Keys while a comment is open: Delete removes the picked mark, Ctrl+Z / Ctrl+Shift+Z undo and
  // redo, letters pick tools. Caught before the canvas, which would act on the selected layers.
  useEffect(() => {
    if (!draft || draft.kind === 'sticky') return
    const key = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null
      if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return
      const r = useReview.getState()
      const cur = r.draft
      if (!cur) return
      const m = useMarks.getState()
      const mod = e.ctrlKey || e.metaKey
      const stop = () => {
        e.preventDefault()
        e.stopImmediatePropagation()
      }
      if ((e.key === 'Delete' || e.key === 'Backspace') && m.sel) {
        stop()
        remember(cur.marks ?? [])
        r.set({ draft: { ...cur, marks: (cur.marks ?? []).filter((x) => x.id !== m.sel) } })
        m.set({ sel: null })
      } else if (mod && e.key.toLowerCase() === 'z') {
        stop()
        if (e.shiftKey) redo()
        else undo()
      } else if (mod && e.key.toLowerCase() === 'y') {
        stop()
        redo()
      } else if (e.key === 'Escape' && m.sel) {
        stop()
        m.set({ sel: null })
      } else if (!mod && !e.altKey) {
        const pick = MARK_TOOLS.find((x) => x.key === e.key.toUpperCase())
        if (pick) {
          stop()
          r.set({ tool: pick.id })
        }
      }
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [draft])

  const live = drawing && drawing.tool !== 'move' ? drawing : null
  const { color, stroke, size } = useMarks()
  const typingAt = typing ? toScreen(typing.world) : null
  return (
    <>
      <div
        ref={surface}
        className="pointer-events-auto absolute inset-0"
        style={{ cursor: tool === 'text' ? 'text' : isMarkTool(tool) ? 'crosshair' : 'default' }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={() => setDrawing(null)}
        data-mark-surface
      />
      {live && live.pts.length > 1 && (
        <svg className="pointer-events-none absolute inset-0 h-full w-full" aria-hidden>
          <MarkShape
            m={{
              id: 'live',
              tool: live.tool,
              points: (live.tool === 'pen' ? live.pts : [live.pts[0] as P, live.pts[live.pts.length - 1] as P]).map(
                (p) => [p.x, p.y] as [number, number],
              ),
              color,
              width: stroke,
              text: null,
              layers: [],
            }}
            toScreen={toScreen}
            zoom={zoom}
          />
        </svg>
      )}
      {typing && typingAt && (
        <textarea
          ref={typeField}
          aria-label="Mark text"
          rows={1}
          value={typing.text}
          onChange={(e) => setTyping({ ...typing, text: e.currentTarget.value })}
          onBlur={() => commitText(typing)}
          onKeyDown={(e) => {
            e.stopPropagation()
            if (e.key === 'Escape') setTyping(null)
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault()
              commitText(typing)
            }
          }}
          className="mark-type pointer-events-auto absolute resize-none bg-transparent outline-none"
          style={{
            left: typingAt.x,
            top: typingAt.y,
            color,
            fontSize: size * zoom,
            lineHeight: 1.25,
            width: Math.max(
              120,
              (typing.text.split('\n').reduce((a, l) => Math.max(a, l.length), 0) + 2) * size * zoom * 0.6,
            ),
            height: (typing.text.split('\n').length * 1.25 + 0.2) * size * zoom,
          }}
          placeholder="Type"
        />
      )}
    </>
  )
}

export function undo() {
  const r = useReview.getState()
  const cur = r.draft
  const m = useMarks.getState()
  const prev = m.past[m.past.length - 1]
  if (!cur || !prev) return
  useMarks.setState({ past: m.past.slice(0, -1), future: [...m.future, cur.marks ?? []], sel: null })
  r.set({ draft: { ...cur, marks: prev } })
}

export function redo() {
  const r = useReview.getState()
  const cur = r.draft
  const m = useMarks.getState()
  const next = m.future[m.future.length - 1]
  if (!cur || !next) return
  useMarks.setState({ future: m.future.slice(0, -1), past: [...m.past, cur.marks ?? []], sel: null })
  r.set({ draft: { ...cur, marks: next } })
}

/** Applies a colour or a stroke to the picked mark too (one undo step). */
function restyle(p: { color?: string; width?: number; size?: number }) {
  const m = useMarks.getState()
  m.set({
    ...(p.color ? { color: p.color } : {}),
    ...(p.width ? { stroke: p.width } : {}),
    ...(p.size ? { size: p.size } : {}),
  })
  const r = useReview.getState()
  const cur = r.draft
  const picked = cur?.marks?.find((x) => x.id === m.sel)
  if (!cur?.marks || !picked) return
  const width = picked.tool === 'text' ? p.size : p.width
  if (!p.color && !width) return
  remember(cur.marks)
  r.set({
    draft: {
      ...cur,
      marks: cur.marks.map((x) =>
        x.id === picked.id ? { ...x, ...(p.color ? { color: p.color } : {}), ...(width ? { width } : {}) } : x,
      ),
    },
  })
}

/** The mark bar: tools, colour, stroke (or text size), undo, redo. */
export function MarkBar({ draft, toScreen }: { draft: Draft; toScreen: (p: P) => P }) {
  const tool = useReview((s) => s.tool)
  const { color, stroke, size, sel, past, future } = useMarks()
  const picked = draft.marks?.find((m) => m.id === sel)
  const textual = picked ? picked.tool === 'text' : tool === 'text'
  const shownColor = picked?.color ?? color
  const steps: readonly number[] = textual ? TEXT_SIZES : STROKES
  const value = picked ? picked.width : textual ? size : stroke
  const step = (dir: 1 | -1) => {
    const i = steps.findIndex((v) => v >= value - 0.01)
    const next = steps[Math.max(0, Math.min(steps.length - 1, (i < 0 ? steps.length - 1 : i) + dir))] as number
    restyle(textual ? { size: next } : { width: next })
  }
  // Above what the comment points at, kept on screen; below it when there is no room above.
  const f = frameBox(useDoc.getState().nodes.get(draft.anchor.frame))
  const node = draft.anchor.node ? worldRect(draft.anchor.node) : null
  const ab = anchorBox(draft)
  const b = node ?? { x: f.x + ab.x, y: f.y + ab.y, w: ab.w, h: ab.h }
  const tl = toScreen({ x: b.x, y: b.y })
  const brY = toScreen({ x: b.x, y: b.y + b.h }).y
  const top = tl.y - 46 < 56 ? brY + 8 : tl.y - 46
  return (
    <div
      role="toolbar"
      aria-label="Marks"
      onPointerDown={(e) => e.stopPropagation()}
      className="mark-bar pop glass-pop pointer-events-auto absolute flex items-center gap-0.5 p-1"
      style={{ left: Math.max(8, tl.x), top: Math.max(8, top) }}
    >
      {MARK_TOOLS.map((t) => {
        const Icon = I[t.icon]
        return (
          <button
            key={t.id}
            type="button"
            className="mark-tool"
            aria-label={t.label}
            aria-pressed={tool === t.id}
            title={`${t.label} (${t.key})`}
            onClick={() => useReview.getState().set({ tool: tool === t.id ? null : t.id })}
          >
            <Icon size={16} />
          </button>
        )
      })}
      <span className="mark-sep" aria-hidden />
      <Popover.Root>
        <Popover.Trigger asChild>
          <button type="button" className="mark-tool" aria-label="Mark colour" title="Colour">
            <span className="mark-swatch" style={{ background: shownColor }} />
          </button>
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content
            side="bottom"
            sideOffset={6}
            className="pop glass-pop z-50 grid grid-cols-4 gap-1 p-1.5"
            onOpenAutoFocus={(e) => e.preventDefault()}
          >
            {MARK_COLORS.map((c) => (
              <Popover.Close asChild key={c.hex}>
                <button
                  type="button"
                  className="mark-tool mark-color"
                  aria-label={c.name}
                  aria-pressed={shownColor.toLowerCase() === c.hex}
                  onClick={() => restyle({ color: c.hex })}
                >
                  <span className="mark-swatch" style={{ background: c.hex }} />
                </button>
              </Popover.Close>
            ))}
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
      <div className="mark-stepper" title={textual ? 'Text size' : 'Stroke width'}>
        <span className="tabular-nums">{value}</span>
        <span className="text-ink-3">px</span>
        <span className="flex flex-col">
          <button
            type="button"
            className="mark-step"
            aria-label={textual ? 'Larger text' : 'Thicker stroke'}
            onClick={() => step(1)}
          >
            <I.chevronUp size={10} />
          </button>
          <button
            type="button"
            className="mark-step"
            aria-label={textual ? 'Smaller text' : 'Thinner stroke'}
            onClick={() => step(-1)}
          >
            <I.chevronDown size={10} />
          </button>
        </span>
      </div>
      <span className="mark-sep" aria-hidden />
      <button
        type="button"
        className="mark-tool"
        aria-label="Undo mark"
        title="Undo (Ctrl+Z)"
        disabled={!past.length}
        onClick={undo}
      >
        <I.undo size={16} />
      </button>
      <button
        type="button"
        className="mark-tool"
        aria-label="Redo mark"
        title="Redo (Ctrl+Shift+Z)"
        disabled={!future.length}
        onClick={redo}
      >
        <I.redo size={16} />
      </button>
    </div>
  )
}

/** The union of a comment's anchor box and its marks, in frame coordinates. */
export function markedArea(c: Pick<Draft, 'anchor' | 'marks'>): { x: number; y: number; w: number; h: number } {
  const ab = anchorBox(c)
  let x0 = ab.x
  let y0 = ab.y
  let x1 = ab.x + ab.w
  let y1 = ab.y + ab.h
  for (const m of c.marks ?? []) {
    const b = m.tool === 'text' ? markBox(m) : bounds(m)
    x0 = Math.min(x0, b.x - m.width)
    y0 = Math.min(y0, b.y - m.width)
    x1 = Math.max(x1, b.x + b.w + m.width)
    y1 = Math.max(y1, b.y + b.h + m.width)
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}
