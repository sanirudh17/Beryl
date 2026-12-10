// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The Export dialog (step 13, D-173). A stage on the left shows what will be written (the frame
 * as the export renders it, on a checkerboard when the format keeps transparency) with the file's
 * name and pixel size; a strip of frame thumbnails below picks what goes out. The column on the
 * right picks the kind and format, the options that format has, and where the files go. After
 * an export the column says where they went and, for vector formats, which layers had to become
 * pictures and why.
 */

import * as Dialog from '@radix-ui/react-dialog'
import * as Menu from '@radix-ui/react-dropdown-menu'
import { type CSSProperties, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { create } from 'zustand'
import { commands, type ExportResult, type Format } from '../bindings'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, Check, radioKeys, Segmented, SwitchRow } from '../ui/kit'

type Kind = 'picture' | 'vector' | 'code' | 'share'

const FORMATS: Record<Kind, { id: Format; name: string; hint: string; ext: string; about?: string[] }[]> = {
  picture: [
    {
      id: 'png',
      name: 'PNG',
      hint: 'Lossless, keeps transparency',
      ext: 'png',
      about: ['One .png a frame, exactly as the canvas draws it', 'Transparent wherever the frame draws nothing'],
    },
    {
      id: 'jpg',
      name: 'JPG',
      hint: 'Small photos, no transparency',
      ext: 'jpg',
      about: ['One .jpg a frame, compressed at the quality you set', 'Empty areas turn white: JPG has no transparency'],
    },
    {
      id: 'webp',
      name: 'WebP',
      hint: 'Lossless and smaller than PNG',
      ext: 'webp',
      about: ['One .webp a frame, a third smaller than PNG', 'Keeps transparency; opens in every current browser'],
    },
    {
      id: 'avif',
      name: 'AVIF',
      hint: 'The smallest files',
      ext: 'avif',
      about: ['One .avif a frame, about half the size of PNG', 'Keeps transparency; some older apps cannot open it'],
    },
  ],
  vector: [
    {
      id: 'svg',
      name: 'SVG',
      hint: 'Shapes and live text',
      ext: 'svg',
      about: [
        'One .svg a frame, as the browser drew it',
        'Boxes, gradients and shadows stay vector; text stays text',
        'Blur, glass and blend effects come in as pictures, listed after export',
      ],
    },
    {
      id: 'pdf',
      name: 'PDF',
      hint: 'Selectable text, a page a frame',
      ext: 'pdf',
      about: [
        'Each frame a page at its own size',
        'Text stays selectable, shapes stay vector',
        'Glass is painted in, so it prints as it looks',
      ],
    },
  ],
  code: [
    {
      id: 'html',
      name: 'HTML',
      hint: 'A standalone page, fonts inline',
      ext: 'html',
      about: [
        'One page a frame that opens offline',
        'Fonts and images inline; matches the canvas pixel for pixel',
        'Glass falls back to a solid surface where blur is missing',
      ],
    },
    {
      id: 'tailwind',
      name: 'Tailwind',
      hint: 'React with Tailwind v4 classes',
      ext: 'tsx',
      about: ['A React component a frame, styled with Tailwind v4 classes', 'Tokens become CSS variables'],
    },
    {
      id: 'jsx',
      name: 'React',
      hint: 'A component, inline styles',
      ext: 'tsx',
      about: ['A React component a frame, with inline styles', 'No build setup needed beyond React'],
    },
    {
      id: 'storybook',
      name: 'Storybook',
      hint: 'Stories for its components',
      ext: 'tsx',
      about: ['A story for each component in the frame', 'Variants become args'],
    },
    {
      id: 'tokens',
      name: 'Tokens',
      hint: 'W3C DTCG JSON with dark mode',
      ext: 'json',
      about: ['Every colour, size, radius and text style', 'Light and dark values, in the W3C format tools read'],
    },
  ],
  share: [
    {
      id: 'share',
      name: 'One HTML file',
      hint: 'States and links, offline',
      ext: 'html',
      about: ['A single file anyone can open, no Beryl needed', 'An overview, a viewer, states and prototype links'],
    },
    {
      id: 'pptx',
      name: 'PowerPoint',
      hint: 'A slide a frame, editable text',
      ext: 'pptx',
      about: ['A slide a frame, sized to fit', 'Text and shapes stay editable in PowerPoint and Keynote'],
    },
    {
      id: 'fig',
      name: 'Figma file',
      hint: 'Auto-layout, live text, fills',
      ext: 'fig',
      about: ['Opens in Figma with auto-layout, live text and fills', 'Images come across as image fills'],
    },
  ],
}

