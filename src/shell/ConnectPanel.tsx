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

/** The status line under a client's name. */
function statusText(c: ClientStatus): string {
  switch (c.state) {
    case 'live':
      return (c.seenSecsAgo ?? 0) < 10 ? 'Connected · working now' : 'Connected · active recently'
    case 'ready':
      return c.method === 'manual' ? 'Allowed · paste the command into it' : `Ready · start ${c.name} to use Beryl`
    case 'allowed':
      return c.method === 'manual' ? 'Allowed' : 'Allowed · not in its settings yet'
    default:
      return c.installed ? 'Not connected' : 'Not found on this computer'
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
  onChange,
}: {
  client: ClientStatus
  open: boolean
  onToggle: () => void
  onChange: (c: ClientStatus) => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const on = c.state !== 'off'
  const act = async (run: () => Promise<ClientStatus>) => {
    setBusy(true)
    setError(null)
    try {
      onChange(await run())
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  const connect = () => act(() => commands.connectClient(c.id, c.method !== 'manual'))
  const disconnect = () => act(() => commands.disconnectClient(c.id))

  return (
    <div className={cx('px-3.5 py-2.5', !c.installed && c.state === 'off' && 'connect-row-absent')}>
      <div className="flex min-h-8 items-center gap-3">
        {c.id === 'vscode' ? (
          <span aria-hidden className="agent-mark grid shrink-0 place-items-center" style={{ width: 28, height: 28 }}>
            <I.code size={15} />
          </span>
        ) : (
          <AgentMark id={c.id} size={28} dim={!c.installed && c.state === 'off'} />
        )}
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
                c.state === 'live' && 'status-dot-on',
                (c.state === 'ready' || c.state === 'allowed') && 'status-dot-ready',
              )}
              aria-hidden
            />
            <span className="truncate">{statusText(c)}</span>
          </span>
        </button>
        {on ? (
          <Button
            size="sm"
            variant="secondary"
            disabled={busy}
            aria-label={`Disconnect ${c.name}`}
            onClick={() => void disconnect()}
          >
            Disconnect
          </Button>
        ) : (
          <Button
            size="sm"
            variant="secondary"
            disabled={busy}
            aria-label={`${c.method === 'manual' ? 'Allow' : 'Connect'} ${c.name}`}
            onClick={() => void connect()}
          >
            {c.method === 'manual' ? 'Allow' : 'Connect'}
          </Button>
        )}
      </div>
      {error && (
        <p role="alert" className="mt-2 ml-10 text-[11.5px] leading-4 text-ink-2">
          {error}
        </p>
      )}
      {open && (
        <div className="mt-2.5 ml-10 space-y-2">
          {c.method === 'command' && (
            <>
              <p className="text-[11.5px] leading-4 text-ink-3">
                Connect runs this in the background. Or run it yourself:
              </p>
              <CopyLine value={c.command} label="command" />
            </>
          )}
          {c.method === 'config' && (
            <>
              <p className="text-[11.5px] leading-4 text-ink-3">
                Connect adds this to <span className="font-mono text-ink-2">{c.configPath}</span> and keeps a copy of
                the old file beside it.
              </p>
              <CopyLine value={c.snippet} label="settings entry" />
            </>
          )}
          {c.method === 'manual' && (
            <>
              <p className="text-[11.5px] leading-4 text-ink-3">Add a stdio MCP server named beryl that runs:</p>
              <CopyLine value={c.command} label="command" />
            </>
          )}
          {c.note && <p className="text-[11.5px] leading-4 text-ink-3">{c.note}</p>}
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

  const shown = showAll ? clients : clients.filter((c) => c.installed || c.state !== 'off')
  const hidden = clients.length - shown.length
  return (
    <div className="divide-y divide-hairline">
      {shown.map((c) => (
        <ClientRow
          key={c.id}
          client={c}
          open={open === c.id}
          onToggle={() => setOpen(open === c.id ? null : c.id)}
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
