// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The home screen: recent and pinned projects as cards with thumbnails (BUILD §12). It shows when
 * no tab is open. A card opens its project in a tab; missing folders say so and can be removed.
 */

import { useMemo, useState } from 'react'
import type { RecentItem } from '../doc/backend'
import { inTauri } from '../state/settings'
import { useWorkspace } from '../state/workspace'
import { I } from '../ui/icons'
import { Button, cx, IconButton } from '../ui/kit'

const MIN = 60_000
const HOUR = 60 * MIN
const DAY = 24 * HOUR

/** "Opened 5 minutes ago", "Opened yesterday", "Opened 12 Mar". */
export function ago(ts: number, now = Date.now()): string {
  const d = now - ts
  if (d < MIN) return 'just now'
  if (d < HOUR) {
    const m = Math.round(d / MIN)
    return `${m} minute${m === 1 ? '' : 's'} ago`
  }
  if (d < DAY) {
    const h = Math.round(d / HOUR)
    return `${h} hour${h === 1 ? '' : 's'} ago`
  }
  if (d < 2 * DAY) return 'yesterday'
  if (d < 7 * DAY) return `${Math.floor(d / DAY)} days ago`
  return new Date(ts).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
}

function Card({ p }: { p: RecentItem }) {
  const { openProject, pin, forget } = useWorkspace.getState()
  return (
    <li className="group relative">
      <button
        type="button"
        disabled={!p.exists}
        onClick={() => void openProject(p.path)}
        aria-label={`Open ${p.name}`}
        title={p.path.startsWith('preview://') ? undefined : p.path}
        className="home-card block w-full text-left disabled:cursor-default"
      >
        {/* The card is a little canvas: the page ground and its dot grid, with the frames on it. */}
        <div
          className={cx('home-thumb relative aspect-[16/10] overflow-hidden rounded-[10px]', p.exists && 'home-canvas')}
        >
          {p.thumb ? (
            <img
              src={p.thumb}
              alt=""
              className="absolute inset-0 m-auto max-h-[80%] max-w-[84%] object-contain drop-shadow-[0_2px_8px_rgb(0_0_0/0.18)]"
            />
          ) : p.exists ? (
            <div className="absolute inset-0 grid place-items-center">
              <span className="home-empty-frame" />
            </div>
          ) : (
            <div className="absolute inset-0 grid place-items-center text-ink-3">
              <I.alert size={26} />
            </div>
          )}
        </div>
        <div className="flex items-start gap-2 px-0.5 pt-3.5">
          <div className="min-w-0 flex-1">
            <p
              className={cx(
                'truncate text-[15px] leading-5 font-medium tracking-[-0.01em]',
                p.exists ? 'text-ink' : 'text-ink-3',
              )}
            >
              {p.name}
            </p>
            <p className="mt-1 truncate font-mono text-[11px] leading-4 text-ink-3">
              {p.exists ? `Opened ${ago(p.openedAt)}` : 'Moved or deleted'}
            </p>
          </div>
        </div>
      </button>
      <div
        className={cx(
          'absolute top-2 right-2 flex gap-1 transition-opacity motion',
          p.pinned ? 'opacity-100' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100',
        )}
      >
        {p.exists ? (
          <IconButton
            icon={I.pin}
            aria-pressed={p.pinned}
            label={p.pinned ? `Unpin ${p.name}` : `Pin ${p.name}`}
            className="home-chip size-7"
            onClick={() => void pin(p.path, !p.pinned)}
          />
        ) : null}
        <IconButton
          icon={I.trash}
          label={`Remove ${p.name} from this list`}
          className="home-chip size-7"
          onClick={() => void forget(p.path)}
        />
      </div>
    </li>
  )
}

function Section({ title, items }: { title: string; items: RecentItem[] }) {
  if (!items.length) return null
  return (
    <section aria-label={title}>
      <h2 className="mb-4 text-[12.5px] leading-[18px] font-medium text-ink-3">{title}</h2>
      <ul className="home-grid grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-x-6 gap-y-8">
        {items.map((p) => (
          <Card key={p.path} p={p} />
        ))}
      </ul>
    </section>
  )
}

export function Home() {
  const recent = useWorkspace((s) => s.recent)
  const { newProject, openFolder } = useWorkspace.getState()
  const [q, setQ] = useState('')
  const shown = useMemo(() => {
    const t = q.trim().toLowerCase()
    return t ? recent.filter((p) => p.name.toLowerCase().includes(t) || p.path.toLowerCase().includes(t)) : recent
  }, [recent, q])
  const pinned = shown.filter((p) => p.pinned)
  const rest = shown.filter((p) => !p.pinned)

  return (
    <div className="home absolute inset-0 overflow-auto">
      <div className="mx-auto flex max-w-[1080px] flex-col gap-12 px-12 pt-16 pb-20">
        <header className="flex flex-wrap items-center gap-2">
          <h1 className="mr-auto font-display text-[34px] leading-[40px] font-normal tracking-[-0.01em] text-ink">
            Projects
          </h1>
          {recent.length > 0 && (
            <label className="field-search mr-1 flex h-8 w-[220px] items-center gap-2 rounded-control px-2.5 text-ink-3">
              <I.search size={15} />
              <input
                value={q}
                onChange={(e) => setQ(e.target.value)}
                placeholder="Search"
                aria-label="Search projects"
                className="t-body w-full bg-transparent text-ink outline-none placeholder:text-ink-3"
              />
            </label>
          )}
          {inTauri && (
            <Button variant="ghost" onClick={() => void openFolder()}>
              Open…
            </Button>
          )}
          <Button variant="ink" icon={I.plus} onClick={() => void newProject()}>
            New project
          </Button>
        </header>

        {recent.length === 0 ? (
          <div className="flex flex-col items-center gap-4 pt-[12vh] text-center">
            <span className="icon-tile" style={{ width: 56, height: 56 }}>
              <I.folder size={26} />
            </span>
            <div>
              <p className="t-body text-[15px] font-semibold text-ink">Start your first project</p>
              <p className="t-secondary mx-auto mt-1 max-w-[42ch] text-ink-2">
                A project is a folder on this computer with its pages, assets and history. Agents design in it with you.
              </p>
            </div>
            <div className="flex gap-2">
              <Button variant="ink" icon={I.plus} onClick={() => void newProject()}>
                New project
              </Button>
              {inTauri && (
                <Button icon={I.folderOpen} onClick={() => void openFolder()}>
                  Open a folder…
                </Button>
              )}
            </div>
          </div>
        ) : shown.length === 0 ? (
          <p className="t-body pt-10 text-center text-ink-2">No project matches “{q.trim()}”.</p>
        ) : (
          <>
            <Section title="Pinned" items={pinned} />
            <Section title={pinned.length ? 'Recent' : 'Recent projects'} items={rest} />
          </>
        )}
      </div>
    </div>
  )
}
