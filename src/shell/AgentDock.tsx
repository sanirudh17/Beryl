// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The agent dock: docked (right or bottom), floating, or a draggable bubble. Ctrl+J toggles it.
 * The model picker lists live models discovered from installed agents (ACP and native protocols)
 * with each agent's real SVG icon beside its model name.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Popover from '@radix-ui/react-popover'
import { useEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { useAgents as useBridge } from '../agents/bridge'
import { matchSlash } from '../agents/commands'
import {
  ACCESS_MODES,
  type AccessMode,
  ALWAYS_ID,
  type DockMessage,
  ensureAgentSessionListener,
  type PermissionRequest,
  prewarmAgent,
  useAgentSession,
  useThread,
} from '../agents/session'
import { zoomToIds } from '../canvas/commands'
import { useGrab } from '../canvas/grab'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { AgentBusy } from '../ui/AgentBusy'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Tip, useThumb } from '../ui/kit'
import type { Settings } from '../ui/theme'
import { AgentMark, type AgentModel, effortFor, protocolFor, useAgents } from './agents'
import {
  ChatMenu,
  ConnectionSwitch,
  matchLayers,
  PickChips,
  PlanList,
  QueueList,
  RoleMenu,
  type Suggestion,
  SuggestList,
  TurnCardView,
} from './DockParts'

type Dock = Settings['panels']['dock']

export function useDock() {
  const dock = useSettings((s) => s.settings.panels.dock)
  const update = useSettings((s) => s.update)
  const set = (patch: Partial<Dock>) =>
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, ...patch } } }))
  return { dock, set }
}

/**
 * Where the floating dock goes when it is put away (D-203). Minimize goes back to the bubble it
 * was opened from, else to the floating pill. Close closes the agent completely, bubble and all;
 * Ctrl+J brings the window back, and minimizing it then still returns to the bubble.
 */
export function awayFrom(dock: Dock, how: 'minimize' | 'close'): Partial<Dock> {
  if (how === 'close') return { open: false, minimized: false }
  if (dock.mode === 'floating' && dock.fromBubble)
    return { mode: 'bubble', open: false, minimized: false, fromBubble: false }
  return { minimized: true }
}

/**
 * Ctrl+J and the palette's Open/Hide the agent: a minimized floating dock comes back (D-194), the
 * bubble opens to a window, and an open dock is put away as its close button would (D-203).
 */
export function toggled(d: Dock): Partial<Dock> {
  if (d.mode === 'bubble') return { mode: 'floating', open: true, minimized: false, fromBubble: true }
  if (d.mode === 'floating' && d.minimized) return { open: true, minimized: false }
  return d.open ? awayFrom(d, 'close') : { open: true }
}

const EFFORT_LABEL: Record<string, string> = {
  auto: 'Auto',
  none: 'Off',
  minimal: 'Minimal',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  xhigh: 'Extra high',
  max: 'Max',
}
const effortLabel = (level: string) => EFFORT_LABEL[level] ?? level.charAt(0).toUpperCase() + level.slice(1)

/**
 * Effort as a stepped slider over the levels the model reports. When the agent does not say which
 * level it uses by default, the first stop is "Auto": the agent decides.
 */
function EffortControl({ agentId, model }: { agentId: string; model: AgentModel | undefined }) {
  const efforts = useAgents((s) => s.efforts)
  const setEffort = useAgents((s) => s.setEffort)
  if (!model || model.efforts.length === 0) {
    return (
      <div className="flex h-10 items-center gap-2 px-3 text-[12px] text-ink-3">
        <I.effort size={15} />
        <span>{model ? 'This model has no effort setting' : 'Choose a model'}</span>
      </div>
    )
  }
  const stops = model.defaultEffort ? model.efforts : ['auto', ...model.efforts]
  const chosen = effortFor({ efforts }, agentId, model)
  const current = chosen ?? model.defaultEffort ?? 'auto'
  const index = Math.max(0, stops.indexOf(current))
  const pick = (i: number) => {
    const level = stops[i]
    setEffort(agentId, model.id, !level || level === 'auto' || level === model.defaultEffort ? null : level)
  }
  return (
    <div className="px-3 pt-2.5 pb-3">
      <div className="flex h-6 items-center">
        <I.effort size={15} className="text-accent" />
        <span className="flex-1 text-center text-[13px] font-medium text-accent" aria-live="polite">
          {effortLabel(current)}
        </span>
        <Tip label="Reset to the model’s default" side="top">
          <button
            type="button"
            aria-label="Reset effort"
            disabled={!chosen}
            onClick={() => setEffort(agentId, model.id, null)}
            className="flex size-6 items-center justify-center rounded-[6px] text-ink-3 transition-colors motion hover:bg-[var(--hover)] hover:text-ink disabled:opacity-35 disabled:hover:bg-transparent"
          >
            <I.restore size={13} />
          </button>
        </Tip>
      </div>
      <StepSlider
        stops={stops.length}
        index={index}
        onPick={pick}
        label="Reasoning effort"
        valueText={effortLabel(current)}
      />
    </div>
  )
}

/**
 * A stepped slider whose fill ends exactly under the knob: both are placed from the same fraction
 * (the knob sits 3 px inside the fill's rounded end) and glide together on one easing curve.
 */
