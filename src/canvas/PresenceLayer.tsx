// SPDX-License-Identifier: AGPL-3.0-only
/**
 * People and agents on the canvas (BUILD §9), drawn over the frames in screen space:
 * - each working agent's pill centred under the frame it works on: a spinner, its name and what it
 *   is doing (owner-labelled `"Claude Code · Alice"` inside a shared room), a stop button for a
 *   turn this window runs; Done when its turn ends
 * - a light around every frame an agent is building (D-225)
 * - outlines around layers agents have claimed, in their colour
 * - ghost frames where task-board cards will land
 * - remote peers' live cursors, selections, and per-frame "who's editing" indicators
 * Nothing here takes the pointer but the stop button.
 */

import { useEffect, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { useAgents as useBridge } from '../agents/bridge'
import { type AgentPresence, buildingFrames, isBuilding, STALE_MS, type Task, usePresence } from '../agents/presence'
import { useAgentSession } from '../agents/session'
import { type AgentAwareness, commands } from '../bindings'
import { type PeerAwareness, useCollab } from '../collab/store'
import { frameBox, frameOf, useDoc } from '../doc/store'
import { useUi } from '../state/ui'
import { inkOn } from '../ui/color'
import { I } from '../ui/icons'
import { deviceFor, deviceId } from './devices'
import { type Rect, union } from './geometry'
import { useMeasure } from './measure'
import { worldRect } from './selection'

/** Agents from outside this window (external MCP clients) fade out a minute after their last call. */
const NO_TASKS: Task[] = []
const NO_AWARENESS: PeerAwareness[] = []
/** Below this on-screen width a frame's title and an editors pill would collide above it. */
const NARROW_FRAME_PX = 260

function useTicker(ms: number) {
  const [, set] = useState(0)
  useEffect(() => {
    if (ms <= 0) return
    const t = setInterval(() => set((n) => n + 1), ms)
    return () => clearInterval(t)
  }, [ms])
}

const overlapRatio = (a: Rect, b: Rect) => {
  const w = Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x))
  const h = Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y))
  return a.w * a.h > 0 ? (w * h) / (a.w * a.h) : 0
}

export function PresenceLayer() {
  const project = useDoc((s) => s.project?.id)
  const pageId = useDoc((s) => s.pageId)
  const hasPresence = usePresence(
    (s) =>
      Object.keys(s.agents).length > 0 ||
      (project ? (s.claims[project]?.length ?? 0) > 0 || (s.tasks[project]?.length ?? 0) > 0 : false),
  )
  const hasRoom = useCollab((s) => (project ? Boolean(s.rooms[project]) : false))
  if (!project || !pageId || (!hasPresence && !hasRoom)) return null
  return <PresenceLayerActive project={project} pageId={pageId} />
}

