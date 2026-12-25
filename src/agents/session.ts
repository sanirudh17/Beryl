// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The agent dock's chats (BUILD §6, step 8):
 * - threads per project, saved in the project's own database and listed in the dock;
 * - each thread has its own messages, running turn, queued follow-ups, access mode, "always"
 *   list and agent sessions to resume, so a chat keeps streaming while another one is open;
 * - every message carries a `<beryl_context>` block (project, page, selection with sizes, the
 *   visible area, mentions and design-mode picks), images, text files and links;
 * - each turn is bracketed by two checkpoints, so its card can list what changed, undo the turn
 *   or restore the canvas to how it was right after it;
 * - Rust's `agent-turn-event` stream (Direct and ACP alike) fills messages: text, thoughts,
 *   tool rows, plans, permission cards and the end of the turn.
 */

import { convertFileSrc } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { create } from 'zustand'
import { commands, type ThreadSummary } from '../bindings'
import { type GrabbedElement, useGrab } from '../canvas/grab'
import { localRect } from '../canvas/measure'
import { useSel } from '../canvas/selection'
import { useMemory } from '../design/memory'
import { useDesign } from '../design/system'
import { contextLines } from '../design/taste'
import { useDoc } from '../doc/store'
import { toBox } from '../doc/types'
import { marksOf } from '../review/marks'
import { useReview } from '../review/store'
import { notifyDone } from '../shell/background'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { expandSlash } from './commands'

export interface ToolCallItem {
  id: string
  name: string
  summary: string
  state: 'running' | 'ok' | 'error'
}

export interface PlanItem {
  content: string
  status: string
}

/** A layer that changed during a turn, grouped the way change review groups it. */
export interface ChangeItem {
  id: string
  group: string
}

/** The two checkpoints around a turn, and what changed between them. */
export interface TurnCard {
  project: string
  page: string
  before: string
  after?: string
  changes?: ChangeItem[]
  /** `undone` after Undo turn; `restored` after Restore to here. */
  action?: 'undone' | 'restored'
}

/** A layer named in a message with `@`. */
export interface Mention {
  id: string
  name: string
}

/** A text file sent with a message. */
export interface FileAttachment {
  id: string
  name: string
  text: string
}

export interface ImageAttachment {
  id: string
  name: string
  mimeType: string
  /** Base64 without the `data:` prefix. */
  data: string
}

export interface PermissionChoice {
  id: string
  name: string
  kind: string
}

export interface PermissionRequest {
  requestId: string
  title: string
  toolKind: string | null
  options: PermissionChoice[]
}

export interface DockMessage {
  id: string
  turnId?: string
  role: 'user' | 'assistant'
  agentId?: string
  modelLabel?: string
  text: string
  thought: string
  statusLine?: string
  tools: ToolCallItem[]
  state: 'queued' | 'running' | 'done' | 'cancelled' | 'error'
  error?: string
  chips?: GrabbedElement[]
  images?: ImageAttachment[]
  files?: { id: string; name: string }[]
  mentions?: Mention[]
  /** The `/` command a user message ran, shown instead of its expansion. */
  command?: string
  /** When the turn was sent and when it ended (ms), for "9 steps · 14 s". */
  startedAt?: number
  endedAt?: number
  /** `acp` or `direct`, once the turn starts. */
  protocol?: string
  /** The turn's MCP client, so its `set_status` lines show here. */
  client?: string
  permissions?: PermissionRequest[]
  plan?: PlanItem[]
  card?: TurnCard
}

/** Access modes (BUILD §6). Canvas chats start on Auto-accept edits. */
export type AccessMode = 'supervised' | 'auto-edits' | 'auto' | 'full'
export const ACCESS_MODES: { id: AccessMode; label: string; hint: string }[] = [
  { id: 'supervised', label: 'Supervised', hint: 'Canvas edits only. Anything else asks first.' },
  { id: 'auto-edits', label: 'Auto-accept edits', hint: 'Canvas edits, plus what you allowed in this chat.' },
  { id: 'auto', label: 'Auto', hint: 'Also reads and searches. Edits and commands ask.' },
  { id: 'full', label: 'Full access', hint: 'Does anything without asking.' },
]

/** The dock's own "Always for this chat" answer, for agents that offer no such option. */
export const ALWAYS_ID = 'beryl:always'

/** What one message sends: the text, where it goes, and how. */
export interface Outgoing {
  text: string
  agentId: string
  modelId: string | null
  modelLabel: string
  effort: string | null
  /** `direct` to skip ACP for this agent; null for the default. */
  protocol: 'acp' | 'direct' | null
}

/** A message with everything that rides along; a follow-up written mid-turn waits as one. */
export interface QueuedMessage extends Outgoing {
  id: string
  chips: GrabbedElement[]
  images: ImageAttachment[]
  files: FileAttachment[]
  mentions: Mention[]
  /** The page the turn works on, when it is not the one in view (task-board cards). */
  page?: string
  /** Said to the agent at work; it hears it with its next step (D-265). */
  told?: boolean
}

/** Roles (BUILD §9): a short brief that shapes how the agent works in a chat or on a card. */
export const ROLES = [
  {
    id: 'Designer',
    hint: 'Builds new screens and sections.',
    brief: 'You are the Designer: build what is asked as finished, polished frames, following the design system.',
  },
  {
    id: 'Critic',
    hint: 'Reviews and reports; changes nothing.',
    brief:
      'You are the Critic: review the frames in question and list the problems by severity with layer ids. Do not edit the canvas; read and screenshot only.',
  },
  {
    id: 'Systems',
    hint: 'Tokens, components and consistency.',
    brief:
      'You are Systems: make the work consistent. Turn repeated values into tokens, repeated parts into components, and fix drift from the design system. Change structure, not the look.',
  },
  {
    id: 'Copy',
    hint: 'Writes and tightens the words.',
    brief:
      'You are Copy: write and tighten the text only (headings, labels, body, buttons) in the product’s voice. Keep layout and styles as they are.',
  },
  {
    id: 'Layout',
    hint: 'Spacing, alignment and responsiveness.',
    brief: 'You are Layout: fix spacing, alignment, grids and responsiveness. Keep the words and colours as they are.',
  },
] as const
export type RoleId = (typeof ROLES)[number]['id']

