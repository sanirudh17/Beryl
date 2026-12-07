// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The agent dock: docked (right or bottom), floating, or a draggable bubble. Ctrl+J toggles it.
 * The model picker lists live models discovered from installed agents (ACP and native protocols)
 * with each agent's real SVG icon beside its model name.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { useEffect, useRef } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { type DockMessage, ensureAgentSessionListener, useAgentSession } from '../agents/session'
import { zoomToIds } from '../canvas/commands'
import { useGrab } from '../canvas/grab'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Tip } from '../ui/kit'
import type { Settings } from '../ui/theme'
import { type AgentInfo, AgentMark, type AgentModel, useAgents } from './agents'

type Dock = Settings['panels']['dock']

export function useDock() {
  const dock = useSettings((s) => s.settings.panels.dock)
  const update = useSettings((s) => s.update)
  const set = (patch: Partial<Dock>) =>
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, ...patch } } }))
  return { dock, set }
}

const SEP = '\u0000'
const encodeChoice = (agentId: string, modelId: string) => `${agentId}${SEP}${modelId}`

/** Choose the model (and its agent) from live ACP / CLI discovery: icon + model beside it only. */
function AgentPicker() {
  const { list, chosen, chosenModel, modelsByAgent, modelsLoading, load, loadModels, choose, chooseModel } = useAgents()
  const openSettings = useUi((s) => s.openSettings)
  useEffect(() => {
    if (!list) void load()
  }, [list, load])

  const installed = list?.filter((a) => a.path) ?? []
  const currentAgent = list?.find((a) => a.id === chosen) ?? installed[0]
  const currentModels = currentAgent ? (modelsByAgent[currentAgent.id] ?? []) : []
  const currentModel = currentModels.find((m) => m.id === chosenModel) ?? currentModels[0]

  const entries: { agent: AgentInfo; model: AgentModel }[] = []
  for (const agent of installed) {
    const models = modelsByAgent[agent.id] ?? []
    for (const model of models) {
      entries.push({ agent, model })
    }
  }
  const agentsWithoutModels = installed.filter((a) => (modelsByAgent[a.id] ?? []).length === 0)
  const radioValue =
    currentAgent && currentModel
      ? encodeChoice(currentAgent.id, currentModel.id)
      : currentAgent
        ? encodeChoice(currentAgent.id, '')
        : ''

  const triggerLabel = currentModel?.label ?? currentAgent?.name ?? 'Choose model'

  return (
    <Menu.Root
      onOpenChange={(open) => {
        if (open) {
          void load()
          void loadModels(false)
        }
      }}
    >
      <Menu.Trigger asChild>
        <button
          type="button"
          className="flex h-7 max-w-[200px] items-center gap-1.5 rounded-control px-2 text-[12.5px] font-medium text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
        >
          {currentAgent && <AgentMark id={currentAgent.id} size={15} bare />}
          <span className="truncate">{triggerLabel}</span>
          <I.chevronDown size={13} className="shrink-0 text-ink-3" />
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content
          side="top"
          align="end"
          sideOffset={8}
          className="pop glass-pop z-50 max-h-80 w-64 overflow-y-auto p-1.5"
        >
          {installed.length === 0 ? (
            <div className="px-2 py-2">
              <p className="text-[12px] text-ink-3">No coding agents detected yet.</p>
              <Menu.Item className="menu-row mt-1.5" onSelect={() => openSettings('agents')}>
                <I.settings size={15} className="text-ink-2" />
                <span className="flex-1">Agent settings</span>
              </Menu.Item>
            </div>
          ) : (
            <Menu.RadioGroup
              value={radioValue}
              onValueChange={(val) => {
                const idx = val.indexOf(SEP)
                if (idx < 0) return
                const agentId = val.slice(0, idx)
                const modelId = val.slice(idx + 1)
                if (modelId) chooseModel(agentId, modelId)
                else choose(agentId)
              }}
            >
              {entries.map(({ agent, model }) => (
                <Menu.RadioItem
                  key={`${agent.id}:${model.id}`}
                  value={encodeChoice(agent.id, model.id)}
                  className="menu-row"
                >
                  <AgentMark id={agent.id} size={16} bare />
                  <span className="min-w-0 flex-1 truncate">{model.label}</span>
                  <Menu.ItemIndicator>
                    <I.check size={14} className="text-accent" />
                  </Menu.ItemIndicator>
                </Menu.RadioItem>
              ))}
              {modelsLoading && entries.length === 0 && (
                <div className="flex h-8 items-center gap-2 px-2 text-[12px] text-ink-3">
                  <span>Detecting models…</span>
                </div>
              )}
              {!modelsLoading &&
                agentsWithoutModels.map((agent) => (
                  <Menu.RadioItem key={agent.id} value={encodeChoice(agent.id, '')} className="menu-row">
                    <AgentMark id={agent.id} size={16} bare />
                    <span className="min-w-0 flex-1 truncate">{agent.name}</span>
                    <Menu.ItemIndicator>
                      <I.check size={14} className="text-accent" />
                    </Menu.ItemIndicator>
                  </Menu.RadioItem>
                ))}
            </Menu.RadioGroup>
          )}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

/** The composer, after Zeron and Synara: one calm field, grabbed chips, the model picker and a live send/stop disc. */
function Composer() {
  const { draft, setDraft } = useUi(useShallow((s) => ({ draft: s.draft, setDraft: s.setDraft })))
  const { chips, remove } = useGrab(useShallow((s) => ({ chips: s.chips, remove: s.remove })))
  const { list, chosen, chosenModel, modelsByAgent } = useAgents()
  const { activeTurnId, send, cancel } = useAgentSession(
    useShallow((s) => ({ activeTurnId: s.activeTurnId, send: s.send, cancel: s.cancel })),
  )
  const input = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    if (draft || chips.length > 0) input.current?.focus()
  }, [draft, chips.length])

  const installed = list?.filter((a) => a.path) ?? []
  const currentAgent = list?.find((a) => a.id === chosen && a.path) ?? installed[0]
  const currentModels = currentAgent ? (modelsByAgent[currentAgent.id] ?? []) : []
  const currentModel = currentModels.find((m) => m.id === chosenModel) ?? currentModels[0]
  const canSend = !activeTurnId && !!currentAgent && draft.trim().length > 0

  const submit = () => {
    if (!canSend || !currentAgent) return
    const prompt = draft
    setDraft('')
    void send(prompt, currentAgent.id, currentModel?.id ?? null, currentModel?.label ?? currentAgent.name)
  }

  return (
    <div className="composer agent-composer rounded-[16px]">
      {chips.length > 0 && (
        <div className="flex flex-wrap gap-1.5 px-3 pt-2.5">
          {chips.map((c) => (
            <span
              key={c.id}
              className="inline-flex max-w-full items-center gap-1 rounded-[7px] bg-surface-2 py-0.5 pr-1 pl-2 text-[11px] text-ink-2 shadow-[inset_0_0_0_1px_var(--hairline)]"
              title={c.path}
            >
              <button
                type="button"
                onClick={() => useSel.getState().set([c.id])}
                className="flex min-w-0 items-center gap-1 text-left hover:text-ink"
              >
                <span className="font-mono text-[10px] text-accent">#{c.id.slice(0, 6)}</span>
                <span className="max-w-[140px] truncate font-medium">{c.name}</span>
              </button>
              <button
                type="button"
                aria-label={`Remove ${c.name}`}
                onClick={() => remove(c.id)}
                className="flex size-4 items-center justify-center rounded-[4px] text-ink-3 hover:bg-[var(--hover)] hover:text-ink"
              >
                <I.close size={10} />
              </button>
            </span>
          ))}
        </div>
      )}
      <textarea
        ref={input}
        rows={2}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault()
            submit()
          }
        }}
        aria-label="Message the agent"
        placeholder={currentAgent ? 'Design anything…' : 'Install or connect an agent to start'}
        className="block max-h-40 min-h-14 w-full resize-none bg-transparent px-3.5 pt-3 text-[13.5px] leading-5 text-ink outline-none placeholder:text-ink-3"
      />
      <div className="flex items-center gap-1 px-2 pt-1 pb-2">
        <div className="flex-1" />
        <AgentPicker />
        {activeTurnId ? (
          <Tip label="Stop agent">
            <button
              type="button"
              aria-label="Stop agent"
              onClick={() => void cancel()}
              className="btn-ink flex size-7 items-center justify-center rounded-full"
            >
              <span className="size-2.5 rounded-[2px] bg-current" aria-hidden />
            </button>
          </Tip>
        ) : (
          <Tip label={currentAgent ? 'Send (Enter)' : 'No installed agent'}>
            <button
              type="button"
              aria-label="Send message"
              disabled={!canSend}
              onClick={submit}
              className={cx(
                'flex size-7 items-center justify-center rounded-full transition-opacity motion',
                canSend ? 'btn-ink' : 'send-disc opacity-45',
              )}
            >
              <I.send size={15} strokeWidth={2} />
            </button>
          </Tip>
        )}
      </div>
    </div>
  )
}

