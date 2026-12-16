// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The six agents Beryl works with (BUILD §6), their real SVG marks (shared with Glint),
 * which ones are installed, and the live models detected over ACP or each agent's local protocol.
 */

import { create } from 'zustand'
import type { Outgoing } from '../agents/session'
import antigravitySvg from '../assets/agents/antigravity.svg'
import claudeDesktopSvg from '../assets/agents/claude-desktop.svg'
import codexSvg from '../assets/agents/codex.svg'
import copilotSvg from '../assets/agents/copilot.svg'
import cursorSvg from '../assets/agents/cursor.svg'
import goatSvg from '../assets/agents/goat.svg'
import grokSvg from '../assets/agents/grok.svg'
import ohMyPiSvg from '../assets/agents/oh-my-pi.svg'
import opencodeSvg from '../assets/agents/opencode.svg'
import piSvg from '../assets/agents/pi.svg'
import stdioSvg from '../assets/agents/stdio.svg'
import {
  type AgentInfo_Serialize as AgentInfo,
  type AgentModel,
  type AgentModels_Serialize as AgentModels,
  commands,
} from '../bindings'
import { inTauri } from '../state/settings'
import { cx } from '../ui/kit'

export type { AgentInfo, AgentModel, AgentModels }

const AGENT_KEY = 'beryl.agent'
const MODEL_KEY = 'beryl.agent.model'

/** The same list the Rust side returns, for the browser preview, where nothing is installed. */
const PREVIEW: AgentInfo[] = [
  ['claude', 'Claude Code', 'claude', 'Your Claude login (claude, then /login)'],
  ['codex', 'Codex', 'codex', 'Your ChatGPT login (codex login)'],
  ['opencode', 'OpenCode', 'opencode', 'OpenCode’s own provider logins'],
  ['pi', 'Pi', 'pi', 'Pi’s own login'],
  ['grok', 'Grok Build', 'grok', 'Your SuperGrok or X Premium+ login'],
  ['antigravity', 'Antigravity CLI', 'agy', 'Your Google login (agy acp --login)'],
].map(([id, name, command, signIn]) => ({ id, name, command, signIn, path: null }) as AgentInfo)

/**
 * `?agents` in the browser preview pretends three agents are installed, with the kinds of model
 * lists they report, so the picker can be seen and tested without the desktop app.
 */
const previewInstalled = typeof location !== 'undefined' && new URLSearchParams(location.search).has('agents')
const LEVELS = ['low', 'medium', 'high', 'xhigh', 'max']
const PREVIEW_MODELS: Record<string, AgentModel[]> = {
  claude: [
    { id: 'opus', label: 'Opus 5.5', default: true, efforts: LEVELS, defaultEffort: null },
    { id: 'sonnet', label: 'Sonnet 5.5', default: false, efforts: LEVELS, defaultEffort: null },
    { id: 'claude-haiku-4-5', label: 'Haiku 4.5', default: false, efforts: [], defaultEffort: null },
  ],
  codex: [
    { id: 'gpt-6-luna', label: 'GPT-6 Luna', default: true, efforts: LEVELS, defaultEffort: 'medium' },
    { id: 'gpt-5.6-luna', label: 'GPT-5.6 Luna', default: false, efforts: LEVELS, defaultEffort: 'medium' },
  ],
  antigravity: [
    {
      id: 'gemini-4-neon',
      label: 'Gemini 4 Neon',
      default: true,
      efforts: ['low', 'medium', 'high', 'xhigh'],
      defaultEffort: 'high',
    },
  ],
}

/** Agent marks (drawings shared with Glint; Pi and Oh My Pi from Ember), trademarks of their owners. `ink` marks invert in dark mode. */
export const AGENT_LOGOS: Record<string, { src: string; ink?: boolean }> = {
  claude: { src: claudeDesktopSvg },
  'claude-code': { src: claudeDesktopSvg },
  'claude-desktop': { src: claudeDesktopSvg },
  codex: { src: codexSvg, ink: true },
  opencode: { src: opencodeSvg, ink: true },
  pi: { src: piSvg },
  'oh-my-pi': { src: ohMyPiSvg, ink: true },
  grok: { src: grokSvg, ink: true },
  antigravity: { src: antigravitySvg },
  cursor: { src: cursorSvg, ink: true },
  copilot: { src: copilotSvg, ink: true },
  goat: { src: goatSvg, ink: true },
  stdio: { src: stdioSvg, ink: true },
}

