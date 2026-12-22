// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The review layer on the canvas (D-166): numbered pins that follow their layer, drawn
 * annotations and sticky notes on their own layer (Shift+C), the composer for a new comment,
 * and a comment's thread with its before/after, Accept and Revert.
 *
 * The comment tool (C) pins to the deepest layer under a click, or to a region when dragged;
 * with a selection, C comments on it. The mark tools draw on the design (D-220): the first mark
 * starts a comment around it, and every mark stays editable until the comment is saved.
 */

import { useEffect, useRef, useState } from 'react'
import { viewport } from '../canvas/commands'
import { useMeasure } from '../canvas/measure'
import { hitPath, useSel, worldRect } from '../canvas/selection'
import { frameBox, useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { useAgents } from '../shell/agents'
import { useUi } from '../state/ui'
import { onHome } from '../state/workspace'
import { I } from '../ui/icons'
import { Button, IconButton } from '../ui/kit'
import { DraftMarks, isMarkTool, MarkBar, MarkDefs, MarkShape, MarkSurface, markedArea } from './MarkLayer'
import { marksOf, useMarks } from './marks'
import { acceptComment, anchorBox, contextOf, cropOf, followUp, revertComment, sendComments, takeBack } from './send'
import { blankComment, type Comment, type Draft, type DrawTool, STATUS_LABEL, useReview } from './store'
import { agentName, TargetPicker, useTarget } from './target'

type P = { x: number; y: number }

const STATUS_COLOR: Record<string, string> = {
  open: 'var(--selection)',
  queued: 'oklch(0.62 0.12 250)',
  working: 'oklch(0.66 0.17 60)',
  review: 'oklch(0.6 0.17 300)',
  resolved: 'oklch(0.6 0.13 150)',
  reopened: 'var(--selection)',
}

const TOOLS: { id: DrawTool | null; label: string; icon: keyof typeof I }[] = [
  { id: null, label: 'Comment', icon: 'comment' },
  { id: 'box', label: 'Box', icon: 'rect' },
  { id: 'ellipse', label: 'Ellipse', icon: 'ellipse' },
  { id: 'arrow', label: 'Arrow', icon: 'arrow' },
  { id: 'text', label: 'Text', icon: 'text' },
  { id: 'pen', label: 'Pen', icon: 'pen' },
  { id: 'sticky', label: 'Sticky note', icon: 'note' },
]

/** World position of a comment's pin (top-right of its layer, or its point). */
export function pinWorld(c: Comment): P | null {
  const { nodes } = useDoc.getState()
  const f = nodes.get(c.anchor.frame)
  if (!f) return null
  const fb = frameBox(f)
  const b = anchorBox(c)
  if (c.anchor.kind === 'node' && c.anchor.node) {
    const r = worldRect(c.anchor.node)
    if (r) return { x: r.x + r.w, y: r.y }
  }
  if (c.anchor.kind === 'region' || c.anchor.kind === 'node') return { x: fb.x + b.x + b.w, y: fb.y + b.y }
  return { x: fb.x + b.x, y: fb.y + b.y }
}

export const isRemoved = (c: Comment) =>
  c.anchor.kind === 'node' && !!c.anchor.node && !useDoc.getState().nodes.has(c.anchor.node)

/** A draft for the layers selected, or for what is under a world point / in a dragged region. */
function draftAt(start: P, end: P | null): Draft | null {
  const { pageId, nodes } = useDoc.getState()
  if (!pageId) return null
  const path = hitPath(start.x, start.y)
  const frame = path[0]
  const f = frame ? nodes.get(frame) : undefined
  if (!frame || !f) return null
  const fb = frameBox(f)
  if (end && Math.hypot(end.x - start.x, end.y - start.y) > 6) {
    const x = Math.min(start.x, end.x) - fb.x
    const y = Math.min(start.y, end.y) - fb.y
    return {
      page: pageId,
      kind: 'comment',
      anchor: { kind: 'region', frame, node: null, x, y, w: Math.abs(end.x - start.x), h: Math.abs(end.y - start.y) },
    }
  }
  const deepest = path[path.length - 1]
  if (deepest && deepest !== frame) {
    const r = worldRect(deepest)
    return {
      page: pageId,
      kind: 'comment',
      anchor: {
        kind: 'node',
        frame,
        node: deepest,
        x: (r?.x ?? start.x) - fb.x,
        y: (r?.y ?? start.y) - fb.y,
        w: r?.w ?? 0,
        h: r?.h ?? 0,
      },
    }
  }
  return {
    page: pageId,
    kind: 'comment',
    anchor: { kind: 'point', frame, node: null, x: start.x - fb.x, y: start.y - fb.y, w: 0, h: 0 },
  }
}

export function draftForSelection(): Draft | null {
  const { ids } = useSel.getState()
  const { nodes, pageId } = useDoc.getState()
  const id = ids[0]
  const n = id ? nodes.get(id) : undefined
  if (!id || !n || !pageId) return null
  const frame = n.kind === 'frame' && !n.parent ? id : n.root
  const f = frame ? nodes.get(frame) : undefined
  if (!frame || !f) return null
  const fb = frameBox(f)
  const r = worldRect(id)
  return {
    page: pageId,
    kind: 'comment',
    anchor: {
      kind: id === frame ? 'point' : 'node',
      frame,
      node: id === frame ? null : id,
      x: (r?.x ?? fb.x) - fb.x + (id === frame ? 24 : 0),
      y: (r?.y ?? fb.y) - fb.y + (id === frame ? 24 : 0),
      w: id === frame ? 0 : (r?.w ?? 0),
      h: id === frame ? 0 : (r?.h ?? 0),
    },
  }
}

export function ReviewLayer() {
  const { zoom, panX, panY } = useUi()
  const tool = useUi((s) => s.tool)
  const pageId = useDoc((s) => s.pageId)
  // Pins follow their layers: re-render when the document or the layout changes.
  useDoc((s) => s.nodes)
  useMeasure((s) => s.v)
  const { comments, active, draft, tool: draw, layer } = useReview()
  const [drag, setDrag] = useState<{ start: P; pts: P[] } | null>(null)
  const surface = useRef<HTMLDivElement>(null)
  const toScreen = (p: P) => ({ x: panX + p.x * zoom, y: panY + p.y * zoom })
  const toWorld = (e: React.PointerEvent) => {
    const r = surface.current?.getBoundingClientRect()
    return { x: (e.clientX - (r?.left ?? 0) - panX) / zoom, y: (e.clientY - (r?.top ?? 0) - panY) / zoom }
  }
  const capturing = tool === 'comment'

  // C with a selection comments on it; leaving the tool drops the drawing tool.
  const prevTool = useRef(tool)
  useEffect(() => {
    if (
      tool === 'comment' &&
      prevTool.current !== 'comment' &&
      useSel.getState().ids.length &&
      !useReview.getState().draft
    ) {
      const d = draftForSelection()
      if (d) {
        useMarks.getState().reset()
        useReview.getState().set({ draft: d, active: null })
      }
    }
    if (tool !== 'comment') useReview.getState().set({ tool: null })
    prevTool.current = tool
  }, [tool])

  // Shift+C shows or hides the annotation layer.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null
      if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return
      if (onHome()) return
      if (e.shiftKey && !e.ctrlKey && !e.metaKey && e.key.toLowerCase() === 'c') {
        e.preventDefault()
        useReview.getState().set({ layer: !useReview.getState().layer })
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])

  const onPage = comments.filter((c) => c.page === pageId)
  const finish = (start: P, pts: P[]) => {
    const end = pts[pts.length - 1] ?? null
    if (draw !== 'sticky') {
      const d = draftAt(start, end)
      if (d) {
        useMarks.getState().reset()
        useReview.getState().set({ draft: d, active: null })
      }
      return
    }
    const d = draftAt(start, null)
    if (!d) return
    const f = useDoc.getState().nodes.get(d.anchor.frame)
    const fb = frameBox(f)
    useReview.getState().set({
      active: null,
      draft: {
        page: d.page,
        kind: 'sticky',
        color: '#fff3b0',
        drawing: null,
        anchor: { kind: 'point', frame: d.anchor.frame, node: null, x: start.x - fb.x, y: start.y - fb.y, w: 0, h: 0 },
      },
    })
  }

  // Marks take the pointer while a comment is being written, or when a mark tool is picked.
  const marking = capturing && ((!!draft && draft.kind !== 'sticky') || isMarkTool(draw) || draw === 'move')

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden" data-review-layer>
      {capturing && !marking && (
        <div
          ref={surface}
          className="pointer-events-auto absolute inset-0"
          style={{ cursor: draw === 'sticky' ? 'copy' : 'cell' }}
          onPointerDown={(e) => {
            if (e.button !== 0) return
            e.stopPropagation()
            e.currentTarget.setPointerCapture(e.pointerId)
            const p = toWorld(e)
            setDrag({ start: p, pts: [] })
          }}
          onPointerMove={(e) => {
            if (!drag) return
            setDrag({ start: drag.start, pts: [toWorld(e)] })
          }}
          onPointerUp={() => {
            if (drag) finish(drag.start, drag.pts)
            setDrag(null)
          }}
        />
      )}
      {/* An area being dragged out for a comment. */}
      {drag &&
        drag.pts.length > 0 &&
        (() => {
          const a = toScreen(drag.start)
          const b = toScreen(drag.pts[drag.pts.length - 1] as P)
          return (
            <div
              className="review-area pointer-events-none absolute"
              style={{
                left: Math.min(a.x, b.x),
                top: Math.min(a.y, b.y),
                width: Math.abs(b.x - a.x),
                height: Math.abs(b.y - a.y),
              }}
            >
              <span className="review-area-size">
                {Math.round(Math.abs(b.x - a.x) / zoom)} × {Math.round(Math.abs(b.y - a.y) / zoom)}
              </span>
            </div>
          )
        })()}
      {draft && draft.kind !== 'sticky' && <DraftArea draft={draft} toScreen={toScreen} />}
      {marking && <MarkSurface draft={draft} toScreen={toScreen} zoom={zoom} pageId={pageId} />}
      {draft && draft.kind !== 'sticky' && <DraftMarks draft={draft} toScreen={toScreen} zoom={zoom} />}
      {layer && <Drawings comments={onPage} toScreen={toScreen} zoom={zoom} />}
      {onPage
        .filter((c) => c.kind !== 'sticky' && (c.status !== 'resolved' || c.id === active))
        .map((c) => {
          const w = pinWorld(c)
          if (!w) return null
          const s = toScreen(w)
          return (
            <button
              key={c.id}
              type="button"
              data-pin={c.number}
              data-working={c.status === 'working' || undefined}
              aria-label={`Comment ${c.number}: ${c.text.slice(0, 60)}${c.status === 'working' ? ' (an agent is on it)' : ''}`}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={() => useReview.getState().set({ active: active === c.id ? null : c.id, draft: null })}
              className="review-pin pointer-events-auto absolute flex h-6 min-w-6 -translate-y-full items-center justify-center rounded-[12px_12px_12px_3px] px-1.5 text-[11px] font-semibold text-white shadow-[0_2px_8px_rgb(0_0_0/0.25)]"
              style={{
                left: s.x,
                top: s.y,
                background: STATUS_COLOR[c.status] ?? 'var(--selection)',
                outline: active === c.id ? '2px solid white' : undefined,
              }}
            >
              {c.kind === 'question' ? '?' : c.number}
            </button>
          )
        })}
      {draft && <Composer draft={draft} toScreen={toScreen} />}
      {draft && draft.kind !== 'sticky' && capturing && <MarkBar draft={draft} toScreen={toScreen} />}
      {active && <Thread id={active} toScreen={toScreen} />}
      {capturing && <ToolBar />}
    </div>
  )
}

