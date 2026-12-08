// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Tastes in the Design system panel (D-159): extract one from a picture, a video, a website or a
 * frame; choose the project's taste; apply one to frames; open or rebuild a board; DESIGN.md.
 */

import * as Popover from '@radix-ui/react-popover'
import { useRef, useState } from 'react'
import { useSel } from '../canvas/selection'
import { changeDesign } from '../design/system'
import { type Taste, tasteApi } from '../design/taste'
import { useDoc } from '../doc/store'
import { inTauri, useSettings } from '../state/settings'
import { I } from '../ui/icons'
import { Button, cx, IconButton } from '../ui/kit'
import { Section } from './fields'

const inputCls =
  'h-7 w-full min-w-0 rounded-control bg-surface-2 px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none placeholder:text-ink-3 focus:shadow-[inset_0_0_0_1px_var(--selection)]'

const errorText = (e: unknown) => String(e instanceof Error ? e.message : e)

const KIND: Record<Taste['source']['kind'], string> = {
  image: 'Picture',
  url: 'Website',
  video: 'Video',
  frame: 'Frame',
}

/** The frames in the selection (a layer counts as its frame). */
function selectedFrames(): string[] {
  const { nodes } = useDoc.getState()
  const out = new Set<string>()
  for (const id of useSel.getState().ids) {
    const n = nodes.get(id)
    if (!n) continue
    const f = n.frame ? n.id : n.root
    if (f) out.add(f)
  }
  return [...out]
}