interface AgentsState {
  list: AgentInfo[] | null
  chosen: string | null
  chosenModel: string | null
  modelsByAgent: Record<string, AgentModel[]>
  modelsLoading: boolean
  modelsLoaded: boolean
  load: () => Promise<void>
  loadModels: (force?: boolean) => Promise<void>
  choose: (id: string) => void
  chooseModel: (agentId: string, modelId: string) => void
  /** Effort chosen per `agent:model`; absent means the model's own default. */
  efforts: Record<string, string>
  setEffort: (agentId: string, modelId: string, level: string | null) => void
  /** Which agents speak ACP here (natively or through an installed adapter). */
  acp: Record<string, boolean>
  /** Agents the user switched to Direct mode; the rest use ACP where they can (BUILD §6). */
  protocols: Record<string, 'direct'>
  setProtocol: (agentId: string, protocol: 'acp' | 'direct') => void
}

const PROTOCOL_KEY = 'beryl.agentProtocols'

/**
 * Agents that have both modes here. Antigravity's headless mode cannot take Beryl's tools per
 * turn (its `--settings` has no MCP servers), so it runs over ACP only (D-141).
 */
export function hasBothModes(s: Pick<AgentsState, 'acp'>, agentId: string): boolean {
  return agentId !== 'antigravity' && !!s.acp[agentId]
}

/** The mode a turn uses: Direct when chosen (or ACP is unavailable), else ACP. */
export function protocolFor(s: Pick<AgentsState, 'acp' | 'protocols'>, agentId: string): 'acp' | 'direct' | null {
  if (!hasBothModes(s, agentId)) return null
  return s.protocols[agentId] === 'direct' ? 'direct' : null
}

/**
 * How a turn for `agentId` would go out from the dock right now: its chosen model (or the
 * agent's default), effort and mode. No agent named: the one chosen in the dock. Null when that
 * agent is not installed. Task-board cards use this (BUILD §9).
 */
export function outgoingFor(agentId?: string | null): Omit<Outgoing, 'text'> | null {
  const s = useAgents.getState()
  const installed = (s.list ?? []).filter((a) => a.path)
  const agent = installed.find((a) => a.id === (agentId ?? s.chosen)) ?? (agentId ? undefined : installed[0])
  if (!agent) return null
  const models = s.modelsByAgent[agent.id] ?? []
  const model =
    (agent.id === s.chosen ? models.find((m) => m.id === s.chosenModel) : undefined) ??
    models.find((m) => m.default) ??
    models[0]
  return {
    agentId: agent.id,
    modelId: model?.id ?? null,
    modelLabel: model?.label ?? agent.name,
    effort: effortFor(s, agent.id, model),
    protocol: protocolFor(s, agent.id),
  }
}

const EFFORT_KEY = 'beryl.agentEfforts'
const effortKey = (agentId: string, modelId: string) => `${agentId}:${modelId}`

/** The effort a turn should use: the chosen level if the model still offers it, else none. */
export function effortFor(s: Pick<AgentsState, 'efforts'>, agentId: string, model: AgentModel | undefined) {
  if (!model) return null
  const level = s.efforts[effortKey(agentId, model.id)]
  return level && model.efforts.includes(level) ? level : null
}

function readStorage(key: string): string | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage.getItem(key)
  } catch {
    return null
  }
}

function writeStorage(key: string, value: string | null) {
  try {
    if (typeof localStorage === 'undefined') return
    if (value === null) localStorage.removeItem(key)
    else localStorage.setItem(key, value)
  } catch {}
}

let inFlightModels: Promise<void> | null = null