/** The area a comment being written points at: a quiet outline with its size. */
function DraftArea({ draft, toScreen }: { draft: Draft; toScreen: (p: P) => P }) {
  if (draft.anchor.kind !== 'region') return null
  const f = frameBox(useDoc.getState().nodes.get(draft.anchor.frame))
  const ab = anchorBox(draft)
  const a = toScreen({ x: f.x + ab.x, y: f.y + ab.y })
  const b = toScreen({ x: f.x + ab.x + ab.w, y: f.y + ab.y + ab.h })
  return (
    <div
      className="review-area pointer-events-none absolute"
      data-draft-area
      style={{ left: a.x, top: a.y, width: b.x - a.x, height: b.y - a.y }}
    />
  )
}

function Drawings({ comments, toScreen, zoom }: { comments: Comment[]; toScreen: (p: P) => P; zoom: number }) {
  const nodes = useDoc((s) => s.nodes)
  // No empty full-canvas SVG: a layer over the frames costs compositing on every update.
  const drawn = comments.some((c) => (c.drawing || c.marks?.length) && c.status !== 'resolved')
  return (
    <>
      {drawn && (
        <svg className="absolute inset-0 h-full w-full" aria-hidden data-annotations>
          <MarkDefs />
          {comments
            .filter((c) => c.marks?.length && c.status !== 'resolved')
            .map((c) => {
              const f = nodes.get(c.anchor.frame)
              if (!f) return null
              const fb = frameBox(f)
              return (
                <g key={`marks-${c.id}`} data-comment-marks={c.number}>
                  {marksOf(c).map((m) => (
                    <MarkShape
                      key={m.id}
                      m={m}
                      toScreen={(p) => toScreen({ x: fb.x + p.x, y: fb.y + p.y })}
                      zoom={zoom}
                    />
                  ))}
                </g>
              )
            })}
          {comments
            .filter((c) => c.drawing && c.status !== 'resolved')
            .map((c) => {
              const d = c.drawing
              const f = nodes.get(c.anchor.frame)
              if (!d || !f) return null
              const fb = frameBox(f)
              const pts = d.points.map(([x, y]) => toScreen({ x: fb.x + (x ?? 0), y: fb.y + (y ?? 0) }))
              const col = d.color || '#e5484d'
              const [a, b] = [pts[0], pts[pts.length - 1]]
              if (!a || !b) return null
              if (d.tool === 'pen')
                return (
                  <polyline
                    key={c.id}
                    points={pts.map((p) => `${p.x},${p.y}`).join(' ')}
                    fill="none"
                    stroke={col}
                    strokeWidth={2.5}
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                )
              if (d.tool === 'box')
                return (
                  <rect
                    key={c.id}
                    x={Math.min(a.x, b.x)}
                    y={Math.min(a.y, b.y)}
                    width={Math.abs(b.x - a.x)}
                    height={Math.abs(b.y - a.y)}
                    rx={4}
                    fill="none"
                    stroke={col}
                    strokeWidth={2.5}
                  />
                )
              if (d.tool === 'arrow') {
                const ang = Math.atan2(b.y - a.y, b.x - a.x)
                const h = (s: number) => `${b.x - 12 * Math.cos(ang + s)},${b.y - 12 * Math.sin(ang + s)}`
                return (
                  <g key={c.id} stroke={col} strokeWidth={2.5} strokeLinecap="round" fill="none">
                    <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} />
                    <polyline points={`${h(0.45)} ${b.x},${b.y} ${h(-0.45)}`} />
                  </g>
                )
              }
              if (d.tool === 'marker')
                return (
                  <g key={c.id}>
                    <circle cx={a.x} cy={a.y} r={11} fill={col} />
                    <text x={a.x} y={a.y + 4} textAnchor="middle" fontSize={11} fontWeight={600} fill="#fff">
                      {c.number}
                    </text>
                  </g>
                )
              return null
            })}
        </svg>
      )}
      {comments
        .filter((c) => (c.kind === 'sticky' || c.drawing?.tool === 'callout') && c.status !== 'resolved')
        .map((c) => {
          const f = nodes.get(c.anchor.frame)
          if (!f) return null
          const fb = frameBox(f)
          const b = anchorBox(c)
          const s = toScreen({ x: fb.x + b.x, y: fb.y + b.y })
          const sticky = c.kind === 'sticky'
          return (
            <button
              key={c.id}
              type="button"
              data-sticky={sticky || undefined}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={() => useReview.getState().set({ active: c.id, draft: null })}
              className={`pointer-events-auto absolute origin-top-left text-left text-[13px] leading-[18px] text-[#3a3000] shadow-[0_6px_18px_rgb(0_0_0/0.18)] ${sticky ? 'w-[180px] rounded-[3px] p-3' : 'max-w-[220px] rounded-[8px] px-2.5 py-1.5'}`}
              style={{
                left: s.x,
                top: s.y,
                transform: `scale(${Math.min(1.4, Math.max(0.6, zoom))})`,
                background: c.color ?? (sticky ? '#fff3b0' : '#ffe4e4'),
              }}
            >
              {c.text}
            </button>
          )
        })}
    </>
  )
}

