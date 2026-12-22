// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The home screen: recent and pinned projects as cards with thumbnails (BUILD §12), grouped in
 * folders (D-195). It shows when no tab is open. A card opens its project in a tab; missing
 * folders say so and can be removed.
 *
 * Folders are Beryl's own grouping, kept in the app database; nothing on disk moves. A folder
 * card holds its newest projects as sheets that fan out on hover. Drag a project onto a folder
 * (a card or its row in the sidebar) to file it, onto another project to make a folder of the
 * two, or onto the "Projects" crumb to take it out; the same moves are in each card's menu for
 * the keyboard.
 *
 * The sidebar (D-221) holds the views (all projects, recent, pinned, the Archive) and the
 * folders, each with its count, so any place is one click away.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { createContext, type ReactNode, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { backend, type FolderItem, type RecentItem } from '../doc/backend'
import { useDoc } from '../doc/store'
import { greeting, type HomeSort, SORT_LABEL, sortProjects, useHomePrefs } from '../state/homePrefs'
import { inTauri } from '../state/settings'
import { useWorkspace } from '../state/workspace'
import { I, type IconType } from '../ui/icons'
import { Button, cx, IconButton, Tip, useThumb } from '../ui/kit'
import { bytes, DeleteProjectDialog, useBackups } from './Backups'
import { type DropTarget, type ProjectDrag, useProjectDrag } from './homeDrag'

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

interface HomeCtx {
  folders: FolderItem[]
  drag: ProjectDrag | null
  startDrag: (p: RecentItem, e: React.PointerEvent<HTMLElement>) => void
  /** A folder that just took a project: its sheets give a small bounce. */
  landed: string | null
  renaming: string | null
  setRenaming: (id: string | null) => void
  openFolder: (id: string | null) => void
  sort: HomeSort
}
const Ctx = createContext<HomeCtx | null>(null)
const useHome = () => {
  const c = useContext(Ctx)
  if (!c) throw new Error('outside Home')
  return c
}

/** Newest first. */
const byOpened = (a: RecentItem, b: RecentItem) => b.openedAt - a.openedAt

/** A small canvas: the page ground and its dot grid, with the project's frames on it. */
function Thumb({ p, className, bare }: { p: RecentItem; className?: string; bare?: boolean }) {
  return (
    <div
      className={cx(
        bare ? 'folder-thumb' : 'home-thumb',
        'relative overflow-hidden',
        p.exists && 'home-canvas',
        className,
      )}
    >
      {p.thumb ? (
        <img
          src={p.thumb}
          alt=""
          // The browser's own image drag would cancel filing by drag.
          draggable={false}
          className="absolute inset-0 m-auto max-h-[86%] max-w-[90%] object-contain drop-shadow-[0_2px_8px_rgb(0_0_0/0.18)]"
        />
      ) : p.exists ? (
        <div className="absolute inset-0 grid place-items-center">
          <span className="home-empty-frame" />
        </div>
      ) : (
        <div className="absolute inset-0 grid place-items-center text-ink-3">
          <I.alert size={22} />
        </div>
      )}
    </div>
  )
}

/** A folder: a back panel with a tab, its newest projects as sheets, and a frosted front. */
function FolderArt({ items, over, landed }: { items: RecentItem[]; over?: boolean; landed?: boolean }) {
  const sheets = [...items].sort(byOpened).slice(0, 3)
  return (
    <div
      className="folder-art relative aspect-[16/10]"
      data-over={over || undefined}
      data-landed={landed || undefined}
      data-count={sheets.length}
    >
      <span className="folder-back" />
      {/* The newest is drawn last, in front. */}
      {[...sheets].reverse().map((p, k) => (
        <span key={p.path} className="folder-sheet" data-i={sheets.length - 1 - k}>
          <Thumb p={p} bare className="size-full" />
        </span>
      ))}
      <span className="folder-front" />
    </div>
  )
}

/** An in-place name field: Enter or leaving it saves, Escape keeps the old name. */
function RenameField({
  initial,
  onDone,
  className,
}: {
  initial: string
  onDone: (name: string | null) => void
  className?: string
}) {
  const [v, setV] = useState(initial)
  const ref = useRef<HTMLInputElement>(null)
  const done = useRef(false)
  useLayoutEffect(() => {
    ref.current?.focus()
    ref.current?.select()
  }, [])
  const finish = (name: string | null) => {
    if (done.current) return
    done.current = true
    onDone(name)
  }
  return (
    <input
      ref={ref}
      value={v}
      maxLength={80}
      aria-label="Folder name"
      onChange={(e) => setV(e.target.value)}
      onBlur={() => finish(v)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault()
          finish(v)
        } else if (e.key === 'Escape') {
          e.preventDefault()
          e.stopPropagation()
          finish(null)
        }
      }}
      className={cx('home-rename rounded-control text-ink outline-none', className)}
    />
  )
}

