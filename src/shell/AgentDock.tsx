// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The agent dock: docked (right or bottom), floating, or a draggable bubble. Ctrl+J toggles it.
 * Step 1 is the shell; agents connect in step 4. The composer already holds a draft, so a
 * request typed on the empty canvas is waiting here.
 */

import { useEffect, useRef } from 'react'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, cx, IconButton, IconTile } from '../ui/kit'
import type { Settings } from '../ui/theme'

type Dock = Settings['panels']['dock']

export function useDock() {
  const dock = useSettings((s) => s.settings.panels.dock)
  const update = useSettings((s) => s.update)
  const set = (patch: Partial<Dock>) =>
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, ...patch } } }))
  return { dock, set }
}

const AGENTS = ['Claude Code', 'Codex', 'Grok', 'Gemini CLI', 'OpenCode', 'Pi']

function DockBody() {
  const { draft, setDraft, openSettings } = useUi()
  const input = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    if (draft) input.current?.focus()
  }, [draft])
  return (
    <>
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-4 overflow-auto px-6 py-6 text-center">
        <IconTile icon={I.agent} size={40} />
        <div>
          <p className="t-panel-title text-ink">Design with your own agent</p>
          <p className="t-secondary mx-auto mt-1 max-w-[34ch] text-ink-2">
            Beryl works through the agents you already use and their sign-in. No API keys, ever.
          </p>
        </div>
        <div className="flex max-w-[300px] flex-wrap justify-center gap-1.5">
          {AGENTS.map((a) => (
            <span key={a} className="agent-chip t-secondary rounded-full px-2.5 py-1 text-ink-2">
              {a}
            </span>
          ))}
        </div>
        <Button variant="ink" size="sm" icon={I.plug} onClick={() => openSettings('agents')}>
          Connect an agent
        </Button>
      </div>
      <div className="p-2">
        <div className="composer rounded-card">
          <textarea
            ref={input}
            rows={2}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            aria-label="Message the agent"
            placeholder="Describe what to design…"
            className="t-body block w-full resize-none bg-transparent px-3 pt-2.5 text-ink outline-none placeholder:text-ink-3"
          />
          <div className="flex items-center justify-between px-1.5 pb-1.5">
            <span className="flex h-7 items-center gap-1.5 rounded-control px-2 text-[12px] text-ink-3">
              <span className="size-1.5 rounded-full bg-ink-3" aria-hidden />
              No agent connected
            </span>
            <IconButton icon={I.send} label="Connect an agent to send" disabled className="size-7" />
          </div>
        </div>
      </div>
    </>
  )
}

function DockHeader({ onDrag }: { onDrag?: (e: React.PointerEvent) => void }) {
  const { dock, set } = useDock()
  return (
    <div
      onPointerDown={onDrag}
      className={cx(
        'flex h-11 shrink-0 items-center gap-0.5 border-b border-hairline pr-1.5 pl-3',
        onDrag && 'cursor-grab',
      )}
    >
      <I.agent size={16} className="mr-1.5 text-ink-2" />
      <h2 className="t-panel-title flex-1 text-ink">Agent</h2>
      {dock.mode === 'docked' ? (
        <IconButton
          icon={dock.side === 'right' ? I.dockBottom : I.dockRight}
          label={dock.side === 'right' ? 'Dock at the bottom' : 'Dock on the right'}
          className="size-7"
          onClick={() => set({ side: dock.side === 'right' ? 'bottom' : 'right' })}
        />
      ) : (
        <IconButton icon={I.dockRight} label="Dock" className="size-7" onClick={() => set({ mode: 'docked' })} />
      )}
      {dock.mode !== 'floating' && (
        <IconButton icon={I.float} label="Float" className="size-7" onClick={() => set({ mode: 'floating' })} />
      )}
      <IconButton
        icon={I.collapse}
        label="Collapse to a bubble"
        className="size-7"
        onClick={() => set({ mode: 'bubble' })}
      />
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
