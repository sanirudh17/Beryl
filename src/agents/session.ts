// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Live in-app agent session store for AgentDock (BUILD §6 & §8):
 * - builds `<beryl_context>` with the active project, page, selection and grabbed element chips;
 * - invokes the Rust Direct/ACP agent harness (`agent_send`, `agent_cancel`, `agent_sign_in`);
 * - streams assistant text, collapsible thoughts, tool-call rows and turn completion into the dock.
 */

import { listen } from '@tauri-apps/api/event'
import { create } from 'zustand'
import { commands } from '../bindings'
import { type GrabbedElement, useGrab } from '../canvas/grab'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'

export interface ToolCallItem {
  id: string
  name: string
  summary: string
  state: 'running' | 'ok' | 'error'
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
  /** Images sent with a user message. */
  images?: ImageAttachment[]
  /** `acp` or `direct`, once the turn starts. */
  protocol?: string
  /** Permission cards waiting for the user. */
  permissions?: PermissionRequest[]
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

/** The dock's own "Always for this chat" answer, for agents that offer no such option. */
export const ALWAYS_ID = 'beryl:always'

/** Access modes (BUILD §6). Canvas chats start on Auto-accept edits. */
export type AccessMode = 'supervised' | 'auto-edits' | 'auto' | 'full'
export const ACCESS_MODES: { id: AccessMode; label: string; hint: string }[] = [
  { id: 'supervised', label: 'Supervised', hint: 'Canvas edits only. Anything else asks first.' },
  { id: 'auto-edits', label: 'Auto-accept edits', hint: 'Canvas edits, plus what you allowed in this chat.' },
  { id: 'auto', label: 'Auto', hint: 'Also reads and searches. Edits and commands ask.' },
  { id: 'full', label: 'Full access', hint: 'Does anything without asking.' },
]
const ACCESS_KEY = 'beryl.agent.access'
const MAX_IMAGES = 6
const MAX_IMAGE_BYTES = 5 * 1024 * 1024
const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/gif']

function readAccess(): AccessMode {
  try {
    const v = localStorage.getItem(ACCESS_KEY)
    if (v && ACCESS_MODES.some((m) => m.id === v)) return v as AccessMode
  } catch {}
  return 'auto-edits'
}

/** Reads an image file as an attachment, or says why it cannot be one. */
export async function toAttachment(file: File): Promise<ImageAttachment | string> {
  if (!IMAGE_TYPES.includes(file.type)) return `${file.name || 'That file'} is not a PNG, JPEG, WebP or GIF image.`
  if (file.size > MAX_IMAGE_BYTES) return `${file.name || 'That image'} is larger than 5 MB.`
  const buf = new Uint8Array(await file.arrayBuffer())
  let bin = ''
  for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000))
  return { id: nextId(), name: file.name || 'Pasted image', mimeType: file.type, data: btoa(bin) }
}

type TurnEvent =
  | { kind: 'started'; turnId: string; agentId: string; modelId: string | null; protocol: string }
  | {
      kind: 'permission'
      turnId: string
      requestId: string
      title: string
      toolKind: string | null
      options: PermissionChoice[]
    }
  | { kind: 'sessionId'; turnId: string; sessionId: string }
  | { kind: 'status'; turnId: string; text: string }
  | { kind: 'textDelta'; turnId: string; text: string }
  | { kind: 'thoughtDelta'; turnId: string; text: string }
  | { kind: 'toolUse'; turnId: string; id: string; name: string; summary: string }
  | { kind: 'toolResult'; turnId: string; id: string; ok: boolean; summary: string }
  | { kind: 'done'; turnId: string; status: string; error: string | null }

interface AgentSessionState {
  messages: DockMessage[]
  activeTurnId: string | null
  resumeByAgent: Record<string, string>
  access: AccessMode
  setAccess: (mode: AccessMode) => void
  /** Tool calls allowed "always" in this chat. */
  allowedTools: string[]
  /** Images waiting in the composer. */
  attachments: ImageAttachment[]
  /** Adds image files to the composer; returns a reason for each one that was refused. */
  attach: (files: File[]) => Promise<string[]>
  detach: (id: string) => void
  answerPermission: (turnId: string, request: PermissionRequest, choice: PermissionChoice | null) => Promise<void>
  send: (
    prompt: string,
    agentId: string,
    modelId: string | null,
    modelLabel: string,
    effort?: string | null,
  ) => Promise<void>
  cancel: () => Promise<void>
  clear: () => void
  signIn: (agentId: string) => Promise<void>
}

