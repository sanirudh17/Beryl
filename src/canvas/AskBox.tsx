// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Asking an agent where the work is (after Monocode and Prototyper):
 * - Ctrl+L opens a small "What should change?" box under the selection, with the installed agents
 *   as chips (0.4.0; it used to sit under every selection). Esc, Ctrl+L again or another
 *   selection closes it; with nothing selected, Ctrl+L opens the agent panel. Enter sends the request with the selection (and anything pointed at) as mentions, and the
 *   agent's pill takes its place while it works
 * - Alt-click points: the layer joins the request, marked on the canvas; Alt-click it again to
 *   let it go
 * Only the box takes the pointer.
 */

import { useEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { useShallow } from 'zustand/react/shallow'
import { type Mention, useAgentSession } from '../agents/session'
import { useDoc } from '../doc/store'
import { AgentMark, outgoingFor, useAgents } from '../shell/agents'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { type Rect, union } from './geometry'
import { useMeasure } from './measure'
import { hitPath, useSel, worldRect } from './selection'

const nameOf = (id: string) => {
  const n = useDoc.getState().nodes.get(id)
  return n ? (n.name ?? n.tag) : null
}

/** The selection the box was opened for (its ids joined); null while it is closed. */
export const useAsk = create<{ at: string | null; set: (at: string | null) => void }>((set) => ({
  at: null,
  set: (at) => set({ at }),
}))

const openDock = () =>
  useSettings.getState().update((s) => ({
    ...s,
    panels: {
      ...s.panels,
      dock: {
        ...s.panels.dock,
        open: true,
        minimized: false,
        mode: s.panels.dock.mode === 'bubble' ? 'docked' : s.panels.dock.mode,
      },
    },
  }))

/** Ctrl+L on the canvas: the box under the selection, or the agent panel with nothing selected. */
export function toggleAsk() {
  const { ids } = useSel.getState()
  const s = useAsk.getState()
  if (!ids.length) return openDock()
  const key = ids.join(',')
  s.set(s.at === key ? null : key)
}

/** Alt-click at a world point: the layer under it joins the request, or leaves it. */
export function togglePoint(p: { x: number; y: number }) {
  const path = hitPath(p.x, p.y)
  const id = path[path.length - 1] as string | undefined
  if (!id) return
  const s = useAgentSession.getState()
  if (s.mentions.some((m) => m.id === id)) return s.unmention(id)
  const name = nameOf(id)
  if (name) s.mention({ id, name })
}

/** Which layers a request about the selection names: what was pointed at, then the selection. */
function subjects(selection: string[], pointed: Mention[]): Mention[] {
  const out = [...pointed]
  for (const id of selection.slice(0, 12)) {
    const name = nameOf(id)
    if (name && !out.some((m) => m.id === id)) out.push({ id, name })
  }
  return out
}

export function AskLayer() {
  const { zoom, panX, panY } = useUi(useShallow((s) => ({ zoom: s.zoom, panX: s.panX, panY: s.panY })))
  useMeasure((s) => s.v)
  const ids = useSel((s) => s.ids)
  const editing = useSel((s) => s.editing)
  const pointed = useAgentSession((s) => s.mentions)
  const working = useAgentSession((s) => !!s.threads[s.activeId]?.activeTurnId)
  const toScreen = (r: Rect): Rect => ({ x: panX + r.x * zoom, y: panY + r.y * zoom, w: r.w * zoom, h: r.h * zoom })

  const marks = pointed.map((m) => ({ m, r: worldRect(m.id) })).filter((x): x is { m: Mention; r: Rect } => !!x.r)
  const sel = union(ids.map((id) => worldRect(id)).filter((r): r is Rect => !!r))
  const key = ids.join(',')
  const at = useAsk((s) => s.at)
  // Another selection closes it for good: picking the first layer again does not bring it back.
  useEffect(() => {
    if (at !== null && at !== key) useAsk.getState().set(null)
  }, [at, key])
  const showBox = !!sel && at === key && !editing && !working

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {marks.map(({ m, r }, i) => {
        const s = toScreen(r)
        return (
          <div
            key={m.id}
            data-pointed={m.id}
            className="pointed-mark absolute rounded-[3px]"
            style={{ left: s.x, top: s.y, width: s.w, height: s.h }}
          >
            <span className="pointed-badge absolute -top-2.5 -left-2.5 grid size-5 place-items-center rounded-full text-[10px] font-semibold">
              {i + 1}
            </span>
          </div>
        )
      })}
      {showBox && sel && <AskBox key={key} rect={toScreen(sel)} subjects={subjects(ids, pointed)} />}
    </div>
  )
}

