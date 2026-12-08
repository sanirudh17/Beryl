// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Multiplayer room sharing popover (BUILD §9, ARCHITECTURE §2.8):
 * host a LAN or relay-assisted E2E room, generate View/Comment/Edit invite links (`#key=…`),
 * manage connected peers (change role, toggle Save a copy, revoke with key rotation), or join
 * an existing room by invite link / inspect nearby LAN rooms.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Popover from '@radix-ui/react-popover'
import { useEffect, useState } from 'react'
import type { PeerInfo, Role } from '../bindings'
import { parseInviteLink, peerInitials, type Room, useCollab } from '../collab/store'
import { useDoc } from '../doc/store'
import { inkOn } from '../ui/color'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Segmented, Tip } from '../ui/kit'

type ShareRole = 'view' | 'comment' | 'edit'

const ROLE_LABEL: Record<Role, string> = {
  host: 'Host',
  edit: 'Can edit',
  comment: 'Can comment',
  view: 'View only',
}

const ROLE_SHORT: Record<ShareRole, string> = {
  view: 'View',
  comment: 'Comment',
  edit: 'Edit',
}

function SwitchRow({
  label,
  hint,
  checked,
  onChange,
  disabled,
}: {
  label: string
  hint?: string
  checked: boolean
  onChange: (next: boolean) => void
  disabled?: boolean
}) {
  return (
    <div className="flex items-center justify-between gap-3 py-1">
      <div className="min-w-0 flex-1">
        <div className="text-[12.5px] font-medium text-ink">{label}</div>
        {hint && <div className="text-[11px] leading-snug text-ink-3">{hint}</div>}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={cx(
          'relative inline-flex h-5 w-9 shrink-0 items-center rounded-full p-0.5 transition-colors motion disabled:opacity-45',
          checked ? 'bg-accent' : 'bg-[var(--hairline)]',
        )}
      >
        <span
          aria-hidden
          className={cx(
            'size-4 rounded-full bg-white shadow-sm transition-transform motion',
            checked ? 'translate-x-4' : 'translate-x-0',
          )}
        />
      </button>
    </div>
  )
}

function PeerRow({
  peer,
  isSelf,
  canManage,
  onRole,
  onRevoke,
}: {
  peer: PeerInfo
  isSelf: boolean
  canManage: boolean
  onRole: (role: ShareRole) => void
  onRevoke: () => void
}) {
  return (
    <li
      data-peer-row={peer.peerId}
      className="flex min-h-9 items-center gap-2 rounded-[8px] px-1.5 py-1.5 hover:bg-[var(--hover)]"
    >
      <span
        className="flex size-6 shrink-0 items-center justify-center rounded-full text-[10.5px] font-semibold"
        style={{ background: peer.colour, color: inkOn(peer.colour) }}
        aria-hidden
      >
        {peerInitials(peer.name)}
      </span>
      <span className="min-w-0 flex-1 truncate text-[12.5px] text-ink">
        {peer.name}
        {isSelf && <span className="ml-1 text-[11px] text-ink-3">(you)</span>}
      </span>
      {canManage && !isSelf && peer.role !== 'host' ? (
        <div className="flex shrink-0 items-center gap-0.5">
          <Menu.Root>
            <Menu.Trigger asChild>
              <button
                type="button"
                aria-label={`Change role for ${peer.name}`}
                className="flex h-6 items-center gap-1 rounded-[6px] px-2 text-[11.5px] font-medium text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-[var(--press)]"
              >
                <span>{ROLE_SHORT[peer.role]}</span>
                <I.chevronDown size={11} className="text-ink-3" />
              </button>
            </Menu.Trigger>
            <Menu.Portal>
              <Menu.Content align="end" sideOffset={4} className="pop glass-pop z-[60] w-36 p-1">
                {(['view', 'comment', 'edit'] as const).map((r) => (
                  <Menu.Item key={r} onSelect={() => onRole(r)} className="menu-row">
                    <span className="flex-1">{ROLE_LABEL[r]}</span>
                    {peer.role === r && <I.check size={13} className="text-accent" />}
                  </Menu.Item>
                ))}
              </Menu.Content>
            </Menu.Portal>
          </Menu.Root>
          <IconButton
            icon={I.close}
            label={`Revoke ${peer.name}`}
            iconSize={13}
            className="size-6! text-ink-3 hover:text-[var(--danger,#e03131)]"
            onClick={onRevoke}
          />
        </div>
      ) : (
        // Same lanes as a managed row: the role sits under the role menus, with an empty slot
        // where their revoke button is, so the column lines up whoever is listed.
        <div className="flex shrink-0 items-center gap-0.5">
          <span className="flex h-6 items-center px-2 text-[11.5px] text-ink-3">{ROLE_LABEL[peer.role]}</span>
          {canManage && <span aria-hidden className="size-6 shrink-0" />}
        </div>
      )}
    </li>
  )
}

