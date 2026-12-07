// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The six agents Beryl works with (BUILD §6), which of them are installed, and the one chosen in
 * the dock. Detection only looks for each command on PATH (`agents_detect`); nothing is run.
 */

import { create } from 'zustand'
import { type AgentInfo_Serialize as AgentInfo, commands } from '../bindings'
import { inTauri } from '../state/settings'
import { cx } from '../ui/kit'

export type { AgentInfo }

const KEY = 'beryl.agent'

/** The same list the Rust side returns, for the browser preview, where nothing is installed. */
const PREVIEW: AgentInfo[] = [
  ['claude', 'Claude Code', 'claude', 'Your Claude login (claude, then /login)'],
  ['codex', 'Codex', 'codex', 'Your ChatGPT login (codex login)'],
  ['opencode', 'OpenCode', 'opencode', 'OpenCode’s own provider logins'],
  ['pi', 'Pi', 'pi', 'Pi’s own login'],
  ['grok', 'Grok Build', 'grok', 'Your SuperGrok or X Premium+ login'],
  ['antigravity', 'Antigravity CLI', 'agy', 'Your Google login (agy acp --login)'],
].map(([id, name, command, signIn]) => ({ id, name, command, signIn, path: null }) as AgentInfo)

interface AgentsState {
  list: AgentInfo[] | null
  chosen: string | null
  load: () => Promise<void>
  choose: (id: string) => void
}

export const useAgents = create<AgentsState>((set, get) => ({
  list: null,
  chosen: typeof localStorage === 'undefined' ? null : localStorage.getItem(KEY),
  load: async () => {
    const list = inTauri ? await commands.agentsDetect() : PREVIEW
    set({ list })
    // Nothing chosen yet: the first installed agent.
    if (!get().chosen) {
      const first = list.find((a) => a.path)
      if (first) set({ chosen: first.id })
    }
  },
  choose: (id) => {
    localStorage.setItem(KEY, id)
    set({ chosen: id })
  },
}))

const MONOGRAM: Record<string, string> = {
  claude: 'Cl',
  codex: 'Cx',
  opencode: 'Oc',
  pi: 'Pi',
  grok: 'Gk',
  antigravity: 'Ag',
}

/** A quiet two-letter tile for an agent: the same weight for all six, no borrowed logos. */
export function AgentMark({ id, size = 28, dim }: { id: string; size?: number; dim?: boolean }) {
  return (
    <span
      aria-hidden
      className={cx('agent-mark shrink-0 font-mono', dim && 'agent-mark-dim')}
      style={{ width: size, height: size, fontSize: Math.round(size * 0.38) }}
    >
      {MONOGRAM[id] ?? id.slice(0, 2)}
    </span>
  )
}
