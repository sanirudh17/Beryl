// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Agents on the canvas (BUILD §9), drawn over the frames in screen space: each working agent's
 * named cursor beside the layers it last touched, with its status line; outlines around the layers
 * agents have claimed, in their colour; and ghost frames where task-board cards will land. Nothing
 * here takes the pointer.
 */

import { useEffect, useState } from 'react'
import { useAgents as useBridge } from '../agents/bridge'
import { type AgentPresence, type Task, usePresence } from '../agents/presence'
import { useDoc } from '../doc/store'
import { useUi } from '../state/ui'
import { type Rect, union } from './geometry'
import { useMeasure } from './measure'
import { worldRect } from './selection'

/** Agents from outside this window (external MCP clients) fade out a minute after their last call. */
const STALE_MS = 60_000
const NO_TASKS: Task[] = []

function useTicker(ms: number) {
  const [, set] = useState(0)
  useEffect(() => {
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
  const { zoom, panX, panY } = useUi()
  useMeasure((s) => s.v)
  useTicker(5000)
  const project = useDoc((s) => s.project?.id)
  const pageId = useDoc((s) => s.pageId)
  const nodes = useDoc((s) => s.nodes)
  const top = useDoc((s) => s.children.get(''))
  const agents = usePresence((s) => s.agents)
  const claims = usePresence((s) => (project ? s.claims[project] : undefined))
  const tasks = usePresence((s) => (project ? s.tasks[project] : undefined)) ?? NO_TASKS
  const status = useBridge((s) => s.status)
  if (!project || !pageId) return null

  const toScreen = (r: Rect): Rect => ({ x: panX + r.x * zoom, y: panY + r.y * zoom, w: r.w * zoom, h: r.h * zoom })
  const here = Object.values(agents).filter(
    (a) => a.project === project && a.page === pageId && Date.now() - a.at < STALE_MS,
  )
  const byOwner = new Map(Object.values(agents).map((a) => [`agent:${a.client}`, a]))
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

      {here.map((a) => (
        <AgentCursor key={a.client} agent={a} line={status[a.client] ?? ''} toScreen={toScreen} />
      ))}
    </div>
  )
}

function AgentCursor({ agent, line, toScreen }: { agent: AgentPresence; line: string; toScreen: (r: Rect) => Rect }) {
  const rect = union(agent.focus.map((id) => worldRect(id)).filter((r): r is Rect => !!r))
  if (!rect) return null
  const r = toScreen(rect)
  // The tip rests just inside the bottom-right of what it is working on.
  const x = r.x + Math.max(0, r.w - 10)
  const y = r.y + Math.max(0, r.h - 10)
  return (
    <div
      data-agent-cursor={agent.client}
      className="agent-cursor absolute top-0 left-0"
      style={{ transform: `translate(${Math.round(x)}px, ${Math.round(y)}px)` }}
    >
      <svg width="18" height="20" viewBox="0 0 18 20" className="block drop-shadow-sm" aria-hidden>
        <path
          d="M1.5 1.5 L1.5 16 L5.6 12.3 L8.4 18.4 L11 17.2 L8.3 11.2 L14 11.2 Z"
          fill={agent.colour}
          stroke="white"
          strokeWidth="1.4"
          strokeLinejoin="round"
        />
      </svg>
      <div className="mt-0.5 ml-3 flex max-w-[240px] flex-col items-start gap-0.5">
        <span
          className="rounded-full px-2 py-[3px] text-[11px] leading-none font-medium whitespace-nowrap text-white shadow-sm"
          style={{ background: agent.colour }}
        >
          {agent.label}
        </span>
        {line && (
          <span className="glass-pop max-w-[240px] truncate rounded-[6px] px-2 py-1 text-[11px] leading-tight text-ink-2 shadow-sm">
            {line}
          </span>
        )}
      </div>
    </div>
  )
}