function ActiveRoomView({ project, room }: { project: string; room: Room }) {
  const { inviteLink, setPeerRole, setAllowSaveCopy, revokePeer, leaveRoom, saveCopy, busy, error } = useCollab()
  // Starts on the access the host chose when starting the room (its snapshot link carries it).
  const [linkRole, setLinkRole] = useState<ShareRole>(() => {
    const r = room.inviteUrl ? parseInviteLink(room.inviteUrl)?.role : null
    return r === 'view' || r === 'comment' || r === 'edit' ? r : 'edit'
  })
  const [url, setUrl] = useState(room.inviteUrl ?? '')
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!room.isHost) return
    void room.epoch
    let live = true
    void inviteLink(project, linkRole)
      .then((next) => {
        if (live) setUrl(next)
      })
      .catch(() => {})
    return () => {
      live = false
    }
  }, [project, room.isHost, room.epoch, linkRole, inviteLink])

  const copy = () => {
    if (!url) return
    void navigator.clipboard.writeText(url).then(() => {
      setCopied(true)
      setTimeout(() => setCopied(false), 1500)
    })
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="status-dot status-dot-on shrink-0" aria-hidden />
          <span className="truncate text-[13px] font-semibold text-ink">
            {room.isHost ? 'Room live' : `Connected · ${ROLE_LABEL[room.localRole]}`}
          </span>
        </div>
        <Tip
          label={`End-to-end encrypted. Key ${room.epoch + 1}${room.epoch > 0 ? ': rotated after a revocation' : ''}`}
        >
          <span
            data-room-epoch={room.epoch}
            className="inline-flex shrink-0 items-center gap-1 rounded-full bg-[var(--hover)] px-2 py-0.5 text-[11px] font-medium text-ink-2"
          >
            <I.lock size={11} className="text-ink-3" />
            Encrypted
          </span>
        </Tip>
      </div>

      <div className="flex items-center justify-between text-[11.5px] text-ink-3">
        <span>{room.relayUrl ? 'LAN + Relay' : 'Local network (LAN)'}</span>
        {room.lanAddr && <span className="font-mono text-[11px] tabular-nums">{room.lanAddr}</span>}
      </div>

      {room.isHost ? (
        <div className="flex flex-col gap-2 border-t border-hairline pt-2.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[12px] font-medium text-ink-2">Invite link access</span>
            <Segmented
              size="sm"
              label="Invite link access"
              value={linkRole}
              onChange={setLinkRole}
              options={[
                { value: 'view', label: 'View' },
                { value: 'comment', label: 'Comment' },
                { value: 'edit', label: 'Edit' },
              ]}
            />
          </div>
          <div className="field flex h-8 items-center gap-1 rounded-control pr-1 pl-2.5">
            <span
              data-invite-url
              className="min-w-0 flex-1 truncate font-mono text-[11px] text-ink-2 select-all"
              title={url}
            >
              {url}
            </span>
            <Button variant="secondary" size="sm" icon={copied ? I.check : I.copy} onClick={copy}>
              {copied ? 'Copied' : 'Copy'}
            </Button>
          </div>
          <p className="text-[11px] leading-snug text-ink-3">
            The room key stays in the <span className="font-mono">#key=</span> fragment and never reaches any server.
          </p>
          <SwitchRow
            label="Allow guests to save a copy"
            hint="Guests work in a temporary session unless this is on."
            checked={room.allowSaveCopy}
            onChange={(next) => void setAllowSaveCopy(project, next)}
          />
        </div>
      ) : (
        <div className="flex flex-col gap-1.5 border-t border-hairline pt-2.5">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0 flex-1">
              <div className="text-[12.5px] font-medium text-ink">Save a local copy</div>
              <div className="text-[11px] text-ink-3">
                {room.allowSaveCopy
                  ? 'Creates your own independent .beryl project on disk.'
                  : 'The host has disabled saving copies for this room.'}
              </div>
            </div>
            <Button
              variant="secondary"
              size="sm"
              icon={I.export}
              disabled={!room.allowSaveCopy || busy}
              onClick={() => void saveCopy(project)}
            >
              Save copy
            </Button>
          </div>
        </div>
      )}

      <div className="flex flex-col gap-1 border-t border-hairline pt-2.5">
        <div className="flex items-center justify-between">
          <span className="text-[11.5px] font-medium text-ink-3">People ({room.peers.length})</span>
          {room.isHost && <span className="text-[10.5px] text-ink-3">Revoking rotates the room key</span>}
        </div>
        <ul aria-label="People in room" className="max-h-40 overflow-y-auto">
          {room.peers.map((p) => (
            <PeerRow
              key={p.peerId}
              peer={p}
              isSelf={p.peerId === room.localPeerId}
              canManage={room.isHost}
              onRole={(role) => void setPeerRole(project, p.peerId, role)}
              onRevoke={() => void revokePeer(project, p.peerId)}
            />
          ))}
        </ul>
      </div>

      {error && <p className="text-[11.5px] text-[var(--danger,#e03131)]">{error}</p>}

      <div className="flex items-center justify-end border-t border-hairline pt-2.5">
        <Button variant="secondary" size="sm" onClick={() => void leaveRoom(project)}>
          {room.isHost ? 'End room' : 'Leave room'}
        </Button>
      </div>
    </div>
  )
}