function selectIdFromSummary(summary: string) {
  const m = summary.match(/(?:id|frame|parent)=([A-Za-z0-9_-]{6,})/)
  const id = m?.[1]
  if (id && useDoc.getState().nodes.has(id)) {
    useSel.getState().set([id])
    zoomToIds([id])
  }
}

function MessageRow({ msg }: { msg: DockMessage }) {
  const signIn = useAgentSession((s) => s.signIn)
  if (msg.role === 'user') {
    return (
      <div className="flex flex-col items-end gap-1">
        {msg.chips && msg.chips.length > 0 && (
          <div className="flex flex-wrap justify-end gap-1">
            {msg.chips.map((c) => (
              <span
                key={c.id}
                className="rounded-[6px] bg-surface-2 px-1.5 py-0.5 font-mono text-[10px] text-ink-3 shadow-[inset_0_0_0_1px_var(--hairline)]"
              >
                #{c.id.slice(0, 6)} {c.name}
              </span>
            ))}
          </div>
        )}
        <div className="max-w-[90%] rounded-[13px] bg-surface-2 px-3 py-2 text-[12.5px] leading-[18px] whitespace-pre-wrap text-ink shadow-[inset_0_0_0_1px_var(--hairline)]">
          {msg.text}
        </div>
      </div>
    )
  }

  const needsLogin = !!msg.error && /auth|login|sign in|unauthorized|credential/i.test(msg.error)

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center gap-1.5 text-[11.5px] text-ink-3">
        {msg.agentId && <AgentMark id={msg.agentId} size={14} bare />}
        <span className="font-medium text-ink-2">{msg.modelLabel ?? 'Agent'}</span>
        {msg.statusLine && <span className="truncate text-ink-3">· {msg.statusLine}</span>}
      </div>

      {msg.thought && (
        <details className="rounded-[8px] bg-surface-2 px-2.5 py-1.5 text-[11.5px] text-ink-3 shadow-[inset_0_0_0_1px_var(--hairline)]">
          <summary className="cursor-pointer font-medium text-ink-2 select-none">Thinking</summary>
          <p className="mt-1.5 leading-4 whitespace-pre-wrap text-ink-3">{msg.thought}</p>
        </details>
      )}

      {msg.tools.length > 0 && (
        <div className="flex flex-col gap-1">
          {msg.tools.map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => selectIdFromSummary(t.summary)}
              className="flex items-center gap-1.5 rounded-[7px] bg-surface-2 px-2 py-1 text-left text-[11.5px] text-ink-2 shadow-[inset_0_0_0_1px_var(--hairline)] transition-colors motion hover:text-ink"
            >
              <span
                className={cx(
                  'size-1.5 shrink-0 rounded-full',
                  t.state === 'running' ? 'bg-accent' : t.state === 'ok' ? 'bg-emerald-500' : 'bg-red-500',
                )}
                aria-hidden
              />
              <span className="font-mono text-[11px] font-medium text-ink">{t.name}</span>
              {t.summary && <span className="min-w-0 flex-1 truncate text-ink-3">{t.summary}</span>}
            </button>
          ))}
        </div>
      )}

      {msg.text && <div className="text-[12.5px] leading-[19px] whitespace-pre-wrap text-ink">{msg.text}</div>}

      {msg.state === 'cancelled' && <p className="text-[11.5px] text-ink-3">Stopped.</p>}

      {msg.error && (
        <div className="rounded-[9px] bg-surface-2 p-2.5 text-[12px] leading-4 text-ink-2 shadow-[inset_0_0_0_1px_var(--hairline)]">
          <p className="break-words whitespace-pre-wrap">{msg.error}</p>
          {needsLogin && msg.agentId && (
            <Button variant="secondary" size="sm" className="mt-2" onClick={() => void signIn(msg.agentId ?? 'claude')}>
              Open sign-in terminal
            </Button>
          )}
        </div>
      )}
    </div>
  )
}

