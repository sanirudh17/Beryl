// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The pen tool and path editing (D-161).
 * - Pen: click for a corner, drag for a curve; click the first point to close; Enter or a double
 *   click ends an open path; Escape ends it (or cancels a single point). The path becomes an SVG
 *   layer in the frame under its first point.
 * - Path editing: double-click a vector (or press Enter with it selected) to show its anchors and
 *   control points; drag them; Escape or a click outside ends. Each drag is one undoable write.
 * - Booleans: union, subtract, intersect and exclude of the selected shapes, as one new vector.
 */

import { useEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { useDoc } from '../doc/store'
import { styleOf } from '../doc/types'
import { useUi } from '../state/ui'
import { onHome } from '../state/workspace'
import { useMeasure } from './measure'
import { hitPath, rootOf, useSel, worldRect } from './selection'
import {
  type Anchor,
  type BoolOp,
  booleanOf,
  layerShape,
  mapAnchors,
  type Pt,
  parseD,
  polygonsToPaths,
  ringsOf,
  type SubPath,
  toD,
  vectorHtml,
} from './vector'

function useView() {
  const { zoom, panX, panY } = useUi(useShallow((s) => ({ zoom: s.zoom, panX: s.panX, panY: s.panY })))
  const toScreen = (p: Pt): Pt => ({ x: panX + p.x * zoom, y: panY + p.y * zoom })
  const toWorld = (e: { clientX: number; clientY: number }, el: Element): Pt => {
    const r = el.getBoundingClientRect()
    return { x: (e.clientX - r.left - panX) / zoom, y: (e.clientY - r.top - panY) / zoom }
  }
  return { zoom, toScreen, toWorld }
}

async function insertVector(frame: string, html: string): Promise<string | null> {
  const r = await useDoc.getState().ops(frame, [{ op: 'insert_html', parent: frame, html, position: 'last' }])
  return r?.created[0] ?? null
}

// ---------- pen ----------

export function PenLayer() {
  const active = useUi((s) => s.tool === 'pen')
  if (!active) return null
  return <PenLayerActive />
}

function PenLayerActive() {
  const { zoom, toScreen, toWorld } = useView()
  const [pts, setPts] = useState<Anchor[]>([])
  const [hover, setHover] = useState<Pt | null>(null)
  const frame = useRef<string | null>(null)
  const down = useRef<{ start: Pt } | null>(null)
  const ref = useRef<HTMLDivElement>(null)

  const finish = async (closed: boolean, list = pts) => {
    setPts([])
    down.current = null
    const f = frame.current
    frame.current = null
    // A double click lands two clicks on one spot: drop repeated points.
    list = list.filter(
      (a, i) => i === 0 || Math.hypot(a.x - (list[i - 1] as Anchor).x, a.y - (list[i - 1] as Anchor).y) > 0.5,
    )
    if (!f || list.length < 2) return
    const fr = worldRect(f)
    if (!fr) return
    const local = mapAnchors([{ anchors: list, closed }], (p) => ({ x: p.x - fr.x, y: p.y - fr.y }))
    const id = await insertVector(f, vectorHtml(local, { stroke: '#1a1a1a', strokeWidth: 2 }))
    useUi.getState().setTool('move')
    if (id) useSel.getState().set([id])
  }

  // Enter and Escape end the path (re-bound every render so they see the latest points).
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.key === 'Enter' || e.key === 'Escape') && !onHome()) {
        e.preventDefault()
        // With no path to keep, Esc goes back to the pointer.
        if (e.key === 'Escape' && pts.length < 2) useUi.getState().setTool('move')
        else void finish(false)
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })

  const near = (a: Pt, b: Pt) => Math.hypot(a.x - b.x, a.y - b.y) * zoom < 8
  const path = toD([{ anchors: [...pts, ...(hover && !down.current ? [{ ...hover }] : [])], closed: false }])
  return (
    <div
      ref={ref}
      role="application"
      aria-label="Pen"
      className="absolute inset-0 z-20"
      style={{ cursor: 'crosshair' }}
      data-pen-layer
      onPointerDown={(e) => {
        if (e.button !== 0) return
        e.stopPropagation()
        e.currentTarget.setPointerCapture(e.pointerId)
        const p = toWorld(e, e.currentTarget)
        if (!pts.length) {
          const path = hitPath(p.x, p.y)
          const f = path.length ? rootOf(useDoc.getState().nodes, path[0] as string) : null
          if (!f) return
          frame.current = f
        } else if (pts.length > 1 && near(p, pts[0] as Pt)) {
          void finish(true)
          return
        }
        down.current = { start: p }
        setPts([...pts, { x: p.x, y: p.y }])
      }}
      onPointerMove={(e) => {
        const p = toWorld(e, e.currentTarget)
        setHover(p)
        const d = down.current
        if (!d || !pts.length) return
        // Dragging pulls out symmetric control points.
        if (Math.hypot(p.x - d.start.x, p.y - d.start.y) * zoom < 3) return
        const last = pts[pts.length - 1] as Anchor
        const next = { ...last, out: p, in: { x: 2 * last.x - p.x, y: 2 * last.y - p.y } }
        setPts([...pts.slice(0, -1), next])
      }}
      onPointerUp={() => {
        down.current = null
      }}
      onDoubleClick={() => void finish(false, pts.slice(0, -1).length >= 2 ? pts.slice(0, -1) : pts)}
    >
      <svg className="pointer-events-none absolute inset-0 h-full w-full overflow-visible" aria-hidden>
        <g transform={`translate(${toScreen({ x: 0, y: 0 }).x} ${toScreen({ x: 0, y: 0 }).y}) scale(${zoom})`}>
          <path d={path} fill="none" stroke="var(--selection)" strokeWidth={1.5 / zoom} />
        </g>
        {pts.map((a, i) => {
          const s = toScreen(a)
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: anchors are positional
            <g key={i}>
              {a.out && <Handle a={s} c={toScreen(a.out)} />}
              {a.in && <Handle a={s} c={toScreen(a.in)} />}
              <rect
                x={s.x - 3.5}
                y={s.y - 3.5}
                width={7}
                height={7}
                fill={i === 0 && pts.length > 1 ? 'var(--selection)' : 'white'}
                stroke="var(--selection)"
              />
            </g>
          )
        })}
      </svg>
    </div>
  )
}