function PresenceLayerActive({ project, pageId }: { project: string; pageId: string }) {
  const { zoom, panX, panY } = useUi(useShallow((s) => ({ zoom: s.zoom, panX: s.panX, panY: s.panY })))
  useMeasure((s) => s.v)
  // Cursors fade as agents go quiet: look again now and then, but only while any are here.
  useTicker(usePresence((s) => Object.keys(s.agents).length > 0) ? 5000 : 0)
  const nodes = useDoc((s) => s.nodes)
  const top = useDoc((s) => s.children.get(''))
  const agents = usePresence((s) => s.agents)
  const claims = usePresence((s) => s.claims[project])
  const tasks = usePresence((s) => s.tasks[project]) ?? NO_TASKS
  const status = useBridge((s) => s.status)
  const room = useCollab((s) => s.rooms[project])

  const toScreen = (r: Rect): Rect => ({ x: panX + r.x * zoom, y: panY + r.y * zoom, w: r.w * zoom, h: r.h * zoom })
  const here = Object.values(agents).filter(
    (a) => a.project === project && a.page === pageId && Date.now() - a.at < STALE_MS,
  )
  const remotePeers = (room?.awareness ?? NO_AWARENESS).filter((a) => a.peerId !== room?.localPeerId)
  const remoteOnPage = remotePeers.filter((a) => !a.page || a.page === pageId)

  // Map `agent:<client>` -> { label, colour } across both local agents and remote peers' agents.
  const byOwner = new Map<string, { label: string; colour: string }>()
  for (const a of Object.values(agents)) {
    byOwner.set(`agent:${a.client}`, {
      label: room ? `${a.label} · ${room.localName}` : a.label,
      colour: a.colour,
    })
  }
  const remoteAgents: { peerId: string; agent: AgentAwareness }[] = []
  for (const p of remotePeers) {
    for (const a of p.agents ?? []) {
      const ownerLabel = `${a.label} · ${a.ownerName || p.name}`
      if (!byOwner.has(`agent:${a.client}`)) {
        byOwner.set(`agent:${a.client}`, { label: ownerLabel, colour: a.colour || p.colour })
      }
      if (a.page === pageId) remoteAgents.push({ peerId: p.peerId, agent: a })
    }
  }

  // Per-frame "who's editing" pill: remote peers selecting nodes inside a frame, or their agents focusing it.
  const frameEditors = new Map<string, { id: string; name: string; colour: string }[]>()
  const addEditor = (frameId: string | null, editor: { id: string; name: string; colour: string }) => {
    if (!frameId) return
    const list = frameEditors.get(frameId) ?? []
    if (!list.some((e) => e.id === editor.id)) {
      list.push(editor)
      frameEditors.set(frameId, list)
    }
  }
  for (const p of remoteOnPage) {
    for (const nodeId of p.selection ?? []) {
      addEditor(frameOf(nodes, nodeId), { id: p.peerId, name: p.name, colour: p.colour })
    }
  }
  for (const { peerId, agent } of remoteAgents) {
    for (const nodeId of agent.focus ?? []) {
      const frameId = frameOf(nodes, nodeId)
      // "Alice Chen, Claude Code", not "Alice Chen, Claude Code · Alice Chen": the owner is
      // named once when they are already in the pill.
      const ownerListed = !!frameId && (frameEditors.get(frameId) ?? []).some((e) => e.id === peerId)
      addEditor(frameId, {
        id: `${peerId}:${agent.client}`,
        name: ownerListed || !agent.ownerName ? agent.label : `${agent.label} · ${agent.ownerName}`,
        colour: agent.colour,
      })
    }
  }

  const frames = (top ?? []).map((id) => worldRect(id)).filter((r): r is Rect => !!r)
  const ghosts = tasks.filter(
    (t) => t.slot && (t.status === 'queued' || t.status === 'running') && (t.page ?? pageId) === pageId,
  )

  return (
    <div aria-hidden className="pointer-events-none absolute inset-0 overflow-hidden">
      {ghosts.map((t) => {
        const w: Rect = { x: t.slot?.x ?? 0, y: t.slot?.y ?? 0, w: t.slot?.w ?? 0, h: t.slot?.h ?? 0 }
        const r = toScreen(w)
        const who = t.assignee ? byOwner.get(t.assignee) : undefined
        // Once the agent's frame fills the spot, the ghost keeps only its working outline.
        const filled = frames.some((f) => overlapRatio(w, f) > 0.5)
        if (filled && t.status !== 'running') return null
        return (
          <div
            key={t.id}
            data-ghost={t.id}
            className="ghost-frame absolute rounded-[3px]"
            data-running={t.status === 'running' || undefined}
            style={
              {
                left: r.x,
                top: r.y,
                width: r.w,
                height: r.h,
                '--agent': who?.colour ?? 'var(--ink-3)',
              } as React.CSSProperties
            }
          >
            {!filled && (
              <div className="absolute -top-6 left-0 flex max-w-full items-center gap-1.5 text-[11px] whitespace-nowrap">
                <span className="truncate font-medium text-ink-2">{t.title}</span>
                <span className="shrink-0 text-ink-3">
                  {t.status === 'running' ? (who ? `${who.label} working` : 'starting') : 'queued'}
                </span>
              </div>
            )}
          </div>
        )
      })}

      {/* Remote peer selections, outlined in each person's colour. */}
      {remoteOnPage.flatMap((p) =>
        (p.selection ?? [])
          .filter((id) => nodes.has(id))
          .map((id) => {
            const rect = worldRect(id)
            if (!rect) return null
            const r = toScreen(rect)
            return (
              <div
                key={`sel:${p.peerId}:${id}`}
                data-peer-selection={id}
                data-peer-id={p.peerId}
                className="absolute rounded-[2px]"
                style={{
                  left: r.x - 1,
                  top: r.y - 1,
                  width: r.w + 2,
                  height: r.h + 2,
                  boxShadow: `0 0 0 1.5px ${p.colour}`,
                }}
              />
            )
          }),
      )}

      {/* Per-frame "who's editing" pills above active frames. */}
      {[...frameEditors.entries()].map(([frameId, editors]) => {
        const rect = worldRect(frameId)
        if (!rect) return null
        const r = toScreen(rect)
        // Above the frame's right end when it is wide enough to keep clear of the frame's title;
        // under its bottom-left corner when it is narrow (a phone frame zoomed out).
        const wide = r.w >= NARROW_FRAME_PX
        return (
          <div
            key={`editors:${frameId}`}
            data-frame-editors={frameId}
            data-placement={wide ? 'above' : 'below'}
            className="canvas-chip glass-pop absolute flex h-5 items-center gap-1.5 rounded-full px-2 text-[10.5px] font-medium whitespace-nowrap text-ink-2 shadow-sm"
            style={
              wide
                ? { left: Math.round(r.x + r.w), top: Math.round(r.y - 24), transform: 'translateX(-100%)' }
                : { left: Math.round(r.x), top: Math.round(r.y + r.h + 6) }
            }
          >
            <span className="flex items-center -space-x-0.5">
              {editors.slice(0, 3).map((e) => (
                <span key={e.id} className="size-2 rounded-full" style={{ background: e.colour }} />
              ))}
            </span>
            <span className="max-w-[200px] truncate">{editors.map((e) => e.name).join(', ')}</span>
          </div>
        )
      })}

      {(claims ?? [])
        .filter((c) => nodes.has(c.node))
        .map((c) => {
          const rect = worldRect(c.node)
          if (!rect) return null
          const r = toScreen(rect)
          const who = byOwner.get(c.owner)
          return (
            <div
              key={`${c.node}:${c.owner}`}
              data-claim={c.node}
              className="absolute rounded-[2px]"
              style={{
                left: r.x - 2,
                top: r.y - 2,
                width: r.w + 4,
                height: r.h + 4,
                boxShadow: `0 0 0 1.5px ${who?.colour ?? 'var(--ink-3)'}`,
              }}
            />
          )
        })}

      <AgentAuras agents={here} toScreen={toScreen} />

      {here.map((a) => (
        <AgentCursor
          key={a.client}
          agent={a}
          badge={room ? `${a.label} · ${room.localName}` : a.label}
          line={status[a.client] || a.doing || ''}
          toScreen={toScreen}
        />
      ))}

      {remoteAgents.map(({ peerId, agent }) => (
        <RemoteAgentCursor key={`${peerId}:${agent.client}`} peerId={peerId} agent={agent} toScreen={toScreen} />
      ))}

      {remoteOnPage.map((p) => {
        if (!p.cursor || p.cursor.x == null || p.cursor.y == null) return null
        const pos = toScreen({ x: p.cursor.x, y: p.cursor.y, w: 0, h: 0 })
        return <PeerCursor key={p.peerId} peer={p} x={pos.x} y={pos.y} />
      })}
    </div>
  )
}

