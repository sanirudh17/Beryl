// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The agent dock: docked (right or bottom), floating, or a draggable bubble. Ctrl+J toggles it.
 * The picker lists the six supported agents and which are installed; sending starts with the
 * agent harness (step 6), so until then an agent connects from outside over MCP.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { useEffect, useRef } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Tip } from '../ui/kit'
import type { Settings } from '../ui/theme'
import { AgentMark, useAgents } from './agents'

type Dock = Settings['panels']['dock']

export function useDock() {
  const dock = useSettings((s) => s.settings.panels.dock)
  const update = useSettings((s) => s.update)
  const set = (patch: Partial<Dock>) =>
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, ...patch } } }))
  return { dock, set }
}

/** Choose which agent the composer talks to: the six supported agents, installed ones first. */
function AgentPicker() {
  const { list, chosen, load, choose } = useAgents()
  const openSettings = useUi((s) => s.openSettings)
  useEffect(() => {
    if (!list) void load()
  }, [list, load])
  const current = list?.find((a) => a.id === chosen)
  const sorted = list ? [...list].sort((a, b) => Number(!a.path) - Number(!b.path)) : []
  return (
    <Menu.Root onOpenChange={(open) => open && void load()}>
      <Menu.Trigger asChild>
        <button
          type="button"
          className="flex h-7 items-center gap-1.5 rounded-control px-2 text-[12.5px] font-medium text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
        >
          {current?.name ?? 'Choose agent'}
          <I.chevronDown size={13} className="text-ink-3" />
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content side="top" align="end" sideOffset={8} className="pop glass-pop z-50 w-72 p-1.5">
          <Menu.Label className="px-2 pt-1.5 pb-1 text-[11.5px] text-ink-3">Agents on this computer</Menu.Label>
          <Menu.RadioGroup value={chosen ?? ''} onValueChange={choose}>
            {sorted.map((a) => (
              <Menu.RadioItem key={a.id} value={a.id} disabled={!a.path} className="menu-row menu-row-tall">
                <AgentMark id={a.id} size={24} dim={!a.path} />
                <span className="min-w-0 flex-1">
                  <span className={cx('block text-[13px]', a.path ? 'text-ink' : 'text-ink-3')}>{a.name}</span>
                  <span className="block truncate font-mono text-[10.5px] text-ink-3">
                    {a.path ? a.command : 'Not installed'}
                  </span>
                </span>
                <Menu.ItemIndicator>
                  <I.check size={14} className="text-accent" />
                </Menu.ItemIndicator>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
          <Menu.Separator className="my-1 h-px bg-[var(--hairline)]" />
          <Menu.Item className="menu-row" onSelect={() => openSettings('agents')}>
            <I.settings size={16} className="text-ink-2" />
            <span className="flex-1">Agent settings</span>
          </Menu.Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

/** The composer, after Zeron and Synara: one calm field, the agent picker and a send disc inside it. */
function Composer() {
  const { draft, setDraft } = useUi(useShallow((s) => ({ draft: s.draft, setDraft: s.setDraft })))
  const input = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    if (draft) input.current?.focus()
  }, [draft])
  return (
    <div className="composer agent-composer rounded-[16px]">
      <textarea
        ref={input}
        rows={2}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        aria-label="Message the agent"
        placeholder="Design anything…"
        className="block max-h-40 min-h-14 w-full resize-none bg-transparent px-3.5 pt-3 text-[13.5px] leading-5 text-ink outline-none placeholder:text-ink-3"
      />
      <div className="flex items-center gap-1 px-2 pt-1 pb-2">
        <IconButton icon={I.plus} label="Attach images or files (with an agent)" disabled className="size-7" />
        <div className="flex-1" />
        <AgentPicker />
        <Tip label="Running agents inside Beryl comes next; connect one over MCP for now">
          <span className="send-disc flex size-7 items-center justify-center rounded-full" aria-hidden>
            <I.send size={15} strokeWidth={2} />
          </span>
        </Tip>
      </div>
    </div>
  )
}

function DockBody() {
  const openSettings = useUi((s) => s.openSettings)
  return (
    <>
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto p-6">
        <Button variant="secondary" size="sm" icon={I.plug} onClick={() => openSettings('agents')}>
          Connect an agent
        </Button>
      </div>
      <div className="px-2.5 pb-2.5">
        <Composer />
      </div>
    </>
  )
}

function LayoutMenu() {
  const { dock, set } = useDock()
  const row = 'menu-row'
  return (
    <Menu.Root>
      <Menu.Trigger asChild>
        <IconButton icon={I.more} label="Agent layout" className="size-7 data-[state=open]:bg-[var(--press)]" />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content align="end" sideOffset={6} className="pop glass-pop z-50 w-52 p-1.5">
          <Menu.Item className={row} onSelect={() => set({ mode: 'docked', side: 'right' })}>
            <I.dockRight size={16} className="text-ink-2" />
            <span className="flex-1">Dock on the right</span>
            {dock.mode === 'docked' && dock.side === 'right' && <I.check size={14} className="text-accent" />}
          </Menu.Item>
          <Menu.Item className={row} onSelect={() => set({ mode: 'docked', side: 'bottom' })}>
            <I.dockBottom size={16} className="text-ink-2" />
            <span className="flex-1">Dock at the bottom</span>
            {dock.mode === 'docked' && dock.side === 'bottom' && <I.check size={14} className="text-accent" />}
          </Menu.Item>
          <Menu.Item className={row} onSelect={() => set({ mode: 'floating' })}>
            <I.float size={16} className="text-ink-2" />
            <span className="flex-1">Float</span>
            {dock.mode === 'floating' && <I.check size={14} className="text-accent" />}
          </Menu.Item>
          <Menu.Item className={row} onSelect={() => set({ mode: 'bubble' })}>
            <I.collapse size={16} className="text-ink-2" />
            <span className="flex-1">Collapse to a bubble</span>
          </Menu.Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

function DockHeader({ onDrag }: { onDrag?: (e: React.PointerEvent) => void }) {
  const { set } = useDock()
  return (
    <div
      onPointerDown={onDrag}
      className={cx('flex h-11 shrink-0 items-center gap-0.5 pr-1.5 pl-3.5', onDrag && 'cursor-grab')}
    >
      <h2 className="t-panel-title flex-1 text-ink">Agent</h2>
      <LayoutMenu />
      <IconButton icon={I.close} label="Close" keys="Ctrl J" className="size-7" onClick={() => set({ open: false })} />
    </div>
  )
}

/** Drags a floating window or the bubble. */
function useDrag() {
  const { dock, set } = useDock()
  const origin = useRef<{ x: number; y: number; dx: number; dy: number } | null>(null)
  return (e: React.PointerEvent) => {
    if ((e.target as HTMLElement).closest('button:not([data-drag])')) return
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    origin.current = { x: e.clientX, y: e.clientY, dx: dock.x, dy: dock.y }
    const move = (ev: PointerEvent) => {
      const o = origin.current
      if (!o) return
      set({ x: Math.round(Math.max(0, o.dx + ev.clientX - o.x)), y: Math.round(Math.max(0, o.dy + ev.clientY - o.y)) })
    }
    const up = () => {
      origin.current = null
      el.removeEventListener('pointermove', move)
      el.removeEventListener('pointerup', up)
    }
    el.addEventListener('pointermove', move)
    el.addEventListener('pointerup', up)
  }
}

/** The docked dock, laid out as a column (right) or a row (bottom) by the shell. */
export function DockedDock() {
  const { dock } = useDock()
  return (
    <section
      aria-label="Agent"
      data-docked={dock.side === 'right' ? '' : undefined}
      className="island flex flex-col overflow-hidden"
      style={dock.side === 'right' ? { width: dock.width } : { height: dock.height }}
    >
      <DockHeader />
      <DockBody />
    </section>
  )
}

/** The floating dock and the bubble, positioned over the canvas. */
export function FloatingDock() {
  const { dock, set } = useDock()
  const drag = useDrag()
  if (dock.mode === 'bubble') {
    return (
      <button
        type="button"
        data-drag
        aria-label="Open agent"
        onPointerDown={drag}
        onDoubleClick={() => set({ mode: 'docked', open: true })}
        onClick={() => set({ mode: 'floating', open: true })}
        className="btn-ink absolute z-30 flex size-12 items-center justify-center rounded-full"
        style={{ left: dock.x, top: dock.y }}
      >
        <I.agent size={20} />
      </button>
    )
  }
  return (
    <section
      aria-label="Agent"
      className="pop glass-pop absolute z-30 flex flex-col overflow-hidden rounded-island"
      style={{ left: dock.x, top: dock.y, width: dock.width, height: 480 }}
    >
      <DockHeader onDrag={drag} />
      <DockBody />
    </section>
  )
}