function Handle({ a, c }: { a: Pt; c: Pt }) {
  return (
    <>
      <line x1={a.x} y1={a.y} x2={c.x} y2={c.y} stroke="var(--selection)" strokeWidth={1} />
      <circle cx={c.x} cy={c.y} r={3} fill="white" stroke="var(--selection)" />
    </>
  )
}

// ---------- path editing ----------

/** The vector's paths in world coordinates, with what maps them back to its viewBox. */
function readVector(id: string) {
  const n = useDoc.getState().nodes.get(id)
  const r = worldRect(id)
  if (!n?.svg || !r) return null
  const tpl = document.createElement('template')
  tpl.innerHTML = n.svg
  const svg = tpl.content.querySelector('svg')
  const paths = svg ? [...svg.querySelectorAll('path')] : []
  if (!svg || paths.length !== 1) return null
  const [vx = 0, vy = 0, vw = r.w, vh = r.h] = (svg.getAttribute('viewBox') ?? `0 0 ${r.w} ${r.h}`)
    .split(/[\s,]+/)
    .map(Number)
  const sx = r.w / (vw || 1)
  const sy = r.h / (vh || 1)
  const toW = (p: Pt) => ({ x: r.x + (p.x - vx) * sx, y: r.y + (p.y - vy) * sy })
  const toV = (p: Pt) => ({ x: (p.x - r.x) / sx + vx, y: (p.y - r.y) / sy + vy })
  return { svg, path: paths[0] as SVGPathElement, sub: mapAnchors(parseD(paths[0]?.getAttribute('d') ?? ''), toW), toV }
}

export function PathEditor() {
  const editing = useUi((s) => s.pathEditing)
  if (!editing) return null
  return <PathEditorActive editing={editing} />
}