export function TastesSection({ project, tastes }: { project: string; tastes: Taste[] }) {
  const [busy, setBusy] = useState<string | null>(null)
  const [note, setNote] = useState<{ text: string; error?: boolean } | null>(null)
  const [site, setSite] = useState(false)
  const [open, setOpen] = useState<string | null>(null)
  const [menu, setMenu] = useState(false)
  const picture = useRef<HTMLInputElement>(null)
  const video = useRef<HTMLInputElement>(null)

  const run = async (what: string, f: () => Promise<Taste | undefined>) => {
    setBusy(what)
    setNote(null)
    try {
      const t = await changeDesign(project, f)
      if (t) {
        setOpen(t.id)
        setNote({
          text: t.board
            ? `“${t.name}” is ready: its board is on the page “Taste · ${t.name}”.`
            : `“${t.name}” is ready.`,
        })
      }
    } catch (e) {
      setNote({ text: errorText(e), error: true })
    } finally {
      setBusy(null)
    }
  }
  const pick = (input: HTMLInputElement | null, kind: 'picture' | 'video') => {
    const file = input?.files?.[0]
    if (!input || !file) return
    input.value = ''
    void run(kind === 'picture' ? 'Measuring the picture…' : 'Sampling the video…', () =>
      kind === 'picture' ? tasteApi.extractPicture(project, file) : tasteApi.extractVideo(project, file),
    )
  }
  const fromFrame = () => {
    const [frame] = selectedFrames()
    if (!frame) {
      setNote({ text: 'Select a frame first.', error: true })
      return
    }
    void run('Measuring the frame…', () => tasteApi.extractFrame(project, frame))
  }

  const item = (label: string, icon: keyof typeof I, onSelect: () => void, disabled = false) => {
    const Icon = I[icon]
    return (
      <button
        type="button"
        role="menuitem"
        disabled={disabled}
        onClick={() => {
          setMenu(false)
          onSelect()
        }}
        className="flex h-8 w-full items-center gap-2 rounded-control px-2 text-left text-[12.5px] text-ink outline-none hover:bg-[var(--hover)] focus-visible:bg-[var(--hover)] disabled:opacity-45"
      >
        <Icon size={14} className="text-ink-3" />
        {label}
      </button>
    )
  }

  return (
    <Section
      title="Tastes"
      count={tastes.length}
      action={
        <Popover.Root open={menu} onOpenChange={setMenu}>
          <Popover.Trigger asChild>
            <IconButton icon={I.plus} label="Extract a taste" iconSize={14} className="-my-1 size-6!" />
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Content
              align="end"
              sideOffset={6}
              role="menu"
              aria-label="Extract a taste from"
              className="island z-50 w-[220px] p-1"
            >
              <p className="t-label px-2 pt-1 pb-1.5 text-ink-3">Extract a taste from</p>
              {item('A picture…', 'image', () => picture.current?.click())}
              {item('A video…', 'video', () => video.current?.click(), !inTauri)}
              {item('A website…', 'web', () => setSite(true), !inTauri)}
              {item('The selected frame', 'frame', fromFrame, !inTauri)}
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
      }
    >
      <input
        ref={picture}
        type="file"
        accept="image/png,image/jpeg,image/webp,image/gif,image/avif"
        hidden
        aria-label="Picture for a taste"
        onChange={(e) => pick(e.currentTarget, 'picture')}
      />
      <input
        ref={video}
        type="file"
        accept="video/*"
        hidden
        aria-label="Video for a taste"
        onChange={(e) => pick(e.currentTarget, 'video')}
      />
      <div className="flex flex-col gap-2" data-tastes>
        {site && <SiteForm project={project} busy={!!busy} onDone={() => setSite(false)} run={run} />}
        {busy && (
          <p className="flex items-center gap-2 text-[12px] text-ink-2" aria-live="polite">
            <I.spinner size={13} className="animate-spin text-ink-3" />
            {busy}
          </p>
        )}
        {note && (
          <p
            className={cx('text-[11.5px] leading-[16px]', note.error ? 'text-danger' : 'text-ink-3')}
            role={note.error ? 'alert' : 'status'}
          >
            {note.text}
          </p>
        )}
        {tastes.length === 0 && !busy && !site && (
          <p className="text-[12px] leading-[18px] text-ink-3">
            Measure a picture, a video, a website or a frame. Beryl writes its palette, type and rules down, draws a
            board, and agents design in it.
          </p>
        )}
        {tastes.map((t) => (
          <TasteRow
            key={t.id}
            project={project}
            taste={t}
            open={open === t.id}
            onToggle={() => setOpen(open === t.id ? null : t.id)}
            onNote={setNote}
          />
        ))}
        {inTauri && tastes.length > 0 && (
          <Button
            size="sm"
            variant="ghost"
            icon={I.code}
            className="w-full"
            onClick={() =>
              void tasteApi.exportDesignMd(project).then(
                (r) => setNote({ text: `Wrote ${r.path}` }),
                (e) => setNote({ text: errorText(e), error: true }),
              )
            }
          >
            Export DESIGN.md
          </Button>
        )}
      </div>
    </Section>
  )
}

function SiteForm({
  project,
  busy,
  onDone,
  run,
}: {
  project: string
  busy: boolean
  onDone: () => void
  run: (what: string, f: () => Promise<Taste | undefined>) => Promise<void>
}) {
  const [url, setUrl] = useState('')
  const always = useSettings((s) => s.settings.measureSites)
  const update = useSettings((s) => s.update)
  const [remember, setRemember] = useState(false)
  return (
    <form
      data-site-form
      className="space-y-2 rounded-[10px] bg-surface-2 p-2.5 shadow-[inset_0_0_0_1px_var(--hairline)]"
      onSubmit={(e) => {
        e.preventDefault()
        if (!url.trim()) return
        if (remember && !always) update((s) => ({ ...s, measureSites: true }))
        void run('Measuring the website…', () => tasteApi.extractSite(project, url.trim(), true)).then(onDone)
      }}
    >
      <input
        className={inputCls}
        aria-label="Website address"
        placeholder="example.com"
        value={url}
        onChange={(e) => setUrl(e.target.value)}
      />
      <p className="text-[11px] leading-[15px] text-ink-3">
        Beryl opens the site in a hidden window and reads what it renders: colours, type, borders, motion. It keeps no
        images or fonts from it.
      </p>
      {!always && (
        <label className="flex items-center gap-2 text-[11.5px] text-ink-2">
          <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
          Always allow, and let agents measure sites
        </label>
      )}
      <div className="flex justify-end gap-1.5">
        <Button size="sm" variant="ghost" type="button" onClick={onDone}>
          Cancel
        </Button>
        <Button size="sm" variant="accent" type="submit" disabled={busy || !url.trim()}>
          Measure
        </Button>
      </div>
    </form>
  )
}

