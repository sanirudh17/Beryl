// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Multiplayer rooms, live awareness, and follow mode (BUILD §9, ARCHITECTURE §2.8).
 *
 * Wraps the Rust `room_*` commands and listens to `collab-event` so the Share popover,
 * TitleBar avatar stack, canvas presence layer, and shared task-board runner stay in sync.
 * In the browser preview (`!inTauri`), rooms run in memory so the full UI and E2E suite work
 * cleanly without a desktop backend.
 */

import { listen } from '@tauri-apps/api/event'
import { create } from 'zustand'
import { useAgents as useBridge } from '../agents/bridge'
import { type Task, usePresence } from '../agents/presence'
import {
  type AgentAwareness,
  type AwarenessState_Serialize,
  commands,
  type JoinedRoom,
  type LanRoomAdvert,
  type PeerInfo,
  type Role,
  type RoomSnapshot_Serialize,
} from '../bindings'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { useWorkspace } from '../state/workspace'

export type Room = RoomSnapshot_Serialize
export type PeerAwareness = AwarenessState_Serialize

export interface ParsedInvite {
  roomId: string
  role: Role
  lanAddr: string | null
  relayUrl: string | null
  hasKey: boolean
}

const NAME_KEY = 'beryl.collab.name'
const SHARED_KEY = 'beryl.collab.runShared'
const PREVIEW_COLOURS = ['#0ca678', '#ae3ec9', '#e8590c', '#1098ad', '#d6336c', '#e67700'] as const

/** Parses a `beryl://room/<id>?role=...&lan=...&relay=...#key=...` invite link. */
export function parseInviteLink(raw: string): ParsedInvite | null {
  const trimmed = raw.trim()
  if (!trimmed.startsWith('beryl://room/')) return null
  const [withoutHash = '', fragment = ''] = trimmed.split('#', 2)
  const rest = withoutHash.slice('beryl://room/'.length)
  const [roomId, query = ''] = rest.split('?', 2)
  if (!roomId) return null
  const params = new URLSearchParams(query)
  const hashParams = new URLSearchParams(fragment)
  // Matches the Rust parser: no role means view. The role here is only a hint; the host admits
  // a guest by the grant in the fragment (D-155).
  const roleRaw = params.get('role') ?? 'view'
  const role: Role = roleRaw === 'view' || roleRaw === 'comment' || roleRaw === 'edit' ? roleRaw : 'view'
  const key = hashParams.get('key') ?? ''
  return {
    roomId,
    role,
    lanAddr: params.get('lan') || null,
    relayUrl: params.get('relay') || null,
    hasKey: key.length >= 16,
  }
}

/** 1–2 uppercase initials for a peer avatar circle. */
export function peerInitials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean)
  if (parts.length === 0) return '?'
  if (parts.length === 1) return (parts[0]?.slice(0, 1) ?? '?').toUpperCase()
  return `${parts[0]?.[0] ?? ''}${parts[parts.length - 1]?.[0] ?? ''}`.toUpperCase()
}

/** True when the given room role can mutate canvas nodes and run agents. */
export function canEditRole(role: Role | null | undefined): boolean {
  return !role || role === 'host' || role === 'edit'
}

/** The task `runner` tag for a room peer (`peer:<id>`). */
export const runnerTag = (peerId: string) => `peer:${peerId}`

/**
 * Decides whether this machine's task-board runner may try a queued card.
 * In a shared room:
 * - View / Comment guests never dispatch agent tasks.
 * - Cards targeting a specific agent that is not installed here are left for another peer.
 * - Cards queued by another peer are picked up only when `runSharedCards` is enabled.
 * - A card another peer in the room has reserved is theirs; a reservation by a peer that left
 *   is stale and may be taken over.
 * Ownership goes by peer id, not display name, which can collide (D-155). Passing this check
 * only makes a card a candidate: the runner still reserves it and waits for the room to agree.
 */