/** The tool rail's pointer (Hugeicons Cursor02, the Move tool's icon), filled in the person's colour. */
function CursorArrow({ colour }: { colour: string }) {
  return (
    <svg width="20" height="20" viewBox="2.5 2.5 19.2 19.2" className="block drop-shadow-sm" aria-hidden>
      <path
        d="M9.80282 4.62973L15.8364 6.99069C19.3164 8.35243 21.0564 9.03329 20.9987 10.1133C20.941 11.1934 19.1251 11.6886 15.4933 12.6791C14.412 12.974 13.8713 13.1215 13.4964 13.4963C13.1215 13.8712 12.9741 14.4119 12.6791 15.4933C11.6887 19.125 11.1934 20.9409 10.1134 20.9986C9.03335 21.0563 8.35249 19.3163 6.99075 15.8363L4.62979 9.80276C3.20411 6.15934 2.49127 4.33764 3.41448 3.41442C4.3377 2.49121 6.15941 3.20405 9.80282 4.62973Z"
        fill={colour}
        stroke="white"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
    </svg>
  )
}

function PeerCursor({ peer, x, y }: { peer: PeerAwareness; x: number; y: number }) {
  return (
    <div
      data-peer-cursor={peer.peerId}
      className="agent-cursor absolute top-0 left-0"
      style={{ transform: `translate(${Math.round(x)}px, ${Math.round(y)}px)` }}
    >
      <CursorArrow colour={peer.colour} />
      <div className="mt-0.5 ml-3 flex max-w-[200px] items-center">
        <span
          className="truncate rounded-full px-2 py-[3px] text-[11px] leading-none font-medium whitespace-nowrap shadow-sm"
          style={{ background: peer.colour, color: inkOn(peer.colour) }}
        >
          {peer.name}
        </span>
      </div>
    </div>
  )
}

