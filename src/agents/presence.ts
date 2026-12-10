// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Several agents on one canvas (BUILD §9). Each agent turn has its own MCP client name; this store
 * gives each one an identity (agent, model, chat) and a colour, follows where it works from its tool
 * calls (`agent-activity`), keeps the activity feed, and mirrors claims and the task board
 * (`board-changed`). In the browser preview the board lives in memory, so it can be seen and tested.
 */

import { listen } from '@tauri-apps/api/event'
import { create } from 'zustand'
import { type Claim, commands, type Task_Deserialize, type Task_Serialize } from '../bindings'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { type DockMessage, type Thread, useAgentSession } from './session'

export type Task = Task_Serialize

/** Agent colours, apart from the selection blue, distinct in light and dark. */
export const AGENT_COLOURS = ['#e8590c', '#0ca678', '#ae3ec9', '#d6336c', '#1098ad', '#e67700'] as const

/** One agent turn as the canvas shows it. */
export interface AgentPresence {
  client: string
  agentId: string
  /** "Opus 5.5" or the agent's name. */
  label: string
  colour: string
  threadId: string | null
  project: string
  page: string
  /** The layers its latest call touched or looked at: where its cursor goes. */
  focus: string[]
  at: number
}

export interface FeedItem {
  id: string
  /** The agent's client, or null for you. */
  client: string | null
  who: string
  colour: string | null
  text: string
  ids: string[]
  page: string
  at: number
}

/** The `agent-activity` event (Rust `mcp::tools::AgentActivity`). */
export interface AgentActivity {
  client: string
  project: string
  page: string
  tool: string
  write: boolean
  ok: boolean
  ids: string[]
  created: string[]
  changed: string[]
  deleted: string[]
  name: string | null
  at: number
}

interface PresenceState {
  agents: Record<string, AgentPresence>
  feed: Record<string, FeedItem[]>
  claims: Record<string, Claim[]>
  tasks: Record<string, Task[]>
  /** When you last looked at each project's activity feed: newer lines light the Activity dot. */
  seen: Record<string, number>
}

export const usePresence = create<PresenceState>(() => ({ agents: {}, feed: {}, claims: {}, tasks: {}, seen: {} }))

/** An agent with no call for this long has gone quiet: its cursor goes and its colour frees up. */
export const STALE_MS = 60_000

/** You looked at a project's feed: what is there now is no longer new. */
export function markSeen(project: string) {
  usePresence.setState((s) => ({ seen: { ...s.seen, [project]: Date.now() } }))
}

/** Feed lines on a project newer than your last look (your own edits never count). */
export function unseenCount(s: PresenceState, project: string | undefined): number {
  if (!project) return 0
  const since = s.seen[project] ?? 0
  let n = 0
  for (const f of s.feed[project] ?? []) {
    if (f.at <= since) break
    if (f.client) n++
  }
  return n
}

/** Drops agents that have gone quiet. External agents (Claude Code, Codex…) never end a turn here. */
export function pruneQuiet(now = Date.now()) {
  usePresence.setState((s) => {
    const quiet = Object.values(s.agents).filter((a) => now - a.at >= STALE_MS)
    if (quiet.length === 0) return s
    const agents = { ...s.agents }
    for (const a of quiet) delete agents[a.client]
    return { agents }
  })
}

const FEED_MAX = 200
let seq = 0

/** The chat and message a client belongs to, if it is one of this window's turns. */
export function turnOf(client: string): { thread: Thread; message: DockMessage } | null {
  for (const thread of Object.values(useAgentSession.getState().threads))
    for (const message of thread.messages) if (message.client === client) return { thread, message }
  return null
}

/** The first colour no other live agent is using, so two agents never share one. */
function pickColour(client: string): string {
  const agents = usePresence.getState().agents
  const mine = agents[client]?.colour
  if (mine) return mine
  const used = new Set(Object.values(agents).map((a) => a.colour))
  return (
    AGENT_COLOURS.find((c) => !used.has(c)) ??
    AGENT_COLOURS[Object.keys(agents).length % AGENT_COLOURS.length] ??
    AGENT_COLOURS[0]
  )
}

const NAMES: Record<string, string> = {
  claude: 'Claude Code',
  'claude-code': 'Claude Code',
  codex: 'Codex',
  opencode: 'OpenCode',
  pi: 'Pi',
  grok: 'Grok Build',
  antigravity: 'Antigravity',
  cursor: 'Cursor',
}

/** A readable name for an agent id or an external client's name. */
export function agentName(id: string): string {
  return NAMES[id] ?? id.charAt(0).toUpperCase() + id.slice(1)
}

/** "claude" for `claude-3fa2c1`; the agent id is the client name before its turn suffix. */
function agentOfClient(client: string): string {
  return client.replace(/-[0-9a-f]{6}$/, '')
}

