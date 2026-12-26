// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Editing aids drawn over the canvas (D-161):
 * - the text bar while a text is being edited: bold, italic, underline, strike, code, link and a
 *   colour from the project's tokens; the same marks have shortcuts inside the frame;
 * - padding and gap handles on a selected flex or grid container: drag a padding band or the gap
 *   between two children (Shift: all four sides), watch the value, release to write it.
 */

import { useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { styleOf } from '../doc/types'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { sendToFrame } from './FrameView'
import type { Rect } from './geometry'
import { useMeasure } from './measure'
import type { ToFrame } from './runtime'
import { rootOf, useSel, worldRect } from './selection'

type Format = Extract<ToFrame, { t: 'format' }>['cmd']

export function EditBars() {
  return (
    <>
      <TextBar />
      <SpacingHandles />
    </>
  )
}

function useScreen() {
  const { zoom, panX, panY } = useUi(useShallow((s) => ({ zoom: s.zoom, panX: s.panX, panY: s.panY })))
  return (r: Rect): Rect => ({ x: panX + r.x * zoom, y: panY + r.y * zoom, w: r.w * zoom, h: r.h * zoom })
}

function TextBar() {
  const editing = useSel((s) => s.editing)
  if (!editing) return null
  return <TextBarActive editing={editing} />
}

function TextBarActive({ editing }: { editing: string }) {
  useMeasure((s) => s.v)
  const toScreen = useScreen()
  const project = useDoc((s) => s.project?.id)
  const system = useSystem(project)
  const [link, setLink] = useState<string | null>(null)
  const frame = rootOf(useDoc.getState().nodes, editing)
  const r = worldRect(editing)
  if (!frame || !r) return null
  const s = toScreen(r)
  const send = (cmd: Format, value?: string) => sendToFrame(frame, { t: 'format', cmd, value })
  const keepFocus = (e: React.PointerEvent | React.MouseEvent) => e.preventDefault()
  const colours = [
    ...system.tokens.filter((t) => t.kind === 'color' && /^#|^rgb|^oklch|^hsl/.test(t.light)).slice(0, 8),
  ].map((t) => ({ name: t.name, value: t.light }))
  const btn = (cmd: Format, label: string, Icon: (typeof I)[keyof typeof I], keys?: string) => (
    <button
      type="button"
      aria-label={label}
      title={keys ? `${label} (${keys})` : label}
      onPointerDown={keepFocus}
      onMouseDown={keepFocus}
      onClick={() => send(cmd)}
      className="flex size-7 items-center justify-center rounded-control text-ink-2 hover:bg-[var(--hover)] hover:text-ink"
    >
      <Icon size={15} />
    </button>
  )
  return (
    <div
      role="toolbar"
      aria-label="Text"
      data-text-bar
      // The canvas would end the edit on a pointer down; the bar keeps it.
      onPointerDown={(e) => e.stopPropagation()}
      className="island pointer-events-auto absolute z-30 flex items-center gap-0.5 p-1"
      style={{ left: Math.max(8, s.x), top: Math.max(8, s.y - 46) }}
    >
      {btn('bold', 'Bold', I.bold, 'Ctrl B')}
      {btn('italic', 'Italic', I.italic, 'Ctrl I')}
      {btn('underline', 'Underline', I.underline, 'Ctrl U')}
      {btn('strike', 'Strikethrough', I.strike, 'Ctrl Shift X')}
      {btn('code', 'Code', I.code, 'Ctrl E')}
      <span className="mx-0.5 h-4 w-px bg-[var(--hairline)]" />
      {link === null ? (
        <button
          type="button"
          aria-label="Link"
          title="Link"
          onPointerDown={(e) => {
            // The input takes focus: the frame holds the edit and the selection meanwhile.
            sendToFrame(frame, { t: 'keep' })
            e.preventDefault()
          }}
          onClick={() => setLink('')}
          className="flex size-7 items-center justify-center rounded-control text-ink-2 hover:bg-[var(--hover)] hover:text-ink"
        >
          <I.link size={15} />
        </button>
      ) : (
        <form
          className="flex items-center"
          onSubmit={(e) => {
            e.preventDefault()
            const v = link.trim()
            send(v ? 'link' : 'unlink', v ? (/^[a-z]+:|^[#/]/i.test(v) ? v : `https://${v}`) : undefined)
            setLink(null)
          }}
        >
          <input
            // biome-ignore lint/a11y/noAutofocus: the link field opens on purpose
            autoFocus
            aria-label="Link address"
            placeholder="Address, or empty to remove"
            value={link}
            onChange={(e) => setLink(e.target.value)}
            onKeyDown={(e) => e.key === 'Escape' && setLink(null)}
            className="h-7 w-48 rounded-control bg-surface-2 px-2 text-[12px] text-ink outline-none shadow-[inset_0_0_0_1px_var(--hairline)]"
          />
        </form>
      )}
      {colours.length > 0 && <span className="mx-0.5 h-4 w-px bg-[var(--hairline)]" />}
      {colours.map((c) => (
        <button
          key={c.name}
          type="button"
          aria-label={`Colour ${c.name}`}
          title={c.name}
          onPointerDown={keepFocus}
          onMouseDown={keepFocus}
          onClick={() => send('color', c.value)}
          className="flex size-7 items-center justify-center rounded-control hover:bg-[var(--hover)]"
        >
          <span
            className="size-3.5 rounded-full shadow-[inset_0_0_0_1px_var(--hairline)]"
            style={{ background: c.value }}
          />
        </button>
      ))}
    </div>
  )
}

const px = (v: string | undefined) => {
  const n = Number.parseFloat(v ?? '')
  return Number.isFinite(n) ? n : 0
}

type Side = 'top' | 'right' | 'bottom' | 'left'
type Drag =
  | { kind: 'pad'; side: Side; all: boolean; x: number; y: number; start: number[] }
  | { kind: 'gap'; x: number; y: number; start: number; row: boolean }

function SpacingHandles() {
  const id = useSel((s) => (s.ids.length === 1 && !s.editing ? (s.ids[0] ?? null) : null))
  const picking = useUi((s) => s.tool === 'move' || s.tool === 'design')
  if (!picking || !id) return null
  return <SpacingHandlesActive id={id} />
}

function SpacingHandlesActive({ id }: { id: string }) {
  const nodes = useDoc((s) => s.nodes)
  const children = useDoc((s) => s.children)
  const computedAll = useMeasure((s) => s.computed)
  useMeasure((s) => s.v)
  const zoom = useUi((s) => s.zoom)
  // A live frame (D-158) takes the pointer: no handles over it, as in the overlay.
  const liveFrame = useUi((s) => s.liveFrame)
  const toScreen = useScreen()
  const drag = useRef<Drag | null>(null)
  const [value, setValue] = useState<{ text: string; x: number; y: number } | null>(null)
  const [draft, setDraft] = useState<{ pad?: number[]; gap?: number } | null>(null)

  const n = nodes.get(id)
  // With a drawing tool on, a press means drawing: nothing of the selection takes it (D-255).
  if (!n || n.locked || (n.kind !== 'el' && n.kind !== 'frame')) return null
  const declared = styleOf(n)
  const computed = computedAll.get(id) ?? {}
  const display = declared.display ?? computed.display ?? ''
  if (!display.includes('flex') && !display.includes('grid')) return null
  const r = worldRect(id)
  const frame = rootOf(nodes, id)
  if (!r || !frame || frame === liveFrame || r.w * zoom < 48 || r.h * zoom < 32) return null

  const pad = draft?.pad ?? [
    px(computed['padding-top']),
    px(computed['padding-right']),
    px(computed['padding-bottom']),
    px(computed['padding-left']),
  ]
  const [pt = 0, pr = 0, pb = 0, pl = 0] = pad
  const gap = draft?.gap ?? px(computed['row-gap'] ?? computed['column-gap'])
  const row =
    display.includes('flex') &&
    !(declared['flex-direction'] ?? computed['flex-direction'] ?? 'row').startsWith('column')
  const kids = (children.get(id) ?? []).map((k) => worldRect(k)).filter((k): k is Rect => !!k)

  const preview = (style: [string, string][]) => sendToFrame(frame, { t: 'preview', id, style })
  const commit = (styles: Record<string, string | null>) =>
    void useDoc
      .getState()
      .ops(frame, [{ op: 'set_styles', id, styles }])
      .then((ok) => !ok && sendToFrame(frame, { t: 'preview', id, style: null }))
  const padValue = (p: number[]) => p.map((v) => `${Math.round(v)}px`).join(' ')

  const down = (d: Drag) => (e: React.PointerEvent) => {
    if (e.button !== 0) return
    e.stopPropagation()
    e.preventDefault()
    e.currentTarget.setPointerCapture(e.pointerId)
    drag.current = d
  }
  const move = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d) return
    if (d.kind === 'pad') {
      const delta = d.side === 'top' || d.side === 'bottom' ? e.clientY - d.y : e.clientX - d.x
      const sign = d.side === 'top' || d.side === 'left' ? 1 : -1
      const i = ['top', 'right', 'bottom', 'left'].indexOf(d.side)
      const v = Math.max(0, Math.round((d.start[i] ?? 0) + (sign * delta) / zoom))
      const next = d.all ? [v, v, v, v] : d.start.map((s, j) => (j === i ? v : s))
      setDraft({ pad: next })
      preview([['padding', padValue(next)]])
      setValue({ text: d.all ? `Padding ${v}` : `Padding ${d.side} ${v}`, x: e.clientX, y: e.clientY })
    } else {
      const delta = d.row ? e.clientX - d.x : e.clientY - d.y
      const v = Math.max(0, Math.round(d.start + delta / zoom))
      setDraft({ gap: v })
      preview([['gap', `${v}px`]])
      setValue({ text: `Gap ${v}`, x: e.clientX, y: e.clientY })
    }
  }
  const up = () => {
    const d = drag.current
    drag.current = null
    setValue(null)
    if (!d || !draft) return setDraft(null)
    if (d.kind === 'pad' && draft.pad)
      commit({
        padding: padValue(draft.pad),
        'padding-top': null,
        'padding-right': null,
        'padding-bottom': null,
        'padding-left': null,
      })
    if (d.kind === 'gap' && draft.gap !== undefined)
      commit({ gap: `${draft.gap}px`, 'row-gap': null, 'column-gap': null })
    setDraft(null)
  }

  const band = (side: Side): Rect =>
    side === 'top'
      ? { x: r.x, y: r.y, w: r.w, h: pt }
      : side === 'bottom'
        ? { x: r.x, y: r.y + r.h - pb, w: r.w, h: pb }
        : side === 'left'
          ? { x: r.x, y: r.y, w: pl, h: r.h }
          : { x: r.x + r.w - pr, y: r.y, w: pr, h: r.h }
  const sides: Side[] = ['top', 'right', 'bottom', 'left']
  const gaps: Rect[] = []
  for (let i = 0; i + 1 < kids.length && display.includes('flex'); i++) {
    const a = kids[i] as Rect
    const b = kids[i + 1] as Rect
    if (row && b.x >= a.x + a.w - 0.5) gaps.push({ x: a.x + a.w, y: r.y + pt, w: b.x - (a.x + a.w), h: r.h - pt - pb })
    else if (!row && b.y >= a.y + a.h - 0.5)
      gaps.push({ x: r.x + pl, y: a.y + a.h, w: r.w - pl - pr, h: b.y - (a.y + a.h) })
  }

  // The band being dragged stays shown; the rest appear only while their handle is hovered.
  const d = drag.current
  const active = draft && d ? (d.kind === 'gap' ? 'gap' : d.all ? 'all' : d.side) : null

  return (
    <div className="pointer-events-none absolute inset-0" data-spacing-handles>
      {sides.map((side) => {
        const b = toScreen(band(side))
        const vertical = side === 'left' || side === 'right'
        const i = sides.indexOf(side)
        // The handle sits in the band's middle (on the edge when there is no padding).
        const cx = vertical ? b.x + b.w / 2 : b.x + b.w / 2
        const cy = vertical ? b.y + b.h / 2 : b.y + b.h / 2
        return (
          <div key={side} className="spacing-zone" data-active={active === side || active === 'all'}>
            {(pad[i] ?? 0) > 0 && (
              <div className="spacing-band absolute" style={{ left: b.x, top: b.y, width: b.w, height: b.h }} />
            )}
            <div
              role="slider"
              aria-label={`Padding ${side}`}
              aria-valuenow={Math.round(pad[i] ?? 0)}
              tabIndex={-1}
              className="spacing-handle pointer-events-auto absolute"
              style={{
                left: cx - (vertical ? 2 : 8),
                top: cy - (vertical ? 8 : 2),
                width: vertical ? 4 : 16,
                height: vertical ? 16 : 4,
                cursor: vertical ? 'ew-resize' : 'ns-resize',
              }}
              onPointerDown={(e) =>
                down({ kind: 'pad', side, all: e.shiftKey, x: e.clientX, y: e.clientY, start: pad })(e)
              }
              onPointerMove={move}
              onPointerUp={up}
            />
          </div>
        )
      })}
      {gaps.map((g, i) => {
        const b = toScreen(g)
        return (
          // biome-ignore lint/suspicious/noArrayIndexKey: gaps are positional
          <div key={i} className="spacing-zone" data-active={active === 'gap'}>
            <div className="spacing-band absolute" style={{ left: b.x, top: b.y, width: b.w, height: b.h }} />
            <div
              role="slider"
              aria-label="Gap"
              aria-valuenow={Math.round(gap)}
              tabIndex={-1}
              className="spacing-handle pointer-events-auto absolute"
              style={{
                left: b.x + b.w / 2 - (row ? 2 : 8),
                top: b.y + b.h / 2 - (row ? 8 : 2),
                width: row ? 4 : 16,
                height: row ? 16 : 4,
                cursor: row ? 'ew-resize' : 'ns-resize',
              }}
              onPointerDown={(e) => down({ kind: 'gap', x: e.clientX, y: e.clientY, start: gap, row })(e)}
              onPointerMove={move}
              onPointerUp={up}
            />
          </div>
        )
      })}
      {value && (
        <div className="size-badge fixed" style={{ left: value.x + 14, top: value.y + 14 }}>
          {value.text}
        </div>
      )}
    </div>
  )
}
