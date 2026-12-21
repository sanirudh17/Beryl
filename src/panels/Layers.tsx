// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The layers panel: the page's tree, virtualized (only the rows in view are in the DOM, so a
 * 5,000-layer page scrolls like a short one). Click selects, Shift extends a range, Ctrl
 * toggles; double-click renames; the eye and lock act on hover. Selecting on the canvas opens
 * the row's ancestors and scrolls it into view.
 */

import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { create } from 'zustand'
import { revealLayer } from '../canvas/commands'
import { openLayerMenuFor } from '../canvas/LayerMenu'
import { useSel } from '../canvas/selection'
import { ancestors, frameOf, useDoc } from '../doc/store'
import { layerName, type NodeData } from '../doc/types'
import { I } from '../ui/icons'

const ROW = 28
const OVERSCAN = 8

interface LayersUi {
  open: Set<string>
  closed: Set<string>
  anchor: string | null
  toggle: (id: string, isOpen: boolean) => void
  reveal: (ids: string[]) => void
}

/** Frames start open, everything below starts closed; the user's toggles win. */
export const useLayersUi = create<LayersUi>((set) => ({
  open: new Set(),
  closed: new Set(),
  anchor: null,
  toggle: (id, isOpen) =>
    set((s) => {
      const open = new Set(s.open)
      const closed = new Set(s.closed)
      if (isOpen) {
        closed.delete(id)
        open.add(id)
      } else {
        open.delete(id)
        closed.add(id)
      }
      return { open, closed }
    }),
  reveal: (ids) =>
    set((s) => {
      const open = new Set(s.open)
      const closed = new Set(s.closed)
      for (const id of ids) {
        open.add(id)
        closed.delete(id)
      }
      return { open, closed }
    }),
}))

interface Row {
  id: string
  depth: number
  hasKids: boolean
  isOpen: boolean
}

function iconFor(n: NodeData) {
  // Components (D-158): a main and an instance read apart at a glance, like Figma's.
  if (n.link?.some(([k]) => k === 'component')) return I.component
  if (n.link?.some(([k]) => k === 'instance')) return I.instance
  if (n.kind === 'frame') return I.frame
  if (n.kind === 'text') return I.text
  if (n.kind === 'svg') return I.pen
  if (n.tag === 'img') return I.image
  return I.rect
}

const NO_NODES = new Map<string, NodeData>()

function setFlag(id: string, key: 'hidden' | 'locked') {
  const doc = useDoc.getState()
  const n = doc.nodes.get(id)
  if (!n) return
  const f = n.kind === 'frame' && !n.parent ? n.id : frameOf(doc.nodes, n.id)
  if (f) void doc.ops(f, [{ op: 'set_flags', id: n.id, [key]: !n[key] }])
}

interface RowProps {
  row: Row
  top: number
  selected: boolean
  hovered: boolean
  renaming: boolean
  onClick: (e: React.MouseEvent, id: string) => void
  setRenaming: (id: string | null) => void
  toggle: (id: string, open: boolean) => void
}