function ToolBar() {
  const draw = useReview((s) => s.tool)
  const layer = useReview((s) => s.layer)
  return (
    <div
      role="toolbar"
      aria-label="Review tools"
      onPointerDown={(e) => e.stopPropagation()}
      className="review-bar island tool-pill pointer-events-auto absolute bottom-16 left-1/2 flex h-10 -translate-x-1/2 items-center gap-0.5 px-1"
    >
      {TOOLS.map((t, i) => (
        <span key={t.label} className="contents">
          {(i === 1 || t.id === 'sticky') && <span className="mx-1.5 h-5 w-px bg-hairline" aria-hidden />}
          <IconButton
            icon={I[t.icon] ?? I.comment}
            iconSize={17}
            label={t.label}
            tipSide="top"
            tone="fill"
            active={draw === t.id}
            onClick={() => useReview.getState().set({ tool: t.id })}
          />
        </span>
      ))}
      <span className="mx-1.5 h-5 w-px bg-hairline" aria-hidden />
      <IconButton
        icon={layer ? I.eye : I.eyeOff}
        iconSize={17}
        label={layer ? 'Hide annotations' : 'Show annotations'}
        keys="Shift+C"
        tipSide="top"
        onClick={() => useReview.getState().set({ layer: !layer })}
      />
    </div>
  )
}

