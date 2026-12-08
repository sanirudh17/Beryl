// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The task board's runner (BUILD §9, Doop): queued cards go to agents as slots free up, never past
 * the agent limit (Settings → Agents), and each one runs as its own background chat. Before a card
 * starts, Beryl reserves the ghost frame where its result will land; when its turn ends, the card is
 * done if the agent changed the canvas (or called `complete_task`), else it fails and waits for a
 * retry. Variants are N cards of one brief, side by side, each told to go its own direction.
 */

import { create } from 'zustand'
import { commands, type FrameBox } from '../bindings'
import { runnerTag, shouldRunSharedTask, useCollab } from '../collab/store'
import { memoryApi, useMemory } from '../design/memory'
import { frameBox, useDoc } from '../doc/store'
import { outgoingFor, useAgents } from '../shell/agents'
import { inTauri, useSettings } from '../state/settings'
import { addFeed, board, ensurePresence, forget, refreshBoard, type Task, usePresence } from './presence'
import { onTurnEnd, type RoleId, useAgentSession } from './session'

const PAUSE_KEY = 'beryl.board.paused'

interface RunnerState {
  /** Projects whose board is paused: cards wait, nothing starts. */
  paused: string[]
  togglePaused: (project: string) => void
}

export const useRunner = create<RunnerState>((set, get) => ({
  paused: (() => {
    try {
      const v = JSON.parse(localStorage.getItem(PAUSE_KEY) ?? '[]')
      return Array.isArray(v) ? v : []
    } catch {
      return []
    }
  })(),
  togglePaused(project) {
    const paused = get().paused.includes(project)
      ? get().paused.filter((p) => p !== project)
      : [...get().paused, project]
    set({ paused })
    try {
      localStorage.setItem(PAUSE_KEY, JSON.stringify(paused))
    } catch {}
    void pump()
  },
}))

export interface NewTask {
  title: string
  brief: string
  role: RoleId | null
  /** An agent id, or null for the one chosen in the dock. */
  agent: string | null
  /** 1 for one card; 2–4 for that many variants side by side. */
  variants: number
}

const newId = () => `k${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`

/** Cards whose turn this window started and has not settled. */
const live = new Map<string, { project: string; threadId: string | null }>()

/** Queues one card, or N variant cards of one brief. */
export async function queueTasks(project: string, t: NewTask) {
  const n = Math.max(1, Math.min(4, Math.round(t.variants)))
  const group = n > 1 ? newId() : null
  const page = useDoc.getState().pageId
  const room = useCollab.getState().rooms[project]
  const owner = room ? room.localName : null
  const ownerPeer = room ? room.localPeerId : null
  for (let i = 1; i <= n; i++) {
    await board.put(project, {
      id: newId(),
      title: n > 1 ? `${t.title.trim()} · ${i} of ${n}` : t.title.trim(),
      brief:
        n > 1
          ? `${t.brief.trim()}\n\nDirection ${i} of ${n}: make this one clearly its own direction (layout, type and colour), not a tweak of the others.`.trim()
          : t.brief.trim(),
      status: 'queued',
      page,
      agent: t.agent,
      role: t.role,
      group,
      owner,
      ownerPeer,
      runner: null,
      created: 0,
      updated: 0,
    })
  }
  addFeed(project, {
    client: null,
    who: 'You',
    colour: null,
    text: n > 1 ? `queued ${n} variants of “${t.title.trim()}”` : `queued “${t.title.trim()}”`,
    ids: [],
    page: page ?? '',
    at: Date.now(),
  })
  await refreshBoard(project)
  void pump()
}

export async function retryTask(project: string, id: string) {
  await board.retry(project, id)
  await refreshBoard(project)
  void pump()
}

export async function removeTask(project: string, id: string) {
  await board.remove(project, id)
  await refreshBoard(project)
}

/** A phone-sized slot when the card asks for a mobile screen, else a desktop one. */
function slotSize(t: Task): [number, number] {
  return /\b(mobile|phone|iphone|android|ios app)\b/i.test(`${t.title} ${t.brief}`) ? [390, 844] : [1440, 1024]
}

