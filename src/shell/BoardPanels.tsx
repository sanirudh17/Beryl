// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The task board and the activity feed (BUILD §9), opened from the canvas extras. The board queues
 * cards that idle agents pick up, as single cards or as 2–4 variants side by side, each with an
 * optional role and agent; failed cards wait for a retry. The feed lists who changed what.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Popover from '@radix-ui/react-popover'
import { type ReactNode, useEffect, useState } from 'react'
import { useAgents as useBridge } from '../agents/bridge'
import {
  type AgentPresence,
  agentName,
  type FeedItem,
  markSeen,
  STALE_MS,
  type Task,
  turnOf,
  unseenCount,
  usePresence,
} from '../agents/presence'
import { ROLES, type RoleId, useAgentSession } from '../agents/session'
import { queueTasks, removeTask, retryTask, useRunner } from '../agents/taskRunner'
import { zoomToIds, zoomToRect } from '../canvas/commands'
import { useSel } from '../canvas/selection'
import { canEditRole, useCollab } from '../collab/store'
import { useDoc } from '../doc/store'
import { useSettings } from '../state/settings'
import { I, type IconType } from '../ui/icons'
import { Button, cx, Empty, IconButton, IconTile, Segmented, Tip } from '../ui/kit'
import { useAgents } from './agents'

const NO_TASKS: Task[] = []
const NO_FEED: FeedItem[] = []