function TasteRow({
  project,
  taste: t,
  open,
  onToggle,
  onNote,
}: {
  project: string
  taste: Taste
  open: boolean
  onToggle: () => void
  onNote: (n: { text: string; error?: boolean } | null) => void
}) {
  const fail = (e: unknown) => onNote({ text: errorText(e), error: true })
  const bands = t.palette.slice(0, 6)
  return (
    <div
      data-taste={t.name}
      className={cx('rounded-[10px] shadow-[inset_0_0_0_1px_var(--hairline)]', open && 'bg-surface-2')}
    >
      <div className="flex items-center gap-2 p-1.5">
        <button
          type="button"
          aria-pressed={t.active}
          title={t.active ? 'Agents design in this taste' : 'Make it the project’s taste'}
          aria-label={`Use ${t.name} as the project’s taste`}
          onClick={() =>
            void changeDesign(project, () => tasteApi.activate(project, t.active ? null : t.id)).catch(fail)
          }
          className={cx(
            'flex size-5 shrink-0 items-center justify-center rounded-full shadow-[inset_0_0_0_1.5px_var(--border)] transition-colors motion',
            t.active && 'bg-accent shadow-none',
          )}
        >
          {t.active && <I.check size={11} className="text-white" />}
        </button>
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={open}
          className="flex min-w-0 flex-1 items-center gap-2 text-left outline-none"
        >
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[12.5px] font-medium text-ink">{t.name}</span>
            <span className="block truncate text-[11px] text-ink-3">
              {KIND[t.source.kind]}
              {t.source.label ? ` · ${t.source.label}` : ''}
            </span>
          </span>
          <span
            className="flex h-4 w-14 shrink-0 overflow-hidden rounded-[4px] shadow-[inset_0_0_0_1px_var(--hairline)]"
            aria-hidden
          >
            {bands.map((s) => (
              <span key={s.hex} style={{ flex: `${Math.max(s.share ?? 0, 4)} 1 0`, background: s.hex }} />
            ))}
          </span>
        </button>
      </div>
      {open && (
        <div className="space-y-2 px-2.5 pb-2.5">
          {t.feels && <p className="text-[12px] leading-[17px] text-ink-2">{t.feels}</p>}
          <ol className="list-decimal space-y-1 pl-4 text-[11.5px] leading-[16px] text-ink-2" data-taste-rules>
            {t.rules.map((r) => (
              <li key={r}>{r}</li>
            ))}
          </ol>
          {t.avoid && <p className="text-[11.5px] leading-[16px] text-ink-3">Avoid: {t.avoid}</p>}
          {t.swaps.length > 0 && t.swaps[0] !== 'none' && (
            <p className="text-[11.5px] leading-[16px] text-ink-3">Swaps: {t.swaps.join('; ')}</p>
          )}
          <div className="flex flex-wrap gap-1.5 pt-0.5">
            {t.board && inTauri && (
              <Button
                size="sm"
                variant="ghost"
                icon={I.frame}
                onClick={() => void useDoc.getState().switchPage(t.board as string)}
              >
                Open board
              </Button>
            )}
            {inTauri && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void changeDesign(project, () => tasteApi.board(project, t.id)).catch(fail)}
              >
                Redraw board
              </Button>
            )}
            <IconButton
              icon={I.trash}
              label={`Remove ${t.name}`}
              iconSize={13}
              className="ml-auto size-7!"
              onClick={() => void changeDesign(project, () => tasteApi.remove(project, t.id)).catch(fail)}
            />
          </div>
        </div>
      )}
    </div>
  )
}
