// SPDX-License-Identifier: AGPL-3.0-only
/**
 * "Edit as files" (D-261), inside Designs in Git: one switch, one line that says where things
 * stand, and only when both sides changed the same thing, its two values side by side. The value
 * is the button, so choosing needs no second step.
 */

import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'
import { create } from 'zustand'
import { commands, type FileChoice, type LiveStatus } from '../bindings'
import { reveal } from '../canvas/reveal'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, SwitchRow } from '../ui/kit'

const useLive = create<{ project: string | null; s: LiveStatus | null }>(() => ({ project: null, s: null }))

async function load(project: string) {
  const s = await commands.liveFilesStatus(project).catch(() => null)
  if (useDoc.getState().project?.id !== project) return
  const was = useLive.getState()
  useLive.setState({ project, s })
  // Said once, for someone who is not looking at the panel.
  const more = s && was.project === project && s.waiting.length > (was.s?.waiting.length ?? 0)
  if (more) useDoc.getState().say('Changed on the canvas and in its file. Choose in the Code tab.')
}

let following = false
/** Follows the files of the open project (desktop app only). */
export async function followLiveFiles() {
  if (!inTauri || following) return
  following = true
  await listen<string>('live-files', (e) => {
    if (e.payload === useDoc.getState().project?.id) void load(e.payload)
  })
}

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`

/** What changed, in the words of someone who does not write CSS. */
function what(c: FileChoice) {
  if (c.what === 'file') return 'File deleted'
  if (c.what === 'removed in the file') return 'Removed in the file, changed on the canvas'
  if (c.what === 'removed on the canvas') return 'Removed on the canvas, changed in the file'
  const s = c.what.replace(/^(attribute|material) /, '').replace(/-/g, ' ')
  return s.charAt(0).toUpperCase() + s.slice(1)
}

function Value({ from, value, onPick, busy }: { from: string; value: string; onPick: () => void; busy: boolean }) {
  return (
    <button
      type="button"
      disabled={busy}
      onClick={onPick}
      aria-label={`Use the ${from.toLowerCase()} version: ${value || 'none'}`}
      title={value}
      className="min-w-0 rounded-control bg-[var(--hover)] px-2.5 py-1.5 text-left outline-none transition-colors motion hover:bg-[var(--active)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)] disabled:opacity-50"
    >
      <span className="block text-[11px] leading-[15px] text-ink-2">{from}</span>
      <span className="line-clamp-2 break-words text-[12px] leading-[16px] text-ink">{value || 'None'}</span>
    </button>
  )
}

export function LiveFiles({ project, onChange }: { project: string; onChange: () => void }) {
  const s = useLive((l) => (l.project === project ? l.s : null))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    void load(project)
  }, [project])

  const run = async (f: () => Promise<LiveStatus>) => {
    setBusy(true)
    setError(null)
    try {
      useLive.setState({ project, s: await f() })
    } catch (e) {
      setError(String(e))
    }
    onChange()
    setBusy(false)
  }
  const choose = (n: number | null, file: boolean) => run(() => commands.liveFilesChoose(project, n, file))
  const waiting = s?.waiting ?? []
  return (
    <div className="space-y-3" data-live-files={s?.on ? 'on' : 'off'}>
      <SwitchRow
        label="Edit as files"
        hint={
          s?.on
            ? 'Saving a file changes the canvas, and the other way round.'
            : 'Change frames in any editor. Turning this on writes the canvas to the files.'
        }
        checked={!!s?.on}
        disabled={busy || !s}
        onChange={(on) => void run(() => commands.liveFilesSet(project, on))}
      />
      {s?.on && waiting.length === 0 && s.last && (
        <button
          type="button"
          onClick={() => s.last && void reveal(s.last.page, s.last.frame)}
          className="flex w-full items-center gap-1.5 rounded-control text-left text-[12px] text-ink-2 outline-none transition-colors motion hover:text-ink focus-visible:shadow-[0_0_0_1px_var(--selection)]"
        >
          <I.check size={13} className="shrink-0 text-ink-3" />
          <span className="truncate">
            {s.last.name}: {count(s.last.changes, 'change', 'changes')} from its file
          </span>
        </button>
      )}
      {waiting.length > 0 && (
        <div className="space-y-3" data-file-choices>
          <p className="t-secondary text-ink-2">
            {count(waiting.length, 'thing', 'things')} changed on both sides. Pick what to keep.
          </p>
          <ul className="space-y-3">
            {waiting.slice(0, 6).map((c) => (
              <li key={c.n} className="space-y-1.5">
                <button
                  type="button"
                  onClick={() => void reveal(c.page, c.frame, c.node)}
                  className="flex w-full items-baseline gap-1.5 rounded-control text-left text-[12px] outline-none hover:underline focus-visible:shadow-[0_0_0_1px_var(--selection)]"
                >
                  <span className="min-w-0 truncate font-medium text-ink">{c.layer}</span>
                  <span className="max-w-[60%] shrink-0 truncate text-ink-2">{what(c)}</span>
                </button>
                <div className="grid grid-cols-2 gap-1.5">
                  <Value
                    from="Canvas"
                    value={c.what === 'file' ? 'Keep the frame' : c.canvas}
                    busy={busy}
                    onPick={() => void choose(c.n, false)}
                  />
                  <Value
                    from="File"
                    value={c.what === 'file' ? 'Delete the frame' : c.file}
                    busy={busy}
                    onPick={() => void choose(c.n, true)}
                  />
                </div>
              </li>
            ))}
          </ul>
          {waiting.length > 1 && (
            <div className="-ml-2.5 flex flex-wrap items-center">
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => void choose(null, false)}>
                Keep canvas for all {waiting.length}
              </Button>
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => void choose(null, true)}>
                Use files for all
              </Button>
            </div>
          )}
        </div>
      )}
      {s?.problems.map((p) => (
        <p key={p.file} className="t-secondary break-words text-ink-2" role="status">
          <span className="font-mono text-[11px] text-ink">{p.file}</span> {p.detail}.
        </p>
      ))}
      {error && (
        <p role="alert" className="t-secondary text-danger">
          {error}
        </p>
      )}
    </div>
  )
}

/** Whether the files follow by themselves, so nothing needs saving. */
export const useLiveOn = (project: string) => useLive((l) => l.project === project && !!l.s?.on)