function AskBox({ rect, subjects }: { rect: Rect; subjects: Mention[] }) {
  const installed = useAgents(useShallow((s) => (s.list ?? []).filter((a) => a.path)))
  const chosen = useAgents((s) => s.chosen)
  const loaded = useAgents((s) => s.list !== null)
  // The list loads with the dock; the box may come first.
  useEffect(() => {
    if (!loaded) void useAgents.getState().load()
  }, [loaded])
  const [agent, setAgent] = useState<string | null>(chosen)
  const [text, setText] = useState('')
  const input = useRef<HTMLInputElement>(null)
  const close = () => useAsk.getState().set(null)
  const current = installed.find((a) => a.id === agent) ?? installed[0]
  // No agent on this computer: the panel says how to connect one.
  const none = loaded && !current
  useEffect(() => {
    if (!none) return
    useAsk.getState().set(null)
    openDock()
  }, [none])
  const ready = !!current
  useEffect(() => {
    if (ready) input.current?.focus({ preventScroll: true })
  }, [ready])
  if (!current) return null

  const submit = () => {
    const out = outgoingFor(current.id)
    if (!out || !text.trim()) return
    const s = useAgentSession.getState()
    for (const m of subjects) s.mention(m)
    const names = subjects.map((m) => `@${m.name}`).join(' ')
    void s.send({ ...out, text: names ? `${text.trim()}\n\n${names}` : text.trim() })
    close()
  }

  return (
    <div
      data-ask-box
      className="ask-box canvas-chip glass-pop pointer-events-auto absolute w-[300px] -translate-x-1/2 rounded-[12px] p-1.5 shadow-lg"
      style={{ left: rect.x + rect.w / 2, top: rect.y + rect.h + 10 }}
      onPointerDown={(e) => e.stopPropagation()}
    >
      {subjects.length > 0 && (
        <div className="truncate px-1.5 pb-1 text-[11px] text-ink-3">
          {subjects.length === 1 ? `In ${subjects[0]?.name}` : `${subjects.length} layers`}
        </div>
      )}
      <input
        ref={input}
        aria-label="What should change?"
        placeholder="What should change?"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation()
          if (e.key === 'Enter' && !e.nativeEvent.isComposing) submit()
          const again = (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l'
          if (e.key === 'Escape' || again) {
            e.preventDefault()
            close()
          }
        }}
        className="h-7 w-full bg-transparent px-1.5 text-[12.5px] text-ink outline-none placeholder:text-ink-3"
      />
      <div className="flex items-center gap-1 pt-1">
        {installed.slice(0, 6).map((a) => (
          <button
            key={a.id}
            type="button"
            aria-label={`Ask ${a.name}`}
            aria-pressed={a.id === current.id}
            title={a.name}
            onClick={() => setAgent(a.id)}
            className="ask-agent grid size-6 place-items-center rounded-full"
          >
            <AgentMark id={a.id} size={16} bare dim={a.id !== current.id} />
          </button>
        ))}
        <span className="ml-1 min-w-0 flex-1 truncate text-[11px] text-ink-3">{current.name}</span>
        <button
          type="button"
          aria-label="Send"
          disabled={!text.trim()}
          onClick={submit}
          className="grid size-6 place-items-center rounded-full bg-[var(--text)] text-[var(--surface)] disabled:opacity-30"
        >
          <I.send size={13} strokeWidth={2.2} />
        </button>
      </div>
    </div>
  )
}
