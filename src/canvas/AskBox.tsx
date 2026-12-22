// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Asking an agent where the work is (after Monocode and Prototyper):
 * - Ctrl+L opens a small "What should change?" box under the selection, with the installed agents
 *   in a menu (D-255; it used to sit under every selection). Esc, Ctrl+L again or another
 *   selection closes it; with nothing selected, Ctrl+L opens the agent panel. Enter sends the request with the selection (and anything pointed at) as mentions, and the
 *   agent's pill takes its place while it works
 * - Alt-click points: the layer joins the request, marked on the canvas; Alt-click it again to
 *   let it go
 * Only the box takes the pointer.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { useShallow } from 'zustand/react/shallow'
import { ensureAgentSessionListener, type Mention, useAgentSession } from '../agents/session'
import { useDoc } from '../doc/store'
import { AgentMark, outgoingFor, useAgents } from '../shell/agents'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { cx } from '../ui/kit'
import { viewport } from './commands'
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
  // The chat belongs to the project in view, whether or not the agent panel was ever open: a
  // request sent from the box is the one the panel shows.
  const project = useDoc((s) => s.project?.id ?? null)
  useEffect(() => {
    ensureAgentSessionListener()
    void useAgentSession.getState().setProject(project)
  }, [project])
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
  const input = useRef<HTMLTextAreaElement>(null)
  const box = useRef<HTMLDivElement>(null)
  const [h, setH] = useState(120)
  // The minimap's corner, in canvas px, while it shows.
  const [map, setMap] = useState<{ x: number; y: number } | null>(null)
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const seen = new ResizeObserver(() => {
      setH(el.offsetHeight)
      const m = document.querySelector('.minimap')?.getBoundingClientRect()
      const o = el.offsetParent?.getBoundingClientRect()
      setMap(m && o ? { x: m.left - o.left, y: m.top - o.top } : null)
    })
    seen.observe(el)
    return () => seen.disconnect()
  })
  // Under the selection's size label, and always whole on screen: a tall or half-hidden selection
  // brings the box up over its lower edge rather than off the canvas.
  const clampTo = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, Math.max(lo, hi)))
  const low = viewport.height - viewport.bottom - h - 16
  const spot = {
    left: clampTo(rect.x + rect.w / 2, viewport.left + 182, viewport.width - viewport.right - 182),
    top: clampTo(rect.y + rect.h + 38, viewport.top + 12, low),
  }
  // Beside the minimap when there is room, above it when there is not.
  if (map && spot.left + 170 > map.x - 12 && spot.top + h > map.y - 12) {
    if (map.x - 12 - 340 > viewport.left + 72) spot.left = map.x - 12 - 170
    else spot.top = Math.max(viewport.top + 12, map.y - 12 - h)
  }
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
    // The work shows where it happens: the panel opens on this chat by itself.
    openDock()
  }

  const model = outgoingFor(current.id)?.modelLabel
  const what = subjects.length === 1 ? subjects[0]?.name : `${subjects.length} layers`

  return (
    <div
      ref={box}
      role="dialog"
      aria-label="Ask an agent"
      data-ask-box
      className="ask-box pop glass-pop pointer-events-auto absolute w-[340px] -translate-x-1/2 rounded-[14px]! p-0!"
      style={spot}
      onPointerDown={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
    >
      {subjects.length > 0 && (
        <p className="flex items-center gap-1.5 px-3.5 pt-3 text-[11.5px] leading-4 text-ink-3">
          <I.design size={13} />
          <span className="min-w-0 truncate">{what}</span>
        </p>
      )}
      <textarea
        ref={input}
        rows={1}
        aria-label="What should change?"
        placeholder="What should change?"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation()
          if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault()
            submit()
          }
          const again = (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l'
          if (e.key === 'Escape' || again) {
            e.preventDefault()
            close()
          }
        }}
        className="block field-sizing-content max-h-[120px] min-h-[36px] w-full resize-none bg-transparent px-3.5 pt-2 pb-2 text-[13.5px] leading-5 text-ink outline-none [scrollbar-width:none] placeholder:text-ink-3"
      />
      <div className="flex items-center justify-between gap-2 px-2 pt-1 pb-2">
        <Menu.Root>
          <Menu.Trigger asChild>
            <button
              type="button"
              aria-label={`Agent: ${current.name}`}
              className="flex h-7 min-w-0 items-center gap-1.5 rounded-control px-1.5 text-[12px] font-medium text-ink-2 outline-none transition-colors motion hover:bg-[var(--hover)] hover:text-ink focus-visible:shadow-[inset_0_0_0_1px_var(--selection)] data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
            >
              <AgentMark id={current.id} size={15} bare />
              <span className="truncate">{current.name}</span>
              <I.chevronDown size={12} className="text-ink-3" />
            </button>
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Content
              align="start"
              sideOffset={6}
              collisionPadding={12}
              className="pop glass-pop z-50 min-w-[220px] p-1.5"
              onCloseAutoFocus={(e) => {
                e.preventDefault()
                input.current?.focus({ preventScroll: true })
              }}
            >
              <Menu.RadioGroup value={current.id} onValueChange={setAgent}>
                {installed.map((a) => {
                  const label = outgoingFor(a.id)?.modelLabel
                  return (
                    <Menu.RadioItem key={a.id} value={a.id} className="menu-row">
                      <AgentMark id={a.id} size={16} bare />
                      <span className="min-w-0 flex-1 truncate">{a.name}</span>
                      {label && label !== a.name && <span className="text-[11.5px] text-ink-3">{label}</span>}
                      <span className="grid w-3.5 place-items-center">
                        <Menu.ItemIndicator>
                          <I.check size={14} />
                        </Menu.ItemIndicator>
                      </span>
                    </Menu.RadioItem>
                  )
                })}
              </Menu.RadioGroup>
            </Menu.Content>
          </Menu.Portal>
        </Menu.Root>
        {model && model !== current.name && (
          <span className="min-w-0 flex-1 truncate text-[12px] text-ink-3">{model}</span>
        )}
        <button
          type="button"
          aria-label="Send"
          disabled={!text.trim()}
          onClick={submit}
          className={cx(
            'grid size-7 shrink-0 place-items-center rounded-full transition-opacity motion',
            text.trim() ? 'btn-ink' : 'send-disc opacity-45',
          )}
        >
          <I.send size={15} strokeWidth={2} />
        </button>
      </div>
    </div>
  )
}
