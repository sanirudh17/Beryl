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
import { I } from '../ui/icons'
import { Button, IconButton, Segmented } from '../ui/kit'
import { isRemoved, pinWorld } from './ReviewLayer'
import { sendComments } from './send'
import { type Comment, type Filter, STATUS_LABEL, useReview } from './store'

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
  const list = visible(comments, filter)
  const unsent = list.filter((c) => (c.status === 'open' || c.status === 'reopened') && c.kind === 'comment')

  // J / K move, Enter jumps (while the panel is open and nothing is being typed).
  useEffect(() => {
    if (!panel) return
    const key = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null
      if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return
      if (e.ctrlKey || e.metaKey || e.altKey) return
      const n = visible(useReview.getState().comments, useReview.getState().filter).length
      if (e.key === 'j' || e.key === 'J') setCursor((c) => Math.min(n - 1, c + 1))
      else if (e.key === 'k' || e.key === 'K') setCursor((c) => Math.max(0, c - 1))
      else if (e.key === 'Enter') {
        const c = visible(useReview.getState().comments, useReview.getState().filter)[cursor]
        if (c) jumpTo(c)
      } else return
      e.preventDefault()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [panel, cursor])

  if (!panel) return null
  return (
    <aside
      aria-label="Review"
      data-review-panel
      onPointerDown={(e) => e.stopPropagation()}
      style={{ right: right + 12 }}
      className="absolute top-14 z-30 flex max-h-[calc(100%-80px)] w-[360px] flex-col rounded-[12px] bg-surface text-ink shadow-[0_0_0_1px_var(--hairline),0_12px_40px_rgb(0_0_0/0.18)]"
    >
      <div className="flex items-center gap-2 px-3 pt-3">
        <span className="text-[13px] font-semibold">Review</span>
        <span className="text-[11.5px] text-ink-3">J / K to move, Enter to open</span>
        <span className="flex-1" />
        <IconButton icon={I.close} label="Close review" onClick={() => useReview.getState().set({ panel: false })} />
      </div>
      <div className="px-3 py-2">
        <Segmented
          label="Filter"
          value={filter}
          options={FILTERS}
          onChange={(v) => {
            useReview.getState().set({ filter: v })
            setCursor(0)
          }}
        />
      </div>
      <ul className="min-h-0 flex-1 overflow-auto px-1.5" aria-label="Comments">
        {list.length === 0 && (
          <li className="px-2 py-6 text-center text-[12px] text-ink-3">
            No comments here. Press C and click a layer to write one.
          </li>
        )}
        {list.map((c, i) => {
          const n = useDoc.getState().nodes.get(c.anchor.node ?? c.anchor.frame)
          return (
            <li key={c.id}>
              <button
                type="button"
                aria-current={i === cursor || c.id === active ? 'true' : undefined}
                onClick={() => {
                  setCursor(i)
                  jumpTo(c)
                }}
                className={`flex w-full gap-2 rounded-[8px] px-2 py-2 text-left ${i === cursor ? 'bg-surface-2' : 'hover:bg-surface-2'}`}
              >
                <span className="mt-px text-[12px] font-semibold tabular-nums">{c.number}</span>
                <span className="min-w-0 flex-1">
                  <span className="line-clamp-2 text-[12.5px] leading-[17px]">{c.text}</span>
                  <span className="mt-0.5 block truncate text-[11px] text-ink-3">
                    {STATUS_LABEL[c.status] ?? c.status} · {n ? layerName(n) : 'Layer removed'}
                    {c.page !== pageId ? ' · other page' : ''}
                    {isRemoved(c) ? ' · removed' : ''}
                    {c.handoff ? ' · hand-off' : ''}
                  </span>
                </span>
              </button>
            </li>
          )
        })}
      </ul>
      {note && <p className="px-3 pt-2 text-[11.5px] text-ink-3">{note}</p>}
      <div className="flex flex-wrap items-center gap-1.5 border-t border-[var(--hairline)] px-3 py-2.5">
        <Button
          size="sm"
          variant="accent"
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
          Send {unsent.length} {unsent.length === 1 ? 'comment' : 'comments'}
        </Button>
        <Segmented
          label="How to send"
          value={mode}
          options={[
            { value: 'sequential', label: 'In order' },
            { value: 'fanout', label: 'In parallel' },
          ]}
          onChange={setMode}
        />
        <Button
          size="sm"
          variant="ghost"
          onClick={async () => {
            const md = await markdown()
            await navigator.clipboard.writeText(md).catch(() => {})
            setNote('Copied the review as Markdown.')
          }}
        >
          Copy as Markdown
        </Button>
      </div>
    </aside>
  )
}
