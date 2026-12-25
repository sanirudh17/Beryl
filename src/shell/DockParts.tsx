// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Pieces of the agent dock (BUILD §6, step 8): the chat menu, the plan checklist, the turn card
 * with Undo turn and Restore to here, queued follow-ups, the `@` and `/` suggestion list, the
 * ACP/Direct switch, and design-mode picks.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Popover from '@radix-ui/react-popover'
import { useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import type { SlashCommand } from '../agents/commands'
import {
  canTell,
  type DockMessage,
  type PlanItem,
  ROLES,
  type RoleId,
  useAgentSession,
  useThread,
} from '../agents/session'
import { zoomToIds } from '../canvas/commands'
import { useGrab } from '../canvas/grab'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { useChangeReview } from '../review/ChangeReview'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Segmented, Tip } from '../ui/kit'
import { hasBothModes, useAgents } from './agents'

/** "just now", "5 min", "3 h", "Mon", "12 Mar". */
function ago(ms: number): string {
  const s = (Date.now() - ms) / 1000
  if (s < 60) return 'just now'
  if (s < 3600) return `${Math.floor(s / 60)} min`
  if (s < 86400) return `${Math.floor(s / 3600)} h`
  const d = new Date(ms)
  return s < 7 * 86400
    ? d.toLocaleDateString(undefined, { weekday: 'short' })
    : d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
}

