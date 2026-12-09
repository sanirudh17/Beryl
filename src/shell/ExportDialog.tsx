// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The Export dialog (step 13, D-173): what to export (frames on this page), as what (pictures,
 * vector, code, or one file to share), and where. The preview is the first chosen frame drawn
 * by the same render window the export uses. After an export the dialog says where the files
 * went and, for vector formats, which layers had to become pictures and why.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { type CSSProperties, useEffect, useMemo, useState } from 'react'
import { create } from 'zustand'
import { commands, type ExportResult, type Format } from '../bindings'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, Check, cx, Segmented, SwitchRow } from '../ui/kit'

type Kind = 'picture' | 'vector' | 'code' | 'share'

const FORMATS: Record<Kind, { id: Format; name: string; hint: string }[]> = {
  picture: [
    { id: 'png', name: 'PNG', hint: 'Lossless, keeps transparency' },
    { id: 'jpg', name: 'JPG', hint: 'Small photos, no transparency' },
    { id: 'webp', name: 'WebP', hint: 'Lossless and smaller than PNG' },
    { id: 'avif', name: 'AVIF', hint: 'The smallest files, current browsers' },
  ],
  vector: [
    { id: 'svg', name: 'SVG', hint: 'Shapes and live text, one file per frame' },
    { id: 'pdf', name: 'PDF', hint: 'Vector pages; text stays selectable' },
  ],
  code: [
    { id: 'html', name: 'HTML', hint: 'A standalone page, fonts inline, glass with a fallback' },
    { id: 'tailwind', name: 'React + Tailwind', hint: 'A component with Tailwind v4 classes' },
    { id: 'jsx', name: 'React', hint: 'A component with inline styles' },
    { id: 'storybook', name: 'Storybook', hint: 'Stories for the frame and its components' },
  ],
  share: [
    { id: 'share', name: 'One HTML file', hint: 'Frames, states and prototype links, offline' },
    { id: 'pptx', name: 'PowerPoint', hint: 'A slide per frame with editable text' },
    // .fig joins this list with the Figma encoder (BUILD §14 step 13, Figma milestone).
  ],
}

const KIND_OF = Object.fromEntries(
  (Object.entries(FORMATS) as [Kind, { id: Format }[]][]).flatMap(([k, list]) => list.map((f) => [f.id, k])),
) as Record<Format, Kind>

export const useExportDialog = create<{ open: boolean; kind: Kind; show: (kind?: Kind) => void; close: () => void }>(
  (set) => ({
    open: false,
    kind: 'picture',
    show: (kind) => set((s) => ({ open: true, kind: kind ?? s.kind })),
    close: () => set({ open: false }),
  }),
)

const SCALES = ['1', '2', '3', 'custom'] as const
type Scale = (typeof SCALES)[number]

/** Top-level frames on the page, top to bottom, left to right. */
function usePageFrames() {
  const nodes = useDoc((s) => s.nodes)
  const children = useDoc((s) => s.children)
  return useMemo(
    () =>
      (children.get('') ?? [])
        .map((id) => nodes.get(id))
        .filter((n): n is NonNullable<typeof n> => n?.kind === 'frame' && !n.hidden)
        .sort((a, b) => (a.frame?.y ?? 0) - (b.frame?.y ?? 0) || (a.frame?.x ?? 0) - (b.frame?.x ?? 0))
        .map((n) => ({ id: n.id, name: n.name ?? 'Frame', w: n.frame?.w ?? 0, h: n.frame?.h ?? 0 })),
    [nodes, children],
  )
}

/** The frames the selection touches; none selected means every frame. */
function selectedFrames(all: { id: string }[]): string[] {
  const { nodes } = useDoc.getState()
  const out = new Set<string>()
  for (const id of useSel.getState().ids) {
    const n = nodes.get(id)
    if (!n) continue
    out.add(n.kind === 'frame' && !n.parent ? n.id : (n.root ?? n.id))
  }
  const ids = all.map((f) => f.id).filter((id) => out.has(id))
  return ids.length ? ids : all.map((f) => f.id)
}

