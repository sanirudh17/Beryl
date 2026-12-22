// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The review panel (D-166): every comment with filters (open, all, mine, by agents, hand-off),
 * J and K to move, Enter to jump to one; "Send N comments" in order to one agent or in parallel;
 * and the review as Markdown (hand-off notes first).
 */

import { useEffect, useState } from 'react'
import { commands } from '../bindings'
import { zoomToRect } from '../canvas/commands'
import { useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { inTauri } from '../state/settings'
import { onHome } from '../state/workspace'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Segmented } from '../ui/kit'
import { isRemoved, pinWorld } from './ReviewLayer'
import { sendComments } from './send'
import { type Comment, type Filter, STATUS_LABEL, useReview } from './store'
import { agentName, TargetPicker, useTarget } from './target'

const FILTERS: { value: Filter; label: string }[] = [
  { value: 'open', label: 'Open' },
  { value: 'all', label: 'All' },
  { value: 'mine', label: 'Mine' },
  { value: 'agents', label: 'Agents' },
  { value: 'handoff', label: 'Hand-off' },
]

export function visible(list: Comment[], f: Filter): Comment[] {
  return list.filter((c) =>
    f === 'all'
      ? true
      : f === 'open'
        ? c.status !== 'resolved'
        : f === 'mine'
          ? c.author === 'user:local'
          : f === 'agents'
            ? c.author.startsWith('agent:') || !!c.agent
            : c.handoff,
  )
}

/** Jumps to a comment: its page's frame comes into view and its thread opens. */
export function jumpTo(c: Comment) {
  const w = pinWorld(c)
  if (w) zoomToRect({ x: w.x - 240, y: w.y - 160, w: 480, h: 320 }, 1)
  useReview.getState().set({ active: c.id, draft: null })
}

/** Markdown of the review; the preview builds it here, the app in Rust. */
async function markdown(): Promise<string> {
  const { project, comments } = useReview.getState()
  if (inTauri && project) return commands.commentMarkdown(project)
  const nodes = useDoc.getState().nodes
  const name = (c: Comment) => {
    const n = nodes.get(c.anchor.node ?? c.anchor.frame)
    return n ? layerName(n) : `${c.anchor.node ?? c.anchor.frame} (removed)`
  }
  const notes = comments.filter((c) => c.handoff)
  return [
    `# Review · ${useDoc.getState().project?.name ?? 'Project'}`,
    '',
    ...(notes.length
      ? ['## Hand-off notes', '', ...notes.map((c) => `- **${c.number}** (${name(c)}): ${c.text}`), '']
      : []),
    '## Comments',
    '',
    ...comments.flatMap((c) => [
      `### ${c.number}. ${name(c)} · ${c.status}`,
      '',
      `${c.author} — ${c.text}`,
      '',
      ...c.replies.map((r) => `> **${r.author}**: ${r.text}`),
      ...(c.replies.length ? [''] : []),
    ]),
  ].join('\n')
}