const KINDS: { value: Kind; label: string }[] = [
  { value: 'picture', label: 'Picture' },
  { value: 'vector', label: 'Vector' },
  { value: 'code', label: 'Code' },
  { value: 'share', label: 'Share' },
]

const KIND_OF = Object.fromEntries(
  (Object.entries(FORMATS) as [Kind, { id: Format }[]][]).flatMap(([k, list]) => list.map((f) => [f.id, k])),
) as Record<Format, Kind>

/** The extension Rust writes (export/mod.rs, Format::ext). */
const EXT: Partial<Record<Format, string>> = {
  tailwind: 'tailwind.tsx',
  storybook: 'stories.tsx',
  jsx: 'tsx',
  tokens: 'tokens.json',
}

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
type Dest = 'ask' | 'project'
type FrameInfo = { id: string; name: string; w: number; h: number }

/** Top-level frames on the page, top to bottom, left to right. */
function usePageFrames(): FrameInfo[] {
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

// ---------- pictures of frames: one render at a time, kept while the dialog is open ----------

const pictures = new Map<string, Promise<string>>()
let queue: Promise<unknown> = Promise.resolve()

/** A picture of `frame` about `px` wide, as an object URL (cached by frame, size and revision). */
function picture(frame: FrameInfo, px: number): Promise<string> {
  const { project, pageId, revs } = useDoc.getState()
  if (!project || !pageId || !inTauri) return Promise.reject(new Error('no preview'))
  const key = `${frame.id}:${px}:${frame.w}x${frame.h}:${revs.get(frame.id) ?? 0}`
  let p = pictures.get(key)
  if (!p) {
    const scale = Math.min(2, Math.max(0.05, (px * 2) / Math.max(1, frame.w)))
    p = queue
      .then(() => commands.exportPreview(project.id, pageId, frame.id, scale))
      .then((png) => URL.createObjectURL(new Blob([new Uint8Array(png)], { type: 'image/png' })))
    queue = p.catch(() => undefined)
    pictures.set(key, p)
    p.catch(() => pictures.delete(key))
  }
  return p
}

function forgetPictures() {
  for (const p of pictures.values())
    void p.then(
      (u) => URL.revokeObjectURL(u),
      () => undefined,
    )
  pictures.clear()
}

function usePicture(frame: FrameInfo | undefined, px: number, delay = 0) {
  const [state, setState] = useState<{ url: string | null; failed: boolean }>({ url: null, failed: false })
  useEffect(() => {
    if (!frame) return setState({ url: null, failed: false })
    let gone = false
    // The last picture stays until the next is ready, so moving along the strip never flashes.
    const t = window.setTimeout(() => {
      picture(frame, px).then(
        (url) => !gone && setState({ url, failed: false }),
        () => !gone && setState((s) => ({ url: s.url, failed: true })),
      )
    }, delay)
    return () => {
      gone = true
      clearTimeout(t)
    }
  }, [frame, px, delay])
  return state
}

// ---------- pieces ----------

/** Transparent formats show what is see-through; JPG flattens on white, as it will be written. */
function Stage({
  frame,
  format,
  fileName,
  size,
}: {
  frame: FrameInfo | undefined
  format: Format
  fileName: string
  size: string
}) {
  const { url, failed } = usePicture(frame, 560, 60)
  const ground =
    format === 'jpg' ? 'white' : format === 'png' || format === 'webp' || format === 'avif' ? 'checker' : 'plain'
  return (
    <div
      className="export-stage relative flex min-h-0 flex-1 flex-col overflow-hidden rounded-[12px]"
      data-ground={ground}
    >
      <div className="relative min-h-0 flex-1">
        {url ? (
          // A flex box of definite size, so a square or tall frame fits the stage instead of
          // overflowing it (max-height has nothing to resolve against in an auto grid row).
          <div className="absolute inset-6 flex items-center justify-center">
            <img
              src={url}
              alt={frame ? `Preview of ${frame.name}` : ''}
              className="export-shot max-h-full max-w-full object-contain"
            />
          </div>
        ) : (
          <p className="t-secondary absolute inset-0 grid place-items-center text-ink-3" aria-live="polite">
            {!frame ? 'Choose a frame below' : failed || !inTauri ? 'Preview in the desktop app' : 'Drawing…'}
          </p>
        )}
      </div>
      <div className="export-stage-bar flex h-9 shrink-0 items-center gap-3 px-3">
        <I.page size={14} className="shrink-0 text-ink-3" />
        <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-ink-2" data-export-file title={fileName}>
          {fileName}
        </span>
        <span className="shrink-0 font-mono text-[11.5px] text-ink-3 tabular-nums">{size}</span>
      </div>
    </div>
  )
}

function Thumb({
  frame,
  on,
  peeking,
  onToggle,
  onPeek,
}: {
  frame: FrameInfo
  on: boolean
  peeking: boolean
  onToggle: () => void
  onPeek: (on: boolean) => void
}) {
  const { url } = usePicture(frame, 120, 120)
  const ratio = frame.w > 0 && frame.h > 0 ? Math.min(1.6, Math.max(0.45, frame.h / frame.w)) : 0.66
  return (
    <li className="shrink-0" onPointerEnter={() => onPeek(true)} onPointerLeave={() => onPeek(false)}>
      {/* biome-ignore lint/a11y/useSemanticElements: a picture tile that is a checkbox */}
      <button
        type="button"
        role="checkbox"
        aria-checked={on}
        aria-label={frame.name}
        onClick={onToggle}
        onFocus={() => onPeek(true)}
        onBlur={() => onPeek(false)}
        data-on={on || undefined}
        data-peek={peeking || undefined}
        className="export-thumb group flex w-[112px] flex-col gap-1.5 rounded-[10px] p-1.5 text-left"
      >
        <span className="export-thumb-pic relative flex h-[64px] w-full items-center justify-center overflow-hidden rounded-[6px]">
          {url ? (
            <img
              src={url}
              alt=""
              className="max-h-full max-w-full object-contain"
              style={{ aspectRatio: `${1 / ratio}` }}
            />
          ) : (
            <span
              className="block w-[46%] rounded-[2px] bg-[var(--surface-3)]"
              style={{ aspectRatio: `${1 / ratio}` }}
            />
          )}
          <span
            aria-hidden
            className="export-thumb-tick absolute top-1 right-1 grid size-4 place-items-center rounded-full"
          >
            <I.check size={10} />
          </span>
        </span>
        <span className="block w-full truncate px-0.5 text-[11.5px] leading-[14px] text-ink">{frame.name}</span>
        <span className="block px-0.5 font-mono text-[10.5px] leading-[12px] text-ink-3 tabular-nums">
          {Math.round(frame.w)}×{Math.round(frame.h)}
        </span>
      </button>
    </li>
  )
}

function FormatTile({ f, on, onPick }: { f: (typeof FORMATS)[Kind][number]; on: boolean; onPick: () => void }) {
  return (
    // biome-ignore lint/a11y/useSemanticElements: a styled radio tile
    <button
      type="button"
      role="radio"
      aria-checked={on}
      aria-label={f.name}
      aria-describedby={`export-hint-${f.id}`}
      tabIndex={on ? 0 : -1}
      data-format={f.id}
      data-on={on || undefined}
      onClick={onPick}
      className="export-tile flex min-h-[70px] min-w-0 flex-col gap-1.5 rounded-[10px] px-3 pt-2.5 pb-3 text-left"
    >
      <span className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-[12.5px] leading-4 font-medium text-ink">{f.name}</span>
        <span
          aria-hidden
          className="export-badge grid h-[18px] shrink-0 place-items-center rounded-[5px] px-1 font-mono text-[9.5px] font-medium uppercase"
        >
          .{f.ext}
        </span>
      </span>
      <span id={`export-hint-${f.id}`} className="block text-[11px] leading-[14px] text-ink-3">
        {f.hint}
      </span>
    </button>
  )
}

/**
 * The frame strip scrolls sideways without a scrollbar: an arrow at each end steps a page of
 * thumbnails, a vertical wheel or swipe scrolls it, and the ends fade while there is more.
 */
function Strip({ children }: { children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null)
  const [more, setMore] = useState({ before: false, after: false })
  const measure = useCallback(() => {
    const el = ref.current
    if (!el) return
    const before = el.scrollLeft > 1
    const after = el.scrollLeft + el.clientWidth < el.scrollWidth - 1
    setMore((m) => (m.before === before && m.after === after ? m : { before, after }))
  }, [])
  useEffect(() => {
    const el = ref.current
    if (!el) return
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    if (el.firstElementChild) ro.observe(el.firstElementChild)
    return () => ro.disconnect()
  }, [measure])
  const step = (dir: 1 | -1) => {
    const el = ref.current
    if (el) el.scrollBy({ left: dir * Math.max(120, el.clientWidth - 120), behavior: 'smooth' })
  }
  return (
    <div className="relative" data-more-before={more.before || undefined} data-more-after={more.after || undefined}>
      <div
        ref={ref}
        className="export-strip -ml-1 overflow-x-auto py-0.5 pr-4 pl-1"
        onScroll={measure}
        onWheel={(e) => {
          const el = ref.current
          if (el && Math.abs(e.deltaY) > Math.abs(e.deltaX)) el.scrollLeft += e.deltaY
        }}
      >
        {children}
      </div>
      <button
        type="button"
        aria-label="Earlier frames"
        tabIndex={-1}
        disabled={!more.before}
        onClick={() => step(-1)}
        className="export-strip-arrow left-1"
      >
        <I.back size={14} />
      </button>
      <button
        type="button"
        aria-label="Later frames"
        tabIndex={-1}
        disabled={!more.after}
        onClick={() => step(1)}
        className="export-strip-arrow right-1"
      >
        <I.chevronRight size={14} />
      </button>
    </div>
  )
}

/** A section of the right column with its small heading. */
function Section({ title, children, className }: { title: string; children: ReactNode; className?: string }) {
  return (
    <section aria-label={title} className={`flex flex-col gap-2.5 ${className ?? ''}`}>
      <h3 className="t-label text-ink-3">{title}</h3>
      {children}
    </section>
  )
}

/** A labelled option row in the right column. */
function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-h-7 items-center gap-3">
      <span className="t-secondary w-[52px] shrink-0 text-ink-2">{label}</span>
      <div className="flex min-w-0 flex-1 items-center gap-2">{children}</div>
    </div>
  )
}

