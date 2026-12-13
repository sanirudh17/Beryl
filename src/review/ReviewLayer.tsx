// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The review layer on the canvas (D-166): numbered pins that follow their layer, drawn
 * annotations and sticky notes on their own layer (Shift+C), the composer for a new comment,
 * and a comment's thread with its before/after, Accept and Revert.
 *
 * The comment tool (C) pins to the deepest layer under a click, or to a region when dragged;
 * with a selection, C comments on it. The drawing tools sketch the instruction itself.
 */

import { useEffect, useRef, useState } from 'react'
import { useMeasure } from '../canvas/measure'
import { hitPath, useSel, worldRect } from '../canvas/selection'
import { frameBox, useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { useAgents } from '../shell/agents'
import { useUi } from '../state/ui'
import { onHome } from '../state/workspace'
import { I } from '../ui/icons'
import { Button, IconButton } from '../ui/kit'
import { acceptComment, anchorBox, contextOf, cropOf, followUp, revertComment, sendComments } from './send'
import { blankComment, type Comment, type Draft, type DrawTool, STATUS_LABEL, useReview } from './store'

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
  { id: 'pen', label: 'Pen', icon: 'pen' },
  { id: 'arrow', label: 'Arrow', icon: 'arrow' },
  { id: 'box', label: 'Box', icon: 'rect' },
  { id: 'marker', label: 'Marker', icon: 'marker' },
  { id: 'callout', label: 'Callout', icon: 'callout' },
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
      if (d) useReview.getState().set({ draft: d, active: null })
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
    if (!draw) {
      const d = draftAt(start, end)
      if (d) useReview.getState().set({ draft: d, active: null })
      return
    }
    const d = draftAt(start, null)
    if (!d) return
    const f = useDoc.getState().nodes.get(d.anchor.frame)
    const fb = frameBox(f)
    const local = (
      draw === 'pen' ? [start, ...pts] : draw === 'arrow' || draw === 'box' ? [start, end ?? start] : [start]
    ).map((p) => [p.x - fb.x, p.y - fb.y] as [number, number])
    const xs = local.map((p) => p[0])
    const ys = local.map((p) => p[1])
    const x = Math.min(...xs)
    const y = Math.min(...ys)
    useReview.getState().set({
      active: null,
      draft: {
        page: d.page,
        kind: draw === 'sticky' ? 'sticky' : 'annotation',
        color: draw === 'sticky' ? '#fff3b0' : undefined,
        drawing: draw === 'sticky' ? null : { tool: draw, points: local, color: '#e5484d' },
        anchor: {
          kind: local.length > 1 ? 'region' : 'point',
          frame: d.anchor.frame,
          node: null,
          x,
          y,
          w: Math.max(...xs) - x,
          h: Math.max(...ys) - y,
        },
      },
    })
  }

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden" data-review-layer>
      {capturing && (
        <div
          ref={surface}
          className="pointer-events-auto absolute inset-0"
          style={{ cursor: draw ? 'crosshair' : 'cell' }}
          onPointerDown={(e) => {
            if (e.button !== 0) return
            e.stopPropagation()
            e.currentTarget.setPointerCapture(e.pointerId)
            const p = toWorld(e)
            setDrag({ start: p, pts: [] })
          }}
          onPointerMove={(e) => {
            if (!drag) return
            const p = toWorld(e)
            setDrag({ start: drag.start, pts: draw === 'pen' ? [...drag.pts, p] : [p] })
          }}
          onPointerUp={() => {
            if (drag) finish(drag.start, drag.pts)
            setDrag(null)
          }}
        />
      )}
      {/* A region being dragged or a drawing in progress. */}
      {drag && drag.pts.length > 0 && (
        <svg className="absolute inset-0 h-full w-full" aria-hidden>
          {draw === 'pen' ? (
            <polyline
              points={[drag.start, ...drag.pts].map((p) => `${toScreen(p).x},${toScreen(p).y}`).join(' ')}
              fill="none"
              stroke="#e5484d"
              strokeWidth={2.5}
            />
          ) : (
            (() => {
              const a = toScreen(drag.start)
              const b = toScreen(drag.pts[drag.pts.length - 1] as P)
              return draw === 'arrow' ? (
                <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} stroke="#e5484d" strokeWidth={2.5} />
              ) : (
                <rect
                  x={Math.min(a.x, b.x)}
                  y={Math.min(a.y, b.y)}
                  width={Math.abs(b.x - a.x)}
                  height={Math.abs(b.y - a.y)}
                  fill={draw ? 'none' : 'color-mix(in oklab, var(--selection) 10%, transparent)'}
                  stroke={draw ? '#e5484d' : 'var(--selection)'}
                  strokeWidth={draw ? 2.5 : 1.5}
                  strokeDasharray={draw ? undefined : '5 4'}
                />
              )
            })()
          )}
        </svg>
      )}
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
              aria-label={`Comment ${c.number}: ${c.text.slice(0, 60)}`}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={() => useReview.getState().set({ active: active === c.id ? null : c.id, draft: null })}
              className="pointer-events-auto absolute flex h-6 min-w-6 -translate-y-full items-center justify-center rounded-[12px_12px_12px_3px] px-1.5 text-[11px] font-semibold text-white shadow-[0_2px_8px_rgb(0_0_0/0.25)]"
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
      {active && <Thread id={active} toScreen={toScreen} />}
      {capturing && <ToolBar />}
    </div>
  )
}