export function shouldRunSharedTask(
  task: Pick<Task, 'agent'> & { ownerPeer?: string | null; runner?: string | null },
  opts: {
    inRoom: boolean
    localPeerId: string | null
    localRole: Role | null
    runSharedCards: boolean
    installedAgentIds: string[]
    roomPeerIds: string[]
  },
): boolean {
  if (!opts.inRoom) return true
  if (!canEditRole(opts.localRole)) return false
  if (task.agent && !opts.installedAgentIds.includes(task.agent)) return false
  const me = opts.localPeerId ? runnerTag(opts.localPeerId) : null
  if (task.runner && task.runner !== me && opts.roomPeerIds.some((id) => runnerTag(id) === task.runner)) return false
  const mine = !task.ownerPeer || task.ownerPeer === opts.localPeerId
  if (!mine && !opts.runSharedCards) return false
  return true
}

function readStoredName(): string {
  try {
    return localStorage.getItem(NAME_KEY)?.trim() || 'Designer'
  } catch {
    return 'Designer'
  }
}

function readStoredShared(): boolean {
  try {
    const raw = localStorage.getItem(SHARED_KEY)
    return raw === null ? true : raw === '1'
  } catch {
    return true
  }
}

function randomBase64Url(bytes = 32): string {
  const arr = new Uint8Array(bytes)
  crypto.getRandomValues(arr)
  let s = ''
  for (const b of arr) s += String.fromCharCode(b)
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

function makePreviewInvite(
  roomId: string,
  role: Role,
  key: string,
  lanAddr: string | null,
  relayUrl: string | null,
): string {
  const q = new URLSearchParams({ role })
  if (lanAddr) q.set('lan', lanAddr)
  if (relayUrl) q.set('relay', relayUrl)
  return `beryl://room/${roomId}?${q.toString()}#key=${key}`
}

/** Keeps the preview's per-room secret key so epoch rotation changes the invite fragment. */
const previewKeys = new Map<string, string>()

type CollabEventPayload =
  | { kind: 'snapshot'; projectId: string; room: Room }
  | { kind: 'awareness'; projectId: string; state: PeerAwareness }
  | { kind: 'peerLeft'; projectId: string; peerId: string }
  | { kind: 'revoked'; projectId: string; reason: string }
  | { kind: 'disconnected'; projectId: string; reason: string }

interface CollabState {
  rooms: Record<string, Room>
  displayName: string
  followPeerId: string | null
  lanRooms: LanRoomAdvert[]
  discovering: boolean
  runSharedCards: boolean
  notice: { project: string; text: string } | null
  busy: boolean
  error: string | null

  setDisplayName: (name: string) => void
  setRunSharedCards: (on: boolean) => void
  clearNotice: () => void
  clearError: () => void
  refreshRoom: (project: string) => Promise<Room | null>
  hostRoom: (
    project: string,
    opts: { displayName?: string; defaultRole: Role; allowSaveCopy: boolean; relayUrl?: string },
  ) => Promise<Room | null>
  inviteLink: (project: string, role: Role) => Promise<string>
  setPeerRole: (project: string, peerId: string, role: Role) => Promise<void>
  setAllowSaveCopy: (project: string, allow: boolean) => Promise<void>
  revokePeer: (project: string, peerId: string) => Promise<void>
  joinRoom: (inviteUrl: string, displayName?: string) => Promise<JoinedRoom | null>
  leaveRoom: (project: string) => Promise<void>
  saveCopy: (project: string, name?: string) => Promise<void>
  discoverLan: () => Promise<void>
  toggleFollow: (peerId: string) => void
  stopFollow: () => void
  /** Preview & test helpers (no-op in Tauri unless explicitly called). */
  simulatePeerJoin: (project: string, peer: PeerInfo, awareness?: Partial<PeerAwareness>) => void
  simulateAwareness: (project: string, state: PeerAwareness) => void
  simulateLanRooms: (list: LanRoomAdvert[]) => void
}

function applyFollow(room: Room, peerId: string | null) {
  if (!peerId) return
  const activeProject = useDoc.getState().project?.id
  if (activeProject !== room.projectId) return
  const a = room.awareness.find((x) => x.peerId === peerId)
  if (!a) return
  if (a.page && a.page !== useDoc.getState().pageId && useDoc.getState().pages.some((p) => p.id === a.page)) {
    void useDoc.getState().switchPage(a.page)
  }
  if (a.viewport && a.viewport.panX != null && a.viewport.panY != null && a.viewport.zoom != null) {
    useUi.getState().setView({ panX: a.viewport.panX, panY: a.viewport.panY, zoom: a.viewport.zoom })
  }
}

export const useCollab = create<CollabState>((set, get) => {
  const putRoom = (project: string, room: Room) => {
    set((s) => {
      const stillHere =
        !s.followPeerId ||
        room.projectId !== useDoc.getState().project?.id ||
        room.peers.some((p) => p.peerId === s.followPeerId)
      return {
        rooms: { ...s.rooms, [project]: room },
        followPeerId: stillHere ? s.followPeerId : null,
      }
    })
    const follow = get().followPeerId
    if (follow) applyFollow(room, follow)
  }

  return {
    rooms: {},
    displayName: readStoredName(),
    followPeerId: null,
    lanRooms: [],
    discovering: false,
    runSharedCards: readStoredShared(),
    notice: null,
    busy: false,
    error: null,

    setDisplayName(name) {
      const next = name.trim() || 'Designer'
      set({ displayName: next })
      try {
        localStorage.setItem(NAME_KEY, next)
      } catch {}
    },

    setRunSharedCards(on) {
      set({ runSharedCards: on })
      try {
        localStorage.setItem(SHARED_KEY, on ? '1' : '0')
      } catch {}
    },

    clearNotice() {
      set({ notice: null })
    },

    clearError() {
      set({ error: null })
    },

    async refreshRoom(project) {
      if (!inTauri) return get().rooms[project] ?? null
      try {
        const snap = await commands.roomState(project)
        if (snap) {
          putRoom(project, snap)
          return snap
        }
        set((s) => {
          if (!(project in s.rooms)) return s
          const next = { ...s.rooms }
          delete next[project]
          return { rooms: next }
        })
        return null
      } catch {
        return null
      }
    },

    async hostRoom(project, opts) {
      const name = opts.displayName?.trim() || get().displayName
      if (opts.displayName?.trim()) get().setDisplayName(name)
      set({ busy: true, error: null })
      try {
        if (!inTauri) {
          const roomId = `rm-${Math.random().toString(36).slice(2, 10)}`
          const key = randomBase64Url(32)
          previewKeys.set(project, key)
          const lanAddr = '192.168.1.24:43120'
          const relayUrl = opts.relayUrl?.trim() || null
          const localPeerId = 'peer-local'
          const room: Room = {
            roomId,
            projectId: project,
            isHost: true,
            localPeerId,
            localName: name,
            localColour: PREVIEW_COLOURS[0],
            localRole: 'host',
            allowSaveCopy: opts.allowSaveCopy,
            epoch: 0,
            lanAddr,
            relayUrl,
            inviteUrl: makePreviewInvite(roomId, opts.defaultRole, key, lanAddr, relayUrl),
            peers: [{ peerId: localPeerId, name, colour: PREVIEW_COLOURS[0], role: 'host', online: true }],
            awareness: [],
          }
          putRoom(project, room)
          set({ busy: false })
          return room
        }
        const snap = await commands.roomHostStart({
          project,
          displayName: name,
          defaultRole: opts.defaultRole,
          allowSaveCopy: opts.allowSaveCopy,
          relayUrl: opts.relayUrl?.trim() || null,
        })
        putRoom(project, snap)
        set({ busy: false })
        scheduleAwarenessPush()
        return snap
      } catch (e) {
        set({ busy: false, error: String(e) })
        return null
      }
    },

    async inviteLink(project, role) {
      if (!inTauri) {
        const room = get().rooms[project]
        if (!room?.isHost) throw new Error('Only the host can generate invite links')
        const key = previewKeys.get(project) ?? randomBase64Url(32)
        previewKeys.set(project, key)
        const url = makePreviewInvite(room.roomId, role, key, room.lanAddr, room.relayUrl)
        putRoom(project, { ...room, inviteUrl: url })
        return url
      }
      return commands.roomInviteLink(project, role)
    },

    async setPeerRole(project, peerId, role) {
      set({ error: null })
      try {
        if (!inTauri) {
          const room = get().rooms[project]
          if (!room) return
          putRoom(project, {
            ...room,
            peers: room.peers.map((p) => (p.peerId === peerId ? { ...p, role } : p)),
            awareness: room.awareness.map((a) => (a.peerId === peerId ? { ...a, role } : a)),
          })
          return
        }
        const snap = await commands.roomSetPeerRole(project, peerId, role)
        putRoom(project, snap)
      } catch (e) {
        set({ error: String(e) })
      }
    },

    async setAllowSaveCopy(project, allow) {
      set({ error: null })
      try {
        if (!inTauri) {
          const room = get().rooms[project]
          if (!room) return
          putRoom(project, { ...room, allowSaveCopy: allow })
          return
        }
        const snap = await commands.roomSetAllowSaveCopy(project, allow)
        putRoom(project, snap)
      } catch (e) {
        set({ error: String(e) })
      }
    },

    async revokePeer(project, peerId) {
      set({ error: null })
      try {
        if (!inTauri) {
          const room = get().rooms[project]
          if (!room) return
          const nextKey = randomBase64Url(32)
          previewKeys.set(project, nextKey)
          const parsed = room.inviteUrl ? parseInviteLink(room.inviteUrl) : null
          const role = parsed?.role ?? 'edit'
          putRoom(project, {
            ...room,
            epoch: room.epoch + 1,
            inviteUrl: makePreviewInvite(room.roomId, role, nextKey, room.lanAddr, room.relayUrl),
            peers: room.peers.filter((p) => p.peerId !== peerId),
            awareness: room.awareness.filter((a) => a.peerId !== peerId),
          })
          return
        }
        const snap = await commands.roomRevokePeer(project, peerId)
        putRoom(project, snap)
      } catch (e) {
        set({ error: String(e) })
      }
    },

    async joinRoom(inviteUrl, displayName) {
      const name = displayName?.trim() || get().displayName
      if (displayName?.trim()) get().setDisplayName(name)
      const parsed = parseInviteLink(inviteUrl)
      if (!parsed?.hasKey) {
        set({ error: 'Invite link must be a valid beryl://room/…#key=… URL.' })
        return null
      }
      set({ busy: true, error: null })
      try {
        if (!inTauri) {
          const project = useDoc.getState().project
          if (!project) throw new Error('Open a project first in preview mode.')
          const localPeerId = 'peer-guest'
          const room: Room = {
            roomId: parsed.roomId,
            projectId: project.id,
            isHost: false,
            localPeerId,
            localName: name,
            localColour: PREVIEW_COLOURS[1],
            localRole: parsed.role,
            allowSaveCopy: true,
            epoch: 0,
            lanAddr: parsed.lanAddr,
            relayUrl: parsed.relayUrl,
            inviteUrl: null,
            peers: [
              { peerId: 'peer-host', name: 'Host', colour: PREVIEW_COLOURS[0], role: 'host', online: true },
              { peerId: localPeerId, name, colour: PREVIEW_COLOURS[1], role: parsed.role, online: true },
            ],
            awareness: [],
          }
          putRoom(project.id, room)
          set({ busy: false })
          return { project, room }
        }
        const joined = await commands.roomJoin(inviteUrl.trim(), name)
        putRoom(joined.project.id, joined.room)
        await useWorkspace.getState().openOpenedProject(joined.project)
        set({ busy: false })
        scheduleAwarenessPush()
        return joined
      } catch (e) {
        set({ busy: false, error: String(e) })
        return null
      }
    },

    async leaveRoom(project) {
      if (inTauri) {
        await commands.roomLeave(project).catch(() => {})
      }
      previewKeys.delete(project)
      set((s) => {
        const next = { ...s.rooms }
        delete next[project]
        return {
          rooms: next,
          followPeerId: useDoc.getState().project?.id === project ? null : s.followPeerId,
        }
      })
    },

    async saveCopy(project, name) {
      set({ busy: true, error: null })
      try {
        if (!inTauri) {
          useDoc.getState().say('Saved a local copy of this shared file.', 'info')
          set({ busy: false })
          return
        }
        const info = await commands.roomSaveCopy(project, name ?? null)
        await useWorkspace.getState().openOpenedProject(info)
        useDoc.getState().say(`Saved a copy as “${info.name}”.`, 'info')
        set({ busy: false })
      } catch (e) {
        set({ busy: false, error: String(e) })
      }
    },

    async discoverLan() {
      set({ discovering: true })
      try {
        if (!inTauri) {
          set({ discovering: false })
          return
        }
        const list = await commands.roomDiscoverLan()
        set({ lanRooms: list, discovering: false })
      } catch {
        set({ discovering: false })
      }
    },

    toggleFollow(peerId) {
      const cur = get().followPeerId
      if (cur === peerId) {
        set({ followPeerId: null })
        return
      }
      set({ followPeerId: peerId })
      const project = useDoc.getState().project?.id
      const room = project ? get().rooms[project] : undefined
      if (room) applyFollow(room, peerId)
    },

    stopFollow() {
      if (get().followPeerId !== null) set({ followPeerId: null })
    },

    simulatePeerJoin(project, peer, awareness) {
      const room = get().rooms[project]
      if (!room) return
      const peers = [...room.peers.filter((p) => p.peerId !== peer.peerId), peer]
      const list = [...room.awareness.filter((a) => a.peerId !== peer.peerId)]
      if (awareness) {
        list.push({
          peerId: peer.peerId,
          name: peer.name,
          colour: peer.colour,
          role: peer.role,
          page: awareness.page ?? useDoc.getState().pageId ?? null,
          cursor: awareness.cursor ?? null,
          selection: awareness.selection ?? [],
          viewport: awareness.viewport ?? null,
          agents: awareness.agents ?? [],
          updatedAt: Date.now(),
        })
      }
      putRoom(project, { ...room, peers, awareness: list })
    },

    simulateAwareness(project, state) {
      const room = get().rooms[project]
      if (!room) return
      const list = [...room.awareness.filter((a) => a.peerId !== state.peerId), state]
      putRoom(project, { ...room, awareness: list })
    },

    simulateLanRooms(list) {
      set({ lanRooms: list })
    },
  }
})

let lastCursor: { x: number; y: number } | null = null
let awarenessTimer: number | null = null

/** Called by Canvas pointer move to update our live cursor for peers (~75 ms throttle). */
export function reportLocalCursor(pt: { x: number; y: number } | null) {
  lastCursor = pt
  scheduleAwarenessPush()
}

function buildLocalAgents(project: string, ownerName: string): AgentAwareness[] {
  const presence = usePresence.getState().agents
  const status = useBridge.getState().status
  const now = Date.now()
  return Object.values(presence)
    .filter((a) => a.project === project && now - a.at < 60_000)
    .map((a) => ({
      client: a.client,
      agentId: a.agentId,
      label: a.label,
      ownerName,
      colour: a.colour,
      page: a.page,
      focus: a.focus,
      status: status[a.client] ?? '',
    }))
}

export function scheduleAwarenessPush() {
  if (!inTauri) return
  const project = useDoc.getState().project?.id
  if (!project || !useCollab.getState().rooms[project]) return
  if (awarenessTimer !== null) return
  awarenessTimer = window.setTimeout(() => {
    awarenessTimer = null
    const doc = useDoc.getState()
    const proj = doc.project?.id
    if (!proj) return
    const room = useCollab.getState().rooms[proj]
    if (!room) return
    const ui = useUi.getState()
    const sel = useSel.getState().ids
    void commands
      .roomSendAwareness(proj, {
        peerId: room.localPeerId,
        name: room.localName,
        colour: room.localColour,
        role: room.localRole,
        page: doc.pageId,
        cursor: lastCursor ? { x: lastCursor.x, y: lastCursor.y } : null,
        selection: sel,
        viewport: { panX: ui.panX, panY: ui.panY, zoom: ui.zoom },
        agents: buildLocalAgents(proj, room.localName),
        updatedAt: Date.now(),
      })
      .catch(() => {})
  }, 75)
}

let wired = false

/** Wires Tauri `collab-event` listener and local awareness subscriptions once. */
export function ensureCollab() {
  if (wired) return
  wired = true

  useDoc.subscribe((s, p) => {
    if (s.project?.id !== p.project?.id) {
      useCollab.getState().stopFollow()
      if (s.project?.id) void useCollab.getState().refreshRoom(s.project.id)
    }
    if (s.pageId !== p.pageId) scheduleAwarenessPush()
  })
  useSel.subscribe((s, p) => {
    if (s.ids !== p.ids) scheduleAwarenessPush()
  })
  useUi.subscribe((s, p) => {
    if (s.panX !== p.panX || s.panY !== p.panY || s.zoom !== p.zoom) scheduleAwarenessPush()
  })
  usePresence.subscribe((s, p) => {
    if (s.agents !== p.agents) scheduleAwarenessPush()
  })
  useBridge.subscribe((s, p) => {
    if (s.status !== p.status) scheduleAwarenessPush()
  })

  if (!inTauri) return
  void listen<CollabEventPayload>('collab-event', ({ payload }) => {
    if (payload.kind === 'snapshot') {
      useCollab.setState((s) => {
        const stillHere =
          !s.followPeerId ||
          payload.projectId !== useDoc.getState().project?.id ||
          payload.room.peers.some((p) => p.peerId === s.followPeerId)
        return {
          rooms: { ...s.rooms, [payload.projectId]: payload.room },
          followPeerId: stillHere ? s.followPeerId : null,
        }
      })
      const follow = useCollab.getState().followPeerId
      if (follow) applyFollow(payload.room, follow)
    } else if (payload.kind === 'awareness') {
      let updated: Room | null = null
      useCollab.setState((s) => {
        const cur = s.rooms[payload.projectId]
        if (!cur) return s
        updated = {
          ...cur,
          awareness: [...cur.awareness.filter((a) => a.peerId !== payload.state.peerId), payload.state],
        }
        return { rooms: { ...s.rooms, [payload.projectId]: updated } }
      })
      const follow = useCollab.getState().followPeerId
      if (follow && updated) applyFollow(updated, follow)
    } else if (payload.kind === 'peerLeft') {
      useCollab.setState((s) => {
        const cur = s.rooms[payload.projectId]
        if (!cur) return s
        const nextRoom: Room = {
          ...cur,
          peers: cur.peers.filter((p) => p.peerId !== payload.peerId),
          awareness: cur.awareness.filter((a) => a.peerId !== payload.peerId),
        }
        const clearFollow = s.followPeerId === payload.peerId && payload.projectId === useDoc.getState().project?.id
        return {
          rooms: { ...s.rooms, [payload.projectId]: nextRoom },
          followPeerId: clearFollow ? null : s.followPeerId,
        }
      })
    } else if (payload.kind === 'revoked' || payload.kind === 'disconnected') {
      useCollab.setState((s) => {
        const next = { ...s.rooms }
        delete next[payload.projectId]
        return {
          rooms: next,
          followPeerId: useDoc.getState().project?.id === payload.projectId ? null : s.followPeerId,
          notice: {
            project: payload.projectId,
            text:
              payload.kind === 'revoked'
                ? 'Your access to this room was revoked by the host.'
                : `Disconnected from room: ${payload.reason}`,
          },
        }
      })
      useDoc
        .getState()
        .say(
          payload.kind === 'revoked'
            ? 'Your access to this room was revoked by the host.'
            : `Room ended: ${payload.reason}`,
          'error',
        )
    }
  })
}