/** `right`: how far the inspector overlaps the canvas, so the panel stays beside it. */
export function ReviewPanel({ right = 0 }: { right?: number }) {
  const { panel, comments, filter, active } = useReview()
  const pageId = useDoc((s) => s.pageId)
  // Layer names and "removed" follow the document.
  useDoc((s) => s.nodes)
  const [cursor, setCursor] = useState(0)
  const [mode, setMode] = useState<'sequential' | 'fanout'>('sequential')
  const [note, setNote] = useState<string | null>(null)
  const { to, clients } = useTarget()
  useEffect(() => {
    if (panel) void useTarget.getState().load()
  }, [panel])
  const list = visible(comments, filter)
  const unsent = list.filter((c) => (c.status === 'open' || c.status === 'reopened') && c.kind === 'comment')

  // J / K move, Enter jumps (while the panel is open and nothing is being typed).
  useEffect(() => {
    if (!panel) return
    const key = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null
      if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return
      if (e.ctrlKey || e.metaKey || e.altKey || onHome()) return
      const n = visible(useReview.getState().comments, useReview.getState().filter).length
      if (e.key === 'j' || e.key === 'J') setCursor((c) => Math.min(n - 1, c + 1))
      else if (e.key === 'k' || e.key === 'K') setCursor((c) => Math.max(0, c - 1))
      else if (e.key === 'Enter') {
        const c = visible(useReview.getState().comments, useReview.getState().filter)[cursor]
        if (c) jumpTo(c)
      } else if (e.key === 'Escape') {
        useReview.getState().set({ panel: false })
      } else return
      e.preventDefault()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [panel, cursor])

  if (!panel) return null
  const open = comments.filter((c) => c.status !== 'resolved').length
  const how = (
    <Segmented
      label="How to send"
      size="sm"
      value={mode}
      options={[
        { value: 'sequential', label: 'In order' },
        { value: 'fanout', label: 'In parallel' },
      ]}
      onChange={setMode}
    />
  )
  return (
    <aside
      aria-label="Review"
      data-review-panel
      onPointerDown={(e) => e.stopPropagation()}
      style={{ right: right + 12 }}
      className="pop glass-pop absolute top-14 z-30 flex max-h-[calc(100%-80px)] w-[340px] flex-col rounded-[14px] bg-surface text-ink shadow-[0_0_0_1px_var(--hairline),0_16px_40px_rgb(0_0_0/0.16)]"
    >
      <div className="flex h-12 items-center gap-2 pr-2 pl-4">
        <span className="text-[13px] font-semibold">Review</span>
        <span className="t-secondary text-ink-3 tabular-nums">{open} open</span>
        <span className="flex-1" />
        <IconButton
          icon={I.copy}
          label="Copy the review as Markdown"
          onClick={async () => {
            const md = await markdown()
            await navigator.clipboard.writeText(md).catch(() => {})
            setNote('Copied the review as Markdown.')
          }}
        />
        <IconButton icon={I.close} label="Close review" onClick={() => useReview.getState().set({ panel: false })} />
      </div>
      <div className="px-3 pb-2.5">
        {/* A sliding switch, like In order / In parallel below: one control, not five buttons. */}
        <Segmented<Filter>
          label="Filter"
          size="sm"
          stretch
          value={filter}
          onChange={(v) => {
            useReview.getState().set({ filter: v })
            setCursor(0)
          }}
          options={FILTERS}
        />
      </div>
      <ul
        className="min-h-0 flex-1 overflow-auto border-t border-[var(--hairline)] p-1.5"
        aria-label="Comments"
        title="J and K move, Enter opens"
      >
        {list.length === 0 && (
          <li className="px-4 py-8 text-center text-[12px] leading-[18px] text-ink-3">
            Nothing here. Press C and click a layer to leave a comment.
          </li>
        )}
        {list.map((c, i) => {
          const n = useDoc.getState().nodes.get(c.anchor.node ?? c.anchor.frame)
          const quiet = c.status === 'resolved'
          return (
            <li key={c.id}>
              <button
                type="button"
                aria-current={i === cursor || c.id === active ? 'true' : undefined}
                onClick={() => {
                  setCursor(i)
                  jumpTo(c)
                }}
                className={cx(
                  'flex w-full items-start gap-2.5 rounded-[9px] px-2.5 py-2.5 text-left transition-colors motion',
                  i === cursor ? 'bg-[var(--press)]' : 'hover:bg-[var(--hover)]',
                )}
              >
                <span
                  aria-hidden
                  data-quiet={quiet || undefined}
                  className="review-pin mt-px grid size-5 shrink-0 place-items-center rounded-full text-[10.5px] font-semibold tabular-nums"
                >
                  {c.number}
                </span>
                <span className="min-w-0 flex-1">
                  <span className={cx('line-clamp-2 text-[12.5px] leading-[17px]', quiet && 'text-ink-3 line-through')}>
                    {c.text}
                  </span>
                  <span className="mt-1 flex min-w-0 items-center gap-1.5 text-[11px] text-ink-3">
                    <span className="truncate">{n ? layerName(n) : 'Layer removed'}</span>
                    {c.status !== 'open' && <span className="shrink-0">· {STATUS_LABEL[c.status] ?? c.status}</span>}
                    {c.to && c.status !== 'resolved' && (
                      <span className="truncate">· {agentName(c.agent ?? c.to)}</span>
                    )}
                    {c.page !== pageId && <span className="shrink-0">· other page</span>}
                    {isRemoved(c) && <span className="shrink-0">· removed</span>}
                    {c.handoff && <span className="review-tag shrink-0 rounded-[4px] px-1">hand-off</span>}
                  </span>
                </span>
              </button>
            </li>
          )
        })}
      </ul>
      {note && <p className="t-secondary px-4 pt-2 text-ink-2">{note}</p>}
      {/* Who it goes to sits beside Send; an outside agent takes comments in its own order. */}
      {clients.length > 0 && to === 'beryl' && unsent.length > 1 && (
        <div className="border-t border-[var(--hairline)] px-3 pt-2.5">{how}</div>
      )}
      <div
        className={cx(
          'flex items-center gap-2 px-3 py-2.5',
          !(clients.length > 0 && to === 'beryl' && unsent.length > 1) && 'border-t border-[var(--hairline)]',
        )}
      >
        {clients.length > 0 ? <TargetPicker className="ml-0" /> : how}
        <span className="flex-1" />
        <Button
          size="sm"
          variant={unsent.length ? 'accent' : 'secondary'}
          icon={I.send}
          disabled={!unsent.length}
          onClick={async () =>
            setNote(
              await sendComments(
                unsent.map((c) => c.id),
                mode,
              ),
            )
          }
        >
          {unsent.length ? `Send ${unsent.length} to agent` : 'Nothing to send'}
        </Button>
      </div>
    </aside>
  )
}
