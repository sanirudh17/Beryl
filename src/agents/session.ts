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
}

type TurnEvent =
  | { kind: 'started'; turnId: string; agentId: string; modelId: string | null }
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

  async send(prompt, agentId, modelId, modelLabel, effort = null) {
    const clean = prompt.trim()
    if (!clean) return
    const chips = useGrab.getState().chips
    if (chips.length > 0) useGrab.getState().clear()

    const userMsg: DockMessage = {
      id: nextId(),
      role: 'user',
      text: clean,
      thought: '',
      tools: [],
      state: 'done',
      chips: chips.length > 0 ? chips : undefined,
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
    set({ messages: [], activeTurnId: null, resumeByAgent: {} })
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
  void listen<TurnEvent>('agent-turn-event', (e) => {
    const ev = e.payload
    useAgentSession.setState((s) => {
      const idx = s.messages.findIndex((m) => m.turnId === ev.turnId)
      if (idx < 0) return s
      const msg = s.messages[idx]
      if (!msg) return s
      const next = [...s.messages]
      let activeTurnId = s.activeTurnId
      let resumeByAgent = s.resumeByAgent

      switch (ev.kind) {
        case 'started':
          next[idx] = { ...msg, state: 'running', statusLine: 'Thinking…' }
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
            name: ev.name.replace(/^mcp__beryl__/, ''),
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
            error: ev.error ?? undefined,
          }
          break
        }
      }
      return { messages: next, activeTurnId, resumeByAgent }
    })
  })
}