/** Called when any chat's turn has settled (its card, if any, is final). */
type TurnEndHook = (thread: Thread, message: DockMessage) => void
const turnEndHooks = new Set<TurnEndHook>()
export function onTurnEnd(f: TurnEndHook): () => void {
  turnEndHooks.add(f)
  return () => turnEndHooks.delete(f)
}

export interface Thread {
  id: string
  projectId: string | null
  title: string
  updated: number
  messages: DockMessage[]
  activeTurnId: string | null
  resumeByAgent: Record<string, string>
  access: AccessMode
  allowedTools: string[]
  queue: QueuedMessage[]
  /** The role this chat's agent plays (BUILD §9); none for no role brief. */
  role: RoleId | null
  /** The task-board card this chat works on. */
  taskId?: string
  /** A side chat's parent: it began from that chat's last reply. */
  parentId?: string
}

// Earlier builds kept the last access mode as a global default; it is per chat now (D-148).
try {
  localStorage.removeItem('beryl.agent.access')
} catch {}
const MAX_IMAGES = 6
const MAX_IMAGE_BYTES = 5 * 1024 * 1024
const MAX_FILE_BYTES = 200 * 1024
const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/gif']
const TEXT_TYPES = /^(text\/|application\/(json|xml|javascript|x-yaml|yaml|toml))/
const TEXT_EXT = /\.(txt|md|mdx|json|css|scss|html|htm|svg|xml|ya?ml|toml|csv|tsx?|jsx?|mjs|vue|svelte|py|rs)$/i

/**
 * Access is per chat (BUILD §Access modes): a new canvas chat starts at Auto-accept edits, never at
 * whatever another chat was last set to, so Full access cannot carry over unnoticed (D-148).
 */
function defaultAccess(): AccessMode {
  return 'auto-edits'
}

let seq = 1
const nextId = (p = 'm') => `${p}${Date.now().toString(36)}${(seq++).toString(36)}`

function newThread(projectId: string | null): Thread {
  return {
    id: nextId('t'),
    projectId,
    title: 'New chat',
    updated: Date.now(),
    messages: [],
    activeTurnId: null,
    resumeByAgent: {},
    access: defaultAccess(),
    allowedTools: [],
    queue: [],
    role: null,
  }
}

/** Reads an image file as an attachment, or says why it cannot be one. */
export async function toAttachment(file: File): Promise<ImageAttachment | string> {
  if (!IMAGE_TYPES.includes(file.type)) return `${file.name || 'That file'} is not a PNG, JPEG, WebP or GIF image.`
  if (file.size > MAX_IMAGE_BYTES) return `${file.name || 'That image'} is larger than 5 MB.`
  const buf = new Uint8Array(await file.arrayBuffer())
  let bin = ''
  for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000))
  return { id: nextId('i'), name: file.name || 'Pasted image', mimeType: file.type, data: btoa(bin) }
}

/** Reads a text file (code, markdown, JSON, CSS, SVG…), or says why it cannot be sent. */
export async function toFile(file: File): Promise<FileAttachment | string> {
  if (/\.(mp4|webm|mov)$/i.test(file.name)) return toRecording(file)
  if (!TEXT_TYPES.test(file.type) && !TEXT_EXT.test(file.name)) return `${file.name} is not a text file.`
  if (file.size > MAX_FILE_BYTES) return `${file.name} is larger than 200 KB.`
  return { id: nextId('f'), name: file.name, text: await file.text() }
}

/** Keeps a screen recording in Beryl's data and tells the agent where to look at it (D-271). */
async function toRecording(file: File): Promise<FileAttachment | string> {
  if (!inTauri) return 'Recordings need the Beryl app.'
  if (file.size > 300 * 1024 * 1024) return `${file.name} is larger than 300 MB.`
  const r = await fetch(`${convertFileSrc('', 'beryl-media')}recording/${file.name.replace(/[^\w.]+/g, '-')}`, {
    method: 'POST',
    body: await file.arrayBuffer(),
  }).catch(() => null)
  const said = await r?.text()
  if (!r?.ok || !said) return said || `${file.name} could not be read.`
  return {
    id: nextId('f'),
    name: file.name,
    text: `A screen recording the user gave you, at ${said}\nLook at it with Beryl's watch_recording tool (through call_tool if it is not listed).`,
  }
}

type TurnEvent =
  | {
      kind: 'started'
      turnId: string
      agentId: string
      modelId: string | null
      protocol: string
      client: string | null
    }
  | {
      kind: 'permission'
      turnId: string
      requestId: string
      title: string
      toolKind: string | null
      options: PermissionChoice[]
    }
  | { kind: 'plan'; turnId: string; entries: PlanItem[] }
  | { kind: 'sessionId'; turnId: string; sessionId: string }
  | { kind: 'status'; turnId: string; text: string }
  | { kind: 'textDelta'; turnId: string; text: string }
  | { kind: 'thoughtDelta'; turnId: string; text: string }
  | { kind: 'toolUse'; turnId: string; id: string; name: string; summary: string }
  | { kind: 'toolResult'; turnId: string; id: string; ok: boolean; summary: string }
  | { kind: 'done'; turnId: string; status: string; error: string | null }