/** The preview has no Rust side: place the ghost right of every frame and other ghost. */
function previewSlot(project: string, t: Task, w: number, h: number): FrameBox {
  const { nodes, children } = useDoc.getState()
  const boxes = (children.get('') ?? []).map((id) => frameBox(nodes.get(id)))
  for (const o of usePresence.getState().tasks[project] ?? [])
    if (o.id !== t.id && o.slot && (o.status === 'queued' || o.status === 'running'))
      boxes.push({ x: o.slot.x ?? 0, y: o.slot.y ?? 0, w: o.slot.w ?? 0, h: o.slot.h ?? 0 })
  const right = Math.max(...boxes.map((b) => b.x + b.w))
  const top = Math.min(...boxes.map((b) => b.y))
  return { x: Number.isFinite(right) ? right + 120 : 0, y: Number.isFinite(top) ? top : 0, w, h }
}

/** What the agent is told: the card, where to build, and how to report back. */
export function taskPrompt(t: Task): string {
  const s = t.slot
  const where = s
    ? `Build it as one new frame named “${t.title}” at x ${Math.round(s.x ?? 0)}, y ${Math.round(s.y ?? 0)}, ${Math.round(s.w ?? 0)}×${Math.round(s.h ?? 0)}${t.page ? ` on page ${t.page}` : ''}: a ghost frame marks the spot.`
    : ''
  return [
    `Task-board card ${t.id}: “${t.title}”`,
    t.brief,
    where,
    `Start with claim_task("${t.id}") and finish with complete_task("${t.id}", frames, note). If you cannot do it, complete_task with failed: true and the reason.`,
    'Other agents may be working on this canvas at the same time: leave their frames and claimed layers alone.',
  ]
    .filter(Boolean)
    .join('\n\n')
}

async function fail(project: string, t: Task, note: string) {
  await board.put(project, { ...t, status: 'failed', note })
  await refreshBoard(project)
}

async function dispatch(project: string, page: string, t: Task) {
  live.set(t.id, { project, threadId: null })
  // The agent list loads with the dock; the board may run before the dock was ever opened.
  if (!useAgents.getState().list) await useAgents.getState().load()
  const out = outgoingFor(t.agent)
  if (!out) {
    live.delete(t.id)
    await fail(project, t, t.agent ? `${t.agent} is not installed` : 'No agent is installed')
    return
  }
  const [w, h] = slotSize(t)
  let placed: Task
  try {
    placed = inTauri
      ? await commands.taskPlace(project, t.id, page, w, h)
      : await board.put(project, { ...t, page: t.page ?? page, slot: t.slot ?? previewSlot(project, t, w, h) })
  } catch (e) {
    live.delete(t.id)
    await fail(project, t, String(e))
    return
  }
  await refreshBoard(project)
  const threadId = await useAgentSession.getState().runInBackground({
    title: t.title,
    role: (t.role as RoleId | null) ?? null,
    taskId: t.id,
    page: placed.page ?? page,
    out: { ...out, text: taskPrompt(placed) },
  })
  live.set(t.id, { project, threadId })
  const thread = useAgentSession.getState().threads[threadId]
  const turnId = thread?.activeTurnId
  if (!turnId || turnId === 'pending') {
    // The agent could not start (not signed in, the preview, …): the card waits for a retry.
    const err = thread?.messages.at(-1)?.error ?? 'The agent could not start'
    live.delete(t.id)
    await fail(project, placed, err)
    return
  }
  try {
    await commands.taskAssign(project, t.id, `agent:${out.agentId}-${turnId.slice(0, 6)}`)
  } catch {
    // Already claimed by the agent itself under the same name; nothing to do.
  }
  await refreshBoard(project)
}

let pumping = false

/** How long a reservation waits for the room to agree before an agent starts (LAN and WebRTC
 * round trips are well under this; concurrent reservations converge to one winner). */
export const RESERVE_SETTLE_MS = 1200

/**
 * In a room, reserves `candidates` for this peer and keeps only those the room agrees are ours
 * after the settle window, so two peers never start agents on the same card (D-155).
 */