function Preview({ frame }: { frame: { id: string; name: string; w: number; h: number } | undefined }) {
  const [url, setUrl] = useState<string | null>(null)
  const [failed, setFailed] = useState(false)
  // The last picture stays until the next is ready, so moving down the list never flashes.
  useEffect(
    () => () =>
      setUrl((u) => {
        if (u) URL.revokeObjectURL(u)
        return null
      }),
    [],
  )
  useEffect(() => {
    setFailed(false)
    if (!frame || !inTauri) return setUrl(null)
    const { project, pageId } = useDoc.getState()
    if (!project || !pageId) return
    let gone = false
    // Sharp at 2× device pixels inside a 280 px wide well.
    const scale = Math.min(2, Math.max(0.1, (280 * 2) / Math.max(1, frame.w)))
    const t = window.setTimeout(() => {
      commands.exportPreview(project.id, pageId, frame.id, scale).then(
        (png) => {
          if (gone) return
          const made = URL.createObjectURL(new Blob([new Uint8Array(png)], { type: 'image/png' }))
          setUrl((old) => {
            if (old) URL.revokeObjectURL(old)
            return made
          })
        },
        () => !gone && setFailed(true),
      )
    }, 90)
    return () => {
      gone = true
      clearTimeout(t)
    }
  }, [frame])
  return (
    <div className="export-well relative flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-[12px] p-5">
      {url ? (
        <img
          src={url}
          alt={frame ? `Preview of ${frame.name}` : ''}
          className="max-h-full max-w-full rounded-[3px] object-contain shadow-[0_0_0_1px_var(--hairline),0_8px_24px_rgb(0_0_0/0.08)]"
        />
      ) : (
        <div className="grid h-full w-full place-items-center">
          <p className="t-secondary text-ink-3">
            {!frame ? 'Choose a frame' : failed ? 'No preview' : inTauri ? 'Drawing…' : 'Preview in the desktop app'}
          </p>
        </div>
      )}
    </div>
  )
}

function fileWord(n: number) {
  return n === 1 ? '1 file' : `${n} files`
}

