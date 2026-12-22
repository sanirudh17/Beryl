// SPDX-License-Identifier: AGPL-3.0-only
/**
 * A draft beside its page (D-247): each changed frame with a slider or side by side, the layers it
 * changed, and, where the page changed too, which side to keep. Apply waits for those choices.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useEffect, useMemo, useState } from 'react'
import { useDoc } from '../doc/store'
import { Choice } from '../panels/fields'
import { Compare } from '../review/ReviewLayer'
import { I } from '../ui/icons'
import { Button, cx, IconButton, Segmented } from '../ui/kit'
import { applyDraft, type Comparison, compareDraft, discardDraft, draftAuthor, framePicture, useDrafts } from './store'

const GROUP: [string, string][] = [
  ['added', 'Added'],
  ['removed', 'Removed'],
  ['text', 'Text'],
  ['layout', 'Layout'],
  ['colour', 'Colour'],
  ['other', 'Other'],
]
type Side = 'page' | 'draft'
type Pics = { page: string | null; draft: string | null }

export function CompareDraft() {
  const id = useDrafts((s) => s.comparing)
  const project = useDoc((s) => s.project?.id ?? null)
  if (!id || !project) return null
  return <CompareDialog key={id} id={id} project={project} />
}

function CompareDialog({ id, project }: { id: string; project: string }) {
  const pages = useDoc((s) => s.pages)
  const [c, setC] = useState<Comparison | null>(null)
  const [frame, setFrame] = useState<string | null>(null)
  const [mode, setMode] = useState<'slider' | 'side'>('slider')
  const [pics, setPics] = useState<Pics | null>(null)
  const [picked, setPicked] = useState<Record<string, Side>>({})
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [sure, setSure] = useState(false)
  const close = () => useDrafts.getState().compare(null)

  useEffect(() => {
    void compareDraft(project, id).then(
      (r) => {
        setC(r)
        // A frame with a choice to make comes first.
        setFrame(r.conflicts[0]?.frame ?? r.frames[0]?.id ?? null)
      },
      (e) => setError(String(e instanceof Error ? e.message : e)),
    )
  }, [project, id])

  const f = c?.frames.find((x) => x.id === frame) ?? null
  useEffect(() => {
    if (!c || !f) return
    let gone = false
    const urls: string[] = []
    setPics(null)
    const take = async (page: string, box: { w: number | null } | null | undefined) => {
      const url = box ? await framePicture(project, page, f.id, box.w ?? 1440).catch(() => null) : null
      if (url?.startsWith('blob:')) urls.push(url)
      return url
    }
    void Promise.all([take(c.draft.of, f.page), take(c.draft.page, f.draft)]).then(([page, draft]) => {
      if (!gone) setPics({ page, draft })
    })
    return () => {
      gone = true
      for (const u of urls) URL.revokeObjectURL(u)
    }
  }, [c, f, project])

  const name = pages.find((p) => p.id === c?.draft.of)?.name ?? 'Page'
  const open = c?.conflicts.filter((x) => !picked[x.id]) ?? []
  const groups = useMemo(
    () =>
      GROUP.map(([g, label]) => ({
        label,
        list: (c?.changes ?? []).filter(
          // A layer with a choice to make is listed above.
          (x) => x.frame === frame && !c?.conflicts.some((y) => y.id === x.id) && String(x.group).toLowerCase() === g,
        ),
      })).filter((g) => g.list.length),
    [c, frame],
  )
  const all = (side: Side) => setPicked(Object.fromEntries((c?.conflicts ?? []).map((x) => [x.id, side])))
  const apply = async () => {
    if (!c) return
    setBusy(true)
    const side = (s: Side) => c.conflicts.filter((x) => picked[x.id] === s).map((x) => x.id)
    await applyDraft(project, c.draft, side('draft'), side('page'))
    setBusy(false)
  }

  return (
    <Dialog.Root open onOpenChange={(o) => !o && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/25" />
        <Dialog.Content
          data-compare-draft
          className="fixed inset-8 z-[71] flex flex-col overflow-hidden rounded-[14px] bg-surface text-ink shadow-[0_0_0_1px_var(--hairline),0_24px_64px_rgb(0_0_0/0.25)] outline-none"
        >
          <div className="flex h-13 shrink-0 items-center gap-3 border-b border-[var(--hairline)] pr-2.5 pl-5">
            <Dialog.Title className="shrink-0 text-[14px] font-semibold">Draft of {name}</Dialog.Title>
            <Dialog.Description className="min-w-0 truncate text-[12px] text-ink-3">
              {c ? [draftAuthor(c.draft), c.draft.note].filter(Boolean).join(' · ') : ''}
            </Dialog.Description>
            <span className="flex-1" />
            {(c?.frames.length ?? 0) > 1 && (
              <div className="w-52">
                <Choice
                  label="Frame"
                  value={frame}
                  options={(c?.frames ?? []).map((x) => ({ value: x.id, label: x.name, hint: String(x.changes) }))}
                  onChange={setFrame}
                />
              </div>
            )}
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
              ) : c && !c.changes.length ? (
                <p className="text-[12.5px] text-ink-3">This draft changes nothing yet.</p>
              ) : (
                <Pictures pics={pics} mode={mode} />
              )}
            </div>
            <aside aria-label="Changes" className="flex w-[320px] shrink-0 flex-col border-l border-[var(--hairline)]">
              <div className="min-h-0 flex-1 overflow-auto px-3 py-4">
                {!!c?.conflicts.length && (
                  <section className="mb-6" data-conflicts>
                    <div className="mb-1 flex h-7 items-center px-2">
                      <h3 className="t-label text-ink">Changed on both</h3>
                      <span className="flex-1" />
                      {c.conflicts.length > 1 && (
                        <>
                          <Button size="sm" variant="ghost" className="h-6 px-1.5" onClick={() => all('page')}>
                            All page
                          </Button>
                          <Button size="sm" variant="ghost" className="h-6 px-1.5" onClick={() => all('draft')}>
                            All draft
                          </Button>
                        </>
                      )}
                    </div>
                    {c.conflicts.map((x) => (
                      <div
                        key={x.id}
                        data-conflict={x.id}
                        className="flex items-center gap-2 rounded-[8px] px-2 py-1.5 hover:bg-[var(--hover)]"
                      >
                        <button
                          type="button"
                          className="min-w-0 flex-1 text-left outline-none focus-visible:underline"
                          onClick={() => x.frame && setFrame(x.frame)}
                        >
                          <span className="block truncate text-[12.5px]">{x.name}</span>
                          <span className="block truncate text-[11px] text-ink-3">
                            {x.deletedIn ? `Deleted in the ${x.deletedIn}` : x.fields.join(', ')}
                          </span>
                        </button>
                        <Sides
                          name={x.name}
                          value={picked[x.id] ?? null}
                          onChange={(side) => setPicked((p) => ({ ...p, [x.id]: side }))}
                        />
                      </div>
                    ))}
                  </section>
                )}
                {groups.map((g) => (
                  <section key={g.label} className="mb-4">
                    <h3 className="t-label mb-1 px-2 text-ink">
                      {g.label} <span className="font-normal text-ink-3">{g.list.length}</span>
                    </h3>
                    {g.list.map((x) => (
                      <div key={x.id} className="px-2 py-1">
                        <span className="block truncate text-[12.5px] text-ink-2">{x.name}</span>
                      </div>
                    ))}
                  </section>
                ))}
              </div>
              <div className="flex h-13 shrink-0 items-center gap-2 border-t border-[var(--hairline)] px-3">
                <Button
                  size="sm"
                  variant="ghost"
                  className="text-danger"
                  disabled={!c || busy}
                  onClick={() => (sure && c ? void discardDraft(project, c.draft) : setSure(true))}
                  onBlur={() => setSure(false)}
                >
                  {sure ? 'Discard this draft?' : 'Discard'}
                </Button>
                <span className="flex-1" />
                <Button
                  size="sm"
                  variant="accent"
                  disabled={!c?.changes.length || open.length > 0 || busy}
                  onClick={() => void apply()}
                >
                  {open.length ? `Choose ${open.length} to apply` : 'Apply draft'}
                </Button>
              </div>
            </aside>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/** Which side of a conflict stays: neither is chosen for the user. */