interface AgentSessionState {
  threads: Record<string, Thread>
  activeId: string
  /** The project the dock shows chats for. */
  projectId: string | null
  /** This project's saved chats, newest first. */
  saved: ThreadSummary[]
  /** Waiting in the composer, for whichever chat is open. */
  attachments: ImageAttachment[]
  files: FileAttachment[]
  mentions: Mention[]

  setProject: (projectId: string | null) => Promise<void>
  newChat: () => void
  openChat: (id: string) => Promise<void>
  deleteChat: (id: string) => Promise<void>
  setAccess: (mode: AccessMode) => void
  setRole: (role: RoleId | null) => void
  /** Starts a chat that runs in the background (task-board cards); returns its id. */
  runInBackground: (o: {
    title: string
    role: RoleId | null
    taskId?: string
    page?: string
    out: Outgoing
    /** Pictures that go with the first message (a comment's crop with its marks). */
    images?: ImageAttachment[]
  }) => Promise<string>
  /** Sends to a given chat (a comment's thread, D-166): queued while it works. */
  sendTo: (threadId: string, out: Outgoing) => Promise<void>
  /** A new chat that starts from the open one's latest reply, without its history. */
  sideChat: () => void
  /** This project's pinned chats, shown first in the chat menu. */
  pinned: string[]
  togglePin: (id: string) => void
  attach: (files: File[]) => Promise<string[]>
  detach: (id: string) => void
  mention: (m: Mention) => void
  unmention: (id: string) => void
  answerPermission: (turnId: string, request: PermissionRequest, choice: PermissionChoice | null) => Promise<void>
  send: (out: Outgoing) => Promise<void>
  unqueue: (id: string) => void
  /** Tells the agent at work now, instead of after its turn (D-265). */
  tell: (id: string) => Promise<void>
  cancel: () => Promise<void>
  undoTurn: (messageId: string) => Promise<string | null>
  restoreTurn: (messageId: string) => Promise<string | null>
  signIn: (agentId: string) => Promise<void>
}

const first = newThread(null)