let seq = 1
const nextId = () => `m${Date.now().toString(36)}${(seq++).toString(36)}`

function buildContextPrompt(userPrompt: string, chips: GrabbedElement[]): string {
  const { project, pages, pageId, nodes, children } = useDoc.getState()
  const pageName = pages.find((p) => p.id === pageId)?.name ?? ''
  const frames = (children.get('') ?? [])
    .map((id) => {
      const n = nodes.get(id)
      return n ? `${n.name ?? 'Frame'} (#${n.id})` : null
    })
    .filter(Boolean)
  const sel = useSel.getState().ids
  const ctxLines = [
    '<beryl_context>',
    project ? `Project: ${project.name} (id: ${project.id}, path: ${project.path})` : 'Project: none open',
    pageId ? `Page: ${pageName} (id: ${pageId})` : null,
    frames.length > 0 ? `Frames: ${frames.join(', ')}` : 'Frames: none yet',
    sel.length > 0 ? `Selected layers: ${sel.map((i) => `#${i}`).join(', ')}` : null,
    'Use the Beryl MCP tools (call canvas_guide first if you have not yet) to inspect and edit this canvas directly.',
    '</beryl_context>',
  ].filter(Boolean)

  const parts = [ctxLines.join('\n')]
  if (chips.length > 0) {
    parts.push(chips.map((c) => c.markdown).join('\n\n'))
  }
  parts.push(userPrompt.trim())
  return parts.join('\n\n')
}

export const useAgentSession = create<AgentSessionState>((set, get) => ({
  messages: [],
  activeTurnId: null,
  resumeByAgent: {},
  access: readAccess(),
  setAccess(mode) {
    try {
      localStorage.setItem(ACCESS_KEY, mode)
    } catch {}
    set({ access: mode })
  },
  allowedTools: [],
  attachments: [],
  async attach(files) {
    const refused: string[] = []
    const added: ImageAttachment[] = []
    for (const f of files) {
      if (get().attachments.length + added.length >= MAX_IMAGES) {
        refused.push(`Up to ${MAX_IMAGES} images per message.`)
        break
      }
      const a = await toAttachment(f)
      if (typeof a === 'string') refused.push(a)
      else added.push(a)
    }
    if (added.length) set((s) => ({ attachments: [...s.attachments, ...added] }))
    return refused
  },
  detach(id) {
    set((s) => ({ attachments: s.attachments.filter((a) => a.id !== id) }))
  },
  async answerPermission(turnId, request, choice) {
    set((s) => ({
      allowedTools:
        choice?.kind === 'allow_always' && !s.allowedTools.includes(request.title)
          ? [...s.allowedTools, request.title]
          : s.allowedTools,
      messages: s.messages.map((m) =>
        m.turnId === turnId
          ? { ...m, permissions: (m.permissions ?? []).filter((p) => p.requestId !== request.requestId) }
          : m,
      ),
    }))
    if (inTauri) await commands.agentPermission(turnId, request.requestId, choice?.id ?? null).catch(() => {})
  },

  async send(prompt, agentId, modelId, modelLabel, effort = null) {
    const clean = prompt.trim()
    if (!clean) return
    const chips = useGrab.getState().chips
    if (chips.length > 0) useGrab.getState().clear()
    const images = get().attachments
    if (images.length > 0) set({ attachments: [] })

    const userMsg: DockMessage = {
      id: nextId(),
      role: 'user',
      text: clean,
      thought: '',
      tools: [],
      state: 'done',
      chips: chips.length > 0 ? chips : undefined,
      images: images.length > 0 ? images : undefined,
    }
    const asstId = nextId()
    const asstMsg: DockMessage = {
      id: asstId,
      role: 'assistant',
      agentId,
      modelLabel,
      text: '',
      thought: '',
      statusLine: 'Starting…',
      tools: [],
      state: 'running',
    }

    set((s) => ({ messages: [...s.messages, userMsg, asstMsg] }))

    if (!inTauri) {
      set((s) => ({
        messages: s.messages.map((m) =>
          m.id === asstId
            ? {
                ...m,
                state: 'error',
                statusLine: undefined,
                error: 'In-app agent execution runs inside the Beryl desktop app.',
              }
            : m,
        ),
      }))
      return
    }

    const fullPrompt = buildContextPrompt(clean, chips)
    const projectDir = useDoc.getState().project?.path ?? null
    const resumeId = get().resumeByAgent[agentId] ?? null

    try {
      const ack = await commands.agentSend({
        agentId,
        modelId,
        effort,
        prompt: fullPrompt,
        projectDir,
        resumeId,
        protocol: null,
        access: get().access,
        allowedTools: get().allowedTools,
        images: images.map(({ mimeType, data }) => ({ mimeType, data })),
      })
      set((s) => ({
        activeTurnId: ack.turnId,
        messages: s.messages.map((m) =>
          m.id === asstId
            ? {
                ...m,
                turnId: ack.turnId,
                state: ack.queued ? 'queued' : 'running',
                statusLine: ack.queued ? 'Queued…' : 'Working…',
              }
            : m,
        ),
      }))
      replayEarly(ack.turnId)
    } catch (e) {
      set((s) => ({
        activeTurnId: null,
        messages: s.messages.map((m) =>
          m.id === asstId ? { ...m, state: 'error', statusLine: undefined, error: String(e) } : m,
        ),
      }))
    }
  },

  async cancel() {
    const tid = get().activeTurnId
    if (!tid || !inTauri) return
    try {
      await commands.agentCancel(tid)
    } catch {}
  },

  clear() {
    if (get().activeTurnId) void get().cancel()
    set({ messages: [], activeTurnId: null, resumeByAgent: {}, allowedTools: [], attachments: [] })
  },

  async signIn(agentId) {
    if (!inTauri) return
    try {
      await commands.agentSignIn(agentId)
    } catch {}
  },
}))