function StepSlider({
  stops,
  index,
  onPick,
  label,
  valueText,
}: {
  stops: number
  index: number
  onPick: (i: number) => void
  label: string
  valueText: string
}) {
  const track = useRef<HTMLDivElement>(null)
  const [dragging, setDragging] = useState(false)
  const last = stops - 1
  const frac = last > 0 ? index / last : 0
  // Knob 22 px, inset 3 px: its travel is the track width less 28 px.
  const at = (f: number) => `calc((100% - 28px) * ${f})`
  const fromPointer = (x: number) => {
    const r = track.current?.getBoundingClientRect()
    if (!r || last <= 0) return
    const f = Math.min(1, Math.max(0, (x - r.left - 14) / (r.width - 28)))
    const i = Math.round(f * last)
    if (i !== index) onPick(i)
  }
  return (
    <div
      ref={track}
      className="effort-track relative mt-2 h-7 touch-none rounded-full select-none"
      data-dragging={dragging || undefined}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId)
        setDragging(true)
        fromPointer(e.clientX)
        e.currentTarget.querySelector<HTMLElement>('[role="slider"]')?.focus()
      }}
      onPointerMove={(e) => dragging && fromPointer(e.clientX)}
      onPointerUp={() => setDragging(false)}
      onPointerCancel={() => setDragging(false)}
    >
      <span
        aria-hidden
        className="effort-range absolute inset-y-0 left-0 rounded-full"
        style={{ width: `calc(28px + ${at(frac)})` }}
      />
      {Array.from({ length: stops }, (_, i) => (
        <span
          // biome-ignore lint/suspicious/noArrayIndexKey: the stops are positions
          key={i}
          aria-hidden
          className={cx(
            'effort-dot absolute top-1/2 size-[5px] -translate-y-1/2 rounded-full',
            i < index && 'on',
            i === index && 'opacity-0',
          )}
          style={{ left: `calc(11.5px + ${at(last > 0 ? i / last : 0)})` }}
        />
      ))}
      <span
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={last}
        aria-valuenow={index}
        aria-valuetext={valueText}
        onKeyDown={(e) => {
          const next =
            e.key === 'ArrowRight' || e.key === 'ArrowUp'
              ? index + 1
              : e.key === 'ArrowLeft' || e.key === 'ArrowDown'
                ? index - 1
                : e.key === 'Home'
                  ? 0
                  : e.key === 'End'
                    ? last
                    : null
          if (next === null) return
          e.preventDefault()
          onPick(Math.min(last, Math.max(0, next)))
        }}
        className="effort-thumb absolute top-[3px] size-[22px] rounded-full outline-none"
        style={{ left: `calc(3px + ${at(frac)})` }}
      />
    </div>
  )
}

/** When the model picker last refreshed the installed agents and their models. */
let lastPickerRefresh = 0

/**
 * The model picker: agents as icon tabs, a search field, the agent's models, and the chosen
 * model's effort. Models and their effort levels come from each agent's own discovery.
 */
function AgentPicker() {
  const { list, chosen, chosenModel, modelsByAgent, modelsLoading, load, loadModels, chooseModel, choose } = useAgents()
  const efforts = useAgents((s) => s.efforts)
  const openSettings = useUi((s) => s.openSettings)
  const [open, setOpen] = useState(false)
  const [tab, setTab] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const strip = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!list) void load()
  }, [list, load])

  const installed = list?.filter((a) => a.path) ?? []
  const currentAgent = installed.find((a) => a.id === chosen) ?? installed[0]
  const currentModels = currentAgent ? (modelsByAgent[currentAgent.id] ?? []) : []
  const currentModel = currentModels.find((m) => m.id === chosenModel) ?? currentModels[0]
  const viewed = installed.find((a) => a.id === tab) ?? currentAgent
  const q = query.trim().toLowerCase()
  const models = (viewed ? (modelsByAgent[viewed.id] ?? []) : []).filter(
    (m) => !q || m.label.toLowerCase().includes(q) || m.id.toLowerCase().includes(q),
  )
  const thumb = useThumb(strip, '[data-on="true"]', `${open}:${viewed?.id}`)
  const level = currentAgent ? effortFor({ efforts }, currentAgent.id, currentModel) : null

  return (
    <Popover.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (o) {
          setTab(currentAgent?.id ?? null)
          setQuery('')
          // Refresh what is installed once the picker is open, not while it opens (D-203): the
          // results re-render it, which made it drop in late. Not again within half a minute.
          if (Date.now() - lastPickerRefresh > 30_000)
            setTimeout(() => {
              lastPickerRefresh = Date.now()
              void load()
              void loadModels(false)
            }, 260)
        }
      }}
    >
      <Popover.Trigger asChild>
        <button
          type="button"
          className="flex h-7 min-w-0 max-w-[200px] items-center gap-1.5 rounded-control px-2 text-[12.5px] font-medium text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
        >
          {currentAgent && <AgentMark id={currentAgent.id} size={15} bare />}
          <span className="truncate">{currentModel?.label ?? currentAgent?.name ?? 'Choose model'}</span>
          {level && <span className="shrink-0 text-ink-3">{effortLabel(level)}</span>}
          <I.chevronDown size={13} className="shrink-0 text-ink-3" />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="top"
          align="end"
          sideOffset={8}
          className="pop glass-pop z-50 flex w-[320px] flex-col overflow-hidden p-0 outline-none"
          onOpenAutoFocus={(e) => {
            e.preventDefault()
            ;(e.currentTarget as HTMLElement).querySelector<HTMLInputElement>('input')?.focus()
          }}
        >
          {installed.length === 0 ? (
            <div className="p-3">
              <p className="text-[12.5px] text-ink-3">No coding agents found on this computer yet.</p>
              <Button className="mt-2" onClick={() => openSettings('agents')}>
                Agent settings
              </Button>
            </div>
          ) : (
            <>
              <div ref={strip} role="tablist" aria-label="Agents" className="relative flex gap-1 px-2 pt-2 pb-1.5">
                {thumb && (
                  <span
                    aria-hidden
                    className="seg-thumb pointer-events-none absolute top-0 left-0"
                    data-still={!thumb.slide || undefined}
                    style={{ width: thumb.w, height: thumb.h, transform: `translate(${thumb.x}px, ${thumb.y}px)` }}
                  />
                )}
                {installed.map((a) => (
                  <Tip key={a.id} label={a.name} side="top">
                    <button
                      type="button"
                      role="tab"
                      aria-label={a.name}
                      aria-selected={a.id === viewed?.id}
                      data-on={a.id === viewed?.id}
                      onClick={() => setTab(a.id)}
                      className={cx(
                        'relative flex size-8 items-center justify-center rounded-[6px] transition-opacity motion',
                        a.id === viewed?.id ? 'opacity-100' : 'opacity-60 hover:opacity-100',
                      )}
                    >
                      <AgentMark id={a.id} size={17} bare />
                      {a.id === currentAgent?.id && a.id !== viewed?.id && (
                        <span aria-hidden className="absolute top-1 right-1 size-[5px] rounded-full bg-accent" />
                      )}
                    </button>
                  </Tip>
                ))}
              </div>
              <label className="mx-2 flex h-8 items-center gap-2 rounded-control bg-[var(--hover)] px-2.5 text-ink-3 focus-within:text-ink-2">
                <I.search size={14} />
                <input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && viewed && models[0]) {
                      chooseModel(viewed.id, models[0].id)
                      setOpen(false)
                    }
                  }}
                  placeholder={`Search ${viewed?.name ?? ''} models…`}
                  aria-label="Search models"
                  className="min-w-0 flex-1 bg-transparent pt-px text-[12.5px] text-ink outline-none placeholder:text-ink-3"
                />
              </label>
              <div role="listbox" aria-label="Models" className="mt-1 max-h-[248px] overflow-y-auto px-1.5 pb-1.5">
                {models.map((m) => {
                  const on = viewed?.id === currentAgent?.id && m.id === currentModel?.id
                  return (
                    <button
                      key={m.id}
                      type="button"
                      role="option"
                      aria-selected={on}
                      onClick={() => viewed && chooseModel(viewed.id, m.id)}
                      className={cx('menu-row w-full text-left', on && 'text-ink')}
                    >
                      <span className="min-w-0 flex-1 truncate">{m.label}</span>
                      {on && <I.check size={14} className="shrink-0 text-accent" />}
                    </button>
                  )
                })}
                {models.length === 0 && (
                  <div className="flex h-9 items-center px-2 text-[12px] text-ink-3">
                    {modelsLoading ? (
                      'Finding models…'
                    ) : q ? (
                      'No model matches'
                    ) : viewed && viewed.id !== currentAgent?.id ? (
                      <button type="button" className="text-accent hover:underline" onClick={() => choose(viewed.id)}>
                        Use {viewed.name} with its default model
                      </button>
                    ) : (
                      'This agent did not list its models'
                    )}
                  </div>
                )}
              </div>
              <div className="border-t border-hairline">
                {currentAgent && <ConnectionSwitch agentId={currentAgent.id} />}
                {currentAgent && <EffortControl agentId={currentAgent.id} model={currentModel} />}
              </div>
            </>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