export const useAgentSession = create<AgentSessionState>((set, get) => ({
  threads: { [first.id]: first },
  activeId: first.id,
  projectId: null,
  saved: [],
  attachments: [],
  files: [],
  mentions: [],

  async setProject(projectId) {
    if (projectId === get().projectId) return
    let pinned: unknown = []
    try {
      pinned = JSON.parse(localStorage.getItem(`beryl.pinnedChats.${projectId}`) ?? '[]')
    } catch {}
    set({ projectId, saved: [], pinned: Array.isArray(pinned) ? pinned : [] })
    // The newest chat of this project that is still in memory, else a fresh one.
    const live = Object.values(get().threads)
      .filter((t) => t.projectId === projectId)
      .sort((a, b) => b.updated - a.updated)[0]
    if (live) set({ activeId: live.id })
    else {
      const t = newThread(projectId)
      set((s) => ({ threads: { ...s.threads, [t.id]: t }, activeId: t.id }))
    }
    prune()
    await refreshSaved()
  },

  newChat() {
    if (active().messages.length === 0) return
    const t = newThread(get().projectId)
    set((s) => ({ threads: { ...s.threads, [t.id]: t }, activeId: t.id }))
    prune()
  },

  async openChat(id) {
    if (get().threads[id]) {
      set({ activeId: id })
      prune()
      return
    }
    const project = get().projectId
    if (!project || !inTauri) return
    const raw = await commands.threadLoad(project, id).catch(() => null)
    if (!raw) return void refreshSaved()
    const t = restoreThread(id, project, raw)
    if (!t) return
    set((s) => ({ threads: { ...s.threads, [t.id]: t }, activeId: t.id }))
    prune()
  },

  async deleteChat(id) {
    const t = get().threads[id]
    if (t?.activeTurnId && t.activeTurnId !== 'pending') await commands.agentCancel(t.activeTurnId).catch(() => {})
    const project = t?.projectId ?? get().projectId
    if (project && inTauri) await commands.threadDelete(project, id).catch(() => {})
    set((s) => {
      const threads = { ...s.threads }
      delete threads[id]
      let activeId = s.activeId
      if (activeId === id) {
        const next = newThread(s.projectId)
        threads[next.id] = next
        activeId = next.id
      }
      return { threads, activeId, saved: s.saved.filter((x) => x.id !== id) }
    })
  },

  setAccess(mode) {
    patch(get().activeId, (t) => ({ ...t, access: mode }))
    persist(get().activeId)
  },

  setRole(role) {
    patch(get().activeId, (t) => ({ ...t, role }))
    persist(get().activeId)
  },

  async runInBackground({ title, role, taskId, page, out, images = [] }) {
    const t = { ...newThread(get().projectId), title, role, taskId }
    set((s) => ({ threads: { ...s.threads, [t.id]: t } }))
    await startTurn(t.id, { ...out, id: nextId('q'), chips: [], images, files: [], mentions: [], page })
    return t.id
  },

  async sendTo(threadId, out) {
    const t = get().threads[threadId]
    if (!t) return
    const item: QueuedMessage = { ...out, id: nextId('q'), chips: [], images: [], files: [], mentions: [] }
    if (t.activeTurnId) {
      patch(threadId, (x) => ({ ...x, queue: [...x.queue, item] }))
      return
    }
    await startTurn(threadId, item)
  },

  sideChat() {
    const from = active()
    const last = [...from.messages].reverse().find((m) => m.role === 'assistant' && m.text.trim())
    const t: Thread = {
      ...newThread(get().projectId),
      title: `Side: ${from.title}`,
      role: from.role,
      access: from.access,
      parentId: from.id,
    }
    if (last) {
      // The side chat starts from the parent's latest reply, quoted, so follow-ups have context.
      t.messages = [
        {
          id: nextId(),
          role: 'user',
          text: `From “${from.title}”:\n\n> ${last.text.trim().slice(0, 1200).replace(/\n/g, '\n> ')}`,
          thought: '',
          tools: [],
          state: 'done',
        },
      ]
    }
    set((s) => ({ threads: { ...s.threads, [t.id]: t }, activeId: t.id }))
  },

  pinned: [],
  togglePin(id) {
    const project = get().projectId
    const pinned = get().pinned.includes(id) ? get().pinned.filter((x) => x !== id) : [id, ...get().pinned]
    set({ pinned })
    try {
      if (project) localStorage.setItem(`beryl.pinnedChats.${project}`, JSON.stringify(pinned))
    } catch {}
  },

  async attach(files) {
    const refused: string[] = []
    const images: ImageAttachment[] = []
    const texts: FileAttachment[] = []
    for (const f of files) {
      if (f.type.startsWith('image/')) {
        if (get().attachments.length + images.length >= MAX_IMAGES) {
          refused.push(`Up to ${MAX_IMAGES} images per message.`)
          continue
        }
        const a = await toAttachment(f)
        if (typeof a === 'string') refused.push(a)
        else images.push(a)
      } else {
        const a = await toFile(f)
        if (typeof a === 'string') refused.push(a)
        else texts.push(a)
      }
    }
    set((s) => ({ attachments: [...s.attachments, ...images], files: [...s.files, ...texts] }))
    return refused
  },

  detach(id) {
    set((s) => ({ attachments: s.attachments.filter((a) => a.id !== id), files: s.files.filter((f) => f.id !== id) }))
  },

  mention(m) {
    set((s) => (s.mentions.some((x) => x.id === m.id) ? s : { mentions: [...s.mentions, m] }))
  },

  unmention(id) {
    set((s) => ({ mentions: s.mentions.filter((m) => m.id !== id) }))
  },

  async answerPermission(turnId, request, choice) {
    const owner = threadOfTurn(turnId)
    if (owner) {
      patch(owner.id, (t) => ({
        ...t,
        allowedTools:
          choice?.kind === 'allow_always' && !t.allowedTools.includes(request.title)
            ? [...t.allowedTools, request.title]
            : t.allowedTools,
        messages: t.messages.map((m) =>
          m.turnId === turnId
            ? { ...m, permissions: (m.permissions ?? []).filter((p) => p.requestId !== request.requestId) }
            : m,
        ),
      }))
    }
    if (inTauri) await commands.agentPermission(turnId, request.requestId, choice?.id ?? null).catch(() => {})
  },

  async send(out) {
    if (!out.text.trim()) return
    const s = get()
    const chips = useGrab.getState().chips
    if (chips.length > 0) useGrab.getState().clear()
    const item: QueuedMessage = {
      ...out,
      id: nextId('q'),
      chips,
      images: s.attachments,
      files: s.files,
      mentions: s.mentions.filter((m) => out.text.includes(`@${m.name}`)),
    }
    set({ attachments: [], files: [], mentions: [] })
    const t = active()
    if (t.activeTurnId) {
      // The agent is working: the message waits its turn (BUILD §6, queued follow-ups).
      patch(t.id, (x) => ({ ...x, queue: [...x.queue, item] }))
      return
    }
    await startTurn(t.id, item)
  },

  async tell(id) {
    const t = active()
    const item = t.queue.find((q) => q.id === id)
    const client = t.messages.find((m) => m.turnId === t.activeTurnId)?.client
    if (!item || item.told || !canTell(item)) return
    if (!inTauri || !client) return
    const mark = (told: boolean) =>
      patch(t.id, (x) => ({ ...x, queue: x.queue.map((q) => (q.id === id ? { ...q, told } : q)) }))
    mark(true)
    const refs = [...item.mentions, ...item.chips].map((m) => `${m.name} = ${m.id}`)
    const text = refs.length ? `${item.text}\n(Layers: ${refs.join(', ')})` : item.text
    // Refused when the turn just ended: the message stays queued and goes as the next one.
    if (!(await commands.agentSteer(client, id, text).catch(() => false))) mark(false)
  },

  unqueue(id) {
    patch(get().activeId, (t) => ({ ...t, queue: t.queue.filter((q) => q.id !== id) }))
  },

  async cancel() {
    const tid = active().activeTurnId
    if (!tid || tid === 'pending' || !inTauri) return
    await commands.agentCancel(tid).catch(() => {})
  },

  async undoTurn(messageId) {
    const card = findCard(messageId)
    if (!card?.after) return 'This turn has nothing to undo.'
    try {
      await commands.checkpointRevert(card.project, card.before, card.after)
    } catch (e) {
      return `Could not undo: ${e}`
    }
    setCard(messageId, { ...card, action: 'undone' })
    return null
  },

  async restoreTurn(messageId) {
    const card = findCard(messageId)
    if (!card?.after) return 'This turn has no point to restore.'
    try {
      await commands.checkpointRestore(card.project, card.after)
    } catch (e) {
      return `Could not restore: ${e}`
    }
    setCard(messageId, { ...card, action: 'restored' })
    return null
  },

  async signIn(agentId) {
    if (!inTauri) return
    await commands.agentSignIn(agentId).catch(() => {})
  },
}))

/** The open chat. */
function active(): Thread {
  const s = useAgentSession.getState()
  return s.threads[s.activeId] ?? newThread(s.projectId)
}

const EMPTY = newThread(null)

/** Reads from the open chat, for components. */
export function useThread<T>(pick: (t: Thread) => T): T {
  return useAgentSession((s) => pick(s.threads[s.activeId] ?? EMPTY))
}

function patch(id: string, fn: (t: Thread) => Thread) {
  useAgentSession.setState((s) => {
    const t = s.threads[id]
    return t ? { threads: { ...s.threads, [id]: fn(t) } } : s
  })
}

function patchMessage(threadId: string, messageId: string, fn: (m: DockMessage) => DockMessage) {
  patch(threadId, (t) => ({ ...t, messages: t.messages.map((m) => (m.id === messageId ? fn(m) : m)) }))
}