/** The glow follows a device's rounded screen; other frames keep the glow's own small corner. */
const corner = (id: string, width: number) => {
  const n = useDoc.getState().nodes.get(id)
  const d = deviceId(n)
  if (!d) return undefined
  const b = frameBox(n)
  return (deviceFor(d, b.w, b.h).radius * width) / b.w
}

/**
 * A light around each frame an agent is building (D-225): a ring in its colour with a highlight
 * running round the edge and a soft sheen crossing the frame, from the write's start until a
 * moment after it lands. A frame that stops building fades out instead of vanishing.
 */
function AgentAuras({ agents, toScreen }: { agents: AgentPresence[]; toScreen: (r: Rect) => Rect }) {
  const now = Date.now()
  const lit = new Map<string, string>()
  for (const a of agents) if (!a.doneAt) for (const f of buildingFrames(a, now)) if (!lit.has(f)) lit.set(f, a.colour)
  const [leaving, setLeaving] = useState<Map<string, { colour: string; until: number }>>(new Map())
  const [prev, setPrev] = useState(lit)
  // A frame that was lit and is not now leaves with a fade.
  const key = [...lit.keys()].sort().join(',')
  const prevKey = [...prev.keys()].sort().join(',')
  if (key !== prevKey) {
    const next = new Map([...leaving].filter(([id, l]) => l.until > now && !lit.has(id)))
    for (const [id, colour] of prev) if (!lit.has(id)) next.set(id, { colour, until: now + 420 })
    setPrev(lit)
    setLeaving(next)
  }
  // Look again while anything glows: the glow ends GLOW_MS after a write, with no event to say so.
  useTicker(lit.size > 0 || leaving.size > 0 ? 400 : 0)
  const shown: [string, string, boolean][] = [
    ...[...lit].map(([id, c]): [string, string, boolean] => [id, c, false]),
    ...[...leaving].filter(([, l]) => l.until > now).map(([id, l]): [string, string, boolean] => [id, l.colour, true]),
  ]
  return (
    <>
      {shown.map(([id, colour, out]) => {
        const rect = worldRect(id)
        if (!rect) return null
        const r = toScreen(rect)
        return (
          <div
            key={`aura:${id}`}
            data-agent-aura={id}
            data-leaving={out || undefined}
            className="agent-aura absolute"
            style={
              {
                left: r.x,
                top: r.y,
                width: r.w,
                height: r.h,
                borderRadius: corner(id, r.w),
                '--agent': colour,
              } as React.CSSProperties
            }
          >
            <div className="agent-aura-sheen" />
          </div>
        )
      })}
    </>
  )
}

/** How long after its last call an agent's orb stops turning (external agents never say they are done). */
const IDLE_MS = 12_000