function PathEditorActive({ editing }: { editing: string }) {
  useMeasure((s) => s.v)
  const nodes = useDoc((s) => s.nodes)
  const { toScreen, toWorld, zoom } = useView()
  const [draft, setDraft] = useState<SubPath[] | null>(null)
  const drag = useRef<{ si: number; ai: number; part: 'a' | 'in' | 'out'; from: Pt } | null>(null)

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape' || e.key === 'Enter') {
        e.preventDefault()
        useUi.getState().setPathEditing(null)
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])

  if (!nodes.get(editing)) return null
  const v = readVector(editing)
  if (!v) return null
  const sub = draft ?? v.sub
  const commit = (paths: SubPath[]) => {
    const frame = rootOf(useDoc.getState().nodes, editing)
    if (!frame) return
    v.path.setAttribute('d', toD(mapAnchors(paths, v.toV)))
    void useDoc.getState().ops(frame, [{ op: 'replace_html', id: editing, html: v.svg.outerHTML }])
  }
  const move = (paths: SubPath[], d: NonNullable<typeof drag.current>, p: Pt): SubPath[] =>
    paths.map((s, si) =>
      si !== d.si
        ? s
        : {
            ...s,
            anchors: s.anchors.map((a, ai) => {
              if (ai !== d.ai) return a
              if (d.part === 'a') {
                const dx = p.x - a.x
                const dy = p.y - a.y
                const sh = (q?: Pt) => q && { x: q.x + dx, y: q.y + dy }
                return { ...a, x: p.x, y: p.y, in: sh(a.in), out: sh(a.out) }
              }
              // A control point moves its twin opposite, keeping the curve smooth.
              const twin = { x: 2 * a.x - p.x, y: 2 * a.y - p.y }
              return d.part === 'in' ? { ...a, in: p, out: a.out && twin } : { ...a, out: p, in: a.in && twin }
            }),
          },
    )
  return (
    <div
      className="absolute inset-0 z-20"
      data-path-editor
      onPointerDown={(e) => {
        // A click away from the anchors ends editing.
        if (e.target === e.currentTarget) useUi.getState().setPathEditing(null)
      }}
      onPointerMove={(e) => {
        const d = drag.current
        if (!d) return
        setDraft(move(sub, d, toWorld(e, e.currentTarget)))
      }}
      onPointerUp={() => {
        if (drag.current && draft) commit(draft)
        drag.current = null
        setDraft(null)
      }}
    >
      <svg className="pointer-events-none absolute inset-0 h-full w-full overflow-visible" aria-hidden>
        <g transform={`translate(${toScreen({ x: 0, y: 0 }).x} ${toScreen({ x: 0, y: 0 }).y}) scale(${zoom})`}>
          <path d={toD(sub)} fill="none" stroke="var(--selection)" strokeWidth={1.25 / zoom} />
        </g>
      </svg>
      {sub.map((s, si) =>
        s.anchors.map((a, ai) => {
          const parts: ['a' | 'in' | 'out', Pt | undefined][] = [
            ['in', a.in],
            ['out', a.out],
            ['a', a],
          ]
          return parts.map(([part, q]) => {
            if (!q) return null
            const sp = toScreen(q)
            const anchor = part === 'a'
            return (
              <div
                // biome-ignore lint/suspicious/noArrayIndexKey: anchors are positional
                key={`${si}-${ai}-${part}`}
                role="slider"
                aria-label={anchor ? `Anchor ${ai + 1}` : `Control ${ai + 1} ${part}`}
                aria-valuenow={Math.round(q.x)}
                tabIndex={-1}
                className={`absolute ${anchor ? 'size-[9px] rounded-[2px] bg-white' : 'size-[7px] rounded-full bg-white'}`}
                style={{
                  left: sp.x - (anchor ? 4.5 : 3.5),
                  top: sp.y - (anchor ? 4.5 : 3.5),
                  boxShadow: '0 0 0 1px var(--selection)',
                  cursor: 'move',
                }}
                onPointerDown={(e) => {
                  e.stopPropagation()
                  e.currentTarget.parentElement?.setPointerCapture(e.pointerId)
                  drag.current = { si, ai, part, from: q }
                }}
              />
            )
          })
        }),
      )}
    </div>
  )
}

// ---------- booleans ----------

/** Combines the selected shapes into one vector (one undoable write); returns its id. */
export async function combine(op: BoolOp, ids = useSel.getState().ids): Promise<string | null> {
  const { nodes } = useDoc.getState()
  const frames = new Set(ids.map((id) => rootOf(nodes, id)))
  const [frame] = [...frames]
  if (ids.length < 2 || frames.size !== 1 || !frame) throw new Error('Select two or more shapes in one frame.')
  const fr = worldRect(frame)
  if (!fr) return null
  const layers = ids.map((id) => {
    const n = nodes.get(id)
    const r = worldRect(id)
    const markup = n && r ? layerShape(n, { x: r.x - fr.x, y: r.y - fr.y, w: r.w, h: r.h }, styleOf(n)) : null
    if (!markup) throw new Error('Only shapes and vectors combine.')
    return ringsOf(markup)
  })
  const result = polygonsToPaths(booleanOf(op, layers))
  if (!result.length) throw new Error('The shapes do not overlap there: nothing is left.')
  const first = nodes.get(ids[0] as string)
  const fill =
    (first && (styleOf(first)['background-color'] ?? styleOf(first).background)) ||
    (first?.svg && /fill="(#[0-9a-fA-F]{3,8}|[a-z]+)"/.exec(first.svg)?.[1]) ||
    '#1a1a1a'
  const html = vectorHtml(result, { fill: fill === 'none' ? '#1a1a1a' : fill, evenOdd: true })
  const r = await useDoc.getState().ops(frame, [
    { op: 'insert_html', parent: frame, html, position: 'last' },
    { op: 'delete', ids },
  ])
  const id = r?.created[0] ?? null
  if (id) useSel.getState().set([id])
  return id
}
