// SPDX-License-Identifier: AGPL-3.0-only
/**
 * What an agent is doing, live (D-255): one line with a small dot matrix whose pattern follows the
 * kind of work (thinking ripples, reading scans, editing fills), the step in plain words and the
 * seconds so far. Its last steps show under it while it works; a click opens all of them with the
 * agent's thinking. When the turn ends it folds to "9 steps · 14 s".
 */

import { useEffect, useState } from 'react'
import type { DockMessage } from '../agents/session'
import { joinSteps, type Phase, stepOf, took } from '../agents/toolWords'
import { zoomToIds } from '../canvas/commands'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { cx } from '../ui/kit'

const DOTS = [0, 1, 2, 3, 4, 5, 6, 7, 8]

export function WorkDots({ phase }: { phase: Phase }) {
  return (
    <span aria-hidden data-work-dots={phase} className="work-dots shrink-0">
      {DOTS.map((i) => (
        <i key={i} style={{ '--x': i % 3, '--y': Math.floor(i / 3) } as React.CSSProperties} />
      ))}
    </span>
  )
}

/** The seconds since `from`, counting while mounted. */
function Clock({ from }: { from: number }) {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [])
  return <span className="t-num shrink-0 text-[11px] text-ink-3">{took(now - from)}</span>
}

const layerOf = (summary: string) => {
  const id = summary.match(/(?:id|frame|parent)=([A-Za-z0-9_-]{6,})/)?.[1]
  return id && useDoc.getState().nodes.has(id) ? id : null
}

export function TurnActivity({ msg, status }: { msg: DockMessage; status?: string }) {
  const [open, setOpen] = useState(false)
  const live = msg.state === 'running' || msg.state === 'queued'
  const steps = msg.tools.map((t) => ({ ...stepOf(t), id: t.id, state: t.state, name: t.name, summary: t.summary }))
  const rows = joinSteps(steps)
  if (!live && !rows.length && !msg.thought) return null

  const running = steps.findLast((s) => s.state === 'running')
  const waiting = !!msg.permissions?.length || msg.state === 'queued'
  // Beryl's own "Starting…" and "Waiting…" lines show; "Running lint…" is said better by its step.
  const said =
    msg.statusLine && !/^(Running|Thinking|Working|Turn finished)/.test(msg.statusLine) ? msg.statusLine : null
  const phase: Phase = waiting ? 'wait' : running ? running.phase : msg.text ? 'write' : 'think'
  const now = (status ?? said ?? running?.text ?? (msg.text ? 'Writing' : 'Thinking')).replace(/(…|\.{3})$/, '')
  const time = msg.startedAt && msg.endedAt ? took(msg.endedAt - msg.startedAt) : null
  const count = steps.length
  const done = [
    count ? `${count} ${count === 1 ? 'step' : 'steps'}` : 'Thought',
    time && (count ? time : `for ${time}`),
  ]
    .filter(Boolean)
    .join(count ? ' · ' : ' ')
  const shown = open ? rows : live ? rows.filter((r) => r.state !== 'running').slice(-3) : []
  // The end of the thinking as it arrives, so waiting shows something moving.
  const tail = live && !open && !running && !msg.text ? msg.thought.trim().slice(-160) : ''
  const more = rows.length > 0 || !!msg.thought

  return (
    <section aria-label="Agent activity" data-activity={live ? 'live' : 'done'} className="flex flex-col">
      <button
        type="button"
        aria-expanded={open}
        disabled={!more}
        onClick={() => setOpen((o) => !o)}
        className="group -mx-1.5 flex h-7 items-center gap-2 rounded-control px-1.5 text-left text-[12px] text-ink-2 outline-none transition-colors motion enabled:hover:bg-[var(--hover)] enabled:hover:text-ink focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
      >
        {live && <WorkDots phase={phase} />}
        <span
          role={live ? 'status' : undefined}
          className={cx('min-w-0 truncate', live && 'work-now font-medium text-ink')}
        >
          {live ? now : done}
        </span>
        {live && msg.startedAt && <Clock from={msg.startedAt} />}
        {more && (
          <I.chevronRight
            size={12}
            className={cx('text-ink-3 transition-transform motion', open && 'rotate-90', live && 'ml-auto')}
          />
        )}
      </button>

      {tail && <p className="work-tail mt-0.5 line-clamp-2 pl-[22px] text-[11.5px] leading-4 text-ink-3">{tail}</p>}

      {open && msg.thought && (
        <p className="mt-1 mb-1.5 pl-[22px] text-[11.5px] leading-[17px] whitespace-pre-wrap text-ink-3" data-thought>
          {msg.thought.trim()}
        </p>
      )}

      {shown.length > 0 && (
        <ol className="work-steps mt-0.5 flex flex-col">
          {shown.map((s) => {
            const layer = layerOf(s.summary)
            return (
              <li key={s.id} className="work-step">
                <button
                  type="button"
                  title={`${s.name} ${s.summary}`.trim()}
                  disabled={!layer}
                  onPointerEnter={() => layer && useSel.getState().setHover(layer)}
                  onPointerLeave={() => layer && useSel.getState().setHover(null)}
                  onClick={() => {
                    if (!layer) return
                    useSel.getState().set([layer])
                    zoomToIds([layer])
                  }}
                  className="flex h-6 w-full items-center gap-2 rounded-[6px] text-left text-[12px] text-ink-3 outline-none transition-colors motion enabled:hover:text-ink focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
                >
                  <span className="grid size-3.5 shrink-0 place-items-center">
                    {s.state === 'error' ? (
                      <I.alert size={12} className="text-danger" />
                    ) : s.state === 'ok' ? (
                      <I.check size={12} />
                    ) : (
                      <span className="size-1 rounded-full bg-current" />
                    )}
                  </span>
                  <span className={cx('min-w-0 truncate', s.state === 'running' && 'text-ink-2')}>
                    {s.text}
                    {s.state === 'error' && <span className="text-ink-3">, did not work</span>}
                  </span>
                  {s.times > 1 && <span className="t-num text-[11px]">×{s.times}</span>}
                </button>
              </li>
            )
          })}
        </ol>
      )}
    </section>
  )
}