function threadOfTurn(turnId: string): Thread | undefined {
  return Object.values(useAgentSession.getState().threads).find((t) => t.messages.some((m) => m.turnId === turnId))
}

function findCard(messageId: string): TurnCard | undefined {
  for (const t of Object.values(useAgentSession.getState().threads)) {
    const m = t.messages.find((x) => x.id === messageId)
    if (m) return m.card
  }
  return undefined
}

function setCard(messageId: string, card: TurnCard) {
  for (const t of Object.values(useAgentSession.getState().threads)) {
    if (t.messages.some((m) => m.id === messageId)) {
      patchMessage(t.id, messageId, (m) => ({ ...m, card }))
      persist(t.id)
      return
    }
  }
}

/** Keeps memory bounded: idle chats that are not open leave memory (saved ones reload from disk). */
function prune() {
  useAgentSession.setState((s) => {
    const idle = Object.values(s.threads)
      .filter((t) => t.id !== s.activeId && (!t.activeTurnId || t.activeTurnId === 'pending') && t.queue.length === 0)
      .filter((t) => !t.activeTurnId && !s.pinned.includes(t.id))
      .sort((a, b) => b.updated - a.updated)
    const drop = idle.slice(6).concat(idle.filter((t) => t.messages.length === 0))
    if (drop.length === 0) return s
    const threads = { ...s.threads }
    for (const t of drop) delete threads[t.id]
    return { threads }
  })
}

async function refreshSaved() {
  const project = useAgentSession.getState().projectId
  if (!project || !inTauri) return
  const saved = await commands.threadList(project).catch(() => [] as ThreadSummary[])
  if (useAgentSession.getState().projectId === project) useAgentSession.setState({ saved })
}

/** Saves a chat into its project, a moment after it last changed. */
const saveTimers = new Map<string, ReturnType<typeof setTimeout>>()
function persist(threadId: string) {
  if (!inTauri) return
  clearTimeout(saveTimers.get(threadId))
  saveTimers.set(
    threadId,
    setTimeout(() => {
      saveTimers.delete(threadId)
      const t = useAgentSession.getState().threads[threadId]
      if (!t?.projectId || t.messages.length === 0) return
      void commands
        .threadSave(t.projectId, t.id, t.title, serialize(t))
        .then(refreshSaved)
        .catch(() => {})
    }, 500),
  )
}

/** Images larger than this are kept by name only in a saved chat. */
const KEEP_IMAGE = 400 * 1024

function serialize(t: Thread): string {
  return JSON.stringify({
    v: 1,
    title: t.title,
    access: t.access,
    role: t.role,
    taskId: t.taskId,
    parentId: t.parentId,
    allowedTools: t.allowedTools,
    resumeByAgent: t.resumeByAgent,
    messages: t.messages.map((m) => ({
      ...m,
      permissions: undefined,
      images: m.images?.map((i) => (i.data.length > KEEP_IMAGE ? { ...i, data: '' } : i)),
    })),
  })
}

function restoreThread(id: string, projectId: string, raw: string): Thread | null {
  try {
    const d = JSON.parse(raw)
    const t = newThread(projectId)
    return {
      ...t,
      id,
      title: typeof d.title === 'string' ? d.title : t.title,
      access: ACCESS_MODES.some((m) => m.id === d.access) ? d.access : t.access,
      role: ROLES.some((r) => r.id === d.role) ? d.role : null,
      taskId: typeof d.taskId === 'string' ? d.taskId : undefined,
      parentId: typeof d.parentId === 'string' ? d.parentId : undefined,
      allowedTools: Array.isArray(d.allowedTools) ? d.allowedTools : [],
      resumeByAgent: d.resumeByAgent && typeof d.resumeByAgent === 'object' ? d.resumeByAgent : {},
      messages: (Array.isArray(d.messages) ? d.messages : []).map((m: DockMessage) =>
        // A turn that was running when Beryl closed did not finish.
        m.state === 'running' || m.state === 'queued' ? { ...m, state: 'cancelled', statusLine: undefined } : m,
      ),
    }
  } catch {
    return null
  }
}

/** The chat's title: its first message, short. */
function titleFrom(text: string): string {
  const line = text.replace(/\s+/g, ' ').trim()
  return line.length > 56 ? `${line.slice(0, 55).trimEnd()}…` : line || 'New chat'
}

/** Size of a layer, as the canvas measures it. */
function sizeOf(id: string): string | null {
  const n = useDoc.getState().nodes.get(id)
  if (!n) return null
  const r = n.frame ? toBox(n.frame) : localRect(n.root ?? n.id, id)
  return r ? `${Math.round(r.w)}×${Math.round(r.h)}` : null
}

/** The design system and design memory in a few lines (D-156, D-157): the brief's line, approved
 * rules, active style guides, pinned references and what the system holds. */
