// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Everything drawn over the frames, in screen space: frame names, hover and selection outlines,
 * resize handles, the size badge, snapping guides, the marquee, the reorder line and the Alt
 * measurements. Only frame names and handles take the pointer.
 */

import { useEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { clientColour, clientLabel } from '../agents/presence'
import { commands } from '../bindings'
import { link } from '../design/componentEngine'
import { useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { layerName, type NodeData } from '../doc/types'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { viewport } from './commands'
import { deviceFor, deviceId } from './devices'
import { gaps, type Rect, union } from './geometry'
import { useLive } from './live'
import { useMeasure } from './measure'
import { useSel, worldRect } from './selection'

export type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w'
const NONE: string[] = []
const HANDLES: Handle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']
const CURSOR: Record<Handle, string> = {
  nw: 'nwse-resize',
  se: 'nwse-resize',
  ne: 'nesw-resize',
  sw: 'nesw-resize',
  n: 'ns-resize',
  s: 'ns-resize',
  e: 'ew-resize',
  w: 'ew-resize',
}

interface Props {
  onFrameLabelDown: (id: string, e: React.PointerEvent) => void
  onHandleDown: (h: Handle, e: React.PointerEvent) => void
}

export function Overlay({ onFrameLabelDown, onHandleDown }: Props) {
  const { zoom, panX, panY } = useUi(useShallow((s) => ({ zoom: s.zoom, panX: s.panX, panY: s.panY })))
  // Re-render when layout, the document or a gesture changes.
  useMeasure((s) => s.v)
  const top = useDoc((s) => s.children.get('') ?? NONE)
  const nodes = useDoc((s) => s.nodes)
  const childMap = useDoc((s) => s.children)
  const rootRef = useRef<HTMLDivElement>(null)
  const project = useDoc((s) => s.project?.id ?? null)
  const pageId = useDoc((s) => s.pageId)
  const system = useSystem(project)
  const {
    ids,
    hover,
    editing: textEditing,
  } = useSel(useShallow((s) => ({ ids: s.ids, hover: s.hover, editing: s.editing })))
  // Before anything below reads live boxes (the slot outlines do).
  const live = useLive()
  const [codeFlipId, setCodeFlipId] = useState<string | null>(null)
  const [flipCode, setFlipCode] = useState<string>('')
  const [flipCopied, setFlipCopied] = useState(false)

  // Close floating Code Flip when selection leaves the flipped component.
  const singleId = ids.length === 1 ? (ids[0] ?? null) : null
  const singleNode = singleId ? nodes.get(singleId) : undefined
  const singleCompId = singleNode ? (link(singleNode, 'component') ?? link(singleNode, 'instance') ?? null) : null
  const singleComp = singleCompId ? (system.components.find((c) => c.id === singleCompId) ?? null) : null
  const isSingleMain = Boolean(singleNode && link(singleNode, 'component'))

  useEffect(() => {
    if (codeFlipId && codeFlipId !== singleId) {
      setCodeFlipId(null)
      setFlipCode('')
    }
  }, [codeFlipId, singleId])

  // Live: the code follows edits, asked for once typing or dragging pauses.
  useEffect(() => {
    if (!codeFlipId || !project || !pageId || !inTauri || !nodes.has(codeFlipId)) return
    let alive = true
    const t = setTimeout(() => {
      commands
        .codeOf(project, pageId, codeFlipId, 'tailwind')
        .then((c) => alive && setFlipCode(c))
        .catch((e) => alive && setFlipCode(String(e)))
    }, 200)
    return () => {
      alive = false
      clearTimeout(t)
    }
  }, [codeFlipId, project, pageId, nodes])

  // Slot overlays inside the selected main component or instance so slots are visually obvious.
  const slotOverlays: { id: string; name: string; rect: Rect }[] = []
  if (singleId && singleCompId) {
    const stack = [...(childMap.get(singleId) ?? [])]
    while (stack.length) {
      const id = stack.pop() as string
      const n = nodes.get(id)
      if (!n) continue
      const sname = link(n, 'slot')
      if (sname) {
        const r = live.boxes.get(id) ?? worldRect(id)
        if (r && r.w > 0 && r.h > 0) slotOverlays.push({ id, name: sname, rect: r })
      }
      for (const k of childMap.get(id) ?? []) stack.push(k)
    }
  }
  // A live frame (D-158) takes the pointer like text editing does: no handles over it.
  const liveFrame = useUi((s) => s.liveFrame)
  const editing = textEditing ?? liveFrame
  // With a drawing tool on, a press means drawing: the handles and labels let it through (D-255).
  const picking = useUi((s) => s.tool === 'move' || s.tool === 'scale' || s.tool === 'design')

  const toScreen = (r: Rect): Rect => ({ x: panX + r.x * zoom, y: panY + r.y * zoom, w: r.w * zoom, h: r.h * zoom })
  const rectOf = (id: string): Rect | null => {
    const lb = live.boxes.get(id)
    return lb ?? worldRect(id)
  }

  const selRects = ids.map(rectOf).filter((r): r is Rect => !!r)
  const selBox = union(selRects)
  const hoverRect = hover && !ids.includes(hover) ? rectOf(hover) : null
  const anyLocked = ids.some((id) => nodes.get(id)?.locked)
  const showHandles = !!selBox && !editing && !anyLocked && ids.length > 0

  let measures: ReturnType<typeof gaps> = []
  if (live.alt && selBox && hover && !ids.includes(hover)) {
    const h = rectOf(hover)
    if (h) measures = gaps(selBox, h)
  }
  if (live.spacing.length) measures = live.spacing

  return (
    <div
      ref={rootRef}
      className="pointer-events-none absolute inset-0 overflow-hidden"
      aria-hidden
      // A selected component draws its outline, handles and size in the component colour.
      style={singleCompId ? ({ '--selection': 'var(--component-solid)' } as React.CSSProperties) : undefined}
    >
      {top.map((fid) => {
        const f = nodes.get(fid)
        if (!f || f.hidden) return null
        const r = rectOf(fid)
        if (!r) return null
        const s = toScreen(r)
        const device = deviceId(f)
        // The name stands clear of the device's body.
        const above = device ? deviceFor(device, r.w, r.h).bezel * zoom : 0
        const selected = ids.includes(fid)
        const showSize = (selected || hover === fid) && s.w > 140
        return (
          <div
            key={fid}
            className={`frame-label pointer-events-auto absolute flex items-baseline gap-1.5 select-none ${selected ? 'text-selection' : 'text-ink-2'}`}
            style={{ left: s.x, top: s.y - 20 - above, maxWidth: Math.max(24, s.w) }}
            onPointerDown={(e) => onFrameLabelDown(fid, e)}
          >
            <span className="truncate">{layerName(f)}</span>
            {(() => {
              const by = (f.link ?? []).find(([k]) => k === 'by')?.[1]
              if (!by || s.w < 160) return null
              return (
                <span data-frame-by className="frame-by flex shrink-0 items-center gap-1 text-ink-3">
                  <span className="size-1.5 rounded-full" style={{ background: clientColour(by) }} />
                  {clientLabel(by)}
                </span>
              )
            })()}
            <StateSwitch frame={fid} />
            {(() => {
              const a = (f.link ?? []).find(([k]) => k === 'approval')?.[1]
              if (!a) return null
              const label = a === 'approved' ? 'Approved' : a === 'changes' ? 'Changes requested' : 'In review'
              return (
                <span className={`frame-approval frame-approval-${a} shrink-0`} title={label}>
                  {a === 'approved' ? '✓ Approved' : a === 'changes' ? 'Changes' : 'In review'}
                </span>
              )
            })()}
            {showSize && (
              <span className="frame-label-size shrink-0">
                {fmt(r.w)} × {fmt(r.h)}
              </span>
            )}
          </div>
        )
      })}

      {hoverRect && <Outline r={toScreen(hoverRect)} thin />}
      {ids.length > 1 && selRects.map((r, i) => <Outline key={ids[i]} r={toScreen(r)} thin />)}
      {selBox && <Outline r={toScreen(selBox)} component={Boolean(singleCompId)} />}

      {/* Slots of the selected component: a dashed edge with the slot's name set into it. */}
      {slotOverlays.map((slot) => {
        const sr = toScreen(slot.rect)
        const comp = selBox ? toScreen(selBox) : null
        // Where the slot shares the component's top edge, the name tucks inside, clear of the tag.
        const tuck = comp ? sr.y - comp.y < 12 : false
        return (
          <div key={slot.id} className="slot-outline pointer-events-none absolute" style={box(sr)}>
            {sr.w >= 40 && sr.h >= 16 && (
              <span className="slot-legend truncate" style={{ top: tuck ? 3 : -8, maxWidth: sr.w - 10 }}>
                {slot.name}
              </span>
            )}
          </div>
        )
      })}

      {/* The selected component's name tag, with its live code one click away. */}
      {singleId && singleNode && singleCompId && selBox && !editing && (
        <ComponentPill
          node={singleNode}
          name={singleComp?.name ?? layerName(singleNode)}
          isMain={isSingleMain}
          codeLinked={Boolean(singleComp?.code)}
          rect={toScreen(selBox)}
          free={{
            l: viewport.left,
            r: (viewport.width || (rootRef.current?.clientWidth ?? window.innerWidth)) - viewport.right,
            t: viewport.top,
            b: (viewport.height || (rootRef.current?.clientHeight ?? window.innerHeight)) - viewport.bottom,
          }}
          flipped={codeFlipId === singleId}
          code={flipCode}
          copied={flipCopied}
          onToggleFlip={() => setCodeFlipId(codeFlipId === singleId ? null : singleId)}
          onCopy={() => {
            if (!flipCode) return
            void navigator.clipboard.writeText(flipCode).then(() => {
              setFlipCopied(true)
              setTimeout(() => setFlipCopied(false), 1400)
            })
          }}
        />
      )}

      {showHandles &&
        picking &&
        selBox &&
        HANDLES.map((h) => {
          const s = toScreen(selBox)
          const corner = h.length === 2
          if (!corner) {
            // Edges resize from an invisible strip along the whole side; only corners are drawn.
            const vertical = h === 'e' || h === 'w'
            const style = vertical
              ? { left: (h === 'w' ? s.x : s.x + s.w) - 4, top: s.y + 6, width: 8, height: Math.max(0, s.h - 12) }
              : { left: s.x + 6, top: (h === 'n' ? s.y : s.y + s.h) - 4, width: Math.max(0, s.w - 12), height: 8 }
            return (
              <div
                key={h}
                className="pointer-events-auto absolute"
                style={{ ...style, cursor: CURSOR[h] }}
                onPointerDown={(e) => onHandleDown(h, e)}
              />
            )
          }
          const x = h.includes('w') ? s.x : s.x + s.w
          const y = h.includes('n') ? s.y : s.y + s.h
          return (
            <div
              key={h}
              className="sel-handle pointer-events-auto absolute"
              style={{ left: x - 4, top: y - 4, cursor: CURSOR[h] }}
              onPointerDown={(e) => onHandleDown(h, e)}
            />
          )
        })}

      {selBox && !editing && !(ids.length === 1 && top.includes(ids[0] ?? '')) && (
        <div
          className="size-badge absolute"
          style={{
            left: toScreen(selBox).x + toScreen(selBox).w / 2,
            top: toScreen(selBox).y + toScreen(selBox).h + 8,
          }}
        >
          {live.scale ? `${Math.round(live.scale * 100)}%` : `${fmt(selBox.w)} × ${fmt(selBox.h)}`}
        </div>
      )}

      {live.guides.map((g, i) => {
        const a =
          g.axis === 'x'
            ? toScreen({ x: g.at, y: g.from, w: 0, h: g.to - g.from })
            : toScreen({ x: g.from, y: g.at, w: g.to - g.from, h: 0 })
        return (
          <div
            // biome-ignore lint/suspicious/noArrayIndexKey: guides are redrawn whole every move
            key={i}
            className="snap-guide absolute"
            style={{ left: a.x, top: a.y, width: Math.max(1, a.w), height: Math.max(1, a.h) }}
          />
        )
      })}

      {live.marquee && <div className="marquee absolute" style={box(toScreen(live.marquee))} />}
      {live.draft && <div className="draft-box absolute" style={box(toScreen(live.draft))} />}
      {live.drop && (
        <div
          className="drop-line absolute"
          style={(() => {
            const a = toScreen({
              x: live.drop.x1,
              y: live.drop.y1,
              w: live.drop.x2 - live.drop.x1,
              h: live.drop.y2 - live.drop.y1,
            })
            return { left: a.x - 1, top: a.y - 1, width: Math.max(2, a.w + 2), height: Math.max(2, a.h + 2) }
          })()}
        />
      )}

      {measures.map((m, i) => {
        const a = toScreen({ x: m.x1, y: m.y1, w: m.x2 - m.x1, h: m.y2 - m.y1 })
        return (
          // biome-ignore lint/suspicious/noArrayIndexKey: measurements are redrawn whole every move
          <div key={i}>
            <div
              className="measure-line absolute"
              style={{ left: a.x, top: a.y, width: Math.max(1, a.w), height: Math.max(1, a.h) }}
            />
            <div className="measure-label absolute" style={{ left: a.x + a.w / 2, top: a.y + a.h / 2 }}>
              {fmt(m.length)}
            </div>
          </div>
        )
      })}
    </div>
  )
}

const fmt = (v: number) => String(Math.round(v * 10) / 10)
const box = (r: Rect) => ({ left: r.x, top: r.y, width: r.w, height: r.h })

function Outline({ r, thin, component }: { r: Rect; thin?: boolean; component?: boolean }) {
  return (
    <div
      className={`absolute ${thin ? 'sel-outline sel-outline-thin' : 'sel-outline'} ${component ? 'sel-outline-component' : ''}`}
      style={box(r)}
    />
  )
}

/** The name tag on a selected component or instance, and its live code card. */
function ComponentPill({
  node,
  name,
  isMain,
  codeLinked,
  rect,
  free,
  flipped,
  code,
  copied,
  onToggleFlip,
  onCopy,
}: {
  node: NodeData
  name: string
  isMain: boolean
  codeLinked: boolean
  rect: Rect
  /** The canvas area the panels leave free: the tag and the code card stay inside it. */
  free: { l: number; r: number; t: number; b: number }
  flipped: boolean
  code: string
  copied: boolean
  onToggleFlip: () => void
  onCopy: () => void
}) {
  const values = (node.link ?? [])
    .filter(([k]) => k.startsWith('prop:'))
    .map(([, v]) => (v.length > 16 ? `${v.slice(0, 15)}…` : v))
    .slice(0, 2)
    .join(' · ')
  const Mark = isMain ? I.component : I.instance
  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, Math.max(lo, hi)))
  // The tag sits just above the component's top edge, inside it when there is no room above.
  const TAG_H = 20
  const tagTop =
    rect.y - TAG_H - 4 >= free.t + 4 ? rect.y - TAG_H - 4 : clamp(rect.y + 4, free.t + 4, free.b - TAG_H - 4)
  const tagLeft = clamp(rect.x, free.l + 4, free.r - 140)
  // The card goes right of the component, else left of it, else over its top-right corner, always
  // inside the free canvas: never under the side panels, the page bar or the toolbar.
  const CARD_W = 360
  const CARD_H = 320
  const cardTop = clamp(rect.y, free.t + 4, free.b - CARD_H - 4)
  let cardLeft = rect.x + rect.w + 12
  if (cardLeft + CARD_W > free.r - 8)
    cardLeft =
      rect.x - CARD_W - 12 >= free.l + 8
        ? rect.x - CARD_W - 12
        : clamp(rect.x + rect.w - CARD_W - 8, free.l + 8, free.r - CARD_W - 8)
  return (
    <>
      <div
        className="comp-tag pointer-events-auto absolute flex items-center gap-1 whitespace-nowrap select-none"
        style={{ left: tagLeft, top: tagTop, maxWidth: Math.max(120, Math.min(320, free.r - tagLeft - 8)) }}
        onPointerDown={(e) => e.stopPropagation()}
      >
        <Mark size={12} className="shrink-0 text-component" />
        <span className="min-w-0 truncate">{name}</span>
        {values && <span className="comp-tag-meta min-w-0 truncate">{values}</span>}
        {inTauri && (
          <button
            type="button"
            tabIndex={-1}
            aria-pressed={flipped}
            title={flipped ? 'Hide code' : codeLinked ? 'Show code (synced with the repo)' : 'Show code'}
            onClick={onToggleFlip}
            className="comp-btn ml-0.5 shrink-0"
          >
            <I.code size={11} />
          </button>
        )}
      </div>
      {flipped && (
        <div
          className="island code-flip pointer-events-auto absolute z-30 flex max-h-[320px] w-[360px] flex-col overflow-hidden"
          style={{ left: cardLeft, top: cardTop }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <div className="flex h-8 shrink-0 items-center gap-1.5 border-b border-hairline pr-1 pl-2.5">
            <Mark size={12} className="shrink-0 text-component" />
            <span className="min-w-0 flex-1 truncate text-[11.5px] font-medium text-ink-2">{name}</span>
            <button
              type="button"
              tabIndex={-1}
              title={copied ? 'Copied' : 'Copy code'}
              onClick={onCopy}
              className="comp-btn comp-btn-lg shrink-0"
            >
              {copied ? <I.check size={12} className="text-success" /> : <I.copy size={12} />}
            </button>
          </div>
          <pre className="min-h-[60px] flex-1 overflow-auto px-3 py-2.5 font-mono text-[11px] leading-[17px] whitespace-pre text-ink">
            {code || 'Writing the code…'}
          </pre>
        </div>
      )}
    </>
  )
}

/** States of a screen (D-163): chips on the frame label; one click shows that state. Like the
 * label, a pointer control inside the aria-hidden overlay (the Layers panel reaches the states). */
function StateSwitch({ frame }: { frame: string }) {
  const nodes = useDoc((s) => s.nodes)
  const kids = useDoc((s) => s.children.get(frame) ?? NONE)
  const states = kids
    .map((id) => nodes.get(id))
    .map((n) =>
      n ? { id: n.id, name: (n.link ?? []).find(([k]) => k === 'screen-state')?.[1], shown: !n.hidden } : null,
    )
    .filter((s): s is { id: string; name: string; shown: boolean } => !!s?.name)
  if (states.length < 2) return null
  const show = (name: string) =>
    void useDoc.getState().ops(
      frame,
      states
        .filter((s) => (s.name === name) !== s.shown)
        .map((s) => ({ op: 'set_flags' as const, id: s.id, hidden: s.name !== name })),
    )
  return (
    <span
      className="flex shrink-0 gap-0.5"
      role="tablist"
      aria-label="States"
      onPointerDown={(e) => e.stopPropagation()}
    >
      {states.map((s) => (
        <button
          key={s.id}
          type="button"
          role="tab"
          tabIndex={-1}
          data-state={s.name}
          aria-selected={s.shown}
          onClick={() => show(s.name)}
          className={`rounded-[4px] px-1.5 text-[10.5px] leading-[15px] ${s.shown ? 'bg-[var(--selection)] text-white' : 'text-ink-3 hover:text-ink'}`}
        >
          {s.name}
        </button>
      ))}
    </span>
  )
}