async function reserveInRoom(project: string, localPeerId: string, roomPeerIds: string[], candidates: Task[]) {
  const me = runnerTag(localPeerId)
  const reserved: string[] = []
  for (const t of candidates) {
    const stale = t.runner && t.runner !== me && !roomPeerIds.some((id) => runnerTag(id) === t.runner) ? t.runner : null
    try {
      await commands.taskReserve(project, t.id, me, stale)
      reserved.push(t.id)
    } catch {
      // Someone else holds it, or it already started.
    }
  }
  if (reserved.length === 0) return []
  await new Promise((r) => setTimeout(r, RESERVE_SETTLE_MS))
  await refreshBoard(project)
  const latest = usePresence.getState().tasks[project] ?? []
  return latest.filter((t) => reserved.includes(t.id) && t.status === 'queued' && t.runner === me && !live.has(t.id))
}

/** Starts queued cards of the open project while agent slots are free. */
export async function pump() {
  if (pumping) return
  pumping = true
  try {
    const { project, pageId } = useDoc.getState()
    if (!project || !pageId || useRunner.getState().paused.includes(project.id)) return
    const limit = useSettings.getState().settings.agentLimit || 4
    const busy = Object.values(useAgentSession.getState().threads).filter((t) => t.activeTurnId).length
    let free = limit - busy
    const rawQueued = (usePresence.getState().tasks[project.id] ?? []).filter(
      (t) => t.status === 'queued' && !live.has(t.id),
    )
    if (rawQueued.length === 0) return
    const collab = useCollab.getState()
    const room = collab.rooms[project.id]
    if (room && !useAgents.getState().list) await useAgents.getState().load()
    const installedAgentIds = (useAgents.getState().list ?? []).filter((a) => a.path).map((a) => a.id)
    const roomPeerIds = (room?.peers ?? []).map((p) => p.peerId)
    let queued = rawQueued.filter((t) =>
      shouldRunSharedTask(t, {
        inRoom: !!room,
        localPeerId: room?.localPeerId ?? null,
        localRole: room?.localRole ?? null,
        runSharedCards: collab.runSharedCards,
        installedAgentIds,
        roomPeerIds,
      }),
    )
    if (room && inTauri) {
      queued = await reserveInRoom(project.id, room.localPeerId, roomPeerIds, queued.slice(0, Math.max(0, free)))
    }
    for (const t of queued) {
      if (free <= 0) break
      free--
      await dispatch(project.id, pageId, t)
    }
  } finally {
    pumping = false
  }
}

/** Asks the distiller for rules, at most once a minute per project. */
const lastDistill = new Map<string, number>()
async function distillSoon(project: string) {
  const now = Date.now()
  if (now - (lastDistill.get(project) ?? 0) < 60_000) return
  lastDistill.set(project, now)
  const found = await memoryApi.distill(project).catch(() => [])
  if (found.length) await useMemory.getState().load(project)
}

let started = false

/** Wires the runner: settle cards as their turns end, and start more as slots and cards appear. */
export function ensureTaskRunner() {
  if (started) return
  started = true
  ensurePresence()
  onTurnEnd((thread, message) => {
    if (message.client) setTimeout(() => forget(message.client as string), 1500)
    const id = thread.taskId
    const project = thread.projectId
    // The user's feedback may now repeat: look for rules once the thread is saved (D-157).
    if (project && message.role === 'assistant') setTimeout(() => void distillSoon(project), 2500)
    if (!id || !project || message.role !== 'assistant') {
      void pump()
      return
    }
    live.delete(id)
    const client =
      message.client ?? (message.agentId && message.turnId ? `${message.agentId}-${message.turnId.slice(0, 6)}` : null)
    const owner = client ? `agent:${client}` : ''
    const failed = message.state !== 'done' || !message.card
    const note = failed
      ? (message.error ??
        (message.state === 'cancelled' ? 'Stopped before it finished' : 'Finished without changing the canvas'))
      : (message.text.trim().split('\n')[0]?.slice(0, 140) ?? null)
    const settle = inTauri && owner ? commands.taskSettle(project, id, owner, failed, note) : Promise.resolve(null)
    void settle
      .catch(() => null)
      .then(() => refreshBoard(project))
      .then(() => pump())
  })
  usePresence.subscribe((s, p) => {
    if (s.tasks !== p.tasks) void pump()
  })
  useSettings.subscribe((s, p) => {
    if (s.settings.agentLimit !== p.settings.agentLimit) void pump()
  })
  useCollab.subscribe((s, p) => {
    if (s.runSharedCards !== p.runSharedCards || s.rooms !== p.rooms) void pump()
  })
}