function DockBody() {
  const openSettings = useUi((s) => s.openSettings)
  const { list, chosen, chosenModel, modelsByAgent, load } = useAgents()
  const messages = useAgentSession((s) => s.messages)
  const scroller = useRef<HTMLDivElement>(null)
  useEffect(() => {
    ensureAgentSessionListener()
    if (!list) void load()
  }, [list, load])
  // biome-ignore lint/correctness/useExhaustiveDependencies: scroll to bottom as streamed turns arrive
  useEffect(() => {
    const el = scroller.current
    if (el) el.scrollTop = el.scrollHeight
  }, [messages])

  const installed = list?.filter((a) => a.path) ?? []
  const current = installed.find((a) => a.id === chosen) ?? installed[0]
  const currentModel = current
    ? ((modelsByAgent[current.id] ?? []).find((m) => m.id === chosenModel) ?? modelsByAgent[current.id]?.[0])
    : null
  return (
    <>
      {messages.length > 0 ? (
        <div ref={scroller} className="flex min-h-0 flex-1 flex-col gap-3.5 overflow-auto px-3 py-2">
          {messages.map((m) => (
            <MessageRow key={m.id} msg={m} />
          ))}
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto p-6">
          {current ? (
            <div className="flex flex-col items-center gap-2 text-center">
              <AgentMark id={current.id} size={36} />
              <p className="t-body font-medium text-ink">{currentModel?.label ?? current.name}</p>
              <p className="t-secondary max-w-[26ch] text-ink-3">
                Ask to design a screen, grab a layer with Ctrl+Shift+G, or edit live over MCP.
              </p>
            </div>
          ) : (
            <Button variant="secondary" size="sm" icon={I.plug} onClick={() => openSettings('agents')}>
              Connect an agent
            </Button>
          )}
        </div>
      )}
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
  const { hasMessages, clear } = useAgentSession(
    useShallow((s) => ({ hasMessages: s.messages.length > 0, clear: s.clear })),
  )
  return (
    <div
      onPointerDown={onDrag}
      className={cx('flex h-11 shrink-0 items-center gap-0.5 pr-1.5 pl-3.5', onDrag && 'cursor-grab')}
    >
      <h2 className="t-panel-title flex-1 text-ink">Agent</h2>
      {hasMessages && <IconButton icon={I.plus} label="New chat" className="size-7" onClick={clear} />}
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