function ago(ms: number): string {
  const s = Math.max(0, (Date.now() - ms) / 1000)
  if (s < 45) return 'just now'
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))} min`
  if (s < 86400) return `${Math.round(s / 3600)} h`
  return new Date(ms).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
}

/** A canvas-extras button that opens a panel above it. */
function Panel({
  label,
  icon: Icon,
  badge,
  badgeWord = 'active',
  live,
  onOpenChange,
  children,
  width = 'w-80',
}: {
  label: string
  icon: IconType
  badge?: number
  /** Agents at work now: their colours light the button, turning, and the label counts them. */
  live?: string[]
  /** What the badge counts, for screen readers: "3 active", "2 new". */
  badgeWord?: string
  onOpenChange?: (open: boolean) => void
  children: ReactNode
  width?: string
}) {
  return (
    <Popover.Root onOpenChange={onOpenChange}>
      <Tip label={label} side="top">
        <Popover.Trigger asChild>
          <button
            type="button"
            aria-label={[label, live?.length ? `${live.length} working` : null, badge ? `${badge} ${badgeWord}` : null]
              .filter(Boolean)
              .join(', ')}
            className="relative inline-flex size-8 items-center justify-center rounded-control text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-accent-subtle data-[state=open]:text-accent"
          >
            <Icon size={16} />
            {!!live?.length && (
              <span
                aria-hidden
                className="agent-live absolute"
                style={{ '--agent': live[0] } as React.CSSProperties}
                data-many={live.length > 1 || undefined}
              />
            )}
            {!!badge && !live?.length && (
              <span className="absolute top-1 right-1 size-1.5 rounded-full bg-accent shadow-[0_0_0_2px_var(--island)]" />
            )}
          </button>
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content
          side="top"
          align="end"
          sideOffset={10}
          aria-label={label}
          // Opening lands in the panel's first text field (the new task), or on the panel itself,
          // never on a header button, whose tooltip would then show with the pointer elsewhere.
          onOpenAutoFocus={(e) => {
            e.preventDefault()
            const panel = e.currentTarget as HTMLElement
            ;(panel.querySelector<HTMLElement>('input, textarea') ?? panel).focus({ preventScroll: true })
          }}
          className={cx('pop glass-pop z-50 flex max-h-[min(560px,calc(100vh-120px))] flex-col outline-none', width)}
        >
          {children}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

function PanelHeader({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="flex h-11 shrink-0 items-center gap-2 border-b border-hairline pr-2 pl-3.5">
      <h2 className="t-panel-title flex-1 text-ink">{title}</h2>
      {children}
    </div>
  )
}

/** A compact menu button for one choice (role, agent). */
function Pick<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: T
  options: { value: T; label: string; hint?: string }[]
  onChange: (v: T) => void
}) {
  const current = options.find((o) => o.value === value)
  return (
    <Menu.Root>
      <Menu.Trigger asChild>
        <button
          type="button"
          aria-label={`${label}: ${current?.label ?? ''}`}
          className="flex h-7 shrink-0 items-center gap-1 rounded-control px-2 text-[12px] font-medium text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-[var(--press)]"
        >
          <span className="text-ink-3">{label}</span>
          <span className="whitespace-nowrap">{current?.label}</span>
          <I.chevronDown size={12} className="shrink-0 text-ink-3" />
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content side="bottom" align="start" sideOffset={6} className="pop glass-pop z-[60] w-56 p-1.5">
          <Menu.Label className="menu-label">{label}</Menu.Label>
          <Menu.RadioGroup value={value} onValueChange={(v) => onChange(v as T)}>
            {options.map((o) => (
              <Menu.RadioItem key={o.value} value={o.value} className="menu-row menu-row-tall items-start">
                <span className="flex min-w-0 flex-1 flex-col">
                  <span>{o.label}</span>
                  {o.hint && <span className="text-[11px] text-ink-3">{o.hint}</span>}
                </span>
                <Menu.ItemIndicator>
                  <I.check size={14} className="mt-0.5 text-accent" />
                </Menu.ItemIndicator>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

function NewTaskForm({ project }: { project: string }) {
  const [title, setTitle] = useState('')
  const [brief, setBrief] = useState('')
  const [role, setRole] = useState<RoleId | 'none'>('Designer')
  const [agent, setAgent] = useState('any')
  const [variants, setVariants] = useState('1')
  const installed = (useAgents((s) => s.list) ?? []).filter((a) => a.path)
  const submit = () => {
    if (!title.trim()) return
    void queueTasks(project, {
      title,
      brief,
      role: role === 'none' ? null : role,
      agent: agent === 'any' ? null : agent,
      variants: Number(variants),
    })
    setTitle('')
    setBrief('')
  }
  return (
    <form
      className="flex shrink-0 flex-col gap-2.5 border-b border-hairline p-3"
      onSubmit={(e) => {
        e.preventDefault()
        submit()
      }}
    >
      <input
        aria-label="New task"
        value={title}
        onChange={(e) => setTitle(e.target.value)}
        placeholder="Queue a task, like “pricing page, dark”"
        className="field h-8 px-2.5 text-[13px]"
      />
      <textarea
        aria-label="Task details"
        value={brief}
        onChange={(e) => setBrief(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) submit()
        }}
        rows={2}
        placeholder="Details for the agent (optional)"
        className="field resize-none px-2.5 py-1.5 text-[12.5px] leading-snug"
      />
      <div className="flex items-center gap-1">
        <Pick
          label="Role"
          value={role}
          onChange={setRole}
          options={[
            ...ROLES.map((r) => ({ value: r.id as RoleId | 'none', label: r.id, hint: r.hint })),
            { value: 'none', label: 'No role', hint: 'Just the task.' },
          ]}
        />
        <Pick
          label="Agent"
          value={agent}
          onChange={setAgent}
          options={[
            { value: 'any', label: 'As in the dock', hint: 'Whichever agent the dock has chosen.' },
            ...installed.map((a) => ({ value: a.id, label: a.name })),
          ]}
        />
      </div>
      <div className="flex items-center gap-2">
        <Segmented
          size="sm"
          label="Variants"
          value={variants}
          onChange={setVariants}
          options={['1', '2', '3', '4'].map((v) => ({ value: v, label: `×${v}` }))}
        />
        <Button type="submit" variant="ink" size="sm" disabled={!title.trim()} className="flex-1">
          {Number(variants) > 1 ? `Queue ${variants} variants` : 'Queue task'}
        </Button>
      </div>
    </form>
  )
}

const STATUS_ORDER = ['running', 'queued', 'failed', 'done'] as const
const STATUS_LABEL: Record<string, string> = { running: 'Working', queued: 'Queued', failed: 'Failed', done: 'Done' }

function TaskRow({ project, t }: { project: string; t: Task }) {
  const agents = usePresence((s) => s.agents)
  const room = useCollab((s) => s.rooms[project])
  const localWho = t.assignee ? Object.values(agents).find((a) => `agent:${a.client}` === t.assignee) : undefined
  const remoteWho =
    !localWho && t.assignee && room
      ? room.awareness.flatMap((p) => p.agents ?? []).find((a) => `agent:${a.client}` === t.assignee)
      : undefined
  const whoLabel = localWho
    ? room
      ? `${localWho.label} · ${room.localName}`
      : localWho.label
    : remoteWho
      ? `${remoteWho.label} · ${remoteWho.ownerName}`
      : null
  const whoColour = localWho?.colour ?? remoteWho?.colour
  const show = () => {
    const ids = (t.result ?? []).filter((id) => useDoc.getState().nodes.has(id))
    if (ids.length > 0) {
      useSel.getState().set(ids)
      zoomToIds(ids)
    } else if (t.slot) zoomToRect({ x: t.slot.x ?? 0, y: t.slot.y ?? 0, w: t.slot.w ?? 0, h: t.slot.h ?? 0 }, 1)
  }
  const meta = [
    t.role,
    whoLabel ?? (t.agent ? agentName(t.agent) : null),
    t.owner ? `by ${t.owner}` : null,
    t.status === 'done' || t.status === 'failed' ? t.note : null,
  ]
    .filter(Boolean)
    .join(' · ')
  return (
    <li className="group flex items-start gap-2.5 rounded-[8px] px-2 py-1.5 hover:bg-[var(--hover)]">
      <span className="mt-[3px] flex size-4 shrink-0 items-center justify-center">
        {t.status === 'running' ? (
          <span className="size-2 animate-pulse rounded-full" style={{ background: whoColour ?? 'var(--accent)' }} />
        ) : t.status === 'done' ? (
          <I.check size={14} className="text-[var(--success,#2f9e44)]" />
        ) : t.status === 'failed' ? (
          <I.alert size={14} className="text-[var(--warning,#d97706)]" />
        ) : (
          <span className="size-2 rounded-full border border-ink-3" />
        )}
      </span>
      <button type="button" onClick={show} className="min-w-0 flex-1 text-left" disabled={!t.slot && !t.result?.length}>
        <span className="block truncate text-[12.5px] text-ink">{t.title}</span>
        {meta && <span className="block truncate text-[11px] text-ink-3">{meta}</span>}
      </button>
      <span className="flex shrink-0 items-center gap-0.5">
        {(t.status === 'failed' || t.status === 'done') && (
          <IconButton
            icon={I.retry}
            label={t.status === 'failed' ? `Retry ${t.title}` : `Run ${t.title} again`}
            className="size-6"
            onClick={() => void retryTask(project, t.id)}
          />
        )}
        {t.status !== 'running' && (
          <IconButton
            icon={I.trash}
            label={`Remove ${t.title}`}
            className="size-6"
            onClick={() => void removeTask(project, t.id)}
          />
        )}
      </span>
    </li>
  )
}

export function TaskBoardPanel() {
  const project = useDoc((s) => s.project?.id)
  const tasks = usePresence((s) => (project ? s.tasks[project] : undefined)) ?? NO_TASKS
  const paused = useRunner((s) => (project ? s.paused.includes(project) : false))
  const toggle = useRunner((s) => s.togglePaused)
  const room = useCollab((s) => (project ? s.rooms[project] : undefined))
  const runSharedCards = useCollab((s) => s.runSharedCards)
  const setRunSharedCards = useCollab((s) => s.setRunSharedCards)
  const editable = !room || canEditRole(room.localRole)
  const running = tasks.filter((t) => t.status === 'running').length
  const queued = tasks.filter((t) => t.status === 'queued').length
  return (
    <Panel label="Task board" icon={I.tasks} badge={running + queued} width="w-[340px]">
      <PanelHeader title="Task board">
        {tasks.length > 0 && (
          <span className="text-[11.5px] text-ink-3 tabular-nums">
            {[running && `${running} working`, queued && `${queued} queued`].filter(Boolean).join(' · ')}
          </span>
        )}
        {project && editable && (
          <IconButton
            icon={paused ? I.play : I.pause}
            label={paused ? 'Resume the board' : 'Pause the board'}
            active={paused}
            className="size-7"
            onClick={() => toggle(project)}
          />
        )}
      </PanelHeader>
      {project ? (
        <>
          {editable ? (
            <NewTaskForm project={project} />
          ) : (
            <p className="shrink-0 border-b border-hairline px-3.5 py-2 text-[11.5px] text-ink-2">
              {room?.localRole === 'comment' ? 'Comment-only access' : 'View-only access'}: ask the host for edit
              permission to queue or run tasks.
            </p>
          )}
          {room && editable && (
            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-hairline px-3.5 py-2">
              <span className="text-[11.5px] text-ink-2">Run cards queued by peers</span>
              <button
                type="button"
                role="switch"
                aria-checked={runSharedCards}
                aria-label="Run cards queued by peers"
                onClick={() => setRunSharedCards(!runSharedCards)}
                className={cx(
                  'relative inline-flex h-4 w-7 shrink-0 items-center rounded-full p-0.5 transition-colors motion',
                  runSharedCards ? 'bg-accent' : 'bg-[var(--hairline)]',
                )}
              >
                <span
                  aria-hidden
                  className={cx(
                    'size-3 rounded-full bg-white shadow-sm transition-transform motion',
                    runSharedCards ? 'translate-x-3' : 'translate-x-0',
                  )}
                />
              </button>
            </div>
          )}
          {paused && (
            <p className="shrink-0 border-b border-hairline px-3.5 py-2 text-[11.5px] text-ink-2">
              Paused: queued cards wait until you resume.
            </p>
          )}
          {tasks.length === 0 ? (
            <Empty art={<IconTile icon={I.tasks} />} title="No tasks queued">
              Queue work and idle agents pick it up, each in its own chat. Ghost frames show where results land.
            </Empty>
          ) : (
            <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
              {STATUS_ORDER.map((st) => {
                const list = tasks.filter((t) => t.status === st)
                if (list.length === 0) return null
                return (
                  <section key={st} aria-label={STATUS_LABEL[st]}>
                    <h3 className="menu-label">{STATUS_LABEL[st]}</h3>
                    <ul>
                      {(st === 'done' ? [...list].reverse() : list).map((t) => (
                        <TaskRow key={t.id} project={project} t={t} />
                      ))}
                    </ul>
                  </section>
                )
              })}
            </div>
          )}
        </>
      ) : (
        <Empty art={<IconTile icon={I.tasks} />} title="Open a project">
          The board belongs to a project.
        </Empty>
      )}
    </Panel>
  )
}

/** How long after its last call an agent still counts as working (external agents never say they are done). */
const WORKING_MS = 12_000

/** The agents at work on a project now, newest first; a finished turn shows Done for a moment. */
function useWorking(project: string | undefined): AgentPresence[] {
  const agents = usePresence((s) => s.agents)
  const now = Date.now()
  return Object.values(agents)
    .filter(
      (a) => a.project === project && now - a.at < STALE_MS && (a.doneAt || a.building || now - a.at < WORKING_MS),
    )
    .sort((a, b) => b.at - a.at)
}

/**
 * One agent at work (after Elyx's agents list): its orb, what it is on, what it is doing now. A
 * click takes the canvas to where it works and, for a chat of this window, opens that chat.
 */
function WorkingRow({ a }: { a: AgentPresence }) {
  const status = useBridge((s) => s.status[a.client])
  const turn = turnOf(a.client)
  const title = turn?.thread.title || a.label
  const done = !!a.doneAt
  const line = done ? 'Done' : status || a.doing || 'Thinking…'
  const open = () => {
    const ids = a.focus.filter((id) => useDoc.getState().nodes.has(id))
    if (ids.length && a.page === useDoc.getState().pageId) zoomToIds(ids)
    if (turn) {
      useAgentSession.setState({ activeId: turn.thread.id })
      useSettings.getState().update((s) => ({
        ...s,
        panels: {
          ...s.panels,
          dock: { ...s.panels.dock, open: true, mode: s.panels.dock.mode === 'bubble' ? 'docked' : s.panels.dock.mode },
        },
      }))
    }
  }
  return (
    <li>
      <button
        type="button"
        onClick={open}
        data-working={a.client}
        className="flex w-full items-center gap-2.5 rounded-[8px] px-2 py-1.5 text-left hover:bg-[var(--hover)]"
        style={{ '--agent': a.colour } as React.CSSProperties}
      >
        <span className="agent-orb agent-orb-sm" data-phase={done ? 'done' : 'working'}>
          {done && <I.check size={10} strokeWidth={2.5} />}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[12.5px] leading-snug font-medium text-ink">{title}</span>
          <span className="block truncate text-[11.5px] leading-snug text-ink-3">
            {turn ? `${a.label} · ` : ''}
            {line}
          </span>
        </span>
      </button>
    </li>
  )
}

/** The Activity button: lit in the working agents' colours while any are at work. */
export function ActivityPanel() {
  const project = useDoc((s) => s.project?.id)
  const working = useWorking(project)
  // An agent stops counting as working when its calls stop, with no event to say so: look again.
  const [, tick] = useState(0)
  useEffect(() => {
    if (working.length === 0) return
    const t = setInterval(() => tick((n) => n + 1), 3000)
    return () => clearInterval(t)
  }, [working.length])
  return <ActivityPanelBody project={project} working={working} />
}

function ActivityPanelBody({ project, working }: { project: string | undefined; working: AgentPresence[] }) {
  const pageId = useDoc((s) => s.pageId)
  const feed = usePresence((s) => (project ? s.feed[project] : undefined)) ?? NO_FEED
  // The dot means "something happened since you last looked", and opening the panel is looking.
  const unseen = usePresence((s) => unseenCount(s, project))
  const show = (f: FeedItem) => {
    const ids = f.ids.filter((id) => useDoc.getState().nodes.has(id))
    if (ids.length === 0) return
    useSel.getState().set(ids)
    zoomToIds(ids)
  }
  return (
    <Panel
      label="Activity"
      icon={I.activity}
      badge={unseen}
      badgeWord="new"
      live={working.filter((a) => !a.doneAt).map((a) => a.colour)}
      onOpenChange={() => {
        // On opening, and again on closing: lines that came in while it was open were seen too.
        if (project) markSeen(project)
      }}
    >
      <PanelHeader title="Activity">
        {working.length > 0 && (
          <span className="pr-1.5 text-[12px] text-ink-3 tabular-nums">
            {working.filter((a) => !a.doneAt).length} working
          </span>
        )}
      </PanelHeader>
      {working.length > 0 && (
        <ul aria-label="Working" className="shrink-0 border-b border-hairline p-1.5">
          {working.map((a) => (
            <WorkingRow key={a.client} a={a} />
          ))}
        </ul>
      )}
      {feed.length === 0 && working.length > 0 ? null : feed.length === 0 ? (
        <Empty art={<IconTile icon={I.activity} />} title="Nothing has happened yet">
          What your agents change on this project, and the tasks you queue, show up here.
        </Empty>
      ) : (
        <ol aria-label="Activity" className="min-h-0 flex-1 overflow-y-auto p-1.5">
          {feed.map((f) => {
            const here = f.page === pageId && f.ids.some((id) => useDoc.getState().nodes.has(id))
            return (
              <li key={f.id}>
                <button
                  type="button"
                  disabled={!here}
                  onClick={() => show(f)}
                  className="flex w-full items-start gap-2.5 rounded-[8px] px-2 py-1.5 text-left enabled:hover:bg-[var(--hover)]"
                >
                  {f.client ? (
                    <span
                      className="mt-[5px] size-2 shrink-0 rounded-full"
                      style={{ background: f.colour ?? 'var(--ink-3)' }}
                    />
                  ) : (
                    <I.user size={13} className="mt-[2px] shrink-0 text-ink-3" />
                  )}
                  <span className="min-w-0 flex-1 text-[12.5px] leading-snug text-ink-2">
                    <span className="font-medium text-ink">{f.who}</span> {f.text}
                  </span>
                  <span className="mt-px shrink-0 text-[11px] text-ink-3 tabular-nums">{ago(f.at)}</span>
                </button>
              </li>
            )
          })}
        </ol>
      )}
    </Panel>
  )
}
