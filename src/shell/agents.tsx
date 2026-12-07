// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The six agents Beryl works with (BUILD §6), their real SVG marks (shared with Glint),
 * which ones are installed, and the live models detected over ACP or each agent's local protocol.
 */

import { create } from 'zustand'
import antigravitySvg from '../assets/agents/antigravity.svg'
import claudeDesktopSvg from '../assets/agents/claude-desktop.svg'
import codexSvg from '../assets/agents/codex.svg'
import copilotSvg from '../assets/agents/copilot.svg'
import cursorSvg from '../assets/agents/cursor.svg'
import grokSvg from '../assets/agents/grok.svg'
import ohMyPiSvg from '../assets/agents/oh-my-pi.svg'
import opencodeSvg from '../assets/agents/opencode.svg'
import piSvg from '../assets/agents/pi.svg'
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

/** Real marks from Glint (CC0 drawings; Pi and Oh My Pi from Ember). `ink` marks invert in dark mode. */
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
  load: async () => {
    const list = inTauri ? await commands.agentsDetect() : PREVIEW
    set({ list })
    const cur = get().chosen
    const curInstalled = cur ? list.some((a) => a.id === cur && a.path) : false
    if (!curInstalled) {
      const first = list.find((a) => a.path)
      if (first) {
        writeStorage(AGENT_KEY, first.id)
        set({ chosen: first.id })
      }
    }
    if (inTauri && list.some((a) => a.path) && !get().modelsLoaded) {
      void get().loadModels(false)
    }
  },
  loadModels: async (force = false) => {
    if (!inTauri) {
      set({ modelsLoading: false, modelsLoaded: true })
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