function IdleShareView({ project }: { project: string }) {
  const { displayName, hostRoom, joinRoom, discoverLan, lanRooms, discovering, busy, error, clearError } = useCollab()
  const [tab, setTab] = useState<'host' | 'join'>('host')
  const [name, setName] = useState(displayName)
  const [defaultRole, setDefaultRole] = useState<ShareRole>('edit')
  const [allowSaveCopy, setAllowSaveCopy] = useState(false)
  const [relayUrl, setRelayUrl] = useState('')
  const [invite, setInvite] = useState('')
  const [pickedLan, setPickedLan] = useState<string | null>(null)

  useEffect(() => {
    if (tab === 'join') void discoverLan()
  }, [tab, discoverLan])

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[13px] font-semibold text-ink">Share this file</span>
        <Segmented
          size="sm"
          label="Share or join"
          value={tab}
          onChange={(v) => {
            clearError()
            setTab(v)
          }}
          options={[
            { value: 'host', label: 'Host' },
            { value: 'join', label: 'Join' },
          ]}
        />
      </div>

      {tab === 'host' ? (
        <form
          className="flex flex-col gap-2.5"
          onSubmit={(e) => {
            e.preventDefault()
            void hostRoom(project, { displayName: name, defaultRole, allowSaveCopy, relayUrl })
          }}
        >
          <label className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-ink-2">Your name</span>
            <input
              aria-label="Your name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Your name"
              className="field h-8 px-2.5 text-[12.5px]"
            />
          </label>
          <div className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-ink-2">Default link access</span>
            <Segmented
              size="sm"
              stretch
              label="Default link access"
              value={defaultRole}
              onChange={setDefaultRole}
              options={[
                { value: 'view', label: 'View' },
                { value: 'comment', label: 'Comment' },
                { value: 'edit', label: 'Edit' },
              ]}
            />
          </div>
          <SwitchRow
            label="Allow guests to save a copy"
            hint="Off by default: your file stays on this computer."
            checked={allowSaveCopy}
            onChange={setAllowSaveCopy}
          />
          <label className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-ink-2">Relay server (optional)</span>
            <input
              aria-label="Relay server"
              value={relayUrl}
              onChange={(e) => setRelayUrl(e.target.value)}
              placeholder="LAN only when blank · ws://host:8787/ws"
              className="field h-8 px-2.5 font-mono text-[11.5px]"
            />
          </label>
          <p className="flex items-start gap-1.5 text-[11px] leading-snug text-ink-3">
            <I.lock size={12} className="mt-0.5 shrink-0" />
            <span>End-to-end encrypted with XChaCha20-Poly1305. No account, no cloud storage.</span>
          </p>
          {error && <p className="text-[11.5px] text-[var(--danger,#e03131)]">{error}</p>}
          <Button type="submit" variant="ink" size="md" disabled={busy} className="w-full">
            {busy ? 'Starting room…' : 'Start room'}
          </Button>
        </form>
      ) : (
        <form
          className="flex flex-col gap-2.5"
          onSubmit={(e) => {
            e.preventDefault()
            void joinRoom(invite, name)
          }}
        >
          <label className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-ink-2">Invite link</span>
            <input
              aria-label="Invite link"
              value={invite}
              onChange={(e) => {
                setInvite(e.target.value)
                clearError()
              }}
              placeholder="beryl://room/…#key=…"
              className="field h-8 px-2.5 font-mono text-[11.5px]"
            />
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-ink-2">Your name</span>
            <input
              aria-label="Your name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Your name"
              className="field h-8 px-2.5 text-[12.5px]"
            />
          </label>
          {error && <p className="text-[11.5px] text-[var(--danger,#e03131)]">{error}</p>}
          <Button type="submit" variant="ink" size="md" disabled={busy || !invite.trim()} className="w-full">
            {busy ? 'Joining…' : 'Join room'}
          </Button>

          <div className="flex flex-col gap-1 border-t border-hairline pt-2.5">
            <div className="flex items-center justify-between">
              <span className="text-[11.5px] font-medium text-ink-3">Nearby on LAN</span>
              <IconButton
                icon={I.retry}
                label="Scan LAN for rooms"
                iconSize={13}
                className="size-6"
                disabled={discovering}
                onClick={() => void discoverLan()}
              />
            </div>
            {lanRooms.length === 0 ? (
              <p className="py-1 text-[11.5px] text-ink-3">
                {discovering ? 'Scanning local network…' : 'No open Beryl rooms found on this network.'}
              </p>
            ) : (
              <ul className="flex flex-col gap-0.5">
                {lanRooms.map((r) => (
                  <li key={r.roomId}>
                    <button
                      type="button"
                      onClick={() => setPickedLan(r.roomId)}
                      className="flex w-full items-center justify-between gap-2 rounded-[8px] px-2 py-1.5 text-left hover:bg-[var(--hover)]"
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[12.5px] font-medium text-ink">{r.projectName}</span>
                        <span className="block truncate text-[11px] text-ink-3">Hosted by {r.hostName}</span>
                      </span>
                      <span className="shrink-0 font-mono text-[10.5px] text-ink-3">{r.addr}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
            {pickedLan && (
              <p className="text-[11px] leading-snug text-ink-3">
                Ask the host for the invite link: encryption keys are never broadcast over the network.
              </p>
            )}
          </div>
        </form>
      )}
    </div>
  )
}

export function ShareButton() {
  const [open, setOpen] = useState(false)
  const project = useDoc((s) => s.project?.id ?? null)
  const room = useCollab((s) => (project ? s.rooms[project] : undefined))
  const refreshRoom = useCollab((s) => s.refreshRoom)

  useEffect(() => {
    if (open && project) void refreshRoom(project)
  }, [open, project, refreshRoom])

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <span className="relative inline-flex">
        <Tip label={room ? `Share · ${room.peers.length} in room` : 'Share'}>
          <Popover.Trigger asChild>
            <Button
              variant="ghost"
              size="sm"
              icon={I.share}
              aria-label="Share"
              aria-pressed={open}
              className="data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
            />
          </Popover.Trigger>
        </Tip>
        {room && (
          <span
            aria-hidden
            data-room-live
            className="pointer-events-none absolute top-1 right-1 size-1.5 rounded-full bg-[var(--success,#2f9e44)] shadow-[0_0_0_2px_var(--island)]"
          />
        )}
      </span>
      <Popover.Portal>
        <Popover.Content
          align="end"
          sideOffset={8}
          aria-label="Share"
          className="pop glass-pop z-50 w-[356px] p-3.5 outline-none"
        >
          {!project ? (
            <p className="text-[12.5px] text-ink-2">Open a project to start or join a room.</p>
          ) : room ? (
            <ActiveRoomView project={project} room={room} />
          ) : (
            <IdleShareView project={project} />
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
