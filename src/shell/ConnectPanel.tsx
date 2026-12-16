// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Connect AI (BUILD §6, External MCP clients): one row per client Beryl can set up, with a live
 * status dot. Connect writes Beryl into the client's settings (or runs its own command); every
 * client reaches the canvas through `beryl mcp --client <id>`, which carries that client's own
 * token, so its settings never hold one. Disconnect forgets the token and removes the entry.
 */

import { useCallback, useEffect, useState } from 'react'
import { type ClientStatus_Serialize as ClientStatus, commands } from '../bindings'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, cx, IconButton } from '../ui/kit'
import { AgentMark } from './agents'

/** Where a client stands, from what Beryl can see. */
type Phase = 'absent' | 'off' | 'incomplete' | 'pasted' | 'ready' | 'live'

function phaseOf(c: ClientStatus): Phase {
  if (c.state === 'live') return 'live'
  if (c.state === 'off') return c.installed ? 'off' : 'absent'
  if (c.method === 'manual') return 'pasted'
  return c.state === 'ready' ? 'ready' : 'incomplete'
}

/** The status line under a client's name. */
function statusText(c: ClientStatus, phase: Phase): string {
  if (c.id === 'stdio' && phase !== 'live') return 'Ready · paste Command and Args into any stdio MCP client'
  switch (phase) {
    case 'live':
      return (c.seenSecsAgo ?? 0) < 10 ? 'Connected · working on the canvas now' : 'Connected · active recently'
    case 'ready':
      return `Connected · start ${c.name} to use the canvas`
    case 'pasted':
      return 'Allowed · add the command below to it'
    case 'incomplete':
      return `Not finished · Beryl isn't in ${c.name}'s settings yet`
    case 'off':
      return 'Not connected'
    default:
      return 'Not installed on this computer'
  }
}

function CopyLine({ value, label, mono = true }: { value: string; label: string; mono?: boolean }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const t = setTimeout(() => setCopied(false), 1400)
    return () => clearTimeout(t)
  }, [copied])
  return (
    <div className="field flex min-h-7 min-w-0 items-start gap-1 rounded-control py-0.5 pr-0.5 pl-2">
      <pre
        className={cx(
          'min-w-0 flex-1 overflow-x-auto py-1 text-[11px] leading-4 whitespace-pre text-ink-2',
          mono && 'font-mono',
        )}
      >
        {value}
      </pre>
      <IconButton
        icon={copied ? I.check : I.copy}
        label={copied ? 'Copied' : `Copy ${label}`}
        iconSize={13}
        className="size-6 shrink-0"
        onClick={() => {
          void navigator.clipboard.writeText(value).then(() => setCopied(true))
        }}
      />
    </div>
  )
}