export function ExportDialog() {
  const { open, kind } = useExportDialog()
  const frames = usePageFrames()
  const [format, setFormat] = useState<Format>('png')
  const [chosen, setChosen] = useState<string[]>([])
  const [scale, setScale] = useState<Scale>('2')
  const [width, setWidth] = useState('')
  const [quality, setQuality] = useState(90)
  const [combine, setCombine] = useState(true)
  const [whole, setWhole] = useState<'page' | 'project'>('page')
  const [busy, setBusy] = useState(false)
  const [done, setDone] = useState<ExportResult | null>(null)
  const [error, setError] = useState<string | null>(null)
  // The row under the pointer or the keyboard previews; otherwise the first chosen frame.
  const [peek, setPeek] = useState<string | null>(null)

  // Opening picks up the selection and the kind the menu asked for (frames are read once, then).
  // biome-ignore lint/correctness/useExhaustiveDependencies: on open only
  useEffect(() => {
    if (!open) return
    setChosen(selectedFrames(frames))
    setDone(null)
    setError(null)
    setFormat((f) => (KIND_OF[f] === kind ? f : (FORMATS[kind][0]?.id ?? 'png')))
    // frames is read once on open; the list below follows later changes.
  }, [open, kind])

  const k = KIND_OF[format]
  const isPicture = k === 'picture'
  const list = frames.filter((f) => chosen.includes(f.id))
  const first = list[0]
  const s = scale === 'custom' ? (Number(width) > 0 && first ? Number(width) / first.w : 0) : Number(scale)
  const oneFile = format === 'share' || format === 'pptx' || format === 'fig' || (format === 'pdf' && combine)
  const count = oneFile ? 1 : list.length
  const needFrames = !(format === 'share' && whole === 'project')
  const canExport = inTauri && !busy && (!needFrames || list.length > 0) && (scale !== 'custom' || !isPicture || s > 0)

  // One frame: its exact output size. Several: how many files, at what size.
  const summary = isPicture
    ? first
      ? list.length === 1
        ? `${Math.round(first.w * s)} × ${Math.round(first.h * s)} px`
        : `${fileWord(count)} · ${scale === 'custom' ? `${Number(width) || 0} px wide` : `${scale}×`}`
      : ''
    : needFrames
      ? `${list.length} ${list.length === 1 ? 'frame' : 'frames'} · ${fileWord(count)}`
      : 'Every page · 1 file'

  const run = async () => {
    const { project, pageId } = useDoc.getState()
    if (!project || !pageId) return
    setBusy(true)
    setError(null)
    setDone(null)
    try {
      const r = await commands.exportFrames({
        project: project.id,
        page: pageId,
        frames: needFrames ? list.map((f) => f.id) : [],
        format,
        scale: isPicture && scale !== 'custom' ? Number(scale) : null,
        width: isPicture && scale === 'custom' ? Number(width) : null,
        quality: format === 'jpg' || format === 'webp' || format === 'avif' ? quality : null,
        combine: format === 'pdf' ? combine : null,
        wholeProject: format === 'share' ? whole === 'project' : null,
        dest: null,
      })
      if (!r.cancelled) setDone(r)
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const allOn = list.length === frames.length && frames.length > 0
  const someOn = list.length > 0 && !allOn
  const rasterized = done?.report?.rasterized ?? []

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && useExportDialog.getState().close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content
          data-export-dialog
          aria-describedby={undefined}
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 flex h-[min(600px,calc(100vh-64px))] w-[min(800px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-dialog text-ink outline-none"
        >
          <div className="flex items-center justify-between gap-3 px-5 pt-4 pb-3">
            <Dialog.Title className="t-dialog-title">Export</Dialog.Title>
            <Dialog.Close asChild>
              <Button variant="ghost" size="sm" icon={I.close} aria-label="Close" />
            </Dialog.Close>
          </div>
          <div className="flex min-h-0 flex-1 gap-5 px-5">
            {/* What is exported: the preview, then the frames. */}
            <div className="flex min-h-0 w-[300px] shrink-0 flex-col gap-3">
              <Preview frame={frames.find((f) => f.id === peek) ?? first} />
              {needFrames ? (
                <div className="flex max-h-[180px] min-h-0 flex-col">
                  <div className="flex h-7 items-center gap-2.5 px-2">
                    <Check
                      label="All frames"
                      checked={allOn}
                      indeterminate={someOn}
                      onChange={() => setChosen(allOn ? [] : frames.map((f) => f.id))}
                    />
                    <span className="t-label flex-1 text-ink-2">Frames</span>
                    <span className="t-secondary font-mono text-ink-3 tabular-nums">
                      {list.length}/{frames.length}
                    </span>
                  </div>
                  <ul
                    className="min-h-0 overflow-y-auto"
                    aria-label="Frames to export"
                    onPointerLeave={() => setPeek(null)}
                    onBlur={(e) => !e.currentTarget.contains(e.relatedTarget as Node) && setPeek(null)}
                  >
                    {frames.map((f) => {
                      const on = chosen.includes(f.id)
                      const toggle = () =>
                        setChosen((c) =>
                          on
                            ? c.filter((x) => x !== f.id)
                            : frames.map((x) => x.id).filter((x) => x === f.id || c.includes(x)),
                        )
                      return (
                        // biome-ignore lint/a11y/useKeyWithClickEvents: the checkbox inside is the keyboard target
                        <li
                          key={f.id}
                          onClick={(e) => !(e.target as HTMLElement).closest('button') && toggle()}
                          onPointerEnter={() => setPeek(f.id)}
                          onFocus={() => setPeek(f.id)}
                          className="flex h-7 cursor-pointer items-center gap-2.5 rounded-[7px] px-2 hover:bg-[var(--hover)]"
                        >
                          <Check label={f.name} checked={on} onChange={toggle} />
                          <span className="t-body min-w-0 flex-1 truncate">{f.name}</span>
                          <span className="t-secondary shrink-0 font-mono text-ink-3 tabular-nums">
                            {Math.round(f.w)}×{Math.round(f.h)}
                          </span>
                        </li>
                      )
                    })}
                  </ul>
                </div>
              ) : (
                <p className="t-secondary px-2 text-ink-2">Every frame on every page goes into the file.</p>
              )}
            </div>

            {/* As what. */}
            <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-4 overflow-y-auto pb-1">
              <Segmented<Kind>
                label="Kind of export"
                stretch
                value={k}
                onChange={(v) => setFormat(FORMATS[v][0]?.id ?? 'png')}
                options={[
                  { value: 'picture', label: 'Picture' },
                  { value: 'vector', label: 'Vector' },
                  { value: 'code', label: 'Code' },
                  { value: 'share', label: 'Share' },
                ]}
              />
              <div role="radiogroup" aria-label="Format" className="flex flex-col gap-0.5">
                {FORMATS[k].map((f) => {
                  const on = f.id === format
                  return (
                    // biome-ignore lint/a11y/useSemanticElements: a styled radio row
                    <button
                      key={f.id}
                      type="button"
                      role="radio"
                      aria-checked={on}
                      aria-label={f.name}
                      aria-describedby={`export-hint-${f.id}`}
                      data-format={f.id}
                      onClick={() => setFormat(f.id)}
                      className={cx(
                        'flex min-h-10 items-center gap-3 rounded-[8px] px-3 py-1.5 text-left transition-colors motion',
                        on ? 'bg-[var(--surface-3)]' : 'hover:bg-[var(--hover)]',
                      )}
                    >
                      <span
                        aria-hidden
                        className={cx(
                          'grid size-[14px] shrink-0 place-items-center rounded-full transition-shadow motion',
                          on
                            ? 'shadow-[inset_0_0_0_4.5px_var(--accent)]'
                            : 'shadow-[inset_0_0_0_1px_var(--check-ring)]',
                        )}
                      />
                      <span className="min-w-0 flex-1">
                        <span className="t-body block font-medium text-ink">{f.name}</span>
                        <span id={`export-hint-${f.id}`} className="t-secondary block truncate text-ink-3">
                          {f.hint}
                        </span>
                      </span>
                    </button>
                  )
                })}
              </div>

              {isPicture && (
                <div className="space-y-3">
                  <div className="flex items-center gap-3">
                    <span className="t-label w-14 shrink-0 text-ink-2">Size</span>
                    <Segmented<Scale>
                      label="Scale"
                      size="sm"
                      value={scale}
                      onChange={setScale}
                      options={SCALES.map((v) => ({ value: v, label: v === 'custom' ? 'Width' : `${v}×` }))}
                    />
                    {scale === 'custom' && (
                      <label className="flex h-7 w-[104px] items-center rounded-control bg-surface-2 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
                        <input
                          aria-label="Width in pixels"
                          inputMode="numeric"
                          value={width}
                          placeholder={first ? String(Math.round(first.w * 2)) : '2880'}
                          onChange={(e) => setWidth(e.currentTarget.value.replace(/[^\d]/g, '').slice(0, 5))}
                          className="h-full min-w-0 flex-1 bg-transparent pl-2 font-mono text-[12px] text-ink tabular-nums outline-none"
                        />
                        <span className="t-secondary pr-2 text-ink-3">px</span>
                      </label>
                    )}
                  </div>
                  {format !== 'png' && (
                    <div className="flex items-center gap-3">
                      <span className="t-label w-14 shrink-0 text-ink-2">Quality</span>
                      <input
                        type="range"
                        min={40}
                        max={100}
                        value={quality}
                        aria-label="Quality"
                        onChange={(e) => setQuality(Number(e.currentTarget.value))}
                        className="range flex-1"
                        style={{ '--v': `${((quality - 40) / 60) * 100}%` } as CSSProperties}
                      />
                      <span className="w-8 text-right font-mono text-[12px] text-ink-2 tabular-nums">{quality}</span>
                    </div>
                  )}
                </div>
              )}
              {format === 'pdf' && (
                <SwitchRow
                  label="One file"
                  hint="A page per frame, each at its frame's size. Off: a PDF per frame."
                  checked={combine}
                  onChange={setCombine}
                />
              )}
              {format === 'share' && (
                <div className="flex items-center gap-3">
                  <span className="t-label w-14 shrink-0 text-ink-2">Include</span>
                  <Segmented<'page' | 'project'>
                    label="Include"
                    size="sm"
                    value={whole}
                    onChange={setWhole}
                    options={[
                      { value: 'page', label: 'This page' },
                      { value: 'project', label: 'Every page' },
                    ]}
                  />
                </div>
              )}

              {(done || error) && (
                <div
                  role="status"
                  data-export-result
                  className={cx('rounded-[10px] px-3 py-2.5', error ? 'bg-[var(--danger-subtle)]' : 'bg-surface-2')}
                >
                  {error ? (
                    <p className="t-secondary text-danger">{error}</p>
                  ) : (
                    done && (
                      <>
                        <div className="flex items-center gap-2">
                          <I.check size={14} className="shrink-0 text-success" />
                          <p className="t-body min-w-0 flex-1 truncate" title={done.files.join('\n')}>
                            Saved{' '}
                            {done.files.length === 1
                              ? (done.files[0]?.split(/[\\/]/).pop() ?? '')
                              : fileWord(done.files.length)}
                          </p>
                          {done.files[0] && (
                            <Button
                              size="sm"
                              variant="ghost"
                              onClick={() => void commands.exportReveal(done.files[0] ?? '')}
                            >
                              Show in folder
                            </Button>
                          )}
                        </div>
                        {done.report && (
                          <p className="t-secondary mt-1 text-ink-2">
                            {done.report.vector} layers as vector
                            {rasterized.length > 0 ? `, ${rasterized.length} as pictures` : ', none as pictures'}
                            {done.report.truncated ? ' · very large frame, partly read' : ''}
                          </p>
                        )}
                        {rasterized.length > 0 && (
                          <ul className="mt-1.5 max-h-[96px] space-y-0.5 overflow-y-auto">
                            {rasterized.map((r, i) => (
                              <li
                                // biome-ignore lint/suspicious/noArrayIndexKey: a fixed list from one export
                                key={i}
                                className="t-secondary flex gap-2 text-ink-3"
                              >
                                <span className="min-w-0 flex-1 truncate text-ink-2">{r.name ?? r.id ?? 'Layer'}</span>
                                <span className="shrink-0">{r.why}</span>
                              </li>
                            ))}
                          </ul>
                        )}
                      </>
                    )
                  )}
                </div>
              )}
            </div>
          </div>
          <div className="mt-4 flex items-center gap-3 border-t border-[var(--hairline)] px-5 py-3">
            <p className="t-secondary min-w-0 flex-1 truncate text-ink-3 tabular-nums" data-export-summary>
              {inTauri ? summary : 'Export needs the desktop app'}
            </p>
            <Dialog.Close asChild>
              <Button size="sm" variant="ghost">
                {done ? 'Done' : 'Cancel'}
              </Button>
            </Dialog.Close>
            <Button size="sm" variant="ink" disabled={!canExport} onClick={() => void run()}>
              {busy ? 'Exporting…' : count > 1 ? `Export ${count} files` : 'Export'}
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