function Drawings({ comments, toScreen, zoom }: { comments: Comment[]; toScreen: (p: P) => P; zoom: number }) {
  const nodes = useDoc((s) => s.nodes)
  // No empty full-canvas SVG: a layer over the frames costs compositing on every update.
  const drawn = comments.some((c) => c.drawing && c.status !== 'resolved')
  return (
    <>
      {drawn && (
        <svg className="absolute inset-0 h-full w-full" aria-hidden data-annotations>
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
      className="pointer-events-auto absolute bottom-16 left-1/2 flex -translate-x-1/2 items-center gap-0.5 rounded-[12px] bg-surface p-1 shadow-[0_0_0_1px_var(--hairline),0_8px_28px_rgb(0_0_0/0.16)]"
    >
      {TOOLS.map((t) => {
        const Icon = I[t.icon] ?? I.comment
        return (
          <button
            key={t.label}
            type="button"
            aria-label={t.label}
            aria-pressed={draw === t.id}
            title={t.label}
            onClick={() => useReview.getState().set({ tool: t.id })}
            className={`flex h-8 w-8 items-center justify-center rounded-[8px] ${draw === t.id ? 'bg-[var(--selection)] text-white' : 'text-ink-2 hover:bg-surface-2'}`}
          >
            <Icon size={16} />
          </button>
        )
      })}
      <span className="mx-1 h-5 w-px bg-[var(--hairline)]" />
      <button
        type="button"
        aria-pressed={layer}
        onClick={() => useReview.getState().set({ layer: !layer })}
        className="h-8 rounded-[8px] px-2 text-[12px] text-ink-2 hover:bg-surface-2"
        title="Shift+C"
      >
        {layer ? 'Hide annotations' : 'Show annotations'}
      </button>
    </div>
  )
}

/** Where a popover sits: next to the anchor, kept on screen. */
function place(c: Pick<Comment, 'anchor'> & Partial<Comment>, toScreen: (p: P) => P): React.CSSProperties {
  const w = pinWorld(c as Comment)
  const s = w ? toScreen(w) : { x: 200, y: 200 }
  return { left: Math.min(Math.max(8, s.x + 12), window.innerWidth - 360), top: Math.max(8, s.y - 8) }
}

function agentMention(text: string): string | null {
  const list = (useAgents.getState().list ?? []).filter((a) => a.path)
  const m = /@([\w-]+)/.exec(text)
  if (!m) return null
  const want = (m[1] ?? '').toLowerCase()
  return list.find((a) => a.id.toLowerCase() === want || a.name.toLowerCase().startsWith(want))?.id ?? null
}

function Composer({ draft, toScreen }: { draft: Draft; toScreen: (p: P) => P }) {
  const [text, setText] = useState('')
  const [note, setNote] = useState<string | null>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  useEffect(() => input.current?.focus(), [])
  const save = async (send: boolean) => {
    const body = text.trim()
    if (!body && draft.kind === 'comment') return
    const c = blankComment(draft, body || (draft.kind === 'sticky' ? 'Note' : 'See drawing'))
    c.context = contextOf(c)
    c.crop = await cropOf(c)
    const saved = await useReview.getState().put(c)
    useReview.getState().set({ draft: null, active: saved?.id ?? null })
    const agent = agentMention(body)
    if (saved && (send || agent)) {
      const err = await sendComments([saved.id], 'sequential', agent)
      if (err) setNote(err)
    }
  }
  const target = draft.anchor.node ? useDoc.getState().nodes.get(draft.anchor.node) : undefined
  return (
    <div
      role="dialog"
      aria-label="New comment"
      onPointerDown={(e) => e.stopPropagation()}
      className="pointer-events-auto absolute w-[320px] rounded-[12px] bg-surface p-3 text-ink shadow-[0_0_0_1px_var(--hairline),0_12px_40px_rgb(0_0_0/0.2)]"
      style={place({ anchor: draft.anchor }, toScreen)}
    >
      <p className="mb-2 truncate text-[11.5px] text-ink-3">
        {draft.kind === 'sticky'
          ? 'Sticky note'
          : draft.kind === 'annotation'
            ? `Drawing · ${draft.drawing?.tool}`
            : target
              ? `On ${layerName(target)}`
              : draft.anchor.kind === 'region'
                ? 'On a region'
                : 'On the frame'}
      </p>
      <textarea
        ref={input}
        aria-label="Comment"
        value={text}
        placeholder={
          draft.kind === 'sticky'
            ? 'Write a note…'
            : 'Say what to change. @agent sends it; Ctrl+Enter sends to the default agent.'
        }
        onChange={(e) => setText(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape') useReview.getState().set({ draft: null })
          if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
            e.preventDefault()
            void save(true)
          }
        }}
        className="h-[84px] w-full resize-none rounded-control bg-surface-2 p-2 text-[13px] leading-[18px] shadow-[inset_0_0_0_1px_var(--hairline)] outline-none"
      />
      {note && <p className="mt-1.5 text-[11.5px] text-ink-3">{note}</p>}
      <div className="mt-2 flex justify-end gap-1.5">
        <Button size="sm" variant="ghost" onClick={() => useReview.getState().set({ draft: null })}>
          Cancel
        </Button>
        <Button size="sm" variant="ghost" onClick={() => void save(false)}>
          {draft.kind === 'sticky' ? 'Add note' : 'Comment'}
        </Button>
        {draft.kind !== 'sticky' && (
          <Button size="sm" variant="accent" onClick={() => void save(true)}>
            Send to agent
          </Button>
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
      <div
        className="pointer-events-none absolute inset-y-0 w-0.5 bg-white shadow-[0_0_4px_rgb(0_0_0/0.4)]"
        style={{ left: `${at}%` }}
      />
      <input
        type="range"
        aria-label="Before and after"
        min={0}
        max={100}
        value={at}
        onChange={(e) => setAt(Number(e.currentTarget.value))}
        className="absolute inset-x-0 bottom-1 w-full opacity-70"
      />
    </div>
  )
}

function Thread({ id, toScreen }: { id: string; toScreen: (p: P) => P }) {
  const c = useReview((s) => s.comments.find((x) => x.id === id))
  const [reply, setReply] = useState('')
  const [note, setNote] = useState<string | null>(null)
  if (!c) return null
  const removed = isRemoved(c)
  const put = (p: Partial<Comment>) => void useReview.getState().put({ ...c, ...p })
  const author = (a: string) => (a === 'user:local' ? 'You' : a.replace(/^agent:/, '').replace(/^user:/, ''))
  return (
    <div
      role="dialog"
      aria-label={`Comment ${c.number}`}
      onPointerDown={(e) => e.stopPropagation()}
      className="pointer-events-auto absolute flex max-h-[70vh] w-[340px] flex-col rounded-[12px] bg-surface text-ink shadow-[0_0_0_1px_var(--hairline),0_12px_40px_rgb(0_0_0/0.2)]"
      style={place(c, toScreen)}
    >
      <div className="flex items-center gap-2 px-3 pt-3 pb-2">
        <span className="text-[12.5px] font-semibold">#{c.number}</span>
        <span
          className="rounded-[4px] px-1.5 text-[10.5px] leading-[16px] font-medium text-white"
          style={{ background: STATUS_COLOR[c.status] }}
          data-status={c.status}
        >
          {STATUS_LABEL[c.status] ?? c.status}
        </span>
        {removed && <span className="text-[11px] text-ink-3">Layer removed</span>}
        <span className="flex-1" />
        <IconButton icon={I.close} label="Close comment" onClick={() => useReview.getState().set({ active: null })} />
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
      {note && <p className="px-3 text-[11.5px] text-ink-3">{note}</p>}
      <div className="flex flex-wrap gap-1.5 border-t border-[var(--hairline)] px-3 py-2">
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
          <Button size="sm" variant="ghost" onClick={async () => setNote(await sendComments([c.id]))}>
            Send to agent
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
        <span className="flex-1" />
        <IconButton icon={I.trash} label="Delete comment" onClick={() => void useReview.getState().remove(c.id)} />
      </div>
      <form
        className="px-3 pb-3"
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
          className="h-8 w-full rounded-control bg-surface-2 px-2 text-[12.5px] shadow-[inset_0_0_0_1px_var(--hairline)] outline-none"
        />
      </form>
    </div>
  )
}