/** The dock's title: the open chat, with every chat of the project one click away. */
export function ChatMenu() {
  const { threads, activeId, saved, projectId, newChat, sideChat, openChat, deleteChat, pinned, togglePin } =
    useAgentSession(
      useShallow((s) => ({
        threads: s.threads,
        activeId: s.activeId,
        saved: s.saved,
        projectId: s.projectId,
        newChat: s.newChat,
        sideChat: s.sideChat,
        openChat: s.openChat,
        deleteChat: s.deleteChat,
        pinned: s.pinned,
        togglePin: s.togglePin,
      })),
    )
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const title = threads[activeId]?.title ?? 'New chat'
  const canSide = (threads[activeId]?.messages.length ?? 0) > 0
  // Chats in memory, then saved ones not in memory: pinned first, then working, then newest.
  const live = Object.values(threads).filter((t) => t.projectId === projectId && t.messages.length > 0)
  const all = [
    ...live.map((t) => ({ id: t.id, title: t.title, updated: t.updated, busy: !!t.activeTurnId })),
    ...saved
      .filter((x) => !threads[x.id])
      .map((x) => ({ id: x.id, title: x.title, updated: x.updated ?? 0, busy: false })),
  ]
    .map((r) => ({ ...r, pinned: pinned.includes(r.id) }))
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || Number(b.busy) - Number(a.busy) || b.updated - a.updated)
  const q = query.trim().toLowerCase()
  const rows = q ? all.filter((r) => r.title.toLowerCase().includes(q)) : all
  return (
    <Popover.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (!o) setQuery('')
      }}
    >
      <Popover.Trigger asChild>
        <button
          type="button"
          aria-label={`Chats: ${title}`}
          className="flex h-7 min-w-0 items-center gap-1 rounded-control px-1.5 text-left transition-colors motion hover:bg-[var(--hover)] data-[state=open]:bg-[var(--press)]"
        >
          <span className="t-panel-title truncate text-ink">{title === 'New chat' ? 'Agent' : title}</span>
          <I.chevronDown size={13} className="shrink-0 text-ink-3" />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={6}
          className="pop glass-pop z-50 flex w-[300px] flex-col p-1.5 outline-none"
          aria-label="Chats"
        >
          <button
            type="button"
            className="menu-row w-full text-left hover:bg-[var(--hover)]"
            onClick={() => {
              newChat()
              setOpen(false)
            }}
          >
            <I.plus size={15} className="text-ink-2" />
            <span className="flex-1">New chat</span>
          </button>
          {canSide && (
            <button
              type="button"
              className="menu-row w-full text-left hover:bg-[var(--hover)]"
              onClick={() => {
                sideChat()
                setOpen(false)
              }}
            >
              <I.comment size={15} className="text-ink-2" />
              <span className="flex-1">Side chat from this one</span>
            </button>
          )}
          {all.length > 5 && (
            <div className="field mx-0.5 my-1 flex h-8 items-center gap-1.5 px-2">
              <I.search size={13} className="shrink-0 text-ink-3" />
              <input
                aria-label="Search chats"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search chats"
                className="min-w-0 flex-1 bg-transparent text-[12.5px] outline-none"
              />
            </div>
          )}
          {rows.length > 0 && <div className="menu-label">Chats in this project</div>}
          {q && rows.length === 0 && <p className="px-2 py-3 text-[12px] text-ink-3">No chat matches “{query}”.</p>}
          <div className="max-h-[300px] overflow-y-auto">
            {rows.map((r) => (
              <div
                key={r.id}
                className={cx(
                  'group menu-row w-full gap-2 pr-1 hover:bg-[var(--hover)]',
                  r.id === activeId && 'bg-[var(--hover)]',
                )}
              >
                <button
                  type="button"
                  className="flex min-w-0 flex-1 items-center gap-2 text-left"
                  onClick={() => {
                    void openChat(r.id)
                    setOpen(false)
                  }}
                >
                  {r.pinned && !r.busy ? (
                    <I.pin size={13} className="shrink-0 text-ink-3" />
                  ) : r.busy ? (
                    <span
                      role="img"
                      aria-label="Working"
                      className="size-1.5 shrink-0 animate-pulse rounded-full bg-accent"
                    />
                  ) : (
                    <I.comment size={14} className="shrink-0 text-ink-3" />
                  )}
                  <span className="min-w-0 flex-1 truncate text-[12.5px]">{r.title}</span>
                  <span className="shrink-0 text-[11px] text-ink-3 tabular-nums group-hover:hidden">
                    {ago(r.updated)}
                  </span>
                </button>
                <button
                  type="button"
                  aria-label={r.pinned ? `Unpin ${r.title}` : `Pin ${r.title}`}
                  aria-pressed={r.pinned}
                  onClick={() => togglePin(r.id)}
                  className="hidden size-6 shrink-0 items-center justify-center rounded-[6px] text-ink-3 hover:bg-[var(--press)] hover:text-ink group-hover:flex focus-visible:flex"
                >
                  {r.pinned ? <I.unpin size={13} /> : <I.pin size={13} />}
                </button>
                <button
                  type="button"
                  aria-label={`Delete ${r.title}`}
                  onClick={() => void deleteChat(r.id)}
                  className="hidden size-6 shrink-0 items-center justify-center rounded-[6px] text-ink-3 hover:bg-[var(--press)] hover:text-ink group-hover:flex focus-visible:flex"
                >
                  <I.trash size={13} />
                </button>
              </div>
            ))}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

/** An agent's plan as a checklist (BUILD §6). */
export function PlanList({ plan }: { plan: PlanItem[] }) {
  const done = plan.filter((p) => p.status === 'completed').length
  return (
    <section
      aria-label="Plan"
      className="rounded-[10px] bg-surface-2 px-2.5 py-2 shadow-[inset_0_0_0_1px_var(--hairline)]"
    >
      <p className="mb-1.5 flex items-center gap-1.5 text-[11px] font-medium text-ink-2">
        <I.tasks size={13} className="text-ink-3" />
        Plan
        <span className="font-normal text-ink-3 tabular-nums">
          {done} of {plan.length}
        </span>
      </p>
      <ul className="flex flex-col gap-1">
        {plan.map((p, i) => (
          <li
            // biome-ignore lint/suspicious/noArrayIndexKey: plan steps have no ids and arrive whole
            key={i}
            className="flex items-start gap-2 text-[12px] leading-[17px]"
          >
            <span
              aria-hidden
              className={cx(
                'mt-[3px] flex size-[11px] shrink-0 items-center justify-center rounded-full',
                p.status === 'completed'
                  ? 'bg-ink-3 text-surface'
                  : p.status === 'in_progress'
                    ? 'shadow-[inset_0_0_0_1.5px_var(--accent)]'
                    : 'shadow-[inset_0_0_0_1.5px_var(--border)]',
              )}
            >
              {p.status === 'completed' && <I.check size={8} strokeWidth={3} />}
              {p.status === 'in_progress' && <span className="size-[5px] rounded-full bg-accent" />}
            </span>
            <span
              className={cx(
                p.status === 'completed' ? 'text-ink-3 line-through decoration-[var(--border)]' : 'text-ink',
              )}
            >
              {p.content}
            </span>
            <span className="sr-only">
              {p.status === 'completed' ? '(done)' : p.status === 'in_progress' ? '(in progress)' : ''}
            </span>
          </li>
        ))}
      </ul>
    </section>
  )
}