function Sides({ name, value, onChange }: { name: string; value: Side | null; onChange: (s: Side) => void }) {
  return (
    <fieldset aria-label={`Keep for ${name}`} className="seg flex h-7 shrink-0 gap-0.5 p-[var(--seg-inset)]">
      {(['page', 'draft'] as const).map((s) => (
        <button
          key={s}
          type="button"
          aria-pressed={value === s}
          onClick={() => onChange(s)}
          className={cx(
            'rounded-[6px] px-2.5 text-[12px] font-medium transition-colors motion',
            value === s ? 'seg-thumb text-ink' : 'text-ink-2 hover:text-ink',
          )}
        >
          {s === 'page' ? 'Page' : 'Draft'}
        </button>
      ))}
    </fieldset>
  )
}

export function Pictures({
  pics,
  mode,
  names = ['Page', 'Draft'],
  missing = ['Not on the page: the draft adds it.', 'The draft removes it.'],
}: {
  pics: Pics | null
  mode: 'slider' | 'side'
  names?: [string, string]
  missing?: [string, string]
}) {
  if (!pics) return <div className="mx-auto h-[60%] max-w-[900px] rounded-[8px] bg-surface-3" aria-busy="true" />
  const { page, draft } = pics
  if (mode === 'slider' && page && draft)
    return (
      <div className="mx-auto max-w-[900px]">
        <div className="mb-2 flex justify-between text-[11.5px] text-ink-3">
          <span>{names[0]}</span>
          <span>{names[1]}</span>
        </div>
        <Compare before={page} after={draft} />
      </div>
    )
  const side = (label: string, url: string | null, missing: string) => (
    <figure className="min-w-0">
      <figcaption className="mb-2 text-[11.5px] text-ink-3">{label}</figcaption>
      {url ? (
        <img src={url} alt={label} className="w-full rounded-[8px] shadow-[0_0_0_1px_var(--hairline)]" />
      ) : (
        <p className="text-[12.5px] text-ink-3">{missing}</p>
      )}
    </figure>
  )
  return (
    <div className="grid grid-cols-2 gap-5">
      {side(names[0], page, missing[0])}
      {side(names[1], draft, missing[1])}
    </div>
  )
}
