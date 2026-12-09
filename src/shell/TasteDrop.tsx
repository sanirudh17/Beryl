// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Dropping a picture, a video or a link on the canvas offers to extract its taste (D-159, D-160);
 * pictures and SVG are also offered as layers, the first choice (D-174).
 * A small card at the drop point says what Beryl will do (for a website: open it in a hidden
 * window and read what it renders), and the click is the consent. The result opens like the
 * Tastes panel's: a board page and a note.
 */

import { create } from 'zustand'
import { importFiles } from '../canvas/importing'
import { changeDesign } from '../design/system'
import { type Taste, tasteApi } from '../design/taste'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button } from '../ui/kit'

/** Aliased: Biome reads `<I.video>` as a media element. */
const VideoIcon = I.video

type Source = { kind: 'picture' | 'video'; file: File } | { kind: 'website'; url: string }

interface DropState {
  at: { x: number; y: number } | null
  source: Source | null
  busy: boolean
  note: { text: string; error?: boolean; board?: string | null } | null
  /** Pictures that can be placed instead, at this canvas point. */
  place: { files: File[]; world: { x: number; y: number } } | null
  offer: (at: { x: number; y: number }, source: Source, place?: DropState['place']) => void
  close: () => void
}

export const useTasteDrop = create<DropState>((set) => ({
  at: null,
  source: null,
  busy: false,
  note: null,
  place: null,
  offer: (at, source, place = null) => set({ at, source, busy: false, note: null, place }),
  close: () => set({ at: null, source: null, busy: false, note: null, place: null }),
}))

const URL_RE = /^https?:\/\/\S+$/i

/** What a drag carries that a taste can come from, if anything (types only: data is hidden until drop). */
export function canDropTaste(dt: DataTransfer): boolean {
  return dt.types.includes('Files') || dt.types.includes('text/uri-list')
}

/** The drop's source, or null when it is nothing a taste comes from. */
export function tasteSource(dt: DataTransfer): Source | null {
  const file = dt.files?.[0]
  if (file?.type.startsWith('image/')) return { kind: 'picture', file }
  if (file?.type.startsWith('video/') && inTauri) return { kind: 'video', file }
  const uri = (dt.getData('text/uri-list') || dt.getData('text/plain') || '')
    .split('\n')
    .map((l) => l.trim())
    .find((l) => l && !l.startsWith('#'))
  if (uri && URL_RE.test(uri) && inTauri) return { kind: 'website', url: uri }
  return null
}

const label = (s: Source, n: number) =>
  s.kind === 'website' ? new URL(s.url).host : n > 1 ? `${s.file.name} and ${n - 1} more` : s.file.name

export function TasteDropCard() {
  const { at, source, busy, note, place, close } = useTasteDrop()
  if (!at || !source) return null
  const run = async () => {
    const project = useDoc.getState().project?.id
    if (!project) return
    useTasteDrop.setState({ busy: true, note: null })
    try {
      const s = source
      const t: Taste | undefined = await changeDesign(project, () =>
        s.kind === 'website'
          ? tasteApi.extractSite(project, s.url, true)
          : s.kind === 'video'
            ? tasteApi.extractVideo(project, s.file)
            : tasteApi.extractPicture(project, s.file),
      )
      useTasteDrop.setState({
        busy: false,
        note: t
          ? { text: `“${t.name}” is ready. Its rules and tokens are in the Design system panel.`, board: t.board }
          : { text: 'Nothing was measured.', error: true },
      })
    } catch (e) {
      useTasteDrop.setState({ busy: false, note: { text: String(e instanceof Error ? e.message : e), error: true } })
    }
  }
  return (
    <div
      role="dialog"
      aria-label="Extract a taste"
      data-taste-drop
      className={`island absolute z-40 p-3 ${place ? 'w-[320px]' : 'w-[280px]'}`}
      style={{ left: at.x, top: at.y }}
      onPointerDown={(e) => e.stopPropagation()}
    >
      <div className="flex items-start gap-2">
        {source.kind === 'website' ? (
          <I.web size={16} className="mt-0.5 shrink-0 text-ink-3" />
        ) : source.kind === 'video' ? (
          <VideoIcon size={16} className="mt-0.5 shrink-0 text-ink-3" />
        ) : (
          <I.image size={16} className="mt-0.5 shrink-0 text-ink-3" />
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate text-[12.5px] font-medium text-ink">{label(source, place?.files.length ?? 1)}</p>
          <p className="mt-0.5 text-[11.5px] leading-[16px] text-ink-3">
            {source.kind === 'website'
              ? 'Beryl opens the site in a hidden window and reads what it renders. It keeps no images or fonts from it.'
              : source.kind === 'video'
                ? 'Beryl samples stills and cuts in this window. The file is not kept.'
                : place
                  ? 'Place it as a layer, or measure its colours into a taste.'
                  : 'Beryl measures its colours here. The file is not kept.'}
          </p>
        </div>
      </div>
      {busy && (
        <p className="mt-2.5 flex items-center gap-2 text-[12px] text-ink-2" aria-live="polite">
          <I.spinner size={13} className="animate-spin text-ink-3" />
          Measuring…
        </p>
      )}
      {note && (
        <p
          className={`mt-2.5 text-[11.5px] leading-[16px] ${note.error ? 'text-danger' : 'text-ink-2'}`}
          role={note.error ? 'alert' : 'status'}
        >
          {note.text}
        </p>
      )}
      <div className="mt-3 flex justify-end gap-1.5">
        <Button size="sm" variant="ghost" onClick={close}>
          {note ? 'Close' : 'Cancel'}
        </Button>
        {note?.board ? (
          <Button
            size="sm"
            variant="accent"
            icon={I.frame}
            onClick={() => {
              void useDoc.getState().switchPage(note.board as string)
              close()
            }}
          >
            Open board
          </Button>
        ) : (
          !note && (
            <>
              <Button size="sm" variant={place ? 'secondary' : 'accent'} disabled={busy} onClick={() => void run()}>
                Extract a taste
              </Button>
              {place && (
                <Button
                  size="sm"
                  variant="accent"
                  disabled={busy}
                  onClick={() => {
                    close()
                    void importFiles(place.files, place.world)
                  }}
                >
                  Place on canvas
                </Button>
              )}
            </>
          )
        )}
      </div>
    </div>
  )
}