const GROUP_LABEL: Record<string, string> = {
  added: 'added',
  removed: 'removed',
  text: 'text',
  layout: 'layout',
  colour: 'colour',
  other: 'other',
}

/** What a turn changed, with Undo turn and Restore to here (BUILD §6, turn cards). */
export function TurnCardView({ msg }: { msg: DockMessage }) {
  const { undoTurn, restoreTurn } = useAgentSession(
    useShallow((s) => ({ undoTurn: s.undoTurn, restoreTurn: s.restoreTurn })),
  )
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const card = msg.card
  if (!card?.after || !card.changes) return null
  const counts = new Map<string, number>()
  for (const c of card.changes) counts.set(c.group, (counts.get(c.group) ?? 0) + 1)
  const n = card.changes.length
  const here = useDoc.getState().project?.id === card.project
  const run = async (f: () => Promise<string | null>) => {
    setBusy(true)
    setError(await f())
    setBusy(false)
  }
  const select = () => {
    const live = card.changes?.map((c) => c.id).filter((id) => useDoc.getState().nodes.has(id)) ?? []
    if (live.length === 0) return
    useSel.getState().set(live)
    zoomToIds(live)
  }
  return (
    <section
      aria-label="Turn changes"
      className="flex flex-col gap-2 rounded-[10px] bg-surface-2 px-2.5 py-2 shadow-[inset_0_0_0_1px_var(--hairline)]"
    >
      <div className="flex items-center gap-2 text-[12px]">
        <button
          type="button"
          onClick={select}
          disabled={!here}
          className="font-medium text-ink hover:underline disabled:no-underline"
        >
          {n} {n === 1 ? 'layer' : 'layers'} changed
        </button>
        <span className="min-w-0 truncate text-[11px] text-ink-3">
          {[...counts]
            .map(([g, k]) => `${k} ${GROUP_LABEL[g] ?? g}`)
            .slice(0, 4)
            .join(' · ')}
        </span>
      </div>
      {/* Both stay offered: Restore to here brings an undone turn back. */}
      <div className="flex items-center gap-1.5">
        <Button
          size="sm"
          disabled={busy || !here || card.action === 'undone'}
          onClick={() => void run(() => undoTurn(msg.id))}
        >
          Undo turn
        </Button>
        <Button size="sm" disabled={busy || !here} onClick={() => void run(() => restoreTurn(msg.id))}>
          Restore to here
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={!here || !inTauri}
          onClick={() => useChangeReview.getState().open(card)}
        >
          Review changes
        </Button>
        {card.action && (
          <span role="status" className="min-w-0 truncate pl-1 text-[11px] text-ink-3">
            {card.action === 'undone' ? 'Undone' : 'Restored'}
          </span>
        )}
      </div>
      {!here && <p className="text-[11px] text-ink-3">Open this project to undo or restore.</p>}
      {error && <p className="text-[11px] text-ink-2">{error}</p>}
    </section>
  )
}

