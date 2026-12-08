// SPDX-License-Identifier: AGPL-3.0-only
import { beforeEach, describe, expect, it } from 'vitest'
import { useDoc } from '../doc/store'
import { useUi } from '../state/ui'
import { canEditRole, parseInviteLink, peerInitials, shouldRunSharedTask, useCollab } from './store'

describe('collab helpers', () => {
  it('parses valid beryl://room invite links and rejects malformed ones', () => {
    const ok = parseInviteLink(
      'beryl://room/rm-abc123?role=comment&lan=192.168.1.5:43120&relay=ws%3A%2F%2Frelay.local%2Fws#key=0123456789abcdef0123456789abcdef',
    )
    expect(ok).toEqual({
      roomId: 'rm-abc123',
      role: 'comment',
      lanAddr: '192.168.1.5:43120',
      relayUrl: 'ws://relay.local/ws',
      hasKey: true,
    })

    const noKey = parseInviteLink('beryl://room/rm-abc123?role=view')
    expect(noKey?.hasKey).toBe(false)
    expect(noKey?.role).toBe('view')
    // No role (or an unknown one) reads as view, like the Rust parser (D-155).
    expect(parseInviteLink('beryl://room/rm-abc123#key=0123456789abcdef0123')?.role).toBe('view')
    expect(parseInviteLink('beryl://room/rm-abc123?role=owner#key=0123456789abcdef0123')?.role).toBe('view')

    expect(parseInviteLink('https://example.com/room')).toBeNull()
    expect(parseInviteLink('beryl://room/')).toBeNull()
  })

  it('derives crisp initials and role editability', () => {
    expect(peerInitials('Alice Chen')).toBe('AC')
    expect(peerInitials('Bob')).toBe('B')
    expect(peerInitials('   ')).toBe('?')

    expect(canEditRole(null)).toBe(true)
    expect(canEditRole('host')).toBe(true)
    expect(canEditRole('edit')).toBe(true)
    expect(canEditRole('comment')).toBe(false)
    expect(canEditRole('view')).toBe(false)
  })

  it('filters shared task-board cards by role, installed agents, peer toggle and reservations', () => {
    const base = {
      inRoom: true,
      localPeerId: 'p-alice.1',
      localRole: 'edit' as const,
      runSharedCards: true,
      installedAgentIds: ['claude', 'opencode'],
      roomPeerIds: ['p-host', 'p-bob.2'],
    }
    // Solo always runs.
    expect(shouldRunSharedTask({ agent: 'codex', ownerPeer: 'p-bob.2' }, { ...base, inRoom: false })).toBe(true)
    // View/Comment guests never run tasks.
    expect(shouldRunSharedTask({ agent: null, ownerPeer: 'p-alice.1' }, { ...base, localRole: 'view' })).toBe(false)
    expect(shouldRunSharedTask({ agent: null, ownerPeer: 'p-alice.1' }, { ...base, localRole: 'comment' })).toBe(false)
    // Missing targeted agent is left for another peer.
    expect(shouldRunSharedTask({ agent: 'codex', ownerPeer: 'p-bob.2' }, base)).toBe(false)
    expect(shouldRunSharedTask({ agent: 'claude', ownerPeer: 'p-bob.2' }, base)).toBe(true)
    // Toggling off shared cards skips peer-owned cards but still runs local cards.
    expect(shouldRunSharedTask({ agent: null, ownerPeer: 'p-bob.2' }, { ...base, runSharedCards: false })).toBe(false)
    expect(shouldRunSharedTask({ agent: null, ownerPeer: 'p-alice.1' }, { ...base, runSharedCards: false })).toBe(true)
  })

  it('never lets two peers run one card: reservations by present peers win, stale ones do not (D-155)', () => {
    const opts = {
      inRoom: true,
      localPeerId: 'p-alice.1',
      localRole: 'edit' as const,
      runSharedCards: true,
      installedAgentIds: ['claude'],
      roomPeerIds: ['p-host', 'p-bob.2'],
    }
    // Two people both called "Designer" no longer look like the same owner: ownership is by peer id.
    expect(shouldRunSharedTask({ agent: null, ownerPeer: 'p-bob.2' }, { ...opts, runSharedCards: false })).toBe(false)
    // Bob (present) reserved it: Alice leaves it alone.
    expect(shouldRunSharedTask({ agent: null, ownerPeer: 'p-alice.1', runner: 'peer:p-bob.2' }, opts)).toBe(false)
    // Alice's own reservation, or one by a peer who left, keeps it a candidate.
    expect(shouldRunSharedTask({ agent: null, runner: 'peer:p-alice.1' }, opts)).toBe(true)
    expect(shouldRunSharedTask({ agent: null, runner: 'peer:p-gone.9' }, opts)).toBe(true)
  })
})

describe('useCollab preview lifecycle', () => {
  beforeEach(() => {
    useCollab.setState({ rooms: {}, followPeerId: null, lanRooms: [], error: null, notice: null })
    useDoc.setState({
      project: { id: 'p1', name: 'Demo', path: '/demo' },
      pages: [{ id: 'pg1', name: 'Page 1', order: 'a0' }],
      pageId: 'pg1',
    })
    useUi.setState({ zoom: 1, panX: 0, panY: 0 })
  })

  it('hosts a room, rotates key on revoke, and tracks follow mode viewport', async () => {
    const room = await useCollab.getState().hostRoom('p1', {
      displayName: 'Anirudh',
      defaultRole: 'edit',
      allowSaveCopy: false,
    })
    expect(room).not.toBeNull()
    expect(room?.epoch).toBe(0)
    const initialInvite = room?.inviteUrl ?? ''
    expect(initialInvite).toContain('#key=')

    const viewInvite = await useCollab.getState().inviteLink('p1', 'view')
    expect(viewInvite).toContain('role=view')

    useCollab
      .getState()
      .simulatePeerJoin(
        'p1',
        { peerId: 'peer-alice', name: 'Alice', colour: '#ae3ec9', role: 'edit', online: true },
        { page: 'pg1', viewport: { panX: 240, panY: 120, zoom: 0.75 }, cursor: { x: 100, y: 200 }, selection: [] },
      )

    useCollab.getState().toggleFollow('peer-alice')
    expect(useCollab.getState().followPeerId).toBe('peer-alice')
    expect(useUi.getState().panX).toBe(240)
    expect(useUi.getState().panY).toBe(120)
    expect(useUi.getState().zoom).toBe(0.75)

    // Revoking Alice rotates the key (epoch 0 -> 1), removes her, and exits follow mode.
    await useCollab.getState().revokePeer('p1', 'peer-alice')
    const after = useCollab.getState().rooms.p1
    expect(after?.epoch).toBe(1)
    expect(after?.peers.some((p) => p.peerId === 'peer-alice')).toBe(false)
    expect(after?.inviteUrl).not.toBe(initialInvite)
    expect(useCollab.getState().followPeerId).toBeNull()
  })
})