const fileWord = (n: number) => (n === 1 ? '1 file' : `${n} files`)
const slug = (s: string) =>
  s
    .replace(/[^\p{L}\p{N}_-]/gu, '-')
    .replace(/-{2,}/g, '-')
    .replace(/^-+|-+$/g, '') || 'frame'
const pascal = (s: string) =>
  s
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .map((w) => w[0]?.toUpperCase() + w.slice(1))
    .join('') || 'Frame'

// ---------- the dialog ----------

export function ExportDialog() {
  const { open, kind } = useExportDialog()
  const frames = usePageFrames()
  const project = useDoc((s) => s.project)
  const [format, setFormat] = useState<Format>('png')
  const [chosen, setChosen] = useState<string[]>([])
  const [scale, setScale] = useState<Scale>('2')
  const [width, setWidth] = useState('')
  const [quality, setQuality] = useState(90)
  const [combine, setCombine] = useState(true)
  const [trim, setTrim] = useState(false)
  const [whole, setWhole] = useState<'page' | 'project'>('page')
  const [dest, setDest] = useState<Dest>('ask')
  const [busy, setBusy] = useState(false)
  const [done, setDone] = useState<ExportResult | null>(null)
  const [error, setError] = useState<string | null>(null)
  // The tile under the pointer or the keyboard is shown on the stage; otherwise the first chosen.
  const [peek, setPeek] = useState<string | null>(null)

  // Opening picks up the selection and the kind the menu asked for.
  // biome-ignore lint/correctness/useExhaustiveDependencies: on open only
  useEffect(() => {
    if (!open) return forgetPictures()
    setChosen(selectedFrames(frames))
    setDone(null)
    setError(null)
    setFormat((f) => (KIND_OF[f] === kind ? f : (FORMATS[kind][0]?.id ?? 'png')))
  }, [open, kind])

  const k = KIND_OF[format]
  const fmt = FORMATS[k].find((f) => f.id === format)
  const isPicture = k === 'picture'
  const list = frames.filter((f) => chosen.includes(f.id))
  const first = list[0]
  const shown = frames.find((f) => f.id === peek) ?? first
  const s = scale === 'custom' ? (Number(width) > 0 && first ? Number(width) / first.w : 0) : Number(scale)
  const oneFile =
    format === 'share' || format === 'pptx' || format === 'fig' || format === 'tokens' || (format === 'pdf' && combine)
  const count = oneFile ? 1 : list.length
  const needFrames = !(format === 'share' && whole === 'project') && format !== 'tokens'
  const canExport = inTauri && !busy && (!needFrames || list.length > 0) && (scale !== 'custom' || !isPicture || s > 0)

  // The name Rust will give the first file (export/mod.rs), so the stage never surprises.
  const ext = EXT[format] ?? fmt?.ext ?? format
  const named = shown ?? first
  const fileName = (() => {
    if (format === 'share') return `${project?.name ?? 'Project'} (shared).html`
    if (format === 'tokens') return `${slug(project?.name ?? 'design')}.tokens.json`
    if (oneFile && list.length > 1) return `${slug(project?.name ?? 'design')}.${ext}`
    if (!named) return '—'
    if (format === 'jsx' || format === 'tailwind' || format === 'storybook') return `${pascal(named.name)}.${ext}`
    if (isPicture && scale !== 'custom' && scale !== '1') return `${slug(named.name)}@${scale}x.${ext}`
    return `${slug(named.name)}.${ext}`
  })()
  const sizeText = named
    ? isPicture
      ? `${Math.round(named.w * (s || 0))} × ${Math.round(named.h * (s || 0))}`
      : `${Math.round(named.w)} × ${Math.round(named.h)}`
    : ''

  const summary = !inTauri
    ? 'In the desktop app'
    : format === 'tokens'
      ? 'Project tokens → 1 file'
      : needFrames
        ? list.length === 0
          ? 'Choose at least one frame'
          : `${list.length} ${list.length === 1 ? 'frame' : 'frames'} → ${fileWord(count)}${isPicture ? ` · ${scale === 'custom' ? `${Number(width) || 0} px wide` : `${scale}×`}` : ''}`
        : 'Every page → 1 file'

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
        trim: isPicture ? trim : null,
        combine: format === 'pdf' ? combine : null,
        wholeProject: format === 'share' ? whole === 'project' : null,
        dest: dest === 'project' ? `${project.path.replace(/[\\/]+$/, '')}/exports/` : null,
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
  const toggle = (id: string) =>
    setChosen((c) =>
      c.includes(id) ? c.filter((x) => x !== id) : frames.map((x) => x.id).filter((x) => x === id || c.includes(x)),
    )

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && useExportDialog.getState().close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content
          data-export-dialog
          aria-describedby={undefined}
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 flex h-[min(720px,calc(100vh-64px))] w-[min(1000px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-dialog text-ink outline-none"
        >
          <div className="flex min-h-0 flex-1">
            {/* What goes out: the stage, then the frames. */}
            <section aria-label="Frames" className="flex min-h-0 min-w-0 flex-1 flex-col gap-3 p-4 pr-0">
              <Stage frame={shown} format={format} fileName={fileName} size={sizeText} />
              {needFrames ? (
                <div className="shrink-0">
                  <div className="mb-1.5 flex h-6 items-center gap-2.5 px-1.5">
                    <Check
                      label="All frames"
                      checked={allOn}
                      indeterminate={someOn}
                      onChange={() => setChosen(allOn ? [] : frames.map((f) => f.id))}
                    />
                    <span className="t-secondary flex-1 text-ink-2">Frames</span>
                    <span className="t-secondary font-mono text-ink-3 tabular-nums">
                      {list.length} of {frames.length}
                    </span>
                  </div>
                  <Strip>
                    <ul aria-label="Frames to export" className="flex gap-1.5">
                      {frames.map((f) => (
                        <Thumb
                          key={f.id}
                          frame={f}
                          on={chosen.includes(f.id)}
                          peeking={peek === f.id}
                          onToggle={() => toggle(f.id)}
                          onPeek={(v) => setPeek((p) => (v ? f.id : p === f.id ? null : p))}
                        />
                      ))}
                    </ul>
                  </Strip>
                </div>
              ) : (
                <p className="t-secondary shrink-0 px-1.5 text-ink-2">
                  {format === 'tokens'
                    ? 'Every design token (light and dark modes) goes into one W3C DTCG JSON file.'
                    : 'Every frame on every page goes into one file.'}
                </p>
              )}
            </section>

            {/* As what, and where. */}
            <aside className="export-side flex w-[360px] shrink-0 flex-col">
              <div className="flex items-center justify-between gap-3 px-5 pt-4 pb-3">
                <Dialog.Title className="t-dialog-title">Export</Dialog.Title>
                <Dialog.Close asChild>
                  <Button variant="ghost" size="sm" icon={I.close} aria-label="Close" />
                </Dialog.Close>
              </div>
              <div className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto px-5 pt-1 pb-5">
                <Segmented<Kind>
                  label="Kind of export"
                  stretch
                  oneRow
                  size="sm"
                  value={k}
                  onChange={(v) => setFormat(FORMATS[v][0]?.id ?? 'png')}
                  options={KINDS}
                />
                <Section title="Format">
                  <div role="radiogroup" aria-label="Format" className="grid grid-cols-2 gap-2" onKeyDown={radioKeys}>
                    {FORMATS[k].map((f) => (
                      <FormatTile key={f.id} f={f} on={f.id === format} onPick={() => setFormat(f.id)} />
                    ))}
                  </div>
                </Section>

                {fmt?.about && !done && !error && (
                  <Section title="In the file">
                    <ul className="export-about flex flex-col gap-2 rounded-[10px] p-3" data-export-about>
                      {fmt.about.map((line) => (
                        <li key={line} className="flex gap-2.5 text-[12px] leading-[17px] text-ink-2">
                          <I.check size={12} className="mt-[3px] shrink-0 text-ink-3" />
                          <span className="min-w-0">{line}</span>
                        </li>
                      ))}
                    </ul>
                  </Section>
                )}

                {(isPicture || format === 'pdf' || format === 'share') && (
                  <Section title="Options">
                    <div className="export-about export-options flex flex-col rounded-[10px] px-3" data-export-options>
                      {isPicture && (
                        <Row label="Size">
                          <Segmented<Scale>
                            label="Scale"
                            size="sm"
                            stretch
                            value={scale}
                            onChange={setScale}
                            options={SCALES.map((v) => ({ value: v, label: v === 'custom' ? 'Width' : `${v}×` }))}
                          />
                        </Row>
                      )}
                      {isPicture && scale === 'custom' && (
                        <Row label="Width">
                          <label className="flex h-7 w-[112px] items-center rounded-control bg-surface-2 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
                            <input
                              aria-label="Width in pixels"
                              inputMode="numeric"
                              value={width}
                              placeholder={first ? String(Math.round(first.w * 2)) : '2880'}
                              onChange={(e) => setWidth(e.currentTarget.value.replace(/[^\d]/g, '').slice(0, 5))}
                              className="h-full min-w-0 flex-1 bg-transparent pl-2 font-mono text-[12px] text-ink tabular-nums outline-none placeholder:text-ink-3"
                            />
                            <span className="t-secondary pr-2 text-ink-3">px</span>
                          </label>
                        </Row>
                      )}
                      {isPicture && format !== 'png' && (
                        <Row label="Quality">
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
                          <span className="w-7 text-right font-mono text-[12px] text-ink-2 tabular-nums">
                            {quality}
                          </span>
                        </Row>
                      )}
                      {isPicture && (
                        <SwitchRow
                          label="Trim transparent edges"
                          hint="Crops to what is drawn, so an icon or a shape exports at its own size."
                          checked={trim}
                          onChange={setTrim}
                        />
                      )}
                      {format === 'pdf' && (
                        <SwitchRow
                          label="One file"
                          hint="A page per frame, each at its own size."
                          checked={combine}
                          onChange={setCombine}
                        />
                      )}
                      {format === 'share' && (
                        <Row label="Include">
                          <Segmented<'page' | 'project'>
                            label="Include"
                            size="sm"
                            stretch
                            value={whole}
                            onChange={setWhole}
                            options={[
                              { value: 'page', label: 'This page' },
                              { value: 'project', label: 'Every page' },
                            ]}
                          />
                        </Row>
                      )}
                    </div>
                  </Section>
                )}

                {(done || error) && (
                  <div
                    role="status"
                    data-export-result
                    data-tone={error ? 'error' : 'ok'}
                    className="export-result mt-auto rounded-[10px] p-3"
                  >
                    {error ? (
                      <div className="flex gap-2">
                        <I.alert size={14} className="mt-px shrink-0 text-danger" />
                        <p className="t-secondary min-w-0 text-danger">{error}</p>
                      </div>
                    ) : (
                      done && (
                        <>
                          <div className="flex items-center gap-2">
                            <span className="grid size-5 shrink-0 place-items-center rounded-full bg-[var(--success)] text-white">
                              <I.check size={11} />
                            </span>
                            <p className="t-body min-w-0 flex-1 font-medium">Saved {fileWord(done.files.length)}</p>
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
                          <ul className="mt-2 space-y-0.5">
                            {done.files.slice(0, 4).map((f) => (
                              <li key={f} className="truncate font-mono text-[11px] text-ink-2" title={f}>
                                {f.split(/[\\/]/).pop()}
                              </li>
                            ))}
                            {done.files.length > 4 && (
                              <li className="text-[11px] text-ink-3">and {done.files.length - 4} more</li>
                            )}
                          </ul>
                          {done.report && (
                            <p className="t-secondary mt-2 border-t border-[var(--hairline)] pt-2 text-ink-2">
                              {done.report.vector} layers as vector
                              {rasterized.length > 0 ? `, ${rasterized.length} as pictures:` : ', none as pictures'}
                              {done.report.truncated ? ' · very large frame, partly read' : ''}
                            </p>
                          )}
                          {rasterized.length > 0 && (
                            <ul className="mt-1 max-h-[84px] space-y-0.5 overflow-y-auto">
                              {rasterized.map((r, i) => (
                                <li
                                  // biome-ignore lint/suspicious/noArrayIndexKey: a fixed list from one export
                                  key={i}
                                  className="flex gap-2 text-[11px] leading-[15px] text-ink-3"
                                >
                                  <span className="min-w-0 flex-1 truncate text-ink-2">
                                    {r.name ?? r.id ?? 'Layer'}
                                  </span>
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
              <div className="export-foot flex items-center gap-2 px-5 py-3">
                <p className="t-secondary min-w-0 flex-1 truncate text-ink-3 tabular-nums" data-export-summary>
                  {summary}
                </p>
                <Dialog.Close asChild>
                  <Button size="sm" variant="ghost">
                    {done ? 'Done' : 'Cancel'}
                  </Button>
                </Dialog.Close>
                {/* Where it goes is a second thought: Export asks (or uses the project folder, once
                    chosen); the arrow beside it changes that. */}
                <div className="export-split flex items-stretch" data-export-split>
                  <Button
                    size="sm"
                    variant="ink"
                    icon={busy ? undefined : I.export}
                    disabled={!canExport}
                    onClick={() => void run()}
                    title={dest === 'project' && project ? `Saves to ${project.name}/exports` : 'Asks where to save'}
                  >
                    {busy ? 'Exporting…' : dest === 'project' ? 'Export to folder' : 'Export'}
                  </Button>
                  <Menu.Root>
                    <Menu.Trigger asChild disabled={busy || (inTauri && !canExport)}>
                      <Button size="sm" variant="ink" icon={I.chevronDown} aria-label="Where to save" />
                    </Menu.Trigger>
                    <Menu.Portal>
                      <Menu.Content
                        side="top"
                        align="end"
                        sideOffset={8}
                        className="pop glass-pop z-50 w-max min-w-60 max-w-[320px] p-1.5"
                      >
                        <Menu.Label className="menu-label">Save to</Menu.Label>
                        <Menu.RadioGroup value={dest} onValueChange={(v) => setDest(v as Dest)}>
                          <Menu.RadioItem value="ask" className="menu-row">
                            <span className="flex size-4 items-center justify-center text-accent">
                              {dest === 'ask' && <I.check size={14} />}
                            </span>
                            <span className="flex-1 whitespace-nowrap">Choose each time…</span>
                          </Menu.RadioItem>
                          <Menu.RadioItem value="project" disabled={!project} className="menu-row menu-row-tall">
                            <span className="flex size-4 items-center justify-center text-accent">
                              {dest === 'project' && <I.check size={14} />}
                            </span>
                            <span className="flex min-w-0 flex-1 flex-col">
                              <span className="whitespace-nowrap">Project folder</span>
                              {project && (
                                <span className="truncate font-mono text-[11px] text-ink-3">
                                  {project.name}/exports
                                </span>
                              )}
                            </span>
                          </Menu.RadioItem>
                        </Menu.RadioGroup>
                      </Menu.Content>
                    </Menu.Portal>
                  </Menu.Root>
                </div>
              </div>
            </aside>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
