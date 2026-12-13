// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Autosave state and version history (BUILD §14 step 4).
 * - Every change is written to the project's database as it happens; the pill says so, and says
 *   when a write is in flight or failed.
 * - Versions are checkpoints in the engine: one is taken automatically every few minutes while
 *   the page changes and when its tab is left; the user can name one at any time.
 * - Restoring first saves the current page as a version, so a restore can always be undone by
 *   restoring that one.
 */

import * as Popover from '@radix-ui/react-popover'
import { useEffect, useState } from 'react'
import { create } from 'zustand'
import { backend, type Version } from '../doc/backend'
import { useDoc } from '../doc/store'
import { leaving } from '../state/workspace'
import { I } from '../ui/icons'
import { Button, cx, Tip } from '../ui/kit'
import { ago } from './Home'

const useVersionsUi = create<{ open: boolean; set: (open: boolean) => void }>((set) => ({
  open: false,
  set: (open) => set({ open }),
}))

export const openVersions = () => useVersionsUi.getState().set(true)

/** Minutes of editing between automatic versions. */
const AUTO_EVERY_MS = 5 * 60_000

/** Edits counted at the last version of each page, so idle pages get no new versions. */
const baseline = new Map<string, number>()
const lastAuto = new Map<string, number>()
const key = (project: string, page: string) => `${project}/${page}`

async function autoVersion(project: string, page: string, edits: number) {
  const k = key(project, page)
  if ((baseline.get(k) ?? 0) >= edits) return
  baseline.set(k, edits)
  lastAuto.set(k, Date.now())
  try {
    await backend.saveVersion(project, page, null, true)
  } catch {
    // The project may have closed meanwhile; the next edit tries again.
  }
}

/** Takes automatic versions: on a timer while editing, and when a page or tab is left. */
export function useAutoVersions() {
  useEffect(() => {
    const tick = setInterval(() => {
      const { project, pageId, edits } = useDoc.getState()
      if (!project || !pageId) return
      const k = key(project.id, pageId)
      if (!baseline.has(k)) baseline.set(k, edits)
      if (Date.now() - (lastAuto.get(k) ?? 0) >= AUTO_EVERY_MS) void autoVersion(project.id, pageId, edits)
    }, 30_000)
    // A page change within a project: version the page being left.
    const unsub = useDoc.subscribe((d, prev) => {
      if (prev.project && prev.pageId && (d.pageId !== prev.pageId || d.project?.id !== prev.project.id)) {
        void autoVersion(prev.project.id, prev.pageId, prev.edits)
      }
      if (d.project && d.pageId && !baseline.has(key(d.project.id, d.pageId))) {
        baseline.set(key(d.project.id, d.pageId), d.edits)
      }
    })
    // Saved without holding up the switch: the version names its project and page (D-204).
    const onLeave = () => {
      const { project, pageId, edits } = useDoc.getState()
      if (project && pageId) void autoVersion(project.id, pageId, edits)
    }
    leaving.add(onLeave)
    return () => {
      clearInterval(tick)
      unsub()
      leaving.delete(onLeave)
    }
  }, [])
}

function label(v: Version): string {
  if (v.label) return v.label
  if (v.kind === 'auto') return 'Autosave'
  if (v.kind === 'restore') return 'Before restore'
  return 'Version'
}

function when(ts: number): string {
  const d = new Date(ts)
  const time = d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
  return Date.now() - ts < 86_400_000
    ? `${ago(ts)} · ${time}`
    : `${d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' })} · ${time}`
}

