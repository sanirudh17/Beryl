// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Who a comment is for (D-245): Beryl's own agent, which starts at once in the chat panel, or an
 * agent connected from outside (Claude Code, Cursor…), which picks the comment up itself with
 * `wait_for_comments` and `claim_comment`. The choice is remembered.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { create } from 'zustand'
import { commands } from '../bindings'
import { inTauri } from '../state/settings'

/** `beryl` is the chat panel's agent, `any` whichever connected agent comes first, else a client's id. */
export type Target = 'beryl' | 'any' | (string & {})
interface Client {
  id: string
  name: string
  /** It has called Beryl within the last minutes. */
  live: boolean
}

const KEY = 'beryl.comment.to'
const mock: Client[] = [
  { id: 'claude-code', name: 'Claude Code', live: true },
  { id: 'cursor', name: 'Cursor', live: false },
]
const read = () => {
  try {
    return localStorage.getItem(KEY) || 'beryl'
  } catch {
    return 'beryl'
  }
}

export const useTarget = create<{
  to: Target
  clients: Client[]
  load: () => Promise<void>
  choose: (to: Target) => void
}>((set) => ({
  to: read(),
  clients: [],
  async load() {
    const clients = inTauri
      ? (await commands.connectClients().catch(() => []))
          .filter((c) => c.state !== 'off' && c.id !== 'stdio')
          .map((c) => ({ id: c.id, name: c.name, live: c.seenSecsAgo != null && c.seenSecsAgo < 300 }))
      : new URLSearchParams(location.search).has('agents')
        ? mock
        : []
    // An agent disconnected since is no longer a choice.
    set((s) => ({
      clients,
      to: s.to === 'beryl' || clients.some((c) => s.to === 'any' || c.id === s.to) ? s.to : 'beryl',
    }))
  },
  choose(to) {
    set({ to })
    try {
      localStorage.setItem(KEY, to)
    } catch {
      // Private storage: the choice lasts until Beryl closes.
    }
  },
}))

/** An agent's name as people know it: "claude-code" is Claude Code. */
export function agentName(id: string | null | undefined): string {
  if (!id || id === 'any') return 'a connected agent'
  if (id === 'beryl') return 'Beryl’s agent'
  return (
    useTarget.getState().clients.find((c) => c.id === id)?.name ??
    id.replace(/[-_]/g, ' ').replace(/\b\w/g, (m) => m.toUpperCase())
  )
}

/** "To Claude Code ▾": nothing at all while no outside agent is connected. */
export function TargetPicker({ className = '' }: { className?: string }) {
  const { to, clients, choose } = useTarget()
  if (!clients.length) return null
  const options: { value: Target; label: string; live?: boolean }[] = [
    { value: 'beryl', label: 'Beryl’s agent' },
    ...clients.map((c) => ({ value: c.id, label: c.name, live: c.live })),
    ...(clients.length > 1 ? [{ value: 'any', label: 'Any connected agent' }] : []),
  ]
  const label = options.find((o) => o.value === to)?.label ?? 'Any connected agent'
  return (
    <Menu.Root modal={false}>
      <Menu.Trigger asChild>
        <button
          type="button"
          aria-label={`Send to: ${label}`}
          className={`-ml-1.5 flex h-7 min-w-0 items-center gap-1 rounded-control px-1.5 text-[12px] text-ink-2 outline-none transition-colors motion hover:bg-[var(--hover)] hover:text-ink focus-visible:shadow-[inset_0_0_0_1px_var(--selection)] data-[state=open]:bg-[var(--hover)] data-[state=open]:text-ink ${className}`}
        >
          <span className="truncate">{label}</span>
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden className="shrink-0 text-ink-3">
            <path
              d="M2.5 3.75L5 6.25l2.5-2.5"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.4"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content
          side="bottom"
          align="start"
          sideOffset={6}
          collisionPadding={8}
          className="pop glass-pop z-[60] min-w-52 p-1.5"
          onPointerDown={(e) => e.stopPropagation()}
          onKeyDown={(e) => e.stopPropagation()}
        >
          <Menu.RadioGroup value={to} onValueChange={choose}>
            {options.map((o) => (
              <Menu.RadioItem key={o.value} value={o.value} className="menu-row">
                <span className="min-w-0 flex-1 truncate">{o.label}</span>
                {o.live && <span className="shrink-0 text-[11px] text-ink-3">Active</span>}
                <span className="w-3.5 shrink-0">
                  <Menu.ItemIndicator>
                    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden className="text-accent">
                      <path
                        d="M3 7.5l2.5 2.5L11 4.5"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1.6"
                        strokeLinecap="round"
                      />
                    </svg>
                  </Menu.ItemIndicator>
                </span>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}