export const useAgents = create<AgentsState>((set, get) => ({
  list: null,
  chosen: readStorage(AGENT_KEY),
  chosenModel: readStorage(MODEL_KEY),
  modelsByAgent: {},
  modelsLoading: false,
  modelsLoaded: false,
  efforts: (() => {
    try {
      return JSON.parse(readStorage(EFFORT_KEY) ?? '{}') as Record<string, string>
    } catch {
      return {}
    }
  })(),
  acp: {},
  protocols: (() => {
    try {
      return JSON.parse(readStorage(PROTOCOL_KEY) ?? '{}') as Record<string, 'direct'>
    } catch {
      return {}
    }
  })(),
  setProtocol: (agentId, protocol) => {
    const protocols = { ...get().protocols }
    if (protocol === 'direct') protocols[agentId] = 'direct'
    else delete protocols[agentId]
    writeStorage(PROTOCOL_KEY, JSON.stringify(protocols))
    set({ protocols })
  },
  setEffort: (agentId, modelId, level) => {
    const efforts = { ...get().efforts }
    if (level) efforts[effortKey(agentId, modelId)] = level
    else delete efforts[effortKey(agentId, modelId)]
    writeStorage(EFFORT_KEY, JSON.stringify(efforts))
    set({ efforts })
  },
  load: async () => {
    const list = inTauri
      ? await commands.agentsDetect()
      : PREVIEW.map((a) => (previewInstalled && a.id in PREVIEW_MODELS ? { ...a, path: a.command } : a))
    set({ list })
    if (inTauri)
      void commands
        .acpSupport()
        .then((rows) => set({ acp: Object.fromEntries(rows.map((r) => [r.agentId, r.native || !!r.installed])) }))
        .catch(() => {})
    else if (previewInstalled) set({ acp: { claude: true, codex: true, opencode: true } })
    const cur = get().chosen
    const curInstalled = cur ? list.some((a) => a.id === cur && a.path) : false
    if (!curInstalled) {
      const first = list.find((a) => a.path)
      if (first) {
        writeStorage(AGENT_KEY, first.id)
        set({ chosen: first.id })
      }
    }
    if ((inTauri || previewInstalled) && list.some((a) => a.path) && !get().modelsLoaded) {
      void get().loadModels(false)
    }
  },
  loadModels: async (force = false) => {
    if (!inTauri) {
      const models = previewInstalled ? PREVIEW_MODELS : {}
      const chosen = get().chosen
      const first = chosen ? models[chosen]?.[0] : undefined
      set({
        modelsByAgent: models,
        chosenModel: get().chosenModel ?? first?.id ?? null,
        modelsLoading: false,
        modelsLoaded: true,
      })
      return
    }
    if (inFlightModels && !force) return inFlightModels
    set({ modelsLoading: true })
    const run = commands
      .agentsModels(null, force)
      .then((results) => {
        const next: Record<string, AgentModel[]> = { ...get().modelsByAgent }
        for (const entry of results) {
          if (entry.models.length > 0 || !(entry.agentId in next)) {
            next[entry.agentId] = entry.models
          }
        }
        let chosen = get().chosen
        let chosenModel = get().chosenModel
        const currentModels = chosen ? (next[chosen] ?? []) : []
        if (!chosenModel || !currentModels.some((m) => m.id === chosenModel)) {
          const def = currentModels.find((m) => m.default) ?? currentModels[0]
          if (def) {
            chosenModel = def.id
          } else {
            // Fall back to the first agent that returned models.
            const firstWithModels = Object.entries(next).find(([, ms]) => ms.length > 0)
            if (firstWithModels) {
              chosen = firstWithModels[0]
              const m = firstWithModels[1].find((x) => x.default) ?? firstWithModels[1][0]
              chosenModel = m?.id ?? null
            }
          }
          if (chosen) writeStorage(AGENT_KEY, chosen)
          writeStorage(MODEL_KEY, chosenModel)
        }
        set({ modelsByAgent: next, chosen, chosenModel, modelsLoading: false, modelsLoaded: true })
      })
      .catch(() => {
        set({ modelsLoading: false, modelsLoaded: true })
      })
      .finally(() => {
        inFlightModels = null
      })
    inFlightModels = run
    return run
  },
  choose: (id) => {
    const models = get().modelsByAgent[id] ?? []
    const def = models.find((m) => m.default) ?? models[0]
    const nextModel = def?.id ?? null
    writeStorage(AGENT_KEY, id)
    writeStorage(MODEL_KEY, nextModel)
    set({ chosen: id, chosenModel: nextModel })
  },
  chooseModel: (agentId, modelId) => {
    writeStorage(AGENT_KEY, agentId)
    writeStorage(MODEL_KEY, modelId)
    set({ chosen: agentId, chosenModel: modelId })
  },
}))

/** Real SVG mark for a coding agent (from Glint). Use `bare` for compact inline rows and triggers. */
export function AgentMark({ id, size = 28, dim, bare }: { id: string; size?: number; dim?: boolean; bare?: boolean }) {
  const logo = AGENT_LOGOS[id]
  const pad = bare ? 0 : Math.max(3, Math.round(size * 0.2))
  return (
    <span
      aria-hidden
      className={cx('agent-mark shrink-0', bare && 'agent-mark-bare', dim && 'agent-mark-dim')}
      style={{ width: size, height: size, padding: pad }}
    >
      {logo ? (
        <img src={logo.src} alt="" className={logo.ink ? 'agent-logo-ink' : undefined} />
      ) : (
        <span className="font-mono text-[10px] font-medium">{id.slice(0, 2)}</span>
      )}
    </span>
  )
}
