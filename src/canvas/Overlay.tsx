// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Everything drawn over the frames, in screen space: frame names, hover and selection outlines,
 * resize handles, the size badge, snapping guides, the marquee, the reorder line and the Alt
 * measurements. Only frame names and handles take the pointer.
 */

import { useEffect, useState } from 'react'
import { commands } from '../bindings'
import { link } from '../design/componentEngine'
import { useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { layerName, type NodeData } from '../doc/types'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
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
  const { zoom, panX, panY } = useUi()
  // Re-render when layout, the document or a gesture changes.
  useMeasure((s) => s.v)
  const top = useDoc((s) => s.children.get('') ?? NONE)
  const nodes = useDoc((s) => s.nodes)
  const project = useDoc((s) => s.project?.id ?? null)
  const pageId = useDoc((s) => s.pageId)
  const system = useSystem(project)
  const { ids, hover, editing: textEditing } = useSel()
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

  useEffect(() => {
    if (!codeFlipId || !project || !pageId || !inTauri || !nodes.has(codeFlipId)) return
    let alive = true
    commands
      .codeOf(project, pageId, codeFlipId, 'tailwind')
      .then((c) => alive && setFlipCode(c))
      .catch((e) => alive && setFlipCode(String(e)))
    return () => {
      alive = false
    }
  }, [codeFlipId, project, pageId, nodes])

  // Slot overlays inside the selected main component or instance so slots are visually obvious.
  const slotOverlays: { id: string; name: string; rect: Rect }[] = []
  if (singleId && singleCompId) {
    const walkSlots = (id: string) => {
      for (const n of nodes.values()) {
        if (n.parent !== id) continue
        const sname = link(n, 'slot')
        if (sname) {
          const r = live.boxes.get(n.id) ?? worldRect(n.id)
          if (r && r.w > 0 && r.h > 0) slotOverlays.push({ id: n.id, name: sname, rect: r })
        }
        walkSlots(n.id)
      }
    }
    walkSlots(singleId)
  }
  // A live frame (D-158) takes the pointer like text editing does: no handles over it.
  const liveFrame = useUi((s) => s.liveFrame)
  const editing = textEditing ?? liveFrame
  const live = useLive()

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

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden>
      {top.map((fid) => {
        const f = nodes.get(fid)
        if (!f || f.hidden) return null
        const r = rectOf(fid)
        if (!r) return null
        const s = toScreen(r)
        const selected = ids.includes(fid)
        const showSize = (selected || hover === fid) && s.w > 140
        return (
          <div
            key={fid}
            className={`frame-label pointer-events-auto absolute flex items-baseline gap-1.5 select-none ${selected ? 'text-selection' : 'text-ink-2'}`}
            style={{ left: s.x, top: s.y - 20, maxWidth: Math.max(24, s.w) }}
            onPointerDown={(e) => onFrameLabelDown(fid, e)}
          >
            <span className="truncate">{layerName(f)}</span>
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

      {/* Paper-style dashed violet slot outlines inside selected components and instances */}
      {slotOverlays.map((slot) => {
        const sr = toScreen(slot.rect)
        return (
          <div
            key={slot.id}
            className="pointer-events-none absolute rounded-[4px] border border-dashed border-[#7c3aed]/70 bg-[#7c3aed]/[0.04]"
            style={box(sr)}
          >
            <span className="absolute -top-4 left-0 rounded-[3px] bg-[#7c3aed] px-1 py-0.5 font-mono text-[9.5px] leading-none font-medium whitespace-nowrap text-white">
              ◇ {slot.name}
            </span>
          </div>
        )
      })}

      {/* Paper-style component header pill with live Code/Design flip toggle */}
      {singleId && singleNode && singleCompId && selBox && !editing && (
        <ComponentPill
          node={singleNode}
          name={singleComp?.name ?? layerName(singleNode)}
          isMain={isSingleMain}
          codeLinked={Boolean(singleComp?.code)}
          rect={toScreen(selBox)}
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
          {fmt(selBox.w)} × {fmt(selBox.h)}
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
      className={thin ? 'sel-outline sel-outline-thin absolute' : 'sel-outline absolute'}
      style={{
        ...box(r),
        ...(component ? { borderColor: '#7c3aed', boxShadow: '0 0 0 1px rgba(124, 58, 237, 0.25)' } : {}),
      }}
    />
  )
}

/** Paper-style floating violet pill above a selected component/instance with inline Code flip. */
function ComponentPill({
  node,
  name,
  isMain,
  codeLinked,
  rect,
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
  flipped: boolean
  code: string
  copied: boolean
  onToggleFlip: () => void
  onCopy: () => void
}) {
  const variantVals = (node.link ?? [])
    .filter(([k]) => k.startsWith('prop:'))
    .map(([, v]) => v)
    .slice(0, 2)
    .join(' · ')
  return (
    <>
      <div
        className="pointer-events-auto absolute flex items-center gap-1 rounded-[6px] bg-[#7c3aed] px-1.5 py-0.5 text-[10.5px] leading-[15px] font-medium whitespace-nowrap text-white shadow-sm select-none"
        style={{ left: rect.x, top: Math.max(4, rect.y - 24) }}
        onPointerDown={(e) => e.stopPropagation()}
      >
        <span aria-hidden>{isMain ? '◎' : '◇'}</span>
        <span>{name}</span>
        {variantVals && <span className="opacity-80">· {variantVals}</span>}
        {codeLinked && (
          <span className="rounded bg-white/20 px-1 font-mono text-[9.5px]" title="Linked to code repo">
            &lt;/&gt;
          </span>
        )}
        {inTauri && (
          <button
            type="button"
            title={flipped ? 'Hide live code' : 'Flip to live code'}
            onClick={onToggleFlip}
            className={`ml-0.5 flex items-center gap-0.5 rounded px-1 py-0.5 text-[9.5px] transition-colors ${
              flipped ? 'bg-white text-[#7c3aed]' : 'bg-white/15 text-white hover:bg-white/25'
            }`}
          >
            <I.code size={10} />
            <span>{flipped ? 'Design' : 'Code'}</span>
          </button>
        )}
      </div>
      {flipped && (
        <div
          className="island pointer-events-auto absolute z-30 flex max-h-[320px] w-[360px] flex-col overflow-hidden rounded-[10px] border border-[#7c3aed]/35 bg-surface shadow-lg"
          style={{ left: rect.x + rect.w + 12, top: Math.max(8, rect.y) }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <div className="flex items-center justify-between border-b border-hairline bg-surface-2 px-2.5 py-1.5">
            <span className="flex items-center gap-1.5 font-mono text-[11px] font-medium text-[#7c3aed] dark:text-[#a78bfa]">
              <I.code size={12} />
              {isMain ? `${name} (component)` : `<${name} />`}
            </span>
            <button
              type="button"
              onClick={onCopy}
              className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[10.5px] text-ink-2 hover:bg-[var(--hover)] hover:text-ink"
            >
              {copied ? <I.check size={11} /> : <I.copy size={11} />}
              {copied ? 'Copied' : 'Copy'}
            </button>
          </div>
          <pre className="min-h-[60px] flex-1 overflow-auto p-2.5 font-mono text-[10.5px] leading-[16px] whitespace-pre text-ink">
            {code || 'Generating code…'}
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
