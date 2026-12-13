// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Dials (D-163): a frame's panel of live controls, written by an agent (`add_dials`) so the user
 * tunes values by hand instead of answering questions. Ctrl+Shift+; opens it for the selected
 * frame. Every change is an ordinary style write (undoable); Reset puts back the values the panel
 * opened with, Keep closes it, Remove deletes the panel.
 */

import { useEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { commands, type Dial } from '../bindings'
import { useSystem } from '../design/system'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { onHome } from '../state/workspace'
import { I } from '../ui/icons'
import { Button, IconButton } from '../ui/kit'
import { rootOf, useSel } from './selection'

export const useDials = create<{ open: boolean; toggle: () => void; close: () => void }>((set) => ({
  open: false,
  toggle: () => set((s) => ({ open: !s.open })),
  close: () => set({ open: false }),
}))

const dialValue = (d: Dial): string => {
  const n = useDoc.getState().nodes.get(d.node)
  return n?.style.find(([k]) => k === d.prop)?.[1] ?? ''
}

export function DialsPanel() {
  const open = useDials((s) => s.open)
  const project = useDoc((s) => s.project?.id)
  const sys = useSystem(project)
  const ids = useSel((s) => s.ids)
  const nodes = useDoc((s) => s.nodes)
  const selFrame = ids[0] ? rootOf(nodes, ids[0]) : null
  const panel = sys.dials.find((d) => d.frame === selFrame) ?? (ids.length ? undefined : sys.dials[0])
  const start = useRef<Map<number, string>>(new Map())
  const [, bump] = useState(0)

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (onHome()) return
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && (e.code === 'Semicolon' || e.key === ':' || e.key === ';')) {
        e.preventDefault()
        useDials.getState().toggle()
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])

  // Remember the values the panel opened with, for Reset.
  useEffect(() => {
    if (!open || !panel) return
    start.current = new Map(panel.dials.map((d, i) => [i, dialValue(d)]))
  }, [open, panel])

  if (!open) return null
  const write = (d: Dial, v: string | null) => {
    if (!panel) return
    void useDoc.getState().ops(panel.frame, [{ op: 'set_styles', id: d.node, styles: { [d.prop]: v } }])
    bump((x) => x + 1)
  }
  const frameName = panel ? (nodes.get(panel.frame)?.name ?? 'Frame') : null

  return (
    <div
      role="dialog"
      aria-label="Dials"
      data-dials
      className="absolute right-4 bottom-4 z-40 w-[260px] rounded-[12px] bg-surface p-3 text-[12px] text-ink shadow-[0_0_0_1px_var(--hairline),0_12px_40px_rgb(0_0_0/0.18)]"
      onPointerDown={(e) => e.stopPropagation()}
    >
      <div className="mb-2 flex items-center gap-2">
        <I.dials size={14} />
        <span className="min-w-0 flex-1 truncate font-medium">{frameName ? `Dials · ${frameName}` : 'Dials'}</span>
        <IconButton icon={I.close} label="Close dials" onClick={() => useDials.getState().close()} />
      </div>
      {!panel ? (
        <p className="text-ink-3 leading-[18px]">
          No dials on this frame. Ask an agent to add dials for values you want to tune.
        </p>
      ) : (
        <>
          <div className="space-y-2.5">
            {panel.dials.map((d) => (
              <DialRow
                key={`${d.node}:${d.prop}:${d.label}`}
                dial={d}
                value={dialValue(d)}
                onChange={(v) => write(d, v)}
              />
            ))}
          </div>
          <div className="mt-3 flex gap-1.5">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                for (const [i, d] of panel.dials.entries()) write(d, start.current.get(i) || null)
              }}
            >
              Reset
            </Button>
            {inTauri && project && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  void commands.dialsRemove(project, panel.frame).then(() => useDials.getState().close())
                }}
              >
                Remove
              </Button>
            )}
            <span className="flex-1" />
            <Button size="sm" variant="accent" onClick={() => useDials.getState().close()}>
              Keep
            </Button>
          </div>
        </>
      )}
    </div>
  )
}

function DialRow({ dial: d, value, onChange }: { dial: Dial; value: string; onChange: (v: string) => void }) {
  const label = <span className="block pb-1 text-ink-2">{d.label}</span>
  if (d.kind === 'slider') {
    const num = Number.parseFloat(value)
    const v = Number.isFinite(num) ? num : (d.min ?? 0)
    return (
      <label className="block">
        <span className="flex justify-between pb-1 text-ink-2">
          {d.label}
          <span className="tabular-nums text-ink-3">
            {v}
            {d.unit}
          </span>
        </span>
        <input
          type="range"
          aria-label={d.label}
          className="w-full accent-[var(--selection)]"
          min={d.min ?? 0}
          max={d.max ?? 100}
          step={d.step ?? 1}
          value={v}
          onChange={(e) => onChange(`${e.currentTarget.value}${d.unit}`)}
        />
      </label>
    )
  }
  if (d.kind === 'color') {
    return (
      <label className="flex items-center justify-between">
        {label}
        <input
          type="color"
          aria-label={d.label}
          className="h-6 w-10 cursor-pointer rounded-[4px] border-0 bg-transparent"
          value={/^#[0-9a-f]{6}$/i.test(value) ? value : '#000000'}
          onChange={(e) => onChange(e.currentTarget.value)}
        />
      </label>
    )
  }
  if (d.kind === 'toggle') {
    const on = value === (d.options ?? [])[1]
    return (
      <label className="flex items-center justify-between">
        {label}
        <input
          type="checkbox"
          aria-label={d.label}
          checked={on}
          onChange={(e) => onChange((e.currentTarget.checked ? (d.options ?? [])[1] : (d.options ?? [])[0]) ?? '')}
        />
      </label>
    )
  }
  return (
    <label className="block">
      {label}
      <select
        aria-label={d.label}
        className="h-7 w-full rounded-control bg-surface-2 px-1.5 shadow-[inset_0_0_0_1px_var(--hairline)]"
        value={value}
        onChange={(e) => onChange(e.currentTarget.value)}
      >
        {(d.options ?? []).map((o) => (
          <option key={o} value={o}>
            {o}
          </option>
        ))}
      </select>
    </label>
  )
}