/** Where a popover sits: beside what it points at (and its marks), inside the free canvas. */
function place(
  c: Pick<Comment, 'anchor'> & { marks?: Draft['marks'] },
  toScreen: (p: P) => P,
  size: { w: number; h: number },
): React.CSSProperties {
  const f = frameBox(useDoc.getState().nodes.get(c.anchor.frame))
  const node = c.anchor.node && !c.marks?.length ? worldRect(c.anchor.node) : null
  const ab = c.marks?.length ? markedArea(c) : anchorBox(c)
  const box = node ?? {
    x: f.x + ab.x,
    y: f.y + ab.y,
    w: c.anchor.kind === 'point' ? 0 : ab.w,
    h: c.anchor.kind === 'point' ? 0 : ab.h,
  }
  const a = toScreen({ x: box.x, y: box.y })
  const b = toScreen({ x: box.x + box.w, y: box.y + box.h })
  const free = {
    l: viewport.left + 8,
    t: viewport.top + 8,
    r: (viewport.width || window.innerWidth) - viewport.right - 8,
    b: (viewport.height || window.innerHeight) - viewport.bottom - 8,
  }
  // Right of it; else left of it; else over it, kept inside the free canvas.
  let left = b.x + 12
  if (left + size.w > free.r) left = a.x - 12 - size.w
  if (left < free.l) left = Math.min(Math.max(free.l, a.x), free.r - size.w)
  const top = Math.min(Math.max(free.t, a.y), Math.max(free.t, free.b - size.h))
  return { left, top }
}

