// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The home screen: recent and pinned projects as cards with thumbnails (BUILD §12), grouped in
 * folders (D-195). It shows when no tab is open. A card opens its project in a tab; missing
 * folders say so and can be removed.
 *
 * Folders are Beryl's own grouping, kept in the app database; nothing on disk moves. A folder
 * card holds its newest projects as sheets that fan out on hover. Drag a project onto a folder
 * to file it, onto another project to make a folder of the two, or onto the "Projects" crumb to
 * take it out; the same moves are in each card's menu for the keyboard.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { createContext, type ReactNode, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { FolderItem, RecentItem } from '../doc/backend'
import { inTauri } from '../state/settings'
import { useWorkspace } from '../state/workspace'
import { I, type IconType } from '../ui/icons'
import { Button, cx, Segmented, Tip } from '../ui/kit'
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

type Layout = 'grid' | 'list'
const LAYOUT_KEY = 'beryl.homeLayout'

interface HomeCtx {
  layout: Layout
  folders: FolderItem[]
  drag: ProjectDrag | null
  startDrag: (p: RecentItem, e: React.PointerEvent<HTMLElement>) => void
  /** A folder that just took a project: its sheets give a small bounce. */
  landed: string | null
  renaming: string | null
  setRenaming: (id: string | null) => void
  openFolder: (id: string | null) => void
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
          className="absolute inset-0 m-auto max-h-[80%] max-w-[84%] object-contain drop-shadow-[0_2px_8px_rgb(0_0_0/0.18)]"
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
function FolderArt({
  items,
  over,
  landed,
  small,
}: {
  items: RecentItem[]
  over?: boolean
  landed?: boolean
  small?: boolean
}) {
  const sheets = items.slice(0, 3)
  return (
    <div
      className={cx('folder-art relative aspect-[16/10]', small && 'folder-art-sm')}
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

function MenuRow({
  icon: Icon,
  children,
  hint,
  onSelect,
}: {
  icon: IconType
  children: ReactNode
  hint?: string
  onSelect: () => void
}) {
  return (
    <Menu.Item onSelect={onSelect} className="menu-row">
      <Icon size={16} className="text-ink-2" />
      <span className="flex-1 whitespace-nowrap">{children}</span>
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
        <Menu.Content align="end" sideOffset={6} className="pop glass-pop z-50 w-max min-w-56 max-w-[320px] p-1.5">
          {children}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

/** Move to a folder, a new folder, or out of one: the keyboard's way to file a project. */
function ProjectMenuItems({ p }: { p: RecentItem }) {
  const { folders, setRenaming } = useHome()
  const { fileProjects, createFolder, pin, forget } = useWorkspace.getState()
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
          <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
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
          {p.folder && (
            <MenuRow icon={I.back} onSelect={() => void fileProjects([p.path], null)}>
              Out of this folder
            </MenuRow>
          )}
        </>
      )}
      <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
      <MenuRow icon={I.trash} hint="The folder stays on disk" onSelect={() => void forget(p.path)}>
        Remove from this list
      </MenuRow>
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
      <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
      <MenuRow icon={I.trash} hint="Projects are kept" onSelect={() => void deleteFolder(f.id)}>
        Delete folder
      </MenuRow>
    </>
  )
}

/** "Marketing · Opened 5 minutes ago". */
function projectMeta(p: RecentItem, folders: FolderItem[], showPlace: boolean) {
  if (!p.exists) return 'Moved or deleted'
  const place = showPlace && p.folder ? folders.find((f) => f.id === p.folder)?.name : null
  return place ? `${place} · Opened ${ago(p.openedAt)}` : `Opened ${ago(p.openedAt)}`
}

function folderMeta(items: RecentItem[]) {
  const n = items.length
  const count = `${n} project${n === 1 ? '' : 's'}`
  const newest = items[0]
  return newest ? `${count} · ${ago(newest.openedAt)}` : 'Empty'
}

function ProjectCard({ p, showPlace }: { p: RecentItem; showPlace: boolean }) {
  const h = useHome()
  const { openProject, pin } = useWorkspace.getState()
  const [menu, setMenu] = useState(false)
  const over = h.drag?.over?.kind === 'project' && h.drag.over.path === p.path
  const list = h.layout === 'list'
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
        className={cx(
          'home-card w-full text-left disabled:cursor-default',
          list ? 'home-row flex items-center gap-3.5 rounded-[10px] py-2 pr-28 pl-2' : 'block',
        )}
      >
        <Thumb
          p={p}
          className={list ? 'aspect-[16/10] w-16 shrink-0 rounded-[6px]' : 'aspect-[16/10] rounded-[10px]'}
        />
        <div className={cx('min-w-0 flex-1', !list && 'px-0.5 pt-3.5')}>
          <p
            className={cx(
              'truncate font-medium tracking-[-0.01em]',
              list ? 'text-[14px] leading-5' : 'text-[15px] leading-5',
              p.exists ? 'text-ink' : 'text-ink-3',
            )}
          >
            {p.name}
          </p>
          <p className="mt-1 truncate font-mono text-[11px] leading-4 text-ink-3">
            {projectMeta(p, h.folders, showPlace)}
          </p>
        </div>
      </button>
      <div
        className={cx(
          'absolute flex gap-1 transition-opacity motion',
          list ? 'top-1/2 right-2 -translate-y-1/2' : 'top-2 right-2',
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

function FolderCard({ f, items }: { f: FolderItem; items: RecentItem[] }) {
  const h = useHome()
  const { renameFolder } = useWorkspace.getState()
  const [menu, setMenu] = useState(false)
  const over = h.drag?.over?.kind === 'folder' && h.drag.over.id === f.id
  const renaming = h.renaming === f.id
  const list = h.layout === 'list'
  const name = renaming ? (
    <RenameField
      initial={f.name}
      className={list ? 'h-7 w-full px-1.5 text-[14px] font-medium' : 'h-7 w-full px-1.5 text-[15px] font-medium'}
      onDone={(n) => {
        h.setRenaming(null)
        if (n?.trim() && n.trim() !== f.name) void renameFolder(f.id, n)
      }}
    />
  ) : (
    <p
      className={cx(
        'truncate font-medium tracking-[-0.01em] text-ink',
        list ? 'text-[14px] leading-5' : 'text-[15px] leading-5',
      )}
    >
      {f.name}
    </p>
  )
  const meta = <p className="mt-1 truncate font-mono text-[11px] leading-4 text-ink-3">{folderMeta(items)}</p>
  const art = <FolderArt items={items} over={over} landed={h.landed === f.id} small={list} />
  const open = () => h.openFolder(f.id)
  const keys = (e: React.KeyboardEvent) => {
    if (e.key === 'F2') {
      e.preventDefault()
      h.setRenaming(f.id)
    }
  }
  return (
    <li className="group relative" data-drop={`folder:${f.id}`} data-over={over || undefined}>
      {list ? (
        <div className="home-card home-row flex items-center gap-3.5 rounded-[10px] py-2 pr-28 pl-2">
          <button
            type="button"
            onClick={open}
            onKeyDown={keys}
            onContextMenu={(e) => {
              e.preventDefault()
              setMenu(true)
            }}
            aria-label={`Open folder ${f.name}, ${items.length} project${items.length === 1 ? '' : 's'}`}
            className="home-hit absolute inset-0 rounded-[10px]"
          />
          <div className="pointer-events-none w-16 shrink-0">{art}</div>
          <div className={cx('relative min-w-0 flex-1', !renaming && 'pointer-events-none')}>
            {name}
            {meta}
          </div>
        </div>
      ) : (
        <>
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
              <div className="px-0.5 pt-3.5">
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
        </>
      )}
      <div
        className={cx(
          'absolute flex gap-1 transition-opacity motion',
          list ? 'top-1/2 right-2 -translate-y-1/2' : 'top-3 right-3',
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
  const { layout } = useHome()
  return (
    <ul
      className={cx(
        'home-grid',
        layout === 'grid'
          ? 'grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-x-6 gap-y-8'
          : 'home-list flex flex-col gap-0.5',
      )}
    >
      {children}
    </ul>
  )
}

function Section({ title, children, count }: { title: string; children: ReactNode; count: number }) {
  if (!count) return null
  return (
    <section aria-label={title}>
      <h2 className="mb-4 text-[12.5px] leading-[18px] font-medium text-ink-3">{title}</h2>
      <Grid>{children}</Grid>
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

export function Home() {
  const recent = useWorkspace((s) => s.recent)
  const folders = useWorkspace((s) => s.folders)
  const { newProject, openFolder: pickFolder, fileProjects, createFolder, renameFolder } = useWorkspace.getState()
  const [q, setQ] = useState('')
  const [inside, setInside] = useState<string | null>(null)
  const [renaming, setRenaming] = useState<string | null>(null)
  const [landed, setLanded] = useState<string | null>(null)
  const [layout, setLayoutState] = useState<Layout>(() =>
    localStorage.getItem(LAYOUT_KEY) === 'list' ? 'list' : 'grid',
  )
  const setLayout = (l: Layout) => {
    setLayoutState(l)
    localStorage.setItem(LAYOUT_KEY, l)
  }
  const folder = inside ? (folders.find((f) => f.id === inside) ?? null) : null
  // A folder deleted (here or by an agent) while open: back to the top.
  useEffect(() => {
    if (inside && !folders.some((f) => f.id === inside)) setInside(null)
  }, [inside, folders])

  const sorted = useMemo(() => [...recent].sort(byOpened), [recent])
  const inFolder = useMemo(() => {
    const m = new Map<string, RecentItem[]>()
    for (const p of sorted) if (p.folder) m.set(p.folder, [...(m.get(p.folder) ?? []), p])
    return m
  }, [sorted])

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

  const ctx: HomeCtx = {
    layout,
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
  }

  const t = q.trim().toLowerCase()
  const searching = t.length > 0
  const matchedProjects = searching
    ? sorted.filter((p) => p.name.toLowerCase().includes(t) || p.path.toLowerCase().includes(t))
    : []
  const matchedFolders = searching ? folders.filter((f) => f.name.toLowerCase().includes(t)) : []
  const pinned = recent.filter((p) => p.pinned)
  const loose = recent.filter((p) => !p.pinned && !p.folder)
  const mine = folder ? (inFolder.get(folder.id) ?? []) : []
  const rootOver = drag?.over?.kind === 'root'

  const folderCards = (list: FolderItem[]) =>
    list.map((f) => <FolderCard key={f.id} f={f} items={inFolder.get(f.id) ?? []} />)
  const projectCards = (list: RecentItem[], showPlace: boolean) =>
    list.map((p) => <ProjectCard key={p.path} p={p} showPlace={showPlace} />)

  const newFolder = async () => {
    const f = await createFolder()
    if (f) setRenaming(f.id)
  }

  return (
    <Ctx.Provider value={ctx}>
      <div className="home absolute inset-0 overflow-auto" data-dragging={drag ? '' : undefined}>
        <div className="mx-auto flex max-w-[1080px] flex-col gap-12 px-12 pt-16 pb-20">
          <header className="flex flex-wrap items-center gap-2">
            {folder ? (
              <nav aria-label="Breadcrumb" className="mr-auto flex min-w-0 items-center gap-1.5">
                <button
                  type="button"
                  data-drop="root"
                  data-over={rootOver || undefined}
                  onClick={() => setInside(null)}
                  className="home-crumb rounded-control px-1.5 font-display text-[34px] leading-[40px] font-normal tracking-[-0.01em] text-ink-3 transition-colors motion hover:text-ink"
                >
                  Projects
                </button>
                <I.chevronRight size={22} className="shrink-0 text-ink-3" />
                {renaming === folder.id ? (
                  <RenameField
                    initial={folder.name}
                    className="h-10 min-w-0 px-1.5 font-display text-[34px] leading-[40px]"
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
                    className="min-w-0 truncate px-1.5 font-display text-[34px] leading-[40px] font-normal tracking-[-0.01em] text-ink"
                  >
                    {folder.name}
                  </h1>
                )}
              </nav>
            ) : (
              <h1 className="mr-auto font-display text-[34px] leading-[40px] font-normal tracking-[-0.01em] text-ink">
                Projects
              </h1>
            )}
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
            {recent.length > 0 && (
              <div className="mr-1">
                <Segmented
                  label="Layout"
                  size="sm"
                  value={layout}
                  onChange={setLayout}
                  options={[
                    { value: 'grid', label: '', icon: I.grid, title: 'Grid' },
                    { value: 'list', label: '', icon: I.list, title: 'List' },
                  ]}
                />
              </div>
            )}
            {inTauri && !folder && (
              <Button variant="ghost" onClick={() => void pickFolder()}>
                Open…
              </Button>
            )}
            {!folder && recent.length > 0 && (
              <Button variant="ghost" icon={I.folderAdd} onClick={() => void newFolder()}>
                New folder
              </Button>
            )}
            <Button variant="ink" icon={I.plus} onClick={() => void newProject(folder?.id ?? null)}>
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
                <Section title="Projects" count={matchedProjects.length}>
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
                <Grid>
                  {projectCards(
                    [...mine].sort((a, b) => Number(b.pinned) - Number(a.pinned)),
                    false,
                  )}
                </Grid>
              </section>
            )
          ) : (
            <>
              <Section title="Pinned" count={pinned.length}>
                {projectCards(pinned, true)}
              </Section>
              <Section title="Folders" count={folders.length}>
                {folderCards(folders)}
              </Section>
              <Section title={pinned.length || folders.length ? 'Recent' : 'Recent projects'} count={loose.length}>
                {projectCards(loose, false)}
              </Section>
            </>
          )}
        </div>
      </div>
      {drag && <Ghost d={drag} p={recent.find((r) => r.path === drag.path)} folders={folders} />}
    </Ctx.Provider>
  )
}