/** Follow-ups written while the agent works; each goes when the turn before it ends. */
export function QueueList() {
  const queue = useThread((t) => t.queue)
  const { unqueue, tell } = useAgentSession.getState()
  const running = useThread((t) => !!t.messages.find((m) => m.turnId === t.activeTurnId)?.client)
  if (queue.length === 0) return null
  return (
    <ul aria-label="Queued messages" className="flex flex-col gap-1 px-3 pt-2.5">
      {queue.map((q) => (
        <li
          key={q.id}
          className="flex items-center gap-2 rounded-[8px] bg-surface-2 py-1 pr-1 pl-2.5 text-[11.5px] shadow-[inset_0_0_0_1px_var(--hairline)]"
        >
          <I.clock size={12} className="shrink-0 text-ink-3" />
          <span className="min-w-0 flex-1 truncate text-ink-2">{q.text}</span>
          {q.told ? (
            <span role="status" className="shrink-0 px-1.5 text-ink-3">
              With its next step
            </span>
          ) : (
            running &&
            canTell(q) && (
              <Tip label="The agent hears it with its next step, without stopping">
                <button
                  type="button"
                  onClick={() => void tell(q.id)}
                  className="h-5 shrink-0 rounded-[5px] px-1.5 text-ink-2 hover:bg-[var(--hover)] hover:text-ink"
                >
                  Tell now
                </button>
              </Tip>
            )
          )}
          <button
            type="button"
            aria-label="Remove queued message"
            disabled={q.told}
            onClick={() => unqueue(q.id)}
            className="flex size-5 shrink-0 items-center justify-center rounded-[5px] text-ink-3 hover:bg-[var(--hover)] hover:text-ink disabled:hidden"
          >
            <I.close size={10} />
          </button>
        </li>
      ))}
    </ul>
  )
}

export type Suggestion =
  | { kind: 'slash'; cmd: SlashCommand }
  | { kind: 'layer'; id: string; name: string; tag: string; frame: string }

/** The `@` layer and `/` command list above the composer; the composer owns the keys. */
export function SuggestList({
  items,
  index,
  onPick,
}: {
  items: Suggestion[]
  index: number
  onPick: (s: Suggestion) => void
}) {
  if (items.length === 0) return null
  return (
    <div
      role="listbox"
      aria-label={items[0]?.kind === 'slash' ? 'Commands' : 'Layers'}
      className="pop glass-pop absolute right-2 bottom-full left-2 z-40 mb-2 max-h-[232px] overflow-y-auto p-1.5"
    >
      {items.map((s, i) => (
        <button
          key={s.kind === 'slash' ? s.cmd.name : s.id}
          type="button"
          role="option"
          aria-selected={i === index}
          // Keeps focus in the composer.
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => onPick(s)}
          className={cx('menu-row w-full gap-2 text-left', i === index && 'bg-[var(--hover)]')}
        >
          {s.kind === 'slash' ? (
            <>
              <span className="w-[86px] shrink-0 font-mono text-[12px] text-ink">
                /{s.cmd.name}
                {s.cmd.args && <span className="text-ink-3"> {s.cmd.args}</span>}
              </span>
              <span className="min-w-0 flex-1 truncate text-[11.5px] text-ink-3">{s.cmd.hint}</span>
            </>
          ) : (
            <>
              <I.layers size={14} className="shrink-0 text-ink-3" />
              <span className="min-w-0 flex-1 truncate text-[12.5px]">{s.name}</span>
              <span className="shrink-0 truncate text-[11px] text-ink-3">{s.frame}</span>
            </>
          )}
        </button>
      ))}
    </div>
  )
}

/** Layers whose name or tag matches what follows `@`, frames first. */
export function matchLayers(query: string, limit = 8): Suggestion[] {
  const { nodes, children } = useDoc.getState()
  const q = query.toLowerCase()
  const frames = new Set(children.get('') ?? [])
  const out: Suggestion[] = []
  for (const n of nodes.values()) {
    const name = n.name ?? ''
    if (!name) continue
    if (q && !name.toLowerCase().includes(q)) continue
    const frame = nodes.get(n.root ?? n.id)?.name ?? ''
    out.push({ kind: 'layer', id: n.id, name, tag: n.tag, frame: frames.has(n.id) ? 'Frame' : frame })
  }
  out.sort((a, b) => {
    const fa = a.kind === 'layer' && a.frame === 'Frame' ? 0 : 1
    const fb = b.kind === 'layer' && b.frame === 'Frame' ? 0 : 1
    return fa - fb
  })
  return out.slice(0, limit)
}