function agentMention(text: string): string | null {
  const list = (useAgents.getState().list ?? []).filter((a) => a.path)
  const m = /@([\w-]+)/.exec(text)
  if (!m) return null
  const want = (m[1] ?? '').toLowerCase()
  return list.find((a) => a.id.toLowerCase() === want || a.name.toLowerCase().startsWith(want))?.id ?? null
}

/** What a comment points at, for a popover's header: the layer, or the area and its size. */
function anchorTitle(d: Pick<Draft, 'anchor' | 'kind'>): { label: string; size: string | null } {
  if (d.kind === 'sticky') return { label: 'Sticky note', size: null }
  const n = d.anchor.node ? useDoc.getState().nodes.get(d.anchor.node) : undefined
  const size = d.anchor.w && d.anchor.h ? `${Math.round(d.anchor.w)} × ${Math.round(d.anchor.h)}` : null
  if (n) return { label: `On ${layerName(n)}`, size }
  if (d.anchor.kind === 'region') return { label: 'Area', size }
  return { label: 'On the frame', size: null }
}

function Composer({ draft, toScreen }: { draft: Draft; toScreen: (p: P) => P }) {
  const [text, setText] = useState('')
  const [busy, setBusy] = useState(false)
  const input = useRef<HTMLTextAreaElement>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: focus once per new comment
  useEffect(() => input.current?.focus(), [draft.anchor.frame, draft.anchor.x, draft.anchor.y])
  useEffect(() => void useTarget.getState().load(), [])
  const marks = draft.marks?.length ?? 0
  const sticky = draft.kind === 'sticky'
  const empty = !text.trim() && !marks
  const save = async (send: boolean) => {
    const body = text.trim()
    if (busy || (!body && draft.kind === 'comment' && !marks)) return
    setBusy(true)
    const c = blankComment(draft, body || (sticky ? 'Note' : marks ? 'See the marks' : 'See drawing'))
    c.context = contextOf(c)
    c.crop = await cropOf(c)
    const saved = await useReview.getState().put(c)
    useMarks.getState().reset()
    useReview.getState().set({ draft: null, active: saved?.id ?? null })
    const agent = agentMention(body)
    if (saved && (send || agent)) {
      // The composer is gone by now: the thread that opens shows why it was not sent.
      const err = await sendComments([saved.id], 'sequential', agent)
      if (err) useReview.getState().set({ notice: err })
    }
    setBusy(false)
  }
  const close = () => {
    useMarks.getState().reset()
    useReview.getState().set({ draft: null })
  }
  const head = anchorTitle(draft)
  return (
    <div
      role="dialog"
      aria-label="New comment"
      onPointerDown={(e) => e.stopPropagation()}
      className="review-pop review-composer pop glass-pop pointer-events-auto absolute w-[296px] text-ink"
      style={place({ anchor: draft.anchor, marks: draft.marks }, toScreen, { w: 296, h: 132 })}
    >
      <div className="flex h-9 items-center gap-1.5 pr-1 pl-3.5">
        <span className="truncate text-[12px] font-medium">{head.label}</span>
        {head.size && <span className="shrink-0 text-[12px] text-ink-3 tabular-nums">{head.size}</span>}
        <span className="flex-1" />
        <IconButton icon={I.close} iconSize={14} label="Discard comment" className="size-7" onClick={close} />
      </div>
      <textarea
        ref={input}
        aria-label="Comment"
        value={text}
        rows={2}
        placeholder={sticky ? 'Write a note' : marks ? 'Say what the marks mean' : 'Add a comment'}
        onChange={(e) => setText(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape') close()
          if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault()
            void save(!sticky)
          }
        }}
        className="block max-h-[180px] min-h-[44px] w-full resize-none bg-transparent px-3.5 text-[13px] leading-[19px] outline-none placeholder:text-ink-3"
      />
      <div className="flex h-11 items-center gap-1 pr-2 pl-3.5">
        {marks > 0 && (
          <span className="flex items-center gap-1.5 text-[11.5px] text-ink-3" data-mark-count>
            <I.pen size={12} />
            {marks} {marks === 1 ? 'mark' : 'marks'}
          </span>
        )}
        {!sticky && <TargetPicker />}
        <span className="flex-1" />
        {sticky ? (
          <Button size="sm" variant="ghost" onClick={() => void save(false)}>
            Add note
          </Button>
        ) : (
          <>
            <IconButton
              icon={I.comment}
              iconSize={15}
              label="Save without sending"
              className="size-7"
              disabled={empty || busy}
              onClick={() => void save(false)}
            />
            <button
              type="button"
              className="review-send"
              aria-label="Send to agent"
              title="Send to agent (Enter)"
              disabled={empty || busy}
              onClick={() => void save(true)}
            >
              <I.send size={15} />
            </button>
          </>
        )}
      </div>
    </div>
  )
}