function History({ onDone }: { onDone: () => void }) {
  const project = useDoc((s) => s.project)
  const pageId = useDoc((s) => s.pageId)
  const [list, setList] = useState<Version[] | null>(null)
  const [naming, setNaming] = useState(false)
  const [name, setName] = useState('')
  const [confirm, setConfirm] = useState<string | null>(null)

  const load = async () => {
    if (!project || !pageId) return
    setList(await backend.versions(project.id, pageId))
  }
  // biome-ignore lint/correctness/useExhaustiveDependencies: reload when the page changes
  useEffect(() => {
    void load()
  }, [project?.id, pageId])

  if (!project || !pageId) return null
  const doc = useDoc.getState()

  const save = async () => {
    const v = await backend.saveVersion(project.id, pageId, name.trim() || null, false)
    baseline.set(key(project.id, pageId), doc.edits)
    setNaming(false)
    setName('')
    doc.say(`Saved “${label(v)}”`)
    await load()
  }
  const restore = async (v: Version) => {
    try {
      await backend.saveVersion(project.id, pageId, `Before restoring “${label(v)}”`, false)
      await backend.restoreVersion(project.id, v.id)
      doc.say(
        `Restored ${label(v).toLowerCase() === 'autosave' ? 'the autosave from' : `“${label(v)}” from`} ${ago(v.ts)}`,
      )
      onDone()
    } catch (e) {
      doc.say(`Could not restore: ${(e as Error).message ?? e}`, 'error')
    }
  }

  return (
    <div className="flex max-h-[min(520px,70vh)] flex-col">
      <div className="flex items-center gap-2 px-2.5 pt-1.5 pb-2">
        <p className="t-body mr-auto font-semibold text-ink">Version history</p>
        {!naming && (
          <Button size="sm" icon={I.plus} onClick={() => setNaming(true)}>
            Save version
          </Button>
        )}
      </div>
      {naming && (
        <form
          className="flex gap-1.5 px-2 pb-2"
          onSubmit={(e) => {
            e.preventDefault()
            void save()
          }}
        >
          <input
            // biome-ignore lint/a11y/noAutofocus: the field opens on request
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.stopPropagation()
                setNaming(false)
              }
            }}
            placeholder="Name this version"
            aria-label="Version name"
            className="t-body h-7 min-w-0 flex-1 rounded-control bg-surface-2 px-2 text-[12.5px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none placeholder:text-ink-3 focus:shadow-[inset_0_0_0_1px_var(--selection)]"
          />
          <Button size="sm" variant="ink" type="submit">
            Save
          </Button>
        </form>
      )}
      <div className="min-h-0 flex-1 overflow-auto border-t border-hairline pt-1">
        <div className="flex items-center gap-2.5 px-2.5 py-2">
          <span className="size-2 shrink-0 rounded-full bg-[var(--success)]" />
          <div className="min-w-0 flex-1">
            <p className="t-body text-ink">Current page</p>
            <p className="t-secondary text-ink-3">Saved as you work</p>
          </div>
        </div>
        {list === null ? (
          <p className="t-secondary px-2.5 py-3 text-ink-3">Loading…</p>
        ) : list.length === 0 ? (
          <p className="t-secondary px-2.5 py-3 text-ink-3">
            No versions yet. Beryl keeps one every few minutes while you work, and you can name one any time.
          </p>
        ) : (
          <ul aria-label="Versions">
            {list.map((v) => (
              <li key={v.id} className="group rounded-control hover:bg-[var(--hover)]">
                <div className="flex items-center gap-2.5 px-2.5 py-2">
                  <span
                    className={cx(
                      'size-2 shrink-0 rounded-full',
                      v.kind === 'manual' ? 'bg-accent' : 'bg-[var(--border)]',
                    )}
                  />
                  <div className="min-w-0 flex-1">
                    <p
                      title={label(v)}
                      className={cx('t-body truncate', v.kind === 'manual' ? 'font-medium text-ink' : 'text-ink-2')}
                    >
                      {label(v)}
                    </p>
                    <p className="t-secondary text-ink-3">{when(v.ts)}</p>
                  </div>
                  {confirm === v.id ? (
                    <span className="flex gap-1">
                      <Button size="sm" onClick={() => setConfirm(null)}>
                        Cancel
                      </Button>
                      <Button size="sm" variant="ink" onClick={() => void restore(v)}>
                        Restore
                      </Button>
                    </span>
                  ) : (
                    <Button
                      size="sm"
                      icon={I.restore}
                      aria-label={`Restore ${label(v)}, ${when(v.ts)}`}
                      className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
                      onClick={() => setConfirm(v.id)}
                    >
                      Restore
                    </Button>
                  )}
                </div>
                {confirm === v.id && (
                  <p className="t-secondary px-2.5 pb-2 pl-7 text-ink-2">
                    The page goes back to this version. Its current state is saved first, so you can come back.
                  </p>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  )
}

/** The save state beside the page name; it opens version history. */
export function SavePill() {
  const pending = useDoc((s) => s.pending)
  const failed = useDoc((s) => s.saveError)
  const open = useVersionsUi((s) => s.open)
  const setOpen = useVersionsUi((s) => s.set)
  // "Saving…" only when a write takes a moment, so quick edits never flicker.
  const [slow, setSlow] = useState(false)
  useEffect(() => {
    if (!pending) return setSlow(false)
    const t = setTimeout(() => setSlow(true), 400)
    return () => clearTimeout(t)
  }, [pending])
  const state = failed ? 'failed' : slow ? 'saving' : 'saved'
  const text = state === 'failed' ? 'Not saved' : state === 'saving' ? 'Saving…' : 'Saved'
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Tip
        label={
          failed ? 'The last change could not be saved' : 'Every change is saved on this computer. Version history'
        }
      >
        <Popover.Trigger asChild>
          <button
            type="button"
            aria-label={`${text}. Version history`}
            className={cx(
              'saved-pill ml-1.5 flex items-center gap-1 rounded-full py-0.5 pr-2 pl-1.5',
              state === 'failed' && 'saved-pill-failed',
            )}
          >
            {state === 'failed' ? (
              <I.alert size={12} />
            ) : state === 'saving' ? (
              <I.clock size={12} />
            ) : (
              <I.check size={12} strokeWidth={2} />
            )}
            <span className="text-[11px] font-medium leading-[14px] @max-[680px]:sr-only">{text}</span>
          </button>
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={10}
          className="pop glass-pop z-50 w-[360px] p-1.5 outline-none"
          aria-label="Version history"
        >
          <History onDone={() => setOpen(false)} />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