export function designLines(project: string | null): string[] {
  if (!project) return []
  const sys = useDesign.getState().byProject[project]
  const mem = useMemory.getState().byProject[project]
  const out: string[] = []
  if (mem?.briefLine) out.push(`Brief: ${mem.briefLine} (get_brief for the whole brief)`)
  const tokens = sys?.tokens ?? []
  const styles = tokens.filter((t) => t.kind === 'typography').length
  const screens = (sys?.screens ?? []).map((s) => `${s.name} ${s.width}`).join(', ')
  out.push(
    tokens.length
      ? `Design system: ${tokens.length - styles} tokens, ${styles} text styles; screens ${screens}. Read get_design_system and use tokens, not raw values.`
      : `Design system: no tokens yet; screens ${screens}.`,
  )
  const rules = (mem?.rules ?? []).filter((r) => r.status === 'approved').slice(0, 8)
  if (rules.length)
    out.push(`Rules (the user approved these; follow them): ${rules.map((r, i) => `${i + 1}) ${r.text}`).join(' ')}`)
  const guides = (mem?.guides ?? []).filter((g) => g.active)
  if (guides.length)
    out.push(`Style guides: ${guides.map((g) => g.name).join(', ')} (read with call_tool("get_guidelines")).`)
  const pins = mem?.pins ?? []
  if (pins.length)
    out.push(
      `Pinned references (more like these): ${pins
        .slice(0, 6)
        .map((p) => `${p.name} (#${p.frame}${p.note ? `: ${p.note}` : ''})`)
        .join(', ')}`,
    )
  // The active taste, compact (D-159): every agent designs in it without reading the board.
  const taste = (sys?.tastes ?? []).find((t) => t.active)
  if (taste) out.push(...contextLines(taste))
  return out
}

/**
 * The comment open on the canvas, if any: a message written beside it ("make this bolder") means
 * it, so the agent gets its words, layer and marks without being told.
 */
function openComment(pageId: string | null): string | null {
  const r = useReview.getState()
  const c = r.active ? r.comments.find((x) => x.id === r.active) : undefined
  if (!c || c.page !== pageId || c.status === 'resolved') return null
  const marks = marksOf(c).length
  return `Comment open in view: ${c.number} (id ${c.id}) “${c.text.slice(0, 200)}” on ${c.anchor.node ? `layer ${c.anchor.node} in ` : ''}frame ${c.anchor.frame}${marks ? `, with ${marks} mark${marks === 1 ? '' : 's'}` : ''}. “This” or “here” in the message means it; get_comment shows it${marks ? ' with the marks drawn in' : ''}.`
}

/** The `<beryl_context>` block (BUILD §6, context injected every turn). */
export function buildContext(item: Pick<QueuedMessage, 'mentions'>): string {
  const { project, pages, pageId, nodes, children } = useDoc.getState()
  const pageName = pages.find((p) => p.id === pageId)?.name ?? ''
  const frames = (children.get('') ?? [])
    .map((id) => {
      const n = nodes.get(id)
      return n ? `${n.name ?? 'Frame'} (#${n.id})` : null
    })
    .filter(Boolean)
  const label = (id: string) => {
    const n = nodes.get(id)
    const size = sizeOf(id)
    return `${n?.name ?? n?.tag ?? 'layer'} (#${id}${size ? `, ${size}` : ''})`
  }
  const sel = useSel.getState().ids
  const { zoom, panX, panY } = useUi.getState()
  const view = `x ${Math.round(-panX / zoom)}, y ${Math.round(-panY / zoom)}, ${Math.round(innerWidth / zoom)}×${Math.round(innerHeight / zoom)} at ${Math.round(zoom * 100)}%`
  return [
    '<beryl_context>',
    project ? `Project: ${project.name} (id: ${project.id}, path: ${project.path})` : 'Project: none open',
    pageId ? `Page: ${pageName} (id: ${pageId})` : null,
    frames.length > 0 ? `Frames: ${frames.join(', ')}` : 'Frames: none yet',
    sel.length > 0 ? `Selection: ${sel.slice(0, 20).map(label).join(', ')}` : 'Selection: none',
    item.mentions.length > 0 ? `Mentioned: ${item.mentions.map((m) => label(m.id)).join(', ')}` : null,
    openComment(pageId),
    `Visible area: ${view}`,
    ...designLines(project?.id ?? null),
    'Small change (a text, a colour, a size, a name): make it straight away with apply_ops on the layer ID, in one or two calls, no guides. "The title" means the heading in the selected or only frame; with no frames it means the project: call_tool("rename_project", {"name": "…"}).',
    'New screen: pick_skills once, then the whole screen in one create_frame with html. Its reply carries the screenshot and the problems: fix those together in one apply_ops (look: true), write a one-line verdict, and finish when it is clean. Off-scale spacing notes are optional.',
    'Restyle: pick_skills once, then apply_ops by layer ID, many ops per call.',
    "Beryl's tools do all canvas work. Leave the shell and the file system alone unless the request is about files or code.",
    '</beryl_context>',
  ]
    .filter(Boolean)
    .join('\n')
}