/** Before and after, with a slider (opens instantly: both crops are already made). */
export function Compare({ before, after }: { before: string; after: string }) {
  const [at, setAt] = useState(50)
  return (
    <div className="relative overflow-hidden rounded-[8px] shadow-[inset_0_0_0_1px_var(--hairline)]" data-compare>
      <img src={after} alt="After" className="block w-full" />
      <img
        src={before}
        alt="Before"
        className="absolute inset-0 block w-full"
        style={{ clipPath: `inset(0 ${100 - at}% 0 0)` }}
      />
      {/* The whole picture drags the line; the range input keeps it on the keyboard. */}
      <input
        type="range"
        aria-label="Before and after"
        min={0}
        max={100}
        value={at}
        onChange={(e) => setAt(Number(e.currentTarget.value))}
        className="compare-range peer absolute inset-0 h-full w-full"
      />
      <div className="compare-line pointer-events-none absolute inset-y-0" style={{ left: `${at}%` }} aria-hidden>
        <span className="compare-grip">
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
            <path
              d="M5 4L2 7l3 3M9 4l3 3-3 3"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.4"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </span>
      </div>
    </div>
  )
}

function Thread({ id, toScreen }: { id: string; toScreen: (p: P) => P }) {
  const c = useReview((s) => s.comments.find((x) => x.id === id))
  const notice = useReview((s) => s.notice)
  const [reply, setReply] = useState('')
  const [note, setNote] = useState<string | null>(null)
  // Names of the agents outside, for who it waits on and who replied.
  useTarget((s) => s.clients)
  useEffect(() => void useTarget.getState().load(), [])
  if (!c) return null
  const waiting = !!c.to && (c.status === 'queued' || c.status === 'working')
  const shown =
    c.to && c.status === 'working'
      ? `${agentName(c.agent)} is on it.`
      : c.to && !waiting
        ? note
        : (note ?? notice ?? (waiting ? `Waiting for ${agentName(c.to)}.` : null))
  const removed = isRemoved(c)
  const put = (p: Partial<Comment>) => void useReview.getState().put({ ...c, ...p })
  const author = (a: string) =>
    a === 'user:local'
      ? 'You'
      : c.to && a.startsWith('agent:')
        ? agentName(a.slice(6))
        : a.replace(/^(agent|user):/, '')
  return (
    <div
      role="dialog"
      aria-label={`Comment ${c.number}`}
      onPointerDown={(e) => e.stopPropagation()}
      className="review-pop pop glass-pop pointer-events-auto absolute flex max-h-[70vh] w-[320px] flex-col text-ink"
      style={place({ anchor: c.anchor, marks: marksOf(c) }, toScreen, { w: 320, h: 260 })}
    >
      <div className="flex h-9 items-center gap-2 pr-1.5 pl-3">
        <span className="text-[12px] font-medium tabular-nums">#{c.number}</span>
        <span className="review-status" style={{ '--status': STATUS_COLOR[c.status] } as React.CSSProperties}>
          <span className="review-status-dot" aria-hidden />
          <span data-status={c.status}>{STATUS_LABEL[c.status] ?? c.status}</span>
        </span>
        {c.marks?.length > 0 && (
          <span className="text-[11px] text-ink-3">
            · {c.marks.length} {c.marks.length === 1 ? 'mark' : 'marks'}
          </span>
        )}
        {removed && <span className="text-[11px] text-ink-3">Layer removed</span>}
        <span className="flex-1" />
        <IconButton
          icon={I.close}
          label="Close comment"
          onClick={() => useReview.getState().set({ active: null, notice: null })}
        />
      </div>
      <div className="min-h-0 flex-1 space-y-2.5 overflow-auto px-3 pb-2 text-[13px] leading-[18px]">
        <p>
          <span className="font-medium">{author(c.author)}</span> {c.text}
        </p>
        {c.crop && c.afterCrop ? (
          <Compare before={c.crop} after={c.afterCrop} />
        ) : (
          c.crop && removed && <img src={c.crop} alt="When written" className="rounded-[8px]" />
        )}
        {c.kind === 'question' && !c.answer && (
          <div className="flex flex-wrap gap-1.5">
            {c.choices.map((x) => (
              <Button key={x} size="sm" variant="ghost" onClick={() => void useReview.getState().answer(c.id, x)}>
                {x}
              </Button>
            ))}
          </div>
        )}
        {c.replies.map((r) => (
          <p key={`${r.at}-${r.author}-${r.text.slice(0, 24)}`} className="border-l-2 border-[var(--hairline)] pl-2">
            <span className="font-medium">{author(r.author)}</span> {r.text}
          </p>
        ))}
      </div>
      {shown && <p className="px-3 pb-1 text-[11.5px] text-ink-3">{shown}</p>}
      <div className="flex flex-wrap items-center gap-1 border-t border-[var(--hairline)] px-2 py-1.5">
        {c.status === 'review' && c.before && c.after && (
          <>
            <Button size="sm" variant="accent" onClick={() => void acceptComment(c)}>
              Accept
            </Button>
            <Button size="sm" variant="ghost" onClick={() => void revertComment(c)}>
              Revert
            </Button>
          </>
        )}
        {(c.status === 'open' || c.status === 'reopened') && c.kind !== 'sticky' && (
          <Button
            size="sm"
            variant="ghost"
            onClick={async () => {
              useReview.getState().set({ notice: null })
              setNote(null)
              const said = await sendComments([c.id])
              // It stays in the thread only until the agent takes the comment.
              useReview.getState().set({ notice: said })
            }}
          >
            Send to agent
          </Button>
        )}
        {waiting && (
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              useReview.getState().set({ notice: null })
              void takeBack(c)
            }}
          >
            Take back
          </Button>
        )}
        {c.status !== 'resolved' ? (
          <Button size="sm" variant="ghost" onClick={() => put({ status: 'resolved' })}>
            Resolve
          </Button>
        ) : (
          <Button size="sm" variant="ghost" onClick={() => put({ status: 'reopened' })}>
            Reopen
          </Button>
        )}
        <label className="flex items-center gap-1 text-[11.5px] text-ink-2">
          <input type="checkbox" checked={c.handoff} onChange={(e) => put({ handoff: e.currentTarget.checked })} />
          Hand-off note
        </label>
        {(c.status === 'open' || c.status === 'reopened') && c.kind !== 'sticky' && <TargetPicker className="ml-0.5" />}
        <span className="flex-1" />
        <IconButton icon={I.trash} label="Delete comment" onClick={() => void useReview.getState().remove(c.id)} />
      </div>
      <form
        className="px-2 pb-2"
        onSubmit={(e) => {
          e.preventDefault()
          const t = reply.trim()
          if (!t) return
          setReply('')
          if (c.kind === 'question' && !c.answer) void useReview.getState().answer(c.id, t)
          else void followUp(c, t)
        }}
      >
        <input
          aria-label="Reply"
          value={reply}
          onChange={(e) => setReply(e.currentTarget.value)}
          placeholder={c.kind === 'question' ? 'Answer…' : c.thread ? 'Reply (continues the agent chat)…' : 'Reply…'}
          className="review-field h-8 w-full px-2.5 text-[12.5px] outline-none placeholder:text-ink-3"
        />
      </form>
    </div>
  )
}