function ClientRow({
  client: c,
  open,
  onToggle,
  onOpen,
  onChange,
}: {
  client: ClientStatus
  open: boolean
  onToggle: () => void
  onOpen: () => void
  onChange: (c: ClientStatus) => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const phase = phaseOf(c)
  const act = async (run: () => Promise<ClientStatus>) => {
    setBusy(true)
    setError(null)
    try {
      const next = await run()
      onChange(next)
      // A client set up by hand needs its command: show it straight away.
      if (next.method === 'manual' && next.state !== 'off') onOpen()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  const connect = () => act(() => commands.connectClient(c.id, c.method !== 'manual'))
  const disconnect = () => act(() => commands.disconnectClient(c.id))
  const install = () => {
    setError(null)
    commands.connectInstall(c.id).catch((e: unknown) => setError(String(e)))
  }

  let action: React.ReactNode
  if (c.id === 'stdio')
    action = (
      <Button size="sm" variant="secondary" aria-label="Show stdio MCP details" onClick={onToggle}>
        {open ? 'Hide' : 'Copy'}
      </Button>
    )
  else if (phase === 'absent')
    action = (
      <Button size="sm" variant="secondary" icon={I.arrow} aria-label={`Install ${c.name}`} onClick={install}>
        Install
      </Button>
    )
  else if (phase === 'off')
    action = (
      <Button
        size="sm"
        variant="secondary"
        disabled={busy}
        aria-label={`${c.method === 'manual' ? 'Allow' : 'Connect'} ${c.name}`}
        onClick={() => void connect()}
      >
        {busy ? 'Connecting…' : c.method === 'manual' ? 'Allow' : 'Connect'}
      </Button>
    )
  else if (phase === 'incomplete')
    action = (
      <Button
        size="sm"
        variant="ink"
        disabled={busy}
        aria-label={`Finish connecting ${c.name}`}
        onClick={() => void connect()}
      >
        {busy ? 'Connecting…' : 'Finish setup'}
      </Button>
    )
  else
    action = (
      <Button
        size="sm"
        variant="secondary"
        disabled={busy}
        aria-label={`Disconnect ${c.name}`}
        onClick={() => void disconnect()}
      >
        Disconnect
      </Button>
    )

  return (
    <div className={cx('px-3.5 py-2.5', phase === 'absent' && 'connect-row-absent')}>
      <div className="flex min-h-8 items-center gap-3">
        <AgentMark id={c.id} size={28} dim={phase === 'absent'} />
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={open}
          className="group min-w-0 flex-1 rounded-[6px] text-left"
        >
          <span className="flex items-center gap-1.5 text-[12.5px] leading-[18px] font-medium text-ink">
            {c.name}
            <I.chevronDown
              size={12}
              className={cx('text-ink-3 transition-transform motion group-hover:text-ink-2', !open && '-rotate-90')}
            />
          </span>
          <span className="mt-0.5 flex items-center gap-1.5 text-[11.5px] leading-4 text-ink-3">
            <span
              className={cx(
                'status-dot',
                phase === 'live' && 'status-dot-on',
                (phase === 'ready' || phase === 'pasted') && 'status-dot-ready',
                phase === 'incomplete' && 'status-dot-warn',
              )}
              aria-hidden
            />
            <span className="truncate">{statusText(c, phase)}</span>
          </span>
        </button>
        {action}
      </div>
      {error && (
        <p role="alert" className="mt-2 ml-10 flex items-start gap-1.5 text-[11.5px] leading-4 text-ink-2">
          <I.alert size={13} className="mt-px shrink-0 text-[var(--warning)]" />
          <span>{error}</span>
        </p>
      )}
      {open && (
        <div className="mt-2.5 ml-10 space-y-2">
          {phase === 'absent' && (
            <p className="text-[11.5px] leading-4 text-ink-3">
              Install opens {c.name}'s own download page. Once it is installed, come back and connect it.
            </p>
          )}
          {phase !== 'absent' && c.method === 'command' && (
            <>
              <p className="text-[11.5px] leading-4 text-ink-3">
                Connect runs this in the background. Or run it yourself:
              </p>
              <CopyLine value={c.command} label="command" />
            </>
          )}
          {phase !== 'absent' && c.method === 'config' && (
            <>
              <p className="text-[11.5px] leading-4 text-ink-3">
                Connect adds this to <span className="font-mono text-ink-2">{c.configPath}</span> and keeps a copy of
                the old file beside it.
              </p>
              <CopyLine value={c.snippet} label="settings entry" />
            </>
          )}
          {phase !== 'absent' && c.method === 'manual' && (
            <>
              <div className="space-y-1.5">
                <p className="text-[11px] font-medium text-ink-3">Command</p>
                <CopyLine value={c.commandBin} label="command binary" />
              </div>
              <div className="space-y-1.5">
                <p className="text-[11px] font-medium text-ink-3">Args</p>
                <CopyLine value={c.commandArgs.join(' ')} label="arguments" />
              </div>
              {(c.id === 'goat' || c.id === 'stdio') && c.snippet && (
                <div className="space-y-1.5">
                  <p className="text-[11px] font-medium text-ink-3">JSON config</p>
                  <CopyLine value={c.snippet} label="JSON config" />
                </div>
              )}
            </>
          )}
          {c.note && phase !== 'absent' && <p className="text-[11.5px] leading-4 text-ink-3">{c.note}</p>}
          {phase === 'incomplete' && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void disconnect()}>
              Remove Beryl's key for {c.name}
            </Button>
          )}
        </div>
      )}
    </div>
  )
}

/** The client list. `compact` hides clients that are neither installed nor connected. */
export function ConnectPanel({ compact }: { compact?: boolean }) {
  const [clients, setClients] = useState<ClientStatus[] | null>(null)
  const [open, setOpen] = useState<string | null>(null)
  const [showAll, setShowAll] = useState(!compact)

  const load = useCallback(async () => {
    if (!inTauri) return
    setClients(await commands.connectClients())
  }, [])

  // The dots follow the clients: poll while the panel is open.
  useEffect(() => {
    void load()
    if (!inTauri) return
    const t = setInterval(() => void load(), 3000)
    return () => clearInterval(t)
  }, [load])

  if (!inTauri) {
    return (
      <div className="px-3.5 py-3 text-[12px] leading-[18px] text-ink-3">Connecting apps works in the desktop app.</div>
    )
  }
  if (!clients) return <div className="h-24" aria-busy="true" />

  // Installed and connected apps first; the ones to install after them.
  const sorted = [...clients].sort((a, b) => Number(phaseOf(a) === 'absent') - Number(phaseOf(b) === 'absent'))
  const shown = showAll ? sorted : sorted.filter((c) => c.installed || c.state !== 'off')
  const hidden = clients.length - shown.length
  return (
    <div className="divide-y divide-hairline">
      {shown.map((c) => (
        <ClientRow
          key={c.id}
          client={c}
          open={open === c.id}
          onToggle={() => setOpen(open === c.id ? null : c.id)}
          onOpen={() => setOpen(c.id)}
          onChange={(n) => setClients((all) => all?.map((x) => (x.id === n.id ? n : x)) ?? null)}
        />
      ))}
      {shown.length === 0 && (
        <p className="px-3.5 py-3 text-[12px] leading-[18px] text-ink-3">
          No AI apps found on this computer. Show them all to set one up by hand.
        </p>
      )}
      {hidden > 0 && (
        <button
          type="button"
          onClick={() => setShowAll(true)}
          className="flex h-9 w-full items-center px-3.5 text-left text-[11.5px] text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink"
        >
          Show {hidden} more {hidden === 1 ? 'app' : 'apps'}
        </button>
      )}
    </div>
  )
}
