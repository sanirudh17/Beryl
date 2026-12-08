// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Change review for any agent turn (D-166): the frames it touched before and after, side by
 * side, with a slider or as an onion skin, changed layers outlined; the changes grouped (added,
 * removed, text, layout, colour, other) and rejectable one by one, keeping the rest.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useEffect, useState } from 'react'
import { create } from 'zustand'
import type { TurnCard } from '../agents/session'
import { commands, type NodeChange } from '../bindings'
import { useMeasure } from '../canvas/measure'
import { frameAtCheckpoint } from '../canvas/render'
import { useDoc } from '../doc/store'
import { layerName } from '../doc/types'
import { Button, Segmented } from '../ui/kit'
import { Compare } from './ReviewLayer'

export const useChangeReview = create<{ card: TurnCard | null; open: (c: TurnCard | null) => void }>((set) => ({
  card: null,
  open: (card) => set({ card }),
}))

const GROUPS = ['added', 'removed', 'text', 'layout', 'colour', 'other'] as const
const GROUP_LABEL: Record<string, string> = {
  added: 'Added',
  removed: 'Removed',
  text: 'Text',
  layout: 'Layout',
  colour: 'Colour',
  other: 'Other',
}

type Mode = 'side' | 'slider' | 'onion'

export function ChangeReview() {
  const card = useChangeReview((s) => s.card)
  const [changes, setChanges] = useState<NodeChange[]>([])
  const [frame, setFrame] = useState<string | null>(null)
  const [mode, setMode] = useState<Mode>('slider')
  const [pics, setPics] = useState<{ before: string | null; after: string | null }>({ before: null, after: null })
  const [onion, setOnion] = useState(50)
  const [rejected, setRejected] = useState<Set<string>>(new Set())
  const [error, setError] = useState<string | null>(null)
  const nodes = useDoc((s) => s.nodes)

  useEffect(() => {
    if (!card?.after) return
    setRejected(new Set())
    setError(null)
    void commands.checkpointDiff(card.project, card.before, card.after).then((d) => {
      const seen = new Set<string>()
      const list = d.filter((c) => !seen.has(c.id) && seen.add(c.id))
      setChanges(list)
      const roots = [
        ...new Set(list.map((c) => useDoc.getState().nodes.get(c.id)?.root ?? null).filter(Boolean)),
      ] as string[]
      setFrame(roots[0] ?? null)
    })
  }, [card])

  useEffect(() => {
    if (!card?.after || !frame) return
    let gone = false
    const after = card.after
    void Promise.all([
      frameAtCheckpoint(card.project, card.before, frame),
      frameAtCheckpoint(card.project, after, frame),
    ]).then(([before, a]) => {
      if (!gone) setPics({ before, after: a })
    })
    return () => {
      gone = true
    }
  }, [card, frame])

  if (!card) return null
  const frames = [...new Set(changes.map((c) => nodes.get(c.id)?.root).filter(Boolean))] as string[]
  const fnode = frame ? nodes.get(frame) : undefined
  const fw = fnode?.frame?.w ?? 1
  const rects = frame ? useMeasure.getState().frames.get(frame) : undefined
  const reject = async (c: NodeChange) => {
    if (!card.after) return
    try {
      await commands.checkpointRevertSome(card.project, card.before, card.after, [c.id])
      setRejected((s) => new Set(s).add(c.id))
    } catch (e) {
      setError(String(e))
    }
  }
  const outlines = (
    <svg
      className="pointer-events-none absolute inset-0 h-full w-full"
      viewBox={`0 0 ${fw} ${fnode?.frame?.h ?? 1}`}
      preserveAspectRatio="none"
      aria-hidden
    >
      {changes
        .filter((c) => nodes.get(c.id)?.root === frame && !rejected.has(c.id))
        .map((c) => {
          const r = rects?.get(c.id)
          return r ? (
            <rect
              key={c.id}
              x={r.x}
              y={r.y}
              width={r.w}
              height={r.h}
              fill="none"
              stroke="oklch(0.62 0.2 300)"
              strokeWidth={2}
              vectorEffect="non-scaling-stroke"
            />
          ) : null
        })}
    </svg>
  )
  return (
    <Dialog.Root open onOpenChange={(o) => !o && useChangeReview.getState().open(null)}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/25" />
        <Dialog.Content className="fixed inset-8 z-[71] flex flex-col rounded-[14px] bg-surface text-ink shadow-[0_0_0_1px_var(--hairline),0_24px_64px_rgb(0_0_0/0.25)]">
          <div className="flex items-center gap-3 border-b border-[var(--hairline)] px-4 py-3">
            <Dialog.Title className="text-[14px] font-semibold">Review changes</Dialog.Title>
            <Dialog.Description className="text-[12px] text-ink-3">
              {changes.length} {changes.length === 1 ? 'change' : 'changes'}; reject one and the others stay.
            </Dialog.Description>
            <span className="flex-1" />
            {frames.length > 1 && (
              <Segmented
                label="Frame"
                value={frame ?? ''}
                options={frames.map((f) => ({
                  value: f,
                  label: layerName(nodes.get(f) ?? ({ name: 'Frame' } as never)),
                }))}
                onChange={setFrame}
              />
            )}
            <Segmented
              label="Compare"
              value={mode}
              options={[
                { value: 'side', label: 'Side by side' },
                { value: 'slider', label: 'Slider' },
                { value: 'onion', label: 'Onion skin' },
              ]}
              onChange={setMode}
            />
            <Dialog.Close asChild>
              <Button size="sm" variant="ghost">
                Done
              </Button>
            </Dialog.Close>
          </div>
          <div className="flex min-h-0 flex-1">
            <div className="min-h-0 flex-1 overflow-auto bg-surface-2 p-6">
              {!pics.before && !pics.after ? (
                <p className="text-[12.5px] text-ink-3">
                  {frame ? 'Drawing the frame before and after…' : 'No frame to show.'}
                </p>
              ) : mode === 'side' ? (
                <div className="grid grid-cols-2 gap-4">
                  <figure>
                    <figcaption className="mb-1.5 text-[11.5px] text-ink-3">Before</figcaption>
                    {pics.before ? (
                      <img src={pics.before} alt="Before" className="w-full rounded-[6px]" />
                    ) : (
                      <p className="text-[12px] text-ink-3">The frame was added.</p>
                    )}
                  </figure>
                  <figure>
                    <figcaption className="mb-1.5 text-[11.5px] text-ink-3">After</figcaption>
                    <div className="relative">
                      {pics.after && <img src={pics.after} alt="After" className="w-full rounded-[6px]" />}
                      {outlines}
                    </div>
                  </figure>
                </div>
              ) : mode === 'slider' && pics.before && pics.after ? (
                <div className="relative mx-auto max-w-[900px]">
                  <Compare before={pics.before} after={pics.after} />
                </div>
              ) : (
                <div className="mx-auto max-w-[900px]">
                  <div className="relative">
                    {pics.before && <img src={pics.before} alt="Before" className="block w-full" />}
                    {pics.after && (
                      <img
                        src={pics.after}
                        alt="After"
                        className="absolute inset-0 block w-full"
                        style={{ opacity: onion / 100 }}
                      />
                    )}
                    {outlines}
                  </div>
                  <input
                    type="range"
                    aria-label="Onion skin"
                    min={0}
                    max={100}
                    value={onion}
                    onChange={(e) => setOnion(Number(e.currentTarget.value))}
                    className="mt-3 w-full"
                  />
                </div>
              )}
            </div>
            <section className="w-[320px] overflow-auto border-l border-[var(--hairline)] p-3" aria-label="Changes">
              {error && <p className="mb-2 text-[12px] text-[oklch(0.55_0.19_25)]">{error}</p>}
              {GROUPS.map((g) => {
                const list = changes.filter((c) => String(c.group).toLowerCase() === g)
                if (!list.length) return null
                return (
                  <section key={g} className="mb-3">
                    <h3 className="mb-1 text-[11px] font-semibold tracking-wide text-ink-3 uppercase">
                      {GROUP_LABEL[g]} · {list.length}
                    </h3>
                    {list.map((c) => {
                      const n = nodes.get(c.id)
                      return (
                        <div
                          key={c.id}
                          className="flex items-center gap-2 rounded-[8px] px-2 py-1.5 hover:bg-surface-2"
                        >
                          <span className="min-w-0 flex-1">
                            <span
                              className={`block truncate text-[12.5px] ${rejected.has(c.id) ? 'text-ink-3 line-through' : ''}`}
                            >
                              {n ? layerName(n) : c.id}
                            </span>
                            <span className="block truncate text-[11px] text-ink-3">{c.fields.join(', ')}</span>
                          </span>
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={rejected.has(c.id)}
                            onClick={() => void reject(c)}
                          >
                            {rejected.has(c.id) ? 'Rejected' : 'Reject'}
                          </Button>
                        </div>
                      )
                    })}
                  </section>
                )
              })}
            </section>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