/** The full prompt: context, design-mode picks, files, links, then the user's words (or command). */
function buildPrompt(item: QueuedMessage, body: string, role: RoleId | null = null): string {
  const parts = [buildContext(item)]
  const brief = ROLES.find((r) => r.id === role)?.brief
  if (brief) parts.push(`<role>${brief}</role>`)
  if (item.chips.length > 0) parts.push(item.chips.map((c, i) => `Pick ${i + 1}:\n${c.markdown}`).join('\n\n'))
  for (const f of item.files)
    parts.push(`<attached_file name="${f.name.replace(/"/g, '')}">\n${f.text}\n</attached_file>`)
  const links = [...new Set(item.text.match(/https?:\/\/[^\s<>"')]+/g) ?? [])]
  if (links.length > 0)
    parts.push(`Links in this message (read one with view_website if it helps): ${links.slice(0, 5).join(' ')}`)
  // Logo work always runs through the bundled Logo Design skill.
  if (LOGO_WORK.test(item.text))
    parts.push(
      'This is logo or brand-mark work: call canvas_guide("logo") first and follow it (brief, concepts on the canvas, tests at 16–64 px, then show the concepts and ask before building the kit).',
    )
  parts.push(body)
  return parts.join('\n\n')
}

const LOGO_WORK =
  /\b(logos?|logotypes?|wordmarks?|monograms?|brand ?marks?|app ?icons?|favicons?|emblems?|brand identity|branding|rebrand)\b/i

async function startTurn(threadId: string, item: QueuedMessage) {
  const { prompt: body, command } = expandSlash(item.text.trim())
  const userMsg: DockMessage = {
    id: nextId(),
    role: 'user',
    text: item.text.trim(),
    thought: '',
    tools: [],
    state: 'done',
    command: command ?? undefined,
    chips: item.chips.length > 0 ? item.chips : undefined,
    images: item.images.length > 0 ? item.images : undefined,
    files: item.files.length > 0 ? item.files.map(({ id, name }) => ({ id, name })) : undefined,
    mentions: item.mentions.length > 0 ? item.mentions : undefined,
  }
  const asstId = nextId()
  const asstMsg: DockMessage = {
    id: asstId,
    role: 'assistant',
    agentId: item.agentId,
    modelLabel: item.modelLabel,
    text: '',
    thought: '',
    statusLine: 'Starting…',
    startedAt: Date.now(),
    tools: [],
    state: 'running',
  }
  patch(threadId, (t) => ({
    ...t,
    title: t.messages.length === 0 ? titleFrom(command ?? item.text) : t.title,
    updated: Date.now(),
    messages: [...t.messages, userMsg, asstMsg],
    // Holds the chat busy until the harness answers with the turn's id.
    activeTurnId: t.activeTurnId ?? 'pending',
  }))

  if (!inTauri) {
    patch(threadId, (t) => ({ ...t, activeTurnId: null }))
    patchMessage(threadId, asstId, (m) => ({
      ...m,
      state: 'error',
      statusLine: undefined,
      error: 'In-app agent execution runs inside the Beryl desktop app.',
    }))
    return
  }

  const thread = useAgentSession.getState().threads[threadId]
  if (!thread) return
  const { project } = useDoc.getState()
  const pageId = item.page ?? useDoc.getState().pageId
  // The turn card's first bookmark.
  let card: TurnCard | undefined
  if (project && pageId) {
    const cp = await commands.checkpointTurn(project.id, pageId, asstId).catch(() => null)
    if (cp) card = { project: project.id, page: pageId, before: cp.id }
  }
  persist(threadId)

  try {
    const ack = await commands.agentSend({
      agentId: item.agentId,
      modelId: item.modelId,
      effort: item.effort,
      prompt: buildPrompt(item, body, thread.role),
      projectDir: project?.path ?? null,
      resumeId: thread.resumeByAgent[item.agentId] ?? null,
      protocol: item.protocol,
      access: thread.access,
      allowedTools: thread.allowedTools,
      images: item.images.map(({ mimeType, data }) => ({ mimeType, data })),
    })
    patch(threadId, (t) => ({ ...t, activeTurnId: ack.turnId }))
    patchMessage(threadId, asstId, (m) => ({
      ...m,
      turnId: ack.turnId,
      card,
      state: ack.queued ? 'queued' : 'running',
      statusLine: ack.queued ? 'Waiting for a free slot…' : 'Working…',
    }))
    replayEarly(ack.turnId)
  } catch (e) {
    patch(threadId, (t) => ({ ...t, activeTurnId: null }))
    patchMessage(threadId, asstId, (m) => ({ ...m, state: 'error', statusLine: undefined, error: String(e) }))
    void drain(threadId)
  }
}

/** After a turn: close its card, save the chat, and send the next queued message. */
async function afterTurn(threadId: string, messageId: string) {
  const t = useAgentSession.getState().threads[threadId]
  const msg = t?.messages.find((m) => m.id === messageId)
  const card = msg?.card
  if (card) {
    try {
      const after = await commands.checkpointTurn(card.project, card.page, messageId)
      const diff = await commands.checkpointDiff(card.project, card.before, after.id)
      const seen = new Set<string>()
      const changes = diff
        .filter((c) => !seen.has(c.id) && seen.add(c.id))
        .map((c) => ({ id: c.id, group: String(c.group).toLowerCase() }))
      patchMessage(threadId, messageId, (m) => ({
        ...m,
        card: changes.length > 0 ? { ...card, after: after.id, changes } : undefined,
      }))
    } catch {
      patchMessage(threadId, messageId, (m) => ({ ...m, card: undefined }))
    }
  }
  persist(threadId)
  const settled = useAgentSession.getState().threads[threadId]
  const final = settled?.messages.find((m) => m.id === messageId)
  if (settled && final) for (const f of turnEndHooks) f(settled, final)
  await drain(threadId)
}

/** Only words can reach an agent mid-turn; pictures and files wait for the next message. */
export const canTell = (q: QueuedMessage) => q.images.length === 0 && q.files.length === 0

/** The agent heard these: they leave the queue and stand in the chat, above the reply at work. */
export function heard(client: string, ids: string[]) {
  for (const t of Object.values(useAgentSession.getState().threads)) {
    const said = t.queue.filter((q) => ids.includes(q.id))
    if (!said.length) continue
    patch(t.id, (x) => {
      const at = x.messages.findIndex((m) => m.client === client && m.turnId === x.activeTurnId)
      const words: DockMessage[] = said.map((q) => ({
        id: q.id,
        role: 'user',
        text: q.text,
        thought: '',
        tools: [],
        state: 'done',
        chips: q.chips,
        mentions: q.mentions,
      }))
      const cut = at < 0 ? x.messages.length : at
      return {
        ...x,
        queue: x.queue.filter((q) => !ids.includes(q.id)),
        messages: [...x.messages.slice(0, cut), ...words, ...x.messages.slice(cut)],
      }
    })
    persist(t.id)
  }
}

async function drain(threadId: string) {
  const t = useAgentSession.getState().threads[threadId]
  const next = t?.queue[0]
  if (!t || !next || t.activeTurnId) return
  patch(threadId, (x) => ({ ...x, queue: x.queue.slice(1) }))
  // Told, but the turn ended before it was heard: take it back, or the agent hears it twice.
  const client = next.told && t.messages.findLast((m) => m.client)?.client
  if (client) await commands.agentSteer(client, next.id, '').catch(() => false)
  await startTurn(threadId, next)
}

let listenerStarted = false

/** Subscribes once to `agent-turn-event` from the Rust agent harness. */
const warmedAt = new Map<string, number>()

/** Starts the agent before the first message (the message box got focus), so sending skips
 *  its seconds-long start-up. Asked at most once a minute per agent and folder. */
/** Stops every turn running in this window (Esc twice on the canvas). How many it stopped. */
export function stopAllTurns(): number {
  if (!inTauri) return 0
  const turns = Object.values(useAgentSession.getState().threads)
    .map((t) => t.activeTurnId)
    .filter((id): id is string => !!id && id !== 'pending')
  for (const id of turns) void commands.agentCancel(id).catch(() => {})
  return turns.length
}

export function prewarmAgent(agentId: string) {
  if (!inTauri) return
  const dir = useDoc.getState().project?.path ?? null
  const key = `${agentId}|${dir ?? ''}`
  const now = Date.now()
  if (now - (warmedAt.get(key) ?? 0) < 60_000) return
  warmedAt.set(key, now)
  void commands.agentPrewarm(agentId, dir).catch(() => warmedAt.delete(key))
}

export function ensureAgentSessionListener() {
  if (listenerStarted || !inTauri) return
  listenerStarted = true
  void listen<TurnEvent>('agent-turn-event', (e) => applyTurnEvent(e.payload))
  void listen<{ client: string; ids: string[] }>('agent-steered', (e) => heard(e.payload.client, e.payload.ids))
}

/**
 * Events for a turn whose id the dock does not know yet. A turn can start, or even fail, before
 * `agent_send` has answered with its id; those events wait here and play once it has.
 */
const early = new Map<string, TurnEvent[]>()

function replayEarly(turnId: string) {
  const evs = early.get(turnId)
  early.delete(turnId)
  for (const ev of evs ?? []) applyTurnEvent(ev)
}

/** Applies one harness event to whichever chat owns the turn, open or not. */
export function applyTurnEvent(ev: TurnEvent) {
  const thread = threadOfTurn(ev.turnId)
  const msg = thread?.messages.find((m) => m.turnId === ev.turnId)
  if (!thread || !msg) {
    const list = early.get(ev.turnId) ?? []
    if (list.length < 500) list.push(ev)
    early.set(ev.turnId, list)
    if (early.size > 50) early.delete(early.keys().next().value as string)
    return
  }
  const id = msg.id
  switch (ev.kind) {
    case 'started':
      patchMessage(thread.id, id, (m) => ({
        ...m,
        state: 'running',
        statusLine: 'Thinking…',
        protocol: ev.protocol,
        client: ev.client ?? undefined,
      }))
      break
    case 'permission':
      patchMessage(thread.id, id, (m) => ({
        ...m,
        statusLine: 'Waiting for you…',
        permissions: [
          ...(m.permissions ?? []),
          { requestId: ev.requestId, title: ev.title, toolKind: ev.toolKind, options: ev.options },
        ],
      }))
      break
    case 'plan':
      patchMessage(thread.id, id, (m) => ({ ...m, plan: ev.entries }))
      break
    case 'sessionId':
      if (msg.agentId) {
        const agent = msg.agentId
        patch(thread.id, (t) => ({ ...t, resumeByAgent: { ...t.resumeByAgent, [agent]: ev.sessionId } }))
      }
      break
    case 'status':
      patchMessage(thread.id, id, (m) => ({ ...m, statusLine: ev.text }))
      break
    case 'textDelta':
      patchMessage(thread.id, id, (m) => ({ ...m, statusLine: undefined, text: m.text + ev.text }))
      break
    case 'thoughtDelta':
      patchMessage(thread.id, id, (m) => ({ ...m, thought: m.thought + ev.text }))
      break
    case 'toolUse':
      patchMessage(thread.id, id, (m) => {
        const name = ev.name.replace(/^(mcp__beryl__|beryl[_:/.])/, '')
        const at = m.tools.findIndex((t) => t.id === ev.id)
        const old = at >= 0 ? m.tools[at] : undefined
        // Later updates refine a row: a real name replaces a placeholder, input fills the summary.
        const item: ToolCallItem = {
          id: ev.id,
          name: old && old.name !== 'tool' && name !== '' ? old.name : name || old?.name || 'tool',
          summary: ev.summary || old?.summary || '',
          state: old?.state ?? 'running',
        }
        const tools = at >= 0 ? m.tools.map((t, i) => (i === at ? item : t)) : [...m.tools, item]
        return { ...m, statusLine: item.state === 'running' ? `Running ${item.name}…` : m.statusLine, tools }
      })
      break
    case 'toolResult':
      patchMessage(thread.id, id, (m) => ({
        ...m,
        tools: m.tools.map((t) =>
          t.id === ev.id
            ? { ...t, state: (ev.ok ? 'ok' : 'error') as ToolCallItem['state'], summary: t.summary || ev.summary }
            : t,
        ),
      }))
      break
    case 'done': {
      const state: DockMessage['state'] =
        ev.status === 'completed' ? 'done' : ev.status === 'cancelled' ? 'cancelled' : 'error'
      if (ev.status !== 'cancelled') void notifyDone()
      patch(thread.id, (t) => ({
        ...t,
        updated: Date.now(),
        activeTurnId: t.activeTurnId === ev.turnId ? null : t.activeTurnId,
      }))
      patchMessage(thread.id, id, (m) => ({
        ...m,
        state,
        endedAt: Date.now(),
        statusLine: undefined,
        permissions: undefined,
        // The agent already said what went wrong: a bare "Internal error" under it adds nothing.
        error: ev.error === 'Internal error' && m.text.trim() ? undefined : (ev.error ?? undefined),
      }))
      void afterTurn(thread.id, id)
      break
    }
  }
}