/** A menu row; `note` is a quiet second line under the label (what the action keeps), `hint` a shortcut. */
function MenuRow({
  icon: Icon,
  children,
  hint,
  note,
  danger,
  onSelect,
}: {
  icon: IconType
  children: ReactNode
  hint?: string
  note?: string
  /** Deletes something: drawn in the danger colour. */
  danger?: boolean
  onSelect: () => void
}) {
  return (
    <Menu.Item
      onSelect={onSelect}
      data-danger={danger || undefined}
      className={cx('menu-row', note && 'menu-row-tall items-start')}
    >
      <Icon size={16} className={cx('menu-row-icon shrink-0 text-ink-2', note && 'mt-px')} />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="whitespace-nowrap">{children}</span>
        {note && <span className="t-secondary text-ink-3">{note}</span>}
      </span>
      {hint && <span className="t-secondary shrink-0 pl-4 whitespace-nowrap text-ink-3">{hint}</span>}
    </Menu.Item>
  )
}

/** The "…" chip on a card, also opened by a right-click on the card. */
function CardMenu({
  label,
  open,
  onOpenChange,
  children,
}: {
  label: string
  open: boolean
  onOpenChange: (o: boolean) => void
  children: ReactNode
}) {
  return (
    <Menu.Root open={open} onOpenChange={onOpenChange}>
      <Tip label={label}>
        <Menu.Trigger asChild>
          <button
            type="button"
            aria-label={label}
            className="home-chip inline-flex size-7 items-center justify-center rounded-control text-ink-2 transition-colors motion hover:text-ink"
          >
            <I.more size={16} />
          </button>
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content
          align="end"
          sideOffset={6}
          className="card-menu pop glass-pop z-50 w-max min-w-[300px] max-w-[360px] p-2"
        >
          {children}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

async function backUp(p: RecentItem) {
  const say = useDoc.getState().say
  try {
    const b = await backend.backupNow(p.path)
    say(`Backed up ${b.name} · ${bytes(b.size)}`)
  } catch (e) {
    say(`Could not back up ${p.name}: ${(e as Error).message ?? e}`, 'error')
  }
}

/** Move to a folder, a new folder, or out of one: the keyboard's way to file a project. */
function ProjectMenuItems({ p }: { p: RecentItem }) {
  const { folders, setRenaming } = useHome()
  const { fileProjects, createFolder, pin, archive, forget } = useWorkspace.getState()
  const others = folders.filter((f) => f.id !== p.folder)
  return (
    <>
      {p.exists && (
        <MenuRow icon={p.pinned ? I.unpin : I.pin} onSelect={() => void pin(p.path, !p.pinned)}>
          {p.pinned ? 'Unpin' : 'Pin'}
        </MenuRow>
      )}
      {p.exists && (
        <>
          <Menu.Separator className="mx-1 my-2 h-px bg-hairline" />
          <Menu.Label className="menu-label">Move to</Menu.Label>
          {others.map((f) => (
            <MenuRow key={f.id} icon={I.folder} onSelect={() => void fileProjects([p.path], f.id)}>
              {f.name}
            </MenuRow>
          ))}
          <MenuRow
            icon={I.folderAdd}
            onSelect={() =>
              void createFolder([p.path]).then((f) => {
                if (f) setRenaming(f.id)
              })
            }
          >
            New folder
          </MenuRow>
        </>
      )}
      {p.exists && (
        <>
          <Menu.Separator className="mx-1 my-2 h-px bg-hairline" />
          <MenuRow icon={I.backup} note="Restore it from Settings › Projects" onSelect={() => void backUp(p)}>
            Back up now
          </MenuRow>
        </>
      )}
      <Menu.Separator className="mx-1 my-2 h-px bg-hairline" />
      <MenuRow
        icon={I.archive}
        note={p.archived ? 'Back with your projects' : 'Out of sight; nothing on disk changes'}
        onSelect={() => void archive(p.path, !p.archived)}
      >
        {p.archived ? 'Take out of Archive' : 'Archive'}
      </MenuRow>
      <MenuRow icon={I.close} note="The folder stays on disk" onSelect={() => void forget(p.path)}>
        Remove from this list
      </MenuRow>
      {p.exists && (
        <MenuRow
          icon={I.trash}
          danger
          note="Moves it to the Recycle Bin"
          onSelect={() => useBackups.getState().askDelete(p)}
        >
          Delete project…
        </MenuRow>
      )}
    </>
  )
}

function FolderMenuItems({ f }: { f: FolderItem }) {
  const { openFolder, setRenaming } = useHome()
  const { deleteFolder } = useWorkspace.getState()
  return (
    <>
      <MenuRow icon={I.folderOpen} onSelect={() => openFolder(f.id)}>
        Open
      </MenuRow>
      <MenuRow icon={I.rename} hint="F2" onSelect={() => setRenaming(f.id)}>
        Rename
      </MenuRow>
      <Menu.Separator className="mx-1 my-2 h-px bg-hairline" />
      <MenuRow icon={I.trash} note="Its projects are kept" onSelect={() => void deleteFolder(f.id)}>
        Delete folder
      </MenuRow>
    </>
  )
}

/** "Marketing · Edited 5 minutes ago" (Opened, when the sort is by opening or no edit is known). */
function projectMeta(p: RecentItem, folders: FolderItem[], showPlace: boolean, sort: HomeSort) {
  if (!p.exists) return 'Moved or deleted'
  const place = showPlace && p.folder ? folders.find((f) => f.id === p.folder)?.name : null
  const when = sort !== 'opened' && p.editedAt ? `Edited ${ago(p.editedAt)}` : `Opened ${ago(p.openedAt)}`
  return place ? `${place} · ${when}` : when
}

function folderMeta(items: RecentItem[]) {
  const n = items.length
  const count = `${n} project${n === 1 ? '' : 's'}`
  // The newest open, whatever the sort.
  const newest = [...items].sort(byOpened)[0]
  return newest ? `${count} · ${ago(newest.openedAt)}` : 'Empty'
}

function ProjectCard({ p, showPlace }: { p: RecentItem; showPlace: boolean }) {
  const h = useHome()
  const { openProject, pin } = useWorkspace.getState()
  const [menu, setMenu] = useState(false)
  const over = h.drag?.over?.kind === 'project' && h.drag.over.path === p.path
  return (
    <li
      className="group relative"
      data-drop={p.exists ? `project:${p.path}` : undefined}
      data-over={over || undefined}
      data-dragged={h.drag?.path === p.path || undefined}
    >
      <button
        type="button"
        disabled={!p.exists}
        onClick={() => void openProject(p.path)}
        onPointerDown={(e) => p.exists && h.startDrag(p, e)}
        onDragStart={(e) => e.preventDefault()}
        onContextMenu={(e) => {
          e.preventDefault()
          setMenu(true)
        }}
        aria-label={`Open ${p.name}`}
        title={p.path.startsWith('preview://') ? undefined : p.path}
        className="home-card block w-full text-left disabled:cursor-default"
      >
        <Thumb p={p} className="aspect-[16/10] rounded-[10px]" />
        <div className="min-w-0 px-0.5 pt-2.5">
          <p
            className={cx(
              'truncate text-[13.5px] leading-5 font-medium tracking-[-0.01em]',
              p.exists ? 'text-ink' : 'text-ink-3',
            )}
          >
            {p.name}
          </p>
          <p className="mt-0.5 truncate text-[12px] leading-4 text-ink-3 tabular-nums">
            {projectMeta(p, h.folders, showPlace, h.sort)}
          </p>
        </div>
      </button>
      <div
        className={cx(
          'absolute top-2 right-2 flex gap-1 transition-opacity motion',
          p.pinned || menu ? 'opacity-100' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100',
        )}
      >
        {p.exists && (
          <Tip label={p.pinned ? `Unpin ${p.name}` : `Pin ${p.name}`}>
            <button
              type="button"
              aria-label={p.pinned ? `Unpin ${p.name}` : `Pin ${p.name}`}
              aria-pressed={p.pinned}
              onClick={() => void pin(p.path, !p.pinned)}
              className="home-chip inline-flex size-7 items-center justify-center rounded-control text-ink-2 transition-colors motion hover:text-ink"
            >
              <I.pin size={16} />
            </button>
          </Tip>
        )}
        <CardMenu label={`More for ${p.name}`} open={menu} onOpenChange={setMenu}>
          <ProjectMenuItems p={p} />
        </CardMenu>
      </div>
    </li>
  )
}

/** A project as a row (list layout, 0.4.0): a small preview, the name and where it is, when. */
function ProjectRow({ p, showPlace }: { p: RecentItem; showPlace: boolean }) {
  const h = useHome()
  const { openProject, pin } = useWorkspace.getState()
  const [menu, setMenu] = useState(false)
  const over = h.drag?.over?.kind === 'project' && h.drag.over.path === p.path
  return (
    <li
      className="group relative"
      data-drop={p.exists ? `project:${p.path}` : undefined}
      data-over={over || undefined}
      data-dragged={h.drag?.path === p.path || undefined}
    >
      <button
        type="button"
        disabled={!p.exists}
        onClick={() => void openProject(p.path)}
        onPointerDown={(e) => p.exists && h.startDrag(p, e)}
        onDragStart={(e) => e.preventDefault()}
        onContextMenu={(e) => {
          e.preventDefault()
          setMenu(true)
        }}
        aria-label={`Open ${p.name}`}
        title={p.path.startsWith('preview://') ? undefined : p.path}
        className="home-row flex h-14 w-full items-center gap-3.5 rounded-[10px] pr-[76px] pl-1.5 text-left transition-[background-color] motion hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)] disabled:cursor-default"
      >
        <Thumb p={p} className="aspect-[16/10] w-[68px] shrink-0 rounded-[6px]" />
        <span className="min-w-0 flex-1">
          <span
            className={cx(
              'block truncate text-[13.5px] leading-5 font-medium tracking-[-0.01em]',
              p.exists ? 'text-ink' : 'text-ink-3',
            )}
          >
            {p.name}
          </span>
          <span className="block truncate text-[12px] leading-4 text-ink-3 tabular-nums">
            {projectMeta(p, h.folders, showPlace, h.sort)}
          </span>
        </span>
      </button>
      <div
        className={cx(
          'absolute top-1/2 right-2 flex -translate-y-1/2 gap-1 transition-opacity motion',
          p.pinned || menu ? 'opacity-100' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100',
        )}
      >
        {p.exists && (
          <Tip label={p.pinned ? `Unpin ${p.name}` : `Pin ${p.name}`}>
            <button
              type="button"
              aria-label={p.pinned ? `Unpin ${p.name}` : `Pin ${p.name}`}
              aria-pressed={p.pinned}
              onClick={() => void pin(p.path, !p.pinned)}
              className="inline-flex size-7 items-center justify-center rounded-control text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink"
            >
              <I.pin size={16} />
            </button>
          </Tip>
        )}
        <CardMenu label={`More for ${p.name}`} open={menu} onOpenChange={setMenu}>
          <ProjectMenuItems p={p} />
        </CardMenu>
      </div>
    </li>
  )
}

function FolderCard({ f, items }: { f: FolderItem; items: RecentItem[] }) {
  const h = useHome()
  const { renameFolder } = useWorkspace.getState()
  const [menu, setMenu] = useState(false)
  const over = h.drag?.over?.kind === 'folder' && h.drag.over.id === f.id
  const renaming = h.renaming === f.id
  const name = renaming ? (
    <RenameField
      initial={f.name}
      className="h-7 w-full px-1.5 text-[15px] font-medium"
      onDone={(n) => {
        h.setRenaming(null)
        if (n?.trim() && n.trim() !== f.name) void renameFolder(f.id, n)
      }}
    />
  ) : (
    <p className="truncate text-[13.5px] leading-5 font-medium tracking-[-0.01em] text-ink">{f.name}</p>
  )
  const meta = <p className="mt-0.5 truncate text-[12px] leading-4 text-ink-3 tabular-nums">{folderMeta(items)}</p>
  const art = <FolderArt items={items} over={over} landed={h.landed === f.id} />
  const open = () => h.openFolder(f.id)
  const keys = (e: React.KeyboardEvent) => {
    if (e.key === 'F2') {
      e.preventDefault()
      h.setRenaming(f.id)
    }
  }
  return (
    <li className="group relative" data-drop={`folder:${f.id}`} data-over={over || undefined}>
      <button
        type="button"
        onClick={open}
        onKeyDown={keys}
        onContextMenu={(e) => {
          e.preventDefault()
          setMenu(true)
        }}
        aria-label={`Open folder ${f.name}, ${items.length} project${items.length === 1 ? '' : 's'}`}
        className="home-card folder-card block w-full text-left"
      >
        {art}
        {!renaming && (
          <div className="px-0.5 pt-2.5">
            {name}
            {meta}
          </div>
        )}
      </button>
      {renaming && (
        <div className="px-0.5 pt-3">
          {name}
          {meta}
        </div>
      )}

      <div
        className={cx(
          'absolute top-3 right-3 flex gap-1 transition-opacity motion',
          menu ? 'opacity-100' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100',
        )}
      >
        <CardMenu label={`More for ${f.name}`} open={menu} onOpenChange={setMenu}>
          <FolderMenuItems f={f} />
        </CardMenu>
      </div>
    </li>
  )
}

function Grid({ children }: { children: ReactNode }) {
  return <ul className="home-grid grid grid-cols-[repeat(auto-fill,minmax(232px,1fr))] gap-x-5 gap-y-7">{children}</ul>
}

/** Projects as cards, or as rows when Home is in list layout (0.4.0). */
function ProjectList({ children }: { children: ReactNode }) {
  const layout = useHomePrefs((s) => s.layout)
  if (layout === 'grid') return <Grid>{children}</Grid>
  return <ul className="home-list flex flex-col gap-0.5">{children}</ul>
}

/** The sort menu and the grid or list switch (0.4.0), beside search. */
function ViewControls() {
  const { sort, layout, set } = useHomePrefs()
  return (
    <div className="flex shrink-0 items-center gap-1">
      <Menu.Root>
        <Tip label="Sort projects">
          <Menu.Trigger asChild>
            <button
              type="button"
              aria-label={`Sort: ${SORT_LABEL[sort]}`}
              className="inline-flex h-8 items-center gap-1.5 rounded-control px-2.5 text-[12.5px] text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-[var(--hover)] data-[state=open]:text-ink"
            >
              {SORT_LABEL[sort]}
              <I.chevronDown size={13} className="text-ink-3" />
            </button>
          </Menu.Trigger>
        </Tip>
        <Menu.Portal>
          <Menu.Content align="end" sideOffset={6} className="pop glass-pop z-50 w-44 p-1.5">
            <Menu.RadioGroup value={sort} onValueChange={(v) => set({ sort: v as HomeSort })}>
              {(Object.keys(SORT_LABEL) as HomeSort[]).map((k) => (
                <Menu.RadioItem key={k} value={k} className="menu-row">
                  <span className="flex-1">{SORT_LABEL[k]}</span>
                  <Menu.ItemIndicator>
                    <I.check size={14} className="text-accent" />
                  </Menu.ItemIndicator>
                </Menu.RadioItem>
              ))}
            </Menu.RadioGroup>
          </Menu.Content>
        </Menu.Portal>
      </Menu.Root>
      <fieldset aria-label="Layout" className="home-layout m-0 flex items-center rounded-control border-0 p-0.5">
        {(
          [
            ['grid', I.grid, 'Grid'],
            ['list', I.list, 'List'],
          ] as const
        ).map(([v, Icon, label]) => (
          <Tip key={v} label={label}>
            <button
              type="button"
              aria-pressed={layout === v}
              aria-label={label}
              onClick={() => set({ layout: v })}
              className={cx(
                'inline-flex size-7 items-center justify-center rounded-[6px] transition-[background-color,color,box-shadow] motion',
                layout === v ? 'home-layout-on text-ink' : 'text-ink-3 hover:text-ink',
              )}
            >
              <Icon size={15} />
            </button>
          </Tip>
        ))}
      </fieldset>
    </div>
  )
}

/** A titled group of cards; its title folds it away (remembered while Home is open). */
const folded = new Set<string>()
function Section({
  title,
  children,
  count,
  projects,
}: {
  title: string
  children: ReactNode
  count: number
  /** Holds projects: follows the grid or list layout. */
  projects?: boolean
}) {
  const [open, setOpen] = useState(!folded.has(title))
  if (!count) return null
  return (
    <section aria-label={title}>
      <h2 className="mb-3">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => {
            if (open) folded.add(title)
            else folded.delete(title)
            setOpen(!open)
          }}
          className="home-section-toggle"
        >
          {title}
          <I.chevronDown size={13} className="home-section-chevron" />
        </button>
      </h2>
      {open && (projects ? <ProjectList>{children}</ProjectList> : <Grid>{children}</Grid>)}
    </section>
  )
}

/** What a drop would do, shown under the dragged card. */
function dropLabel(t: DropTarget | null, folders: FolderItem[]) {
  if (!t) return null
  if (t.kind === 'folder') return `Move to ${folders.find((f) => f.id === t.id)?.name ?? 'folder'}`
  if (t.kind === 'root') return 'Out of the folder'
  return 'New folder with both'
}

function Ghost({ d, p, folders }: { d: ProjectDrag; p: RecentItem | undefined; folders: FolderItem[] }) {
  const label = dropLabel(d.over, folders)
  return (
    <div className="home-ghost pointer-events-none fixed z-[60]" style={{ left: d.x, top: d.y }} aria-hidden>
      <div className="home-ghost-card w-[132px] overflow-hidden rounded-[8px]">
        {p ? <Thumb p={p} className="aspect-[16/10]" /> : null}
      </div>
      {label && (
        <div className="home-ghost-label t-secondary mt-2 w-max rounded-full px-2.5 py-1 font-medium">{label}</div>
      )}
    </div>
  )
}

type View = 'all' | 'recent' | 'pinned' | 'archive'
/** The views. Monochrome, like the folders under them: the label carries the meaning. */
const VIEWS: { id: View; label: string; icon: IconType }[] = [
  { id: 'all', label: 'All projects', icon: I.allProjects },
  { id: 'recent', label: 'Recent', icon: I.history },
  { id: 'pinned', label: 'Pinned', icon: I.pinned },
  { id: 'archive', label: 'Archive', icon: I.archive },
]
const VIEW_TITLE: Record<View, string> = { all: 'All projects', recent: 'Recent', pinned: 'Pinned', archive: 'Archive' }
/** "Recent" is what was opened in the last two weeks. */
const RECENT_DAYS = 14

/** A row in the sidebar: a view or a folder, with its count. */
function SideRow({
  icon: Icon,
  label,
  count,
  selected,
  onSelect,
  drop,
  over,
  rail,
}: {
  icon: IconType
  rail?: boolean
  label: string
  count: number
  selected: boolean
  onSelect: () => void
  drop?: string
  over?: boolean
}) {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={selected}
      data-drop={drop}
      data-over={over || undefined}
      onClick={onSelect}
      title={rail ? label : undefined}
      className="home-side-row"
    >
      <Icon size={16} className="home-side-glyph shrink-0" />
      <span className="home-side-text min-w-0 flex-1 truncate text-left">{label}</span>
      {count > 0 && <span className="home-side-count">{count}</span>}
    </button>
  )
}