let listenerStarted = false

/** Subscribes once to `agent-turn-event` from the Rust agent harness. */
export function ensureAgentSessionListener() {
  if (listenerStarted || !inTauri) return
  listenerStarted = true
  void listen<TurnEvent>('agent-turn-event', (e) => applyTurnEvent(e.payload))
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

function applyTurnEvent(ev: TurnEvent) {
  useAgentSession.setState((s) => {
    const idx = s.messages.findIndex((m) => m.turnId === ev.turnId)
    if (idx < 0) {
      const list = early.get(ev.turnId) ?? []
      if (list.length < 500) list.push(ev)
      early.set(ev.turnId, list)
      if (early.size > 50) early.delete(early.keys().next().value as string)
      return s
    }
    const msg = s.messages[idx]
    if (!msg) return s
    const next = [...s.messages]
    let activeTurnId = s.activeTurnId
    let resumeByAgent = s.resumeByAgent

    switch (ev.kind) {
      case 'started':
        next[idx] = { ...msg, state: 'running', statusLine: 'Thinking…', protocol: ev.protocol }
        break
      case 'permission':
        next[idx] = {
          ...msg,
          statusLine: 'Waiting for you…',
          permissions: [
            ...(msg.permissions ?? []),
            { requestId: ev.requestId, title: ev.title, toolKind: ev.toolKind, options: ev.options },
          ],
        }
        break
      case 'sessionId':
        if (msg.agentId) resumeByAgent = { ...resumeByAgent, [msg.agentId]: ev.sessionId }
        break
      case 'status':
        next[idx] = { ...msg, statusLine: ev.text }
        break
      case 'textDelta':
        next[idx] = { ...msg, statusLine: undefined, text: msg.text + ev.text }
        break
      case 'thoughtDelta':
        next[idx] = { ...msg, thought: msg.thought + ev.text }
        break
      case 'toolUse': {
        const existing = msg.tools.findIndex((t) => t.id === ev.id)
        const item: ToolCallItem = {
          id: ev.id,
          name: ev.name.replace(/^(mcp__beryl__|beryl[_:/.])/, ''),
          summary: ev.summary,
          state: 'running',
        }
        const tools = existing >= 0 ? msg.tools.map((t, i) => (i === existing ? item : t)) : [...msg.tools, item]
        next[idx] = { ...msg, statusLine: `Running ${item.name}…`, tools }
        break
      }
      case 'toolResult': {
        const tools = msg.tools.map((t) =>
          t.id === ev.id
            ? { ...t, state: (ev.ok ? 'ok' : 'error') as ToolCallItem['state'], summary: t.summary || ev.summary }
            : t,
        )
        next[idx] = { ...msg, tools }
        break
      }
      case 'done': {
        if (activeTurnId === ev.turnId) activeTurnId = null
        const state: DockMessage['state'] =
          ev.status === 'completed' ? 'done' : ev.status === 'cancelled' ? 'cancelled' : 'error'
        next[idx] = {
          ...msg,
          state,
          statusLine: undefined,
          permissions: undefined,
          error: ev.error ?? undefined,
        }
        break
      }
    }
    return { messages: next, activeTurnId, resumeByAgent }
  })
}