const ACCESS_SHORT: Record<AccessMode, string> = {
  supervised: 'Supervised',
  'auto-edits': 'Auto edits',
  auto: 'Auto',
  full: 'Full access',
}

/** The thread's access mode (BUILD §6): what the agent may do without asking. */
const ACCESS_ICON: Record<AccessMode, (p: { size?: number; className?: string }) => React.ReactNode> = {
  supervised: I.accessSupervised,
  'auto-edits': I.accessEdits,
  auto: I.accessAuto,
  full: I.accessFull,
}

function AccessPicker({ agentId }: { agentId?: string }) {
  const access = useThread((t) => t.access)
  const setAccess = useAgentSession((s) => s.setAccess)
  const busy = useThread((t) => t.activeTurnId !== null)
  const Icon = ACCESS_ICON[access]
  return (
    <Menu.Root>
      <Tip label="What the agent may do without asking" side="top">
        <Menu.Trigger asChild>
          <button
            type="button"
            aria-label={`Access: ${ACCESS_MODES.find((m) => m.id === access)?.label}`}
            className={cx(
              'flex h-7 shrink-0 items-center gap-1.5 rounded-control px-1.5 text-[12px] font-medium whitespace-nowrap transition-colors motion hover:bg-[var(--hover)] data-[state=open]:bg-[var(--press)]',
              access === 'full' ? 'text-[var(--warning,#d97706)]' : 'text-ink-3 hover:text-ink',
            )}
          >
            <Icon size={14} />
            <span>{ACCESS_SHORT[access]}</span>
          </button>
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content side="top" align="start" sideOffset={8} className="pop glass-pop z-50 w-[336px] p-1.5">
          <Menu.RadioGroup
            value={access}
            onValueChange={(v) => setAccess(v as AccessMode)}
            className="flex flex-col gap-0.5"
          >
            {ACCESS_MODES.map((m) => {
              const ModeIcon = ACCESS_ICON[m.id]
              return (
                <Menu.RadioItem
                  key={m.id}
                  value={m.id}
                  className="menu-row menu-row-tall items-start gap-2.5 py-2 data-[state=checked]:bg-[var(--hover)]"
                >
                  <ModeIcon
                    size={16}
                    className={cx('mt-px shrink-0', m.id === 'full' ? 'text-[var(--warning,#d97706)]' : 'text-ink-2')}
                  />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="text-[12.5px] leading-4 font-medium text-ink">{m.label}</span>
                    <span className="text-[11.5px] leading-4 text-ink-3">{m.hint}</span>
                  </span>
                  <Menu.ItemIndicator className="mt-px shrink-0">
                    <I.check size={14} className="text-ink" />
                  </Menu.ItemIndicator>
                </Menu.RadioItem>
              )
            })}
          </Menu.RadioGroup>
          {(busy || agentId === 'pi') && (
            <p className="mx-2 mt-1 border-t border-[var(--hairline)] pt-2 pb-1 text-[11px] leading-4 text-ink-3">
              {busy
                ? 'A change applies from the next message.'
                : 'Pi has no permission controls of its own in Direct mode. Install its ACP adapter in Settings → Agents to use these.'}
            </p>
          )}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

const KIND_VERB: Record<string, string> = {
  read: 'read',
  edit: 'edit',
  delete: 'delete',
  move: 'move',
  search: 'search',
  execute: 'run a command',
  fetch: 'fetch from the web',
}

/** A permission card (BUILD §6): the agent waits until the user answers. */
function PermissionCard({ turnId, req }: { turnId: string; req: PermissionRequest }) {
  const answer = useAgentSession((s) => s.answerPermission)
  const find = (prefix: string) => req.options.find((o) => o.kind.startsWith(prefix))
  const once = find('allow_once') ?? find('allow')
  // Supervised asks every time, so it offers no "always". Agents without an "always" option
  // get Beryl's own, which the runner remembers for this chat (`beryl:always`).
  const access = useThread((t) => t.access)
  const always =
    access === 'supervised'
      ? undefined
      : (find('allow_always') ?? (once ? { ...once, id: ALWAYS_ID, kind: 'allow_always' } : undefined))
  const deny = find('reject_once') ?? find('reject')
  const verb = req.toolKind ? KIND_VERB[req.toolKind] : undefined
  return (
    <div
      role="alertdialog"
      aria-label="The agent asks for permission"
      className="rounded-[11px] bg-surface-2 p-3 shadow-[inset_0_0_0_1px_var(--hairline)]"
    >
      <p className="text-[11.5px] text-ink-3">{verb ? `Wants to ${verb}` : 'Asks for permission'}</p>
      <p className="mt-0.5 font-mono text-[11.5px] break-words text-ink">{req.title}</p>
      <div className="mt-2.5 flex flex-wrap gap-1.5">
        {once && (
          <Button variant="ink" size="sm" onClick={() => void answer(turnId, req, once)}>
            Allow once
          </Button>
        )}
        {always && (
          <Button size="sm" onClick={() => void answer(turnId, req, always)}>
            Always for this chat
          </Button>
        )}
        <Button size="sm" onClick={() => void answer(turnId, req, deny ?? null)}>
          Deny
        </Button>
      </div>
    </div>
  )
}

/** Images waiting in the composer, as small thumbnails with a remove button. */
function AttachmentStrip() {
  const { attachments, files, mentions, detach, unmention } = useAgentSession(
    useShallow((s) => ({
      attachments: s.attachments,
      files: s.files,
      mentions: s.mentions,
      detach: s.detach,
      unmention: s.unmention,
    })),
  )
  if (attachments.length === 0 && files.length === 0 && mentions.length === 0) return null
  return (
    <div className="flex flex-wrap items-center gap-1.5 px-3 pt-2.5">
      {mentions.map((m) => (
        <Chip key={m.id} icon={I.layers} label={`@${m.name}`} onRemove={() => unmention(m.id)} />
      ))}
      {files.map((f) => (
        <Chip key={f.id} icon={I.page} label={f.name} onRemove={() => detach(f.id)} />
      ))}
      {attachments.map((a) => (
        <span
          key={a.id}
          className="group relative size-12 overflow-hidden rounded-[8px] shadow-[inset_0_0_0_1px_var(--hairline)]"
        >
          <img src={`data:${a.mimeType};base64,${a.data}`} alt={a.name} className="size-full object-cover" />
          <button
            type="button"
            aria-label={`Remove ${a.name}`}
            onClick={() => detach(a.id)}
            className="absolute top-0.5 right-0.5 flex size-4 items-center justify-center rounded-full bg-[rgb(0_0_0/0.6)] text-white opacity-0 transition-opacity motion group-hover:opacity-100 focus-visible:opacity-100"
          >
            <I.close size={9} />
          </button>
        </span>
      ))}
    </div>
  )
}

/** A small removable chip for a mention or a text file. */
function Chip({
  icon: Icon,
  label,
  onRemove,
}: {
  icon: (p: { size?: number; className?: string }) => React.ReactNode
  label: string
  onRemove?: () => void
}) {
  return (
    <span className="inline-flex h-6 max-w-[180px] items-center gap-1 rounded-[7px] bg-surface-2 pr-1 pl-1.5 text-[11px] text-ink-2 shadow-[inset_0_0_0_1px_var(--hairline)]">
      <Icon size={12} className="text-ink-3" />
      <span className="min-w-0 truncate font-medium">{label}</span>
      {onRemove && (
        <button
          type="button"
          aria-label={`Remove ${label}`}
          onClick={onRemove}
          className="flex size-4 shrink-0 items-center justify-center rounded-[4px] text-ink-3 hover:bg-[var(--hover)] hover:text-ink"
        >
          <I.close size={10} />
        </button>
      )}
    </span>
  )
}

/** The `@` or `/` word the caret is in, if any. */
function tokenAt(text: string, caret: number): { kind: '@' | '/'; query: string; start: number } | null {
  const before = text.slice(0, caret)
  const at = before.match(/(^|\s)@([^\s@]*)$/)
  if (at) return { kind: '@', query: at[2] ?? '', start: caret - (at[2]?.length ?? 0) - 1 }
  const slash = before.match(/^\/([a-z-]*)$/)
  if (slash) return { kind: '/', query: slash[1] ?? '', start: 0 }
  return null
}

/** The composer, after Zeron and Synara: one calm field, grabbed chips, the model picker and a live send/stop disc. */
function Composer() {
  const { draft, setDraft } = useUi(useShallow((s) => ({ draft: s.draft, setDraft: s.setDraft })))
  const chips = useGrab((s) => s.chips)
  const { list, chosen, chosenModel, modelsByAgent, efforts, acp, protocols } = useAgents()
  const activeTurnId = useThread((t) => t.activeTurnId)
  const { send, cancel, attach, mention } = useAgentSession(
    useShallow((s) => ({ send: s.send, cancel: s.cancel, attach: s.attach, mention: s.mention })),
  )
  const input = useRef<HTMLTextAreaElement>(null)
  const filePick = useRef<HTMLInputElement>(null)
  const [refusal, setRefusal] = useState<string | null>(null)
  const [dropping, setDropping] = useState(false)
  const [caret, setCaret] = useState(0)
  const [pickIndex, setPickIndex] = useState(0)
  const [dismissed, setDismissed] = useState<string | null>(null)
  const token = tokenAt(draft, caret)
  const tokenKey = token ? `${token.kind}${token.start}` : null
  const suggestions: Suggestion[] =
    !token || dismissed === tokenKey
      ? []
      : token.kind === '/'
        ? matchSlash(token.query).map((cmd) => ({ kind: 'slash', cmd }))
        : matchLayers(token.query)
  const pickSuggestion = (sug: Suggestion) => {
    if (!token) return
    const insert = sug.kind === 'slash' ? `/${sug.cmd.name} ${sug.cmd.args ?? ''}`.trimEnd() : `@${sug.name}`
    if (sug.kind === 'layer') mention({ id: sug.id, name: sug.name })
    const next = `${draft.slice(0, token.start)}${insert} ${draft.slice(caret)}`
    const at = token.start + insert.length + 1
    setDraft(next)
    setCaret(at)
    setPickIndex(0)
    requestAnimationFrame(() => input.current?.setSelectionRange(at, at))
  }
  /** Ctrl+L: the selection becomes mentions in the message. */
  const mentionSelection = () => {
    const { nodes } = useDoc.getState()
    const names: string[] = []
    for (const id of useSel.getState().ids.slice(0, 12)) {
      const n = nodes.get(id)
      if (!n) continue
      const name = n.name ?? n.tag
      mention({ id, name })
      names.push(`@${name}`)
    }
    if (names.length === 0) return
    const sep = draft && !/\s$/.test(draft) ? ' ' : ''
    setDraft(`${draft}${sep}${names.join(' ')} `)
  }
  const addFiles = async (files: File[]) => {
    if (files.length === 0) return
    const refused = await attach(files)
    setRefusal(refused[0] ?? null)
    input.current?.focus()
  }
  useEffect(() => {
    if (draft || chips.length > 0) input.current?.focus()
  }, [draft, chips.length])

  const installed = list?.filter((a) => a.path) ?? []
  const currentAgent = list?.find((a) => a.id === chosen && a.path) ?? installed[0]
  const currentModels = currentAgent ? (modelsByAgent[currentAgent.id] ?? []) : []
  const currentModel = currentModels.find((m) => m.id === chosenModel) ?? currentModels[0]
  // While the agent works, a message joins the queue instead.
  const canSend = !!currentAgent && draft.trim().length > 0

  const submit = () => {
    if (!canSend || !currentAgent) return
    const text = draft
    setDraft('')
    void send({
      text,
      agentId: currentAgent.id,
      // The model list loads lazily: before it arrives, send the saved choice, never "none"
      // (an agent left to its own default may pick a model its provider has retired).
      modelId: currentModel?.id ?? (currentAgent.id === chosen ? chosenModel : null),
      modelLabel: currentModel?.label ?? currentAgent.name,
      effort: effortFor({ efforts }, currentAgent.id, currentModel),
      protocol: protocolFor({ acp, protocols }, currentAgent.id),
    })
  }

  // Settings → Library hands a paste to the agent: send it once the agent list is in.
  const draftSend = useUi((s) => s.draftSend)
  const sentNonce = useRef(0)
  // biome-ignore lint/correctness/useExhaustiveDependencies: fires once per handed-over request, when sending becomes possible
  useEffect(() => {
    if (draftSend > sentNonce.current && canSend) {
      sentNonce.current = draftSend
      submit()
    }
  }, [draftSend, canSend])

  return (
    <section
      aria-label="Message composer"
      className={cx('composer agent-composer relative rounded-[16px]', dropping && 'composer-drop')}
      onDragOver={(e) => {
        if (!e.dataTransfer.types.includes('Files')) return
        e.preventDefault()
        setDropping(true)
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDropping(false)
      }}
      onDrop={(e) => {
        if (!e.dataTransfer.files.length) return
        e.preventDefault()
        setDropping(false)
        void addFiles([...e.dataTransfer.files])
      }}
    >
      <SuggestList items={suggestions} index={Math.min(pickIndex, suggestions.length - 1)} onPick={pickSuggestion} />
      <QueueList />
      <PickChips />
      <AttachmentStrip />
      <textarea
        ref={input}
        rows={2}
        value={draft}
        onChange={(e) => {
          setDraft(e.target.value)
          setCaret(e.target.selectionStart)
          setPickIndex(0)
          setDismissed(null)
        }}
        onSelect={(e) => setCaret(e.currentTarget.selectionStart)}
        onKeyDown={(e) => {
          if (suggestions.length > 0) {
            if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault()
              const d = e.key === 'ArrowDown' ? 1 : -1
              setPickIndex((i) => (i + d + suggestions.length) % suggestions.length)
              return
            }
            if (e.key === 'Enter' || e.key === 'Tab') {
              e.preventDefault()
              const sug = suggestions[Math.min(pickIndex, suggestions.length - 1)]
              if (sug) pickSuggestion(sug)
              return
            }
            if (e.key === 'Escape') {
              e.preventDefault()
              e.stopPropagation()
              setDismissed(tokenKey)
              return
            }
          }
          if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
            e.preventDefault()
            mentionSelection()
            return
          }
          if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault()
            submit()
          }
        }}
        onPaste={(e) => {
          const files = [...e.clipboardData.files]
          if (files.length === 0) return
          e.preventDefault()
          void addFiles(files)
        }}
        onFocus={() => {
          if (currentAgent) prewarmAgent(currentAgent.id)
        }}
        aria-label="Message the agent"
        placeholder={
          !currentAgent
            ? 'Install or connect an agent to start'
            : activeTurnId
              ? 'Queue a follow-up…'
              : 'Design anything. @ a layer, / for commands'
        }
        className="block max-h-40 min-h-14 w-full resize-none bg-transparent px-3.5 pt-3 text-[13.5px] leading-5 text-ink outline-none placeholder:text-ink-3"
      />
      {refusal && (
        <p role="status" className="px-3.5 pb-1 text-[11.5px] text-ink-3">
          {refusal}
        </p>
      )}
      <div className="flex items-center gap-1 px-2 pt-1 pb-2">
        <input
          ref={filePick}
          type="file"
          accept="image/png,image/jpeg,image/webp,image/gif,text/*,.md,.mdx,.json,.css,.scss,.html,.svg,.xml,.yaml,.yml,.toml,.csv,.ts,.tsx,.js,.jsx,.vue,.svelte"
          multiple
          hidden
          onChange={(e) => {
            void addFiles([...(e.target.files ?? [])])
            e.target.value = ''
          }}
        />
        <Tip label="Attach images or text files (or paste or drop them)" side="top">
          <button
            type="button"
            aria-label="Attach files"
            onClick={() => filePick.current?.click()}
            className="flex size-7 shrink-0 items-center justify-center rounded-control text-ink-3 transition-colors motion hover:bg-[var(--hover)] hover:text-ink"
          >
            <I.plus size={16} />
          </button>
        </Tip>
        <AccessPicker agentId={currentAgent?.id} />
        <div className="flex-1" />
        <AgentPicker />
        {activeTurnId && !draft.trim() ? (
          <Tip label="Stop agent">
            <button
              type="button"
              aria-label="Stop agent"
              onClick={() => void cancel()}
              className="btn-ink flex size-7 shrink-0 items-center justify-center rounded-full"
            >
              <span className="size-2.5 rounded-[2px] bg-current" aria-hidden />
            </button>
          </Tip>
        ) : (
          <Tip label={!currentAgent ? 'No installed agent' : activeTurnId ? 'Queue (Enter)' : 'Send (Enter)'}>
            <button
              type="button"
              aria-label={activeTurnId ? 'Queue message' : 'Send message'}
              disabled={!canSend}
              onClick={submit}
              className={cx(
                'flex size-7 shrink-0 items-center justify-center rounded-full transition-opacity motion',
                canSend ? 'btn-ink' : 'send-disc opacity-45',
              )}
            >
              <I.send size={15} strokeWidth={2} />
            </button>
          </Tip>
        )}
      </div>
    </section>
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

/** A user message with its `@layer` mentions as links that select the layer. */
function MentionText({ text, mentions }: { text: string; mentions?: { id: string; name: string }[] }) {
  if (!mentions?.length) return <>{text}</>
  const names = [...mentions].sort((a, b) => b.name.length - a.name.length)
  const re = new RegExp(`@(${names.map((m) => m.name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})`, 'g')
  const out: React.ReactNode[] = []
  let last = 0
  for (const m of text.matchAll(re)) {
    const at = m.index ?? 0
    out.push(text.slice(last, at))
    const hit = mentions.find((x) => x.name === m[1])
    out.push(
      <button
        key={at}
        type="button"
        onClick={() => hit && selectId(hit.id)}
        className="rounded-[4px] bg-[var(--hover)] px-0.5 font-medium text-ink hover:underline"
      >
        {m[0]}
      </button>,
    )
    last = at + m[0].length
  }
  out.push(text.slice(last))
  return <>{out}</>
}

function selectId(id: string) {
  if (!useDoc.getState().nodes.has(id)) return
  useSel.getState().set([id])
  zoomToIds([id])
}

function MessageRow({ msg }: { msg: DockMessage }) {
  const signIn = useAgentSession((s) => s.signIn)
  // The status line the agent set over MCP (`set_status`) while this turn runs.
  const mcpStatus = useBridge((s) => (msg.client && msg.state === 'running' ? s.status[msg.client] : undefined))
  if (msg.role === 'user') {
    return (
      <div className="flex flex-col items-end gap-1">
        {msg.chips && msg.chips.length > 0 && (
          <div className="flex flex-wrap justify-end gap-1">
            {msg.chips.map((c, i) => (
              <button
                key={c.id}
                type="button"
                onClick={() => selectId(c.id)}
                className="inline-flex items-center gap-1.5 rounded-[7px] bg-surface-2 py-0.5 pr-1.5 pl-0.5 text-[11px] text-ink-2 shadow-[inset_0_0_0_1px_var(--hairline)] hover:text-ink"
              >
                {c.crop ? (
                  <img
                    src={`data:image/png;base64,${c.crop}`}
                    alt=""
                    className="size-5 rounded-[5px] bg-[var(--canvas)] object-contain"
                  />
                ) : null}
                <span className="font-medium tabular-nums text-ink-3">{i + 1}</span>
                <span className="max-w-[120px] truncate">{c.name}</span>
              </button>
            ))}
          </div>
        )}
        {((msg.mentions?.length ?? 0) > 0 || (msg.files?.length ?? 0) > 0) && (
          <div className="flex flex-wrap justify-end gap-1">
            {msg.files?.map((f) => (
              <Chip key={f.id} icon={I.page} label={f.name} />
            ))}
          </div>
        )}
        {msg.images && msg.images.length > 0 && (
          <div className="flex flex-wrap justify-end gap-1">
            {msg.images.map((a) => (
              <img
                key={a.id}
                src={`data:${a.mimeType};base64,${a.data}`}
                alt={a.name}
                className="size-16 rounded-[8px] object-cover shadow-[inset_0_0_0_1px_var(--hairline)]"
              />
            ))}
          </div>
        )}
        <div className="max-w-[90%] rounded-[13px] bg-surface-2 px-3 py-2 text-[12.5px] leading-[18px] whitespace-pre-wrap text-ink shadow-[inset_0_0_0_1px_var(--hairline)]">
          {msg.command ? (
            <span className="font-mono text-[12px]">{msg.text}</span>
          ) : (
            <MentionText text={msg.text} mentions={msg.mentions} />
          )}
        </div>
      </div>
    )
  }

  // Claude Code's Remote Control banner (a user setting) is not part of the answer.
  const reply = msg.text.replace(
    /^\s*>\s*\*\*Remote Control connected:?\*\*[\s\S]*?remote-control off to disconnect\.?\s*/i,
    '',
  )
  const needsLogin = !!msg.error && /auth|login|sign in|unauthorized|credential/i.test(msg.error)

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center gap-1.5 text-[11.5px] text-ink-3">
        {msg.agentId && <AgentMark id={msg.agentId} size={14} bare />}
        <span className="font-medium text-ink-2">{msg.modelLabel ?? 'Agent'}</span>
        {(mcpStatus ?? msg.statusLine) && <span className="truncate text-ink-3">· {mcpStatus ?? msg.statusLine}</span>}
      </div>

      {msg.thought && (
        <details className="rounded-[8px] bg-surface-2 px-2.5 py-1.5 text-[11.5px] text-ink-3 shadow-[inset_0_0_0_1px_var(--hairline)]">
          <summary className="cursor-pointer font-medium text-ink-2 select-none">Thinking</summary>
          <p className="mt-1.5 leading-4 whitespace-pre-wrap text-ink-3">{msg.thought}</p>
        </details>
      )}

      {msg.plan && msg.plan.length > 0 && <PlanList plan={msg.plan} />}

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

      {msg.turnId &&
        msg.permissions?.map((p) => <PermissionCard key={p.requestId} turnId={msg.turnId ?? ''} req={p} />)}

      {reply && <div className="text-[12.5px] leading-[19px] whitespace-pre-wrap text-ink">{reply}</div>}

      {msg.state === 'cancelled' && <p className="text-[11.5px] text-ink-3">Stopped.</p>}

      {msg.state !== 'running' && msg.state !== 'queued' && <TurnCardView msg={msg} />}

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
  const messages = useThread((t) => t.messages)
  const projectId = useDoc((s) => s.project?.id ?? null)
  const setProject = useAgentSession((s) => s.setProject)
  useEffect(() => {
    void setProject(projectId)
  }, [projectId, setProject])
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
                Ask for a screen, type @ to name a layer, or press D and pick layers on the canvas.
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
          <Menu.Item className={row} onSelect={() => set({ mode: 'floating', fromBubble: false })}>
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

/** The header's chat and role menus follow their own stores; the dock moving skips them. */
const HEADER_MENUS = { chat: <ChatMenu />, role: <RoleMenu /> }

function DockHeader({
  onDrag,
  onAway,
}: {
  onDrag?: (e: React.PointerEvent) => void
  /** Floating: minimize or close with the exit animation. */
  onAway?: (how: 'minimize' | 'close') => void
}) {
  const { dock, set } = useDock()
  const hasMessages = useThread((t) => t.messages.length > 0)
  const newChat = useAgentSession((s) => s.newChat)
  const tool = useUi((s) => s.tool)
  const setTool = useUi((s) => s.setTool)
  return (
    <div
      onPointerDown={onDrag}
      className={cx('flex h-11 shrink-0 items-center gap-0.5 pr-1.5 pl-2', onDrag && 'cursor-grab')}
    >
      <h2 className="sr-only">Agent</h2>
      <div className="flex min-w-0 flex-1">{HEADER_MENUS.chat}</div>
      {HEADER_MENUS.role}
      <IconButton
        icon={I.design}
        label="Design mode: pick layers for the agent"
        keys="D"
        active={tool === 'design'}
        className="size-7"
        onClick={() => setTool(tool === 'design' ? 'move' : 'design')}
      />
      {hasMessages && <IconButton icon={I.plus} label="New chat" className="size-7" onClick={newChat} />}
      <LayoutMenu />
      {/* Floating, the dock can shrink to a small pill where it stands and come back from it (D-194). */}
      {dock.mode === 'floating' && (
        <IconButton
          icon={I.minus}
          label={dock.fromBubble ? 'Minimize to the bubble' : 'Minimize'}
          className="size-7"
          onClick={() => (onAway ? onAway('minimize') : set(awayFrom(dock, 'minimize')))}
        />
      )}
      <IconButton
        icon={I.close}
        label="Close"
        keys="Ctrl J"
        className="size-7"
        onClick={() => (onAway ? onAway('close') : set(awayFrom(dock, 'close')))}
      />
    </div>
  )
}

/** The floating window's height. */
const FLOAT_H = 480
/** The canvas's bottom row (tools, zoom, minimap toggle) that floating things stay above. */
const BOTTOM_ROW = 64

/**
 * Where a floating thing of size `w` × `h` may stand: inside the canvas area and above its bottom
 * row, so the tools and zoom are never covered (D-194). The stored place is kept; only the shown
 * place is held in, so a larger window gives the old place back.
 */
function useHeldIn(x: number, y: number, w: number, h: number) {
  const [area, setArea] = useState(() => ({ w: window.innerWidth, h: window.innerHeight }))
  useEffect(() => {
    const on = () => setArea({ w: window.innerWidth, h: window.innerHeight })
    window.addEventListener('resize', on)
    return () => window.removeEventListener('resize', on)
  }, [])
  // The canvas area is the window less the title bar (44) and the workspace margins (6 + 6).
  const maxX = Math.max(0, area.w - 12 - w)
  const maxY = Math.max(0, area.h - 56 - BOTTOM_ROW - h)
  return { left: Math.min(x, maxX), top: Math.min(y, maxY) }
}

/** Drags a floating window or the bubble. */
function useDrag(shown?: { left: number; top: number }) {
  const { dock, set } = useDock()
  const origin = useRef<{ x: number; y: number; dx: number; dy: number } | null>(null)
  return (e: React.PointerEvent) => {
    if ((e.target as HTMLElement).closest('button:not([data-drag])')) return
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    // Start from where it is shown, which may be held in from where it was left.
    origin.current = { x: e.clientX, y: e.clientY, dx: shown?.left ?? dock.x, dy: shown?.top ?? dock.y }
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
/** The chat, made once: moving, minimizing or resizing the dock re-renders only its frame. */
const BODY = <DockBody />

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
      {BODY}
    </section>
  )
}

/**
 * The floating dock, minimized: a pill where the dock stood, naming the chat and showing the
 * working mark while a turn runs. A click (not a drag), Restore or Ctrl+J brings the dock back
 * at the same place and size (D-194).
 */
function MinimizedDock() {
  const { dock, set } = useDock()
  const place = useHeldIn(dock.x, dock.y, 240, 40)
  const drag = useDrag(place)
  const title = useThread((t) => t.title)
  const busy = useThread((t) => t.activeTurnId !== null)
  const down = useRef<{ x: number; y: number } | null>(null)
  const restore = () => set({ minimized: false, open: true })
  return (
    // biome-ignore lint/a11y/useSemanticElements: the pill holds a button of its own, so it cannot be one
    <div
      role="button"
      tabIndex={0}
      aria-label={`Agent, minimized: ${title || 'New chat'}. Restore`}
      data-drag
      onPointerDown={(e) => {
        down.current = { x: e.clientX, y: e.clientY }
        drag(e)
      }}
      onClick={(e) => {
        const d = down.current
        // A drag moves the pill; only a click restores it.
        if (d && Math.hypot(e.clientX - d.x, e.clientY - d.y) > 3) return
        restore()
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          restore()
        }
      }}
      className="pop glass-pop dock-min dock-arrive absolute z-30 flex h-10 w-60 cursor-pointer items-center gap-2.5 pr-1 pl-3.5 select-none"
      style={place}
    >
      {busy ? <AgentBusy label="Agent working" /> : <I.agent size={15} className="shrink-0 text-ink-2" />}
      <span className="t-secondary min-w-0 flex-1 truncate font-medium text-ink">{title || 'New chat'}</span>
      <IconButton
        icon={I.expand}
        label="Restore"
        keys="Ctrl J"
        tipSide="top"
        className="size-8"
        onClick={(e) => {
          e.stopPropagation()
          restore()
        }}
      />
    </div>
  )
}

/**
 * The floating dock and the bubble, positioned over the canvas. The window stays mounted while it
 * is put away (minimized, or back in the bubble), hidden and inert, so bringing it back is only a
 * fade and a scale on the compositor rather than a fresh chat mount each time (D-203).
 */
export function FloatingDock() {
  const { dock, set } = useDock()
  const bubble = dock.mode === 'bubble'
  const bubblePlace = useHeldIn(dock.x, dock.y, 48, 48)
  const place = useHeldIn(dock.x, dock.y, dock.width, FLOAT_H)
  const dragBubble = useDrag(bubblePlace)
  const drag = useDrag(place)
  const down = useRef<{ x: number; y: number } | null>(null)
  const away = bubble || dock.minimized
  // Shrinks toward where it goes: the bubble's centre, or the pill's middle, at its top-left.
  const origin = dock.fromBubble || bubble ? '24px 24px' : '120px 20px'
  return (
    <>
      {bubble && (
        <button
          type="button"
          data-drag
          aria-label="Open agent"
          onPointerDown={(e) => {
            down.current = { x: e.clientX, y: e.clientY }
            dragBubble(e)
          }}
          onDoubleClick={() => set({ mode: 'docked', open: true, fromBubble: false })}
          onClick={(e) => {
            // A drag moves the bubble; only a click opens it.
            const d = down.current
            if (d && Math.hypot(e.clientX - d.x, e.clientY - d.y) > 3) return
            set({ mode: 'floating', open: true, minimized: false, fromBubble: true })
          }}
          className="btn-ink dock-arrive absolute z-30 flex size-12 items-center justify-center rounded-full"
          style={bubblePlace}
        >
          <I.agent size={20} />
        </button>
      )}
      {!bubble && dock.minimized && <MinimizedDock />}
      <section
        aria-label="Agent"
        aria-hidden={away || undefined}
        inert={away}
        data-away={away || undefined}
        className="pop glass-pop dock-window absolute z-30 flex flex-col overflow-hidden rounded-island"
        style={{ ...place, width: dock.width, height: FLOAT_H, transformOrigin: origin }}
      >
        <DockHeader onDrag={drag} onAway={(how) => set(awayFrom(useSettings.getState().settings.panels.dock, how))} />
        {BODY}
      </section>
    </>
  )
}