const SIDE_KEY = 'beryl.homeSidebar'
function readSide(): boolean {
  try {
    return localStorage.getItem(SIDE_KEY) !== 'closed'
  } catch {
    return true
  }
}
function writeSide(open: boolean) {
  try {
    localStorage.setItem(SIDE_KEY, open ? 'open' : 'closed')
  } catch {}
}

export function Home() {
  const recent = useWorkspace((s) => s.recent)
  const folders = useWorkspace((s) => s.folders)
  const { newProject, openFolder: pickFolder, fileProjects, createFolder, renameFolder } = useWorkspace.getState()
  const [q, setQ] = useState('')
  const [inside, setInside] = useState<string | null>(null)
  const [renaming, setRenaming] = useState<string | null>(null)
  const [landed, setLanded] = useState<string | null>(null)
  const [view, setView] = useState<View>('all')
  const folder = inside ? (folders.find((f) => f.id === inside) ?? null) : null
  // A folder deleted (here or by an agent) while open: back to the top.
  useEffect(() => {
    if (inside && !folders.some((f) => f.id === inside)) setInside(null)
  }, [inside, folders])

  const { sort, layout, greeting: greet } = useHomePrefs()
  const sorted = useMemo(() => sortProjects(recent, sort), [recent, sort])
  // Archived projects (D-221) leave every view but the Archive and search.
  const live = useMemo(() => sorted.filter((p) => !p.archived), [sorted])
  const archived = useMemo(() => sorted.filter((p) => p.archived), [sorted])
  const inFolder = useMemo(() => {
    const m = new Map<string, RecentItem[]>()
    for (const p of live) if (p.folder) m.set(p.folder, [...(m.get(p.folder) ?? []), p])
    return m
  }, [live])
  const fresh = useMemo(() => {
    const since = Date.now() - RECENT_DAYS * DAY
    return live.filter((p) => p.openedAt >= since)
  }, [live])

  const land = (id: string) => {
    setLanded(id)
    setTimeout(() => setLanded((x) => (x === id ? null : x)), 650)
  }
  const { drag, onPointerDown } = useProjectDrag(
    (path, t) => {
      const p = recent.find((r) => r.path === path)
      if (!p) return false
      if (t.kind === 'folder') return p.folder !== t.id
      if (t.kind === 'root') return p.folder !== null
      const q = recent.find((r) => r.path === t.path)
      return t.path !== path && !!q && q.exists && q.folder === null
    },
    (path, t) => {
      if (t.kind === 'folder') {
        land(t.id)
        void fileProjects([path], t.id)
      } else if (t.kind === 'root') void fileProjects([path], null)
      else
        void createFolder([t.path, path]).then((f) => {
          if (f) {
            land(f.id)
            setRenaming(f.id)
          }
        })
    },
  )
  // Escape inside a folder goes back up (not while naming one or dragging).
  useEffect(() => {
    if (!inside) return
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || renaming) return
      const t = e.target as HTMLElement | null
      if (t?.closest('input, textarea, [role="menu"], [role="dialog"]')) return
      setInside(null)
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [inside, renaming])

  // The sidebar folds away (Ctrl+B or the button by the title), remembered between visits.
  const hasSide = recent.length + folders.length > 0
  const [sideOpen, setSideOpen] = useState(() => readSide())
  const toggleSide = () =>
    setSideOpen((o) => {
      writeSide(!o)
      return !o
    })
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'b') return
      const t = e.target as HTMLElement | null
      if (t?.closest('input, textarea, [contenteditable="true"]')) return
      e.preventDefault()
      setSideOpen((o) => {
        writeSide(!o)
        return !o
      })
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])

  // The sidebar's highlight slides to the chosen row, as in Settings.
  const sideList = useRef<HTMLDivElement>(null)
  const sideThumb = useThumb(
    sideList,
    '[aria-selected="true"]',
    `${view}:${inside ?? ''}:${q.trim() !== ''}:${folders.length}`,
  )

  // Ctrl+N: a new project, into the folder in view.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'n') return
      e.preventDefault()
      void useWorkspace.getState().newProject(inside ?? null)
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [inside])

  const ctx: HomeCtx = {
    folders,
    drag,
    startDrag: (p, e) => onPointerDown(p, e),
    landed,
    renaming,
    setRenaming,
    openFolder: (id) => {
      setQ('')
      setInside(id)
    },
    sort,
  }
  const go = (v: View) => {
    setQ('')
    setInside(null)
    setView(v)
  }

  const t = q.trim().toLowerCase()
  const searching = t.length > 0
  const matchedProjects = searching
    ? sorted.filter((p) => p.name.toLowerCase().includes(t) || p.path.toLowerCase().includes(t))
    : []
  const matchedFolders = searching ? folders.filter((f) => f.name.toLowerCase().includes(t)) : []
  const pinned = live.filter((p) => p.pinned)
  const loose = live.filter((p) => !p.pinned && !p.folder)
  const mine = folder ? (inFolder.get(folder.id) ?? []) : []
  const rootOver = drag?.over?.kind === 'root'

  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`
  const summary = folder
    ? plural(mine.length, 'project')
    : view === 'all'
      ? [folders.length ? plural(folders.length, 'folder') : '', plural(live.length, 'project')]
          .filter(Boolean)
          .join(' · ')
      : plural((view === 'recent' ? fresh : view === 'pinned' ? pinned : archived).length, 'project')

  const folderCards = (list: FolderItem[]) =>
    list.map((f) => <FolderCard key={f.id} f={f} items={inFolder.get(f.id) ?? []} />)
  const projectCards = (list: RecentItem[], showPlace: boolean) =>
    list.map((p) =>
      layout === 'list' ? (
        <ProjectRow key={p.path} p={p} showPlace={showPlace} />
      ) : (
        <ProjectCard key={p.path} p={p} showPlace={showPlace} />
      ),
    )

  const newFolder = async () => {
    const f = await createFolder()
    if (f) setRenaming(f.id)
  }

  return (
    <Ctx.Provider value={ctx}>
      <div
        className="home absolute inset-0 flex"
        data-dragging={drag ? '' : undefined}
        data-side={hasSide || undefined}
      >
        {hasSide && (
          <aside className="home-side" aria-label="Project views" data-collapsed={!sideOpen || undefined}>
            <div className="home-side-inner">
              <Tip label={sideOpen ? 'Collapse sidebar' : 'Expand sidebar'} keys="Ctrl B" side="right">
                <button
                  type="button"
                  aria-label={sideOpen ? 'Collapse sidebar' : 'Expand sidebar'}
                  aria-expanded={sideOpen}
                  className="home-side-toggle"
                  onClick={toggleSide}
                >
                  <I.panels size={15} />
                </button>
              </Tip>
              <button
                type="button"
                className="home-side-new"
                aria-keyshortcuts="Control+N"
                title={sideOpen ? undefined : 'New project'}
                onClick={() => void newProject(folder?.id ?? null)}
              >
                <I.plus size={14} className="shrink-0" />
                <span className="home-side-text flex-1 text-left">New project</span>
                <span className="home-side-keys flex items-center gap-0.5" aria-hidden>
                  <kbd className="home-side-key">Ctrl</kbd>
                  <kbd className="home-side-key">N</kbd>
                </span>
              </button>
              <label
                className="home-side-search"
                title={sideOpen ? undefined : 'Search'}
                onPointerDown={() => {
                  if (!sideOpen) toggleSide()
                }}
              >
                <I.search size={14} className="shrink-0" />
                <input
                  value={q}
                  onChange={(e) => setQ(e.target.value)}
                  placeholder="Search"
                  aria-label="Search projects"
                  className="w-full bg-transparent text-ink outline-none placeholder:text-ink-3"
                />
              </label>
              <div
                ref={sideList}
                role="tablist"
                aria-orientation="vertical"
                aria-label="Views"
                className="relative flex flex-col gap-0.5"
              >
                {sideThumb && (
                  <span
                    aria-hidden
                    className="nav-on nav-thumb pointer-events-none absolute right-0 left-0 rounded-[7px]"
                    data-still={!sideThumb.slide || undefined}
                    style={{ transform: `translateY(${sideThumb.y}px)`, top: 0, height: sideThumb.h }}
                  />
                )}
                {VIEWS.map((v) => (
                  <SideRow
                    rail={!sideOpen}
                    key={v.id}
                    icon={v.icon}
                    label={v.label}
                    count={
                      v.id === 'all'
                        ? live.length
                        : v.id === 'recent'
                          ? fresh.length
                          : v.id === 'pinned'
                            ? pinned.length
                            : archived.length
                    }
                    selected={!folder && !searching && view === v.id}
                    onSelect={() => go(v.id)}
                  />
                ))}
                <div className="home-side-label">
                  <span className="home-side-text">Folders</span>
                  <Tip label="New folder">
                    <button
                      type="button"
                      aria-label="Create folder"
                      className="home-side-add"
                      onClick={() => {
                        setView('all')
                        void newFolder()
                      }}
                    >
                      <I.plus size={14} />
                    </button>
                  </Tip>
                </div>
                {folders.map((f) => (
                  <SideRow
                    rail={!sideOpen}
                    key={f.id}
                    icon={I.folder}
                    label={f.name}
                    count={inFolder.get(f.id)?.length ?? 0}
                    selected={folder?.id === f.id && !searching}
                    onSelect={() => ctx.openFolder(f.id)}
                    drop={`folder:${f.id}`}
                    over={drag?.over?.kind === 'folder' && drag.over.id === f.id}
                  />
                ))}
                {folders.length === 0 && (
                  <p className="home-side-empty">Group projects by dragging one onto another.</p>
                )}
              </div>
            </div>
          </aside>
        )}
        <div className="min-w-0 flex-1 overflow-auto">
          <div className="home-main flex flex-col gap-9 px-9 pt-8 pb-20">
            {/* One row (D-221, after the reference the user chose): the title and what it holds on the
              left; search, the quieter actions and New project on the right, ending on the grid's edge. */}
            <header className="flex min-w-0 items-center gap-2">
              <div className="min-w-0 flex-1">
                {folder ? (
                  <nav aria-label="Breadcrumb" className="-ml-1.5 flex min-w-0 items-center gap-1">
                    <button
                      type="button"
                      data-drop="root"
                      data-over={rootOver || undefined}
                      onClick={() => setInside(null)}
                      className="home-crumb rounded-control px-1.5 font-display text-[26px] leading-[32px] font-normal tracking-[-0.01em] text-ink-3 transition-colors motion hover:text-ink"
                    >
                      Projects
                    </button>
                    <I.chevronRight size={18} className="shrink-0 text-ink-3" />
                    {renaming === folder.id ? (
                      <RenameField
                        initial={folder.name}
                        className="h-8 min-w-0 px-1.5 font-display text-[26px] leading-[32px]"
                        onDone={(n) => {
                          setRenaming(null)
                          if (n?.trim() && n.trim() !== folder.name) void renameFolder(folder.id, n)
                        }}
                      />
                    ) : (
                      <h1
                        aria-current="page"
                        title="Double-click to rename"
                        onDoubleClick={() => setRenaming(folder.id)}
                        className="min-w-0 truncate px-1.5 font-display text-[26px] leading-[32px] font-normal tracking-[-0.01em] text-ink"
                      >
                        {folder.name}
                      </h1>
                    )}
                  </nav>
                ) : (
                  <h1 className="-ml-1.5 min-w-0 truncate px-1.5 font-display text-[26px] leading-[32px] font-normal tracking-[-0.01em] text-ink">
                    {view === 'all' && greet ? greeting() : VIEW_TITLE[view]}
                  </h1>
                )}
                <p className="mt-0.5 truncate text-[12px] leading-4 text-ink-3 tabular-nums">{summary}</p>
              </div>
              {recent.length > 0 && (
                <label className="home-head-only field-search flex h-8 w-[232px] min-w-[140px] shrink items-center gap-2 rounded-control px-2.5 text-ink-3">
                  <I.search size={15} />
                  <input
                    value={q}
                    onChange={(e) => setQ(e.target.value)}
                    placeholder="Search projects"
                    aria-label="Search projects"
                    className="t-body w-full bg-transparent text-ink outline-none placeholder:text-ink-3"
                  />
                </label>
              )}
              {recent.length > 0 && <ViewControls />}
              {inTauri && !folder && (
                <IconButton icon={I.folderOpen} label="Open a project folder" onClick={() => void pickFolder()} />
              )}
              {!folder && view === 'all' && recent.length > 0 && (
                <IconButton icon={I.folderAdd} label="New folder" onClick={() => void newFolder()} />
              )}
              <Button
                variant="ink"
                icon={I.plus}
                className="home-head-only ml-1"
                onClick={() => void newProject(folder?.id ?? null)}
              >
                New project
              </Button>
            </header>

            {recent.length === 0 && folders.length === 0 ? (
              <div className="flex flex-col items-center gap-4 pt-[12vh] text-center">
                <span className="icon-tile" style={{ width: 56, height: 56 }}>
                  <I.folder size={26} />
                </span>
                <div>
                  <p className="t-body text-[15px] font-semibold text-ink">Start your first project</p>
                  <p className="t-secondary mx-auto mt-1 max-w-[42ch] text-ink-2">
                    A project is a folder on this computer with its pages, assets and history. Agents design in it with
                    you.
                  </p>
                </div>
                <div className="flex gap-2">
                  <Button variant="ink" icon={I.plus} onClick={() => void newProject()}>
                    New project
                  </Button>
                  {inTauri && (
                    <Button icon={I.folderOpen} onClick={() => void pickFolder()}>
                      Open a folder…
                    </Button>
                  )}
                </div>
              </div>
            ) : searching ? (
              matchedFolders.length + matchedProjects.length === 0 ? (
                <p className="t-body pt-10 text-center text-ink-2">No project or folder matches “{q.trim()}”.</p>
              ) : (
                <>
                  <Section title="Folders" count={matchedFolders.length}>
                    {folderCards(matchedFolders)}
                  </Section>
                  <Section title="Projects" count={matchedProjects.length} projects>
                    {projectCards(matchedProjects, true)}
                  </Section>
                </>
              )
            ) : folder ? (
              mine.length === 0 ? (
                <div className="flex flex-col items-center gap-3 pt-[10vh] text-center">
                  <div className="w-[180px]">
                    <FolderArt items={[]} />
                  </div>
                  <p className="t-body text-[15px] font-semibold text-ink">This folder is empty</p>
                  <p className="t-secondary max-w-[44ch] text-ink-2">
                    Drag projects onto it from Projects, or start one here.
                  </p>
                </div>
              ) : (
                <section aria-label={folder.name}>
                  <ProjectList>
                    {projectCards(
                      [...mine].sort((a, b) => Number(b.pinned) - Number(a.pinned)),
                      false,
                    )}
                  </ProjectList>
                </section>
              )
            ) : view === 'all' ? (
              <>
                <Section title="Pinned" count={pinned.length} projects>
                  {projectCards(pinned, true)}
                </Section>
                <Section title="Folders" count={folders.length}>
                  {folderCards(folders)}
                </Section>
                <Section title="Projects" count={loose.length} projects>
                  {projectCards(loose, false)}
                </Section>
              </>
            ) : (
              (() => {
                const list = view === 'recent' ? fresh : view === 'pinned' ? pinned : archived
                if (!list.length)
                  return (
                    <div className="flex flex-col items-center gap-2 pt-[10vh] text-center">
                      <p className="t-body text-[15px] font-semibold text-ink">
                        {view === 'recent'
                          ? 'Nothing opened in the last two weeks'
                          : view === 'pinned'
                            ? 'No pinned projects'
                            : 'The Archive is empty'}
                      </p>
                      <p className="t-secondary max-w-[44ch] text-ink-2">
                        {view === 'recent'
                          ? 'Projects you open show up here.'
                          : view === 'pinned'
                            ? 'Pin a project from its menu to keep it at the top.'
                            : 'Archive a project from its menu to put it away. Nothing on disk changes.'}
                      </p>
                    </div>
                  )
                return (
                  <section aria-label={VIEW_TITLE[view]}>
                    <ProjectList>{projectCards(list, true)}</ProjectList>
                  </section>
                )
              })()
            )}
          </div>
        </div>
      </div>
      {drag && <Ghost d={drag} p={recent.find((r) => r.path === drag.path)} folders={folders} />}
      <DeleteProjectDialog />
    </Ctx.Provider>
  )
}