/** ACP or Direct for the chosen agent, where both work here (BUILD §6, the mode picker). */
export function ConnectionSwitch({ agentId }: { agentId: string }) {
  const { acp, protocols, setProtocol } = useAgents(
    useShallow((s) => ({ acp: s.acp, protocols: s.protocols, setProtocol: s.setProtocol })),
  )
  if (!hasBothModes({ acp }, agentId)) return null
  const value = protocols[agentId] === 'direct' ? 'direct' : 'acp'
  return (
    <div className="flex flex-col gap-1.5 border-b border-hairline px-3 py-2.5">
      <div className="flex items-center gap-2">
        <span className="flex-1 text-[12px] text-ink-2">Connection</span>
        <Segmented
          size="sm"
          even
          label="Connection"
          value={value}
          onChange={(v) => setProtocol(agentId, v)}
          options={[
            { value: 'acp', label: 'ACP' },
            { value: 'direct', label: 'Direct' },
          ]}
        />
      </div>
      {value === 'direct' && (
        <p className="text-[11px] leading-4 text-ink-3">
          {agentId === 'grok'
            ? 'Direct runs one headless turn with no approvals mid-run.'
            : 'Uses the agent’s own protocol. Permission cards need ACP.'}
        </p>
      )}
    </div>
  )
}

/** Design-mode picks in the composer: numbered, with their crop, one click selects. */
export function PickChips() {
  const { chips, remove } = useGrab(useShallow((s) => ({ chips: s.chips, remove: s.remove })))
  if (chips.length === 0) return null
  return (
    <div className="flex flex-wrap gap-1.5 px-3 pt-2.5">
      {chips.map((c, i) => (
        <span
          key={c.id}
          className="inline-flex max-w-full items-center gap-1.5 rounded-[8px] bg-surface-2 py-1 pr-1 pl-1 text-[11px] text-ink-2 shadow-[inset_0_0_0_1px_var(--hairline)]"
          title={c.path}
        >
          <button
            type="button"
            onClick={() => {
              useSel.getState().set([c.id])
              zoomToIds([c.id])
            }}
            className="flex min-w-0 items-center gap-1.5 text-left hover:text-ink"
          >
            <span className="relative flex size-7 shrink-0 items-center justify-center overflow-hidden rounded-[5px] bg-[var(--canvas)] shadow-[inset_0_0_0_1px_var(--hairline)]">
              {c.crop ? (
                <img src={`data:image/png;base64,${c.crop}`} alt="" className="size-full object-contain" />
              ) : (
                <I.design size={13} className="text-ink-3" />
              )}
              <span className="absolute -top-px -left-px flex h-3.5 min-w-3.5 items-center justify-center rounded-br-[5px] bg-accent px-[3px] text-[9px] font-semibold text-[var(--on-accent)] tabular-nums">
                {i + 1}
              </span>
            </span>
            <span className="max-w-[120px] truncate font-medium">{c.name}</span>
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
  )
}

/** The role this chat's agent plays (BUILD §9): Designer, Critic, Systems, Copy or Layout. */
export function RoleMenu() {
  const role = useThread((t) => t.role)
  const setRole = useAgentSession((s) => s.setRole)
  return (
    <Menu.Root>
      <Menu.Trigger asChild>
        <IconButton icon={I.people} label={role ? `Role: ${role}` : 'Role: none'} active={!!role} className="size-7" />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content align="end" sideOffset={6} className="pop glass-pop z-50 w-64 p-1.5">
          <Menu.Label className="menu-label">The agent’s role in this chat</Menu.Label>
          <Menu.RadioGroup value={role ?? 'none'} onValueChange={(v) => setRole(v === 'none' ? null : (v as RoleId))}>
            {[...ROLES, { id: 'none', hint: 'No role brief.' }].map((r) => (
              <Menu.RadioItem key={r.id} value={r.id} className="menu-row menu-row-tall items-start">
                <span className="flex min-w-0 flex-1 flex-col">
                  <span>{r.id === 'none' ? 'No role' : r.id}</span>
                  <span className="text-[11px] text-ink-3">{r.hint}</span>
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