function AgentCursor({
  agent,
  badge,
  line,
  toScreen,
}: {
  agent: AgentPresence
  badge: string
  line: string
  toScreen: (r: Rect) => Rect
}) {
  const nodes = useDoc((s) => s.nodes)
  // Under the frame it works on, centred, where the eye already is (after Monocode): the frames
  // its latest call touched, not the layer, so the pill holds still while it edits inside one.
  const frames = [...new Set(agent.focus.map((id) => frameOf(nodes, id) ?? id))]
  const rect = union(frames.map((id) => worldRect(id)).filter((r): r is Rect => !!r))
  const stoppable = useAgentSession((s) => {
    const t = agent.threadId ? s.threads[agent.threadId] : undefined
    return t?.activeTurnId && t.activeTurnId !== 'pending' ? t.activeTurnId : null
  })
  if (!rect) return null
  const r = toScreen(rect)
  const now = Date.now()
  const done = !!agent.doneAt
  const phase = done ? 'done' : isBuilding(agent, now) || now - agent.at < IDLE_MS ? 'working' : 'idle'
  const status = done ? 'Done' : line || (phase === 'idle' ? 'Waiting' : 'Thinking…')
  // Its pointer glides to the layer it touched last, so you can follow it from part to part.
  const spot = agent.focus[0] ? worldRect(agent.focus[0]) : null
  const at = spot ? toScreen(spot) : null
  return (
    <>
      {at && !done && (
        <div
          data-agent-pointer={agent.client}
          className="agent-cursor agent-pointer absolute top-0 left-0"
          style={{
            transform: `translate(${Math.round(at.x + at.w / 2)}px, ${Math.round(at.y + Math.min(at.h / 2, 40))}px)`,
          }}
        >
          <CursorArrow colour={agent.colour} />
        </div>
      )}
      <div
        data-agent-cursor={agent.client}
        data-phase={phase}
        className="agent-cursor absolute top-0 left-0"
        style={
          {
            transform: `translate(${Math.round(r.x + r.w / 2)}px, ${Math.round(r.y + r.h + 10)}px)`,
            '--agent': agent.colour,
          } as React.CSSProperties
        }
      >
        <span
          className="agent-pill canvas-chip glass-pop flex h-7 max-w-[320px] -translate-x-1/2 items-center gap-2 rounded-full pr-1.5 pl-2.5 text-[11.5px] leading-none whitespace-nowrap shadow-sm"
          data-done={done || undefined}
        >
          <span className="agent-spin" data-phase={phase} aria-hidden>
            {done && <I.check size={10} strokeWidth={3} />}
          </span>
          <span className="shrink-0 font-medium text-ink">{badge}</span>
          <span className="agent-status min-w-0 truncate text-ink-2" data-live={phase === 'working' || undefined}>
            {status}
          </span>
          {stoppable && !done ? (
            <button
              type="button"
              aria-label={`Stop ${badge}`}
              title="Stop"
              onPointerDown={(e) => e.stopPropagation()}
              onClick={() => void commands.agentCancel(stoppable).catch(() => {})}
              className="pointer-events-auto grid size-5 shrink-0 place-items-center rounded-full text-ink-3 transition-colors motion hover:bg-[var(--hover)] hover:text-ink"
            >
              <I.close size={11} strokeWidth={2.2} />
            </button>
          ) : (
            <span className="w-1" />
          )}
        </span>
      </div>
    </>
  )
}

function RemoteAgentCursor({
  peerId,
  agent,
  toScreen,
}: {
  peerId: string
  agent: AgentAwareness
  toScreen: (r: Rect) => Rect
}) {
  const rect = union(agent.focus.map((id) => worldRect(id)).filter((r): r is Rect => !!r))
  if (!rect) return null
  const r = toScreen(rect)
  const x = r.x + Math.max(0, r.w - 10)
  const y = r.y + Math.max(0, r.h - 10)
  const badge = agent.ownerName ? `${agent.label} · ${agent.ownerName}` : agent.label
  return (
    <div
      data-remote-agent-cursor={`${peerId}:${agent.client}`}
      className="agent-cursor absolute top-0 left-0"
      style={{ transform: `translate(${Math.round(x)}px, ${Math.round(y)}px)` }}
    >
      <CursorArrow colour={agent.colour} />
      <div className="mt-0.5 ml-3 flex max-w-[240px] flex-col items-start gap-0.5">
        <span
          className="rounded-full px-2 py-[3px] text-[11px] leading-none font-medium whitespace-nowrap shadow-sm"
          style={{ background: agent.colour, color: inkOn(agent.colour) }}
        >
          {badge}
        </span>
        {agent.status && (
          <span className="canvas-chip glass-pop max-w-[240px] truncate rounded-[6px] px-2 py-1 text-[11px] leading-tight text-ink-2 shadow-sm">
            {agent.status}
          </span>
        )}
      </div>
    </div>
  )
}