/** One row; it re-renders only when its own layer, selection or hover changes. */
const LayerRow = memo(function LayerRow({
  row: r,
  top,
  selected: isSel,
  hovered,
  renaming,
  onClick,
  setRenaming,
  toggle,
}: RowProps) {
  const n = useDoc((s) => s.nodes.get(r.id))
  if (!n) return null
  const Icon = iconFor(n)
  const name = layerName(n)
  const isMain = n.link?.some(([k]) => k === 'component') ?? false
  const isInst = n.link?.some(([k]) => k === 'instance') ?? false
  const slotName = n.link?.find(([k]) => k === 'slot')?.[1] ?? null
  const hasOverrides = Boolean(n.link?.find(([k]) => k === 'ov')?.[1])
  const isComp = isMain || isInst
  return (
    <div
      role="treeitem"
      aria-selected={isSel}
      aria-expanded={r.hasKids ? r.isOpen : undefined}
      aria-level={r.depth + 1}
      aria-label={name}
      tabIndex={-1}
      className={`layer-row group absolute right-0 left-0 flex items-center gap-1.5 rounded-row pr-1 text-[12px] ${
        isSel ? 'bg-accent-subtle text-ink' : hovered ? 'layer-hover text-ink' : 'text-ink-2'
      } ${n.hidden ? 'opacity-50' : ''}`}
      style={{ top, height: ROW, paddingLeft: 6 + r.depth * 14 }}
      onClick={(e) => onClick(e, r.id)}
      onContextMenu={(e) => {
        e.preventDefault()
        openLayerMenuFor(r.id, { x: e.clientX, y: e.clientY })
      }}
      onKeyDown={(e) => {
        if (e.key === 'F2') setRenaming(r.id)
      }}
      onDoubleClick={(e) => {
        // Two quick clicks on the arrow (open, then close) or on the eye or lock are not a rename.
        if ((e.target as HTMLElement).closest('button')) return
        setRenaming(r.id)
      }}
      onPointerEnter={() => useSel.getState().setHover(r.id)}
      onPointerLeave={() => useSel.getState().setHover(null)}
    >
      <button
        type="button"
        aria-label={r.isOpen ? 'Collapse' : 'Expand'}
        tabIndex={-1}
        className={`grid size-4 shrink-0 place-items-center rounded text-ink-3 hover:text-ink ${r.hasKids ? '' : 'invisible'}`}
        onClick={(e) => {
          e.stopPropagation()
          toggle(r.id, !r.isOpen)
        }}
      >
        <I.chevronRight size={12} className={`motion transition-transform ${r.isOpen ? 'rotate-90' : ''}`} />
      </button>
      <Icon
        size={14}
        className={`shrink-0 ${isComp || slotName ? 'text-component' : isSel ? 'text-selection' : 'text-ink-3'}`}
      />
      {renaming ? (
        <input
          // biome-ignore lint/a11y/noAutofocus: rename starts from a double-click on this row
          autoFocus
          defaultValue={name}
          aria-label="Layer name"
          className="t-body h-6 min-w-0 flex-1 rounded-[5px] bg-surface px-1 text-ink shadow-[inset_0_0_0_1px_var(--selection)] outline-none"
          onClick={(e) => e.stopPropagation()}
          onKeyDown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
            if (e.key === 'Escape') setRenaming(null)
          }}
          onBlur={(e) => {
            const next = e.currentTarget.value.trim()
            setRenaming(null)
            const doc = useDoc.getState()
            const f = frameOf(doc.nodes, n.id)
            if (f && next !== name) void doc.ops(f, [{ op: 'rename', id: n.id, name: next || null }])
          }}
        />
      ) : (
        <span
          className={`min-w-0 flex-1 truncate ${
            n.kind === 'frame' && !n.parent ? 'font-medium text-ink' : isComp ? 'font-medium text-component' : ''
          }`}
        >
          {name}
        </span>
      )}
      {slotName && !renaming && (
        <span
          title={`Slot: ${slotName}`}
          className="shrink-0 rounded-[4px] bg-component/10 px-1 py-0.5 font-mono text-[9.5px] leading-none font-medium text-component"
        >
          {slotName}
        </span>
      )}
      {hasOverrides && !renaming && (
        <span title="Overridden on this instance" className="size-1.5 shrink-0 rounded-full bg-component" />
      )}
      <span className={`flex shrink-0 items-center ${n.hidden || n.locked ? '' : 'opacity-0 group-hover:opacity-100'}`}>
        <button
          type="button"
          aria-label={n.locked ? 'Unlock' : 'Lock'}
          className="grid size-6 place-items-center rounded-[5px] text-ink-3 hover:text-ink"
          onClick={(e) => {
            e.stopPropagation()
            setFlag(n.id, 'locked')
          }}
        >
          {n.locked ? <I.lock size={13} /> : <I.unlock size={13} />}
        </button>
        <button
          type="button"
          aria-label={n.hidden ? 'Show' : 'Hide'}
          className="grid size-6 place-items-center rounded-[5px] text-ink-3 hover:text-ink"
          onClick={(e) => {
            e.stopPropagation()
            setFlag(n.id, 'hidden')
          }}
        >
          {n.hidden ? <I.eyeOff size={13} /> : <I.eye size={13} />}
        </button>
      </span>
    </div>
  )
})

