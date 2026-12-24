// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The canvas beside the design on a branch or in a commit (D-250, D-257): every frame that differs, with a slider or side
 * by side, so a design change is looked at before it is merged. The branch's frame can be placed
 * next to the current one; nothing on the canvas is replaced.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useEffect, useState } from 'react'
import { create } from 'zustand'
import { commands, type DesignChange } from '../bindings'
import { placeWebpage } from '../canvas/importing'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Segmented } from '../ui/kit'
import { Pictures } from './CompareDraft'
import { framePicture } from './store'

/** `label` names a commit by its message; a branch names itself. */
export const useRepoCompare = create<{
  against: string | null
  label: string | null
  show: (against: string | null, label?: string) => void
}>((set) => ({
  against: null,
  label: null,
  show: (against, label) => set({ against, label: label ?? null }),
}))

const WORD: Record<string, string> = { added: 'New', removed: 'Removed', changed: 'Changed' }

export function CompareRepo() {
  const against = useRepoCompare((s) => s.against)
  const project = useDoc((s) => s.project?.id ?? null)
  if (!against || !project) return null
  return <CompareDialog key={`${project} ${against}`} project={project} against={against} />
}

function CompareDialog({ project, against }: { project: string; against: string }) {
  const [list, setList] = useState<DesignChange[] | null>(null)
  const [id, setId] = useState<string | null>(null)
  const [mode, setMode] = useState<'slider' | 'side'>('slider')
  const [pics, setPics] = useState<{ page: string | null; draft: string | null } | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const close = () => useRepoCompare.getState().show(null)
  const label = useRepoCompare((s) => s.label)
  const there = against === 'saved' ? 'Saved' : (label ?? against)

  useEffect(() => {
    commands.designRepoCompare(project, against).then(
      (l) => {
        setList(l)
        setId((l.find((x) => x.status === 'changed') ?? l[0])?.id ?? null)
      },
      (e) => setError(String(e)),
    )
  }, [project, against])

  const f = list?.find((x) => x.id === id) ?? null
  useEffect(() => {
    if (!f) return
    let gone = false
    const urls: string[] = []
    setPics(null)
    const keep = (u: string) => {
      urls.push(u)
      return u
    }
    const old = async () => {
      if (f.status === 'added') return null
      const png = await commands.designRepoPicture(
        project,
        against,
        f.id,
        Math.min(2, Math.max(1, 2400 / (f.w || 1440))),
      )
      return keep(URL.createObjectURL(new Blob([new Uint8Array(png)], { type: 'image/png' })))
    }
    const now = async () => {
      const page = f.status === 'removed' ? null : await commands.designRepoPage(project, f.id)
      const url = page ? await framePicture(project, page, f.id, f.w || 1440) : null
      return url && keep(url)
    }
    const done = () => {
      for (const u of urls) URL.revokeObjectURL(u)
    }
    Promise.all([old(), now()]).then(
      ([page, draft]) => (gone ? done() : setPics({ page, draft })),
      (e) => !gone && setError(String(e)),
    )
    return () => {
      gone = true
      done()
    }
  }, [f, project, against])

  const place = async () => {
    if (!f) return
    setBusy(true)
    try {
      const d = await commands.designRepoFrame(project, against, f.id)
      await placeWebpage({
        html: d.html,
        width: d.w,
        height: d.h,
        title: `${d.name} (${there})`,
        url: '',
        images: 0,
        colorsAsTokens: 0,
        notes: [],
      })
      close()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog.Root open onOpenChange={(o) => !o && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/25" />
        <Dialog.Content
          data-compare-repo
          aria-describedby={undefined}
          className="fixed inset-8 z-[71] flex flex-col overflow-hidden rounded-[14px] bg-surface text-ink shadow-[0_0_0_1px_var(--hairline),0_24px_64px_rgb(0_0_0/0.25)] outline-none"
        >
          <div className="flex h-13 shrink-0 items-center gap-3 border-b border-[var(--hairline)] pr-2.5 pl-5">
            <Dialog.Title className="min-w-0 truncate text-[14px] font-semibold">
              {against === 'saved' ? 'Canvas and the saved design' : `Canvas and ${there}`}
            </Dialog.Title>
            <span className="flex-1" />
            <Segmented
              label="Compare"
              size="sm"
              value={mode}
              options={[
                { value: 'slider', label: 'Slider' },
                { value: 'side', label: 'Side by side' },
              ]}
              onChange={setMode}
            />
            <IconButton icon={I.close} label="Close" onClick={close} />
          </div>
          <div className="flex min-h-0 flex-1">
            <div className="min-h-0 min-w-0 flex-1 overflow-auto bg-surface-2 p-6">
              {error ? (
                <p role="alert" className="text-[12.5px] text-danger">
                  {error}
                </p>
              ) : list && !list.length ? (
                <p className="text-[12.5px] text-ink-2">Every frame is the same.</p>
              ) : (
                <Pictures
                  pics={pics}
                  mode={mode}
                  names={[there, 'Canvas']}
                  missing={['Not in this version.', 'Not on the canvas.']}
                />
              )}
            </div>
            {!!list?.length && (
              <aside aria-label="Frames" className="flex w-[280px] shrink-0 flex-col border-l border-[var(--hairline)]">
                <ul className="min-h-0 flex-1 overflow-auto p-2">
                  {list.map((x) => (
                    <li key={x.id}>
                      <button
                        type="button"
                        aria-current={x.id === id}
                        data-frame-change={x.id}
                        onClick={() => {
                          setError(null)
                          setId(x.id)
                        }}
                        className={cx(
                          'flex w-full items-center gap-3 rounded-[8px] px-2.5 py-2 text-left transition-colors motion',
                          x.id === id ? 'bg-[var(--press)]' : 'hover:bg-[var(--hover)]',
                        )}
                      >
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-[12.5px]">{x.name}</span>
                          <span className="block truncate text-[11.5px] text-ink-2">{x.page}</span>
                        </span>
                        <span className="shrink-0 text-[11.5px] text-ink-2">{WORD[x.status] ?? x.status}</span>
                      </button>
                    </li>
                  ))}
                </ul>
                <div className="flex h-13 shrink-0 items-center justify-end border-t border-[var(--hairline)] px-3">
                  <Button size="sm" disabled={!f || f.status === 'added' || busy} onClick={() => void place()}>
                    Place this version on the canvas
                  </Button>
                </div>
              </aside>
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