/** "the hero" or "Pricing": the frame a layer sits in, for feed lines. */
function frameName(id: string | undefined): string | null {
  if (!id) return null
  const { nodes } = useDoc.getState()
  let n = nodes.get(id)
  while (n?.parent) n = nodes.get(n.parent)
  return n?.name ?? null
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`

/** The feed line for one call, or null for calls the feed does not list. */
export function feedLine(a: AgentActivity): string | null {
  if (!a.ok || !a.write) return null
  const name = a.name ? `“${a.name}”` : null
  switch (a.tool) {
    case 'create_frame':
      return `created frame ${name ?? frameName(a.created[0]) ?? ''}`.trim()
    case 'delete_frames':
      return `deleted ${plural(a.ids.length, 'frame')}`
    case 'update_frame':
      return `moved or resized ${frameName(a.ids[0]) ?? 'a frame'}`
    case 'duplicate_frames':
      return `duplicated ${plural(a.ids.length, 'frame')}`
    case 'claim_nodes':
      return `claimed ${plural(a.ids.length, 'layer')}`
    case 'release_nodes':
      return null
    case 'claim_task':
      return `took a task`
    case 'complete_task':
      return `finished a task`
    case 'select_nodes':
    case 'zoom_to':
    case 'show_page':
      return null
  }
  const parts = [
    a.created.length > 0 ? `added ${plural(a.created.length, 'layer')}` : null,
    a.changed.length > 0 ? `changed ${plural(a.changed.length, 'layer')}` : null,
    a.deleted.length > 0 ? `removed ${plural(a.deleted.length, 'layer')}` : null,
  ].filter(Boolean)
  if (parts.length === 0) return null
  const where = frameName(a.created[0] ?? a.changed[0] ?? a.ids[0])
  return `${parts.join(', ')}${where ? ` in ${where}` : ''}`
}

/** Adds a line to a project's feed, folding it into the agent's previous line on the same frame. */
export function addFeed(project: string, item: Omit<FeedItem, 'id'>) {
  usePresence.setState((s) => {
    const list = s.feed[project] ?? []
    return { feed: { ...s.feed, [project]: [{ ...item, id: `f${++seq}` }, ...list].slice(0, FEED_MAX) } }
  })
}

export function applyActivity(a: AgentActivity) {
  const turn = turnOf(a.client)
  const agentId = turn?.message.agentId ?? agentOfClient(a.client)
  // An external client or a turn from another window: the agent's own name ("Claude Code").
  const label = turn?.message.modelLabel ?? agentName(agentId)
  const colour = pickColour(a.client)
  const focus = [...a.created, ...a.changed, ...a.ids].filter((id) => !a.deleted.includes(id)).slice(0, 24)
  usePresence.setState((s) => {
    const prev = s.agents[a.client]
    return {
      agents: {
        ...s.agents,
        [a.client]: {
          client: a.client,
          agentId,
          label,
          colour,
          threadId: turn?.thread.id ?? null,
          project: a.project,
          page: a.page,
          focus: focus.length > 0 ? focus : (prev?.focus ?? []),
          at: a.at || Date.now(),
        },
      },
    }
  })
  const text = feedLine(a)
  if (text)
    addFeed(a.project, {
      client: a.client,
      who: label,
      colour,
      text,
      ids: [...a.created, ...a.changed, ...a.ids].slice(0, 24),
      page: a.page,
      at: a.at || Date.now(),
    })
}

/** An agent's turn ended: its cursor goes, its colour frees up. */
export function forget(client: string) {
  usePresence.setState((s) => {
    if (!s.agents[client]) return s
    const agents = { ...s.agents }
    delete agents[client]
    return { agents }
  })
}

// ---------- the board ----------

/** The preview's in-memory board, keyed by project (the desktop app keeps it in the project). */
const memory = new Map<string, Task[]>()

export const board = {
  async list(project: string): Promise<Task[]> {
    return inTauri ? commands.tasksList(project) : [...(memory.get(project) ?? [])]
  },
  async put(project: string, task: Task_Deserialize): Promise<Task> {
    if (inTauri) return commands.taskPut(project, task)
    const now = Date.now()
    const list = memory.get(project) ?? []
    const prev = list.find((t) => t.id === task.id)
    const t = {
      brief: '',
      page: null,
      agent: null,
      role: null,
      group: null,
      assignee: null,
      owner: null,
      ownerPeer: null,
      runner: null,
      slot: null,
      result: [],
      note: null,
      attempts: 0,
      ...prev,
      ...task,
      created: prev?.created ?? now,
      updated: now,
    } as Task
    memory.set(
      project,
      [...list.filter((x) => x.id !== t.id), t].sort((a, b) => (a.created ?? 0) - (b.created ?? 0)),
    )
    return t
  },
  async remove(project: string, id: string) {
    if (inTauri) return commands.taskRemove(project, id)
    memory.set(
      project,
      (memory.get(project) ?? []).filter((t) => t.id !== id),
    )
  },
  async retry(project: string, id: string): Promise<Task | null> {
    if (inTauri) return commands.taskRetry(project, id)
    const t = memory.get(project)?.find((x) => x.id === id)
    return t ? board.put(project, { ...t, status: 'queued', assignee: null, note: null }) : null
  },
}

/** Re-reads a project's tasks and claims (after `board-changed`, or when it opens). */
export async function refreshBoard(project: string) {
  const [tasks, claims] = await Promise.all([
    board.list(project).catch(() => [] as Task[]),
    // The preview has no claims of its own; keep whatever is shown.
    inTauri
      ? commands.claimsList(project).catch(() => [] as Claim[])
      : Promise.resolve(usePresence.getState().claims[project] ?? []),
  ])
  usePresence.setState((s) => ({ tasks: { ...s.tasks, [project]: tasks }, claims: { ...s.claims, [project]: claims } }))
}

let started = false

/** Subscribes once to the Rust presence events, and keeps the open project's board fresh. */
export function ensurePresence() {
  if (started) return
  started = true
  const project = () => useDoc.getState().project?.id
  useDoc.subscribe((d, p) => {
    if (d.project?.id && d.project.id !== p.project?.id) void refreshBoard(d.project.id)
  })
  if (project()) void refreshBoard(project() as string)
  // Claims expire on their own; look again now and then while any are held. Quiet agents go too.
  setInterval(() => {
    pruneQuiet()
    const id = project()
    if (id && (usePresence.getState().claims[id]?.length ?? 0) > 0) void refreshBoard(id)
  }, 15_000)
  if (!inTauri) return
  void listen<AgentActivity>('agent-activity', (e) => applyActivity(e.payload))
  void listen<{ project: string }>('board-changed', (e) => void refreshBoard(e.payload.project))
}