export function Layers({ query }: { query: string }) {
  // The whole node map only while searching (names); otherwise rows follow the tree alone, so a
  // stream of style and text edits re-renders just the rows whose layers changed.
  const searching = query.trim().length > 0
  const nodes = useDoc((s) => (searching ? s.nodes : NO_NODES))
  const children = useDoc((s) => s.children)
  const { open, closed, toggle, reveal } = useLayersUi()
  const selected = useSel((s) => s.ids)
  const hover = useSel((s) => s.hover)
  const scroller = useRef<HTMLDivElement>(null)
  const [scroll, setScroll] = useState({ top: 0, height: 600 })
  const [renaming, setRenaming] = useState<string | null>(null)

  const rows = useMemo(() => {
    const q = query.trim().toLowerCase()
    let keep: Set<string> | null = null
    if (q) {
      keep = new Set()
      for (const n of nodes.values()) {
        if (layerName(n).toLowerCase().includes(q)) {
          keep.add(n.id)
          for (const a of ancestors(nodes, n.id)) keep.add(a)
        }
      }
    }
    const out: Row[] = []
    const walk = (parent: string, depth: number) => {
      for (const id of children.get(parent) ?? []) {
        if (keep && !keep.has(id)) continue
        const kids = children.get(id) ?? []
        const isOpen = keep ? true : closed.has(id) ? false : open.has(id) || parent === ''
        out.push({ id, depth, hasKids: kids.length > 0, isOpen })
        if (isOpen && kids.length) walk(id, depth + 1)
      }
    }
    walk('', 0)
    return out
  }, [nodes, children, open, closed, query])

  // Canvas selection reveals its rows.
  useEffect(() => {
    if (!selected.length) return
    const all = useDoc.getState().nodes
    const need = selected.flatMap((id) => ancestors(all, id))
    if (need.some((a) => !open.has(a))) reveal(need)
  }, [selected, open, reveal])

  useEffect(() => {
    const first = selected[0]
    const el = scroller.current
    if (!first || !el) return
    const i = rows.findIndex((r) => r.id === first)
    if (i < 0) return
    const y = i * ROW
    if (y < el.scrollTop || y + ROW > el.scrollTop + el.clientHeight)
      el.scrollTop = Math.max(0, y - el.clientHeight / 3)
  }, [selected, rows])

  useEffect(() => {
    const el = scroller.current
    if (!el) return
    const ro = new ResizeObserver(() => setScroll((s) => ({ ...s, height: el.clientHeight })))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  const rowsRef = useRef(rows)
  rowsRef.current = rows
  const onRowClick = useCallback((e: React.MouseEvent, id: string) => {
    const sel = useSel.getState()
    const ui = useLayersUi.getState()
    const all = useDoc.getState().nodes
    const list = rowsRef.current
    if (e.shiftKey && ui.anchor) {
      const a = list.findIndex((r) => r.id === ui.anchor)
      const b = list.findIndex((r) => r.id === id)
      if (a >= 0 && b >= 0) {
        const parent = all.get(id)?.parent ?? null
        sel.set(
          list
            .slice(Math.min(a, b), Math.max(a, b) + 1)
            .map((r) => r.id)
            .filter((x) => (all.get(x)?.parent ?? null) === parent),
        )
        return
      }
    }
    // The frame you were in, before this pick.
    const was = sel.ids[sel.ids.length - 1]
    const wasFrame = was ? frameOf(all, was) : null
    if (e.ctrlKey || e.metaKey) sel.toggle(id)
    else sel.set([id])
    useLayersUi.setState({ anchor: id })
    // A layer out of view is brought into it at once; a layer in another frame always is.
    if (useSel.getState().ids.includes(id)) revealLayer(id, wasFrame !== null && frameOf(all, id) !== wasFrame)
  }, [])

  const start = Math.max(0, Math.floor(scroll.top / ROW) - OVERSCAN)
  const end = Math.min(rows.length, Math.ceil((scroll.top + scroll.height) / ROW) + OVERSCAN)

  if (!rows.length) return null

  return (
    <div
      ref={scroller}
      role="tree"
      aria-label="Layers"
      aria-multiselectable
      className="layers min-h-0 flex-1 overflow-auto px-1.5"
      onScroll={(e) => setScroll({ top: e.currentTarget.scrollTop, height: e.currentTarget.clientHeight })}
    >
      <div className="relative" style={{ height: rows.length * ROW }}>
        {rows.slice(start, end).map((r, k) => (
          <LayerRow
            key={r.id}
            row={r}
            top={(start + k) * ROW}
            selected={selected.includes(r.id)}
            hovered={hover === r.id}
            renaming={renaming === r.id}
            onClick={onRowClick}
            setRenaming={setRenaming}
            toggle={toggle}
          />
        ))}
      </div>
    </div>
  )
}
