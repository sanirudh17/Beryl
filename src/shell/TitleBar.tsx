// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Custom Windows title bar: project switcher, tab strip, command palette, caption buttons.
 * Empty space is a drag region; double-click maximises (data-tauri-drag-region).
 */

import * as Popover from '@radix-ui/react-popover'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { useAgentSession } from '../agents/session'
import { PeerAvatar } from '../collab/PeerAvatar'
import { useCollab } from '../collab/store'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { useUi } from '../state/ui'
import { useWorkspace } from '../state/workspace'
import { AgentBusy } from '../ui/AgentBusy'
import { inkOn } from '../ui/color'
import { I } from '../ui/icons'
import { cx, IconButton, Tip } from '../ui/kit'
import { useTabDrag, useTabSettle } from './useTabDrag'
import { useSlotMotion, useTabMotion } from './useTabMotion'

export function BerylMark({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 1024 1024" aria-hidden>
      <polygon points="512,96 808,268 808,756 512,928 216,756 216,268" fill="#0E6E7D" />
      <polygon points="512,96 808,268 512,440 216,268" fill="#7AD3DA" />
      <polygon points="216,268 512,440 512,928 216,756" fill="#2FA4B4" />
      <polygon points="512,440 808,268 808,756 512,928" fill="#137F8F" />
    </svg>
  )
}

/** A project's mark: a folder, as on disk (a project is a `.beryl` folder). */
export function ProjectTile({ size = 22 }: { size?: number }) {
  return (
    <span aria-hidden className="grid shrink-0 place-items-center text-ink-2" style={{ width: size, height: size }}>
      {/* The folder's tab puts its weight low: a size near the cap height, lifted 1px, centres its
          body on the name's letters rather than its bounding box. */}
      <I.folder size={Math.round(size * 0.74)} className="-translate-y-px" />
    </span>
  )
}

/** How many agent turns are running per project (BUILD §9: the switcher and tabs show it). */
function useRunning(): Record<string, number> {
  const key = useAgentSession((s) =>
    Object.values(s.threads)
      .filter((t) => t.activeTurnId && t.projectId)
      .map((t) => t.projectId)
      .sort()
      .join(','),
  )
  const out: Record<string, number> = {}
  for (const id of key ? key.split(',') : []) out[id] = (out[id] ?? 0) + 1
  return out
}

function ProjectSwitcher() {
  const running = useRunning()
  const { tabs, activeId, recent } = useWorkspace(
    useShallow((s) => ({ tabs: s.tabs, activeId: s.activeId, recent: s.recent })),
  )
  const ws = useWorkspace.getState()
  const current = tabs.find((t) => t.id === activeId)?.project ?? null
  const [open, setOpen] = useState(false)
  const [q, setQ] = useState('')
  const list = recent.filter((p) => p.exists && p.name.toLowerCase().includes(q.trim().toLowerCase())).slice(0, 12)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'p') {
        e.preventDefault()
        setOpen((o) => !o)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
  useEffect(() => {
    if (open) void useWorkspace.getState().refreshRecent()
  }, [open])

  const go = (f: () => Promise<void>) => {
    setOpen(false)
    void f()
  }

  return (
    <Popover.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        setQ('')
      }}
    >
      <Tip label="Switch project" keys="Ctrl P">
        <Popover.Trigger asChild>
          <button
            type="button"
            className="flex h-8 items-center gap-2 rounded-control pr-1.5 pl-1.5 text-ink transition-colors motion hover:bg-[var(--hover)] data-[state=open]:bg-[var(--press)]"
          >
            <ProjectTile />
            <span className="t-body optical max-w-[180px] truncate font-semibold tracking-[-0.1px]">
              {current?.name ?? 'Projects'}
            </span>
            <I.chevronDown size={14} className="text-ink-3" />
          </button>
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content align="start" sideOffset={6} className="pop glass-pop z-50 w-[320px] p-1.5 outline-none">
          <label className="mb-1 flex h-9 items-center gap-2 rounded-control bg-surface-2 px-2.5 text-ink-3 shadow-[inset_0_0_0_1px_var(--hairline)]">
            <I.search size={15} />
            <input
              // biome-ignore lint/a11y/noAutofocus: the switcher opens to search, like Ctrl+P elsewhere
              autoFocus
              value={q}
              onChange={(e) => setQ(e.target.value)}
              onKeyDown={(e) => {
                const first = list[0]
                if (e.key === 'Enter' && first) go(() => ws.openProject(first.path))
              }}
              placeholder="Search projects"
              aria-label="Search projects"
              className="t-body w-full bg-transparent text-ink outline-none placeholder:text-ink-3"
            />
          </label>
          <div className="menu-label">{list.some((p) => p.pinned) ? 'Pinned and recent' : 'Recent'}</div>
          {list.length === 0 && (
            <p className="t-secondary px-2 py-3 text-ink-3">
              {q.trim() ? `No project matches “${q.trim()}”.` : 'No recent projects yet.'}
            </p>
          )}
          <div className="max-h-[320px] overflow-auto">
            {list.map((p) => {
              const count = tabs.filter((t) => t.project.path === p.path).length
              const on = current?.path === p.path
              const busy = running[tabs.find((t) => t.project.path === p.path)?.project.id ?? ''] ?? 0
              return (
                <button
                  key={p.path}
                  type="button"
                  onClick={() => go(() => ws.openProject(p.path))}
                  className="menu-row w-full text-left hover:bg-[var(--hover)]"
                >
                  <ProjectTile size={20} />
                  <span className="flex-1 truncate">{p.name}</span>
                  {p.pinned && <I.pin size={13} className="text-ink-3" aria-label="Pinned" />}
                  {busy > 0 && (
                    <span className="flex items-center gap-1 text-[11.5px] text-accent tabular-nums">
                      <span className="size-1.5 animate-pulse rounded-full bg-accent" aria-hidden />
                      {busy} {busy === 1 ? 'agent' : 'agents'}
                    </span>
                  )}
                  {count > 0 && (
                    <span className="t-secondary text-ink-3 tabular-nums">
                      {count} {count === 1 ? 'tab' : 'tabs'}
                    </span>
                  )}
                  {on && <I.check size={14} className="text-accent" />}
                </button>
              )
            })}
          </div>
          <div className="mx-1 my-1.5 h-px bg-hairline" />
          <button
            type="button"
            onClick={() => go(ws.newProject)}
            className="menu-row w-full text-left hover:bg-[var(--hover)]"
          >
            <I.folderAdd size={16} className="text-ink-2" />
            <span className="flex-1">New project</span>
          </button>
          {inTauri && (
            <button
              type="button"
              onClick={() => go(ws.openFolder)}
              className="menu-row w-full text-left hover:bg-[var(--hover)]"
            >
              <I.folderOpen size={16} className="text-ink-2" />
              <span className="flex-1">Open a folder…</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => go(ws.goHome)}
            className="menu-row w-full text-left hover:bg-[var(--hover)]"
          >
            <I.home size={16} className="text-ink-2" />
            <span className="flex-1">All projects</span>
          </button>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

/** Slides the active tab's highlight to wherever the active tab is, following its size. */
/** Where the active tab's highlight sits. `order` re-measures it after a reorder, where neither the
 * active tab nor the count changed but the tab moved. */
function useTabPill(
  list: React.RefObject<HTMLDivElement | null>,
  activeId: string | null,
  order: string,
  moving: boolean,
) {
  const [pill, setPill] = useState<{ x: number; w: number } | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when tabs come and go
  useLayoutEffect(() => {
    // Home is a stop on the same track, so going home and back slides like any tab change.
    const el = list.current?.querySelector<HTMLElement>(`[data-tab="${activeId ?? 'home'}"]`)
    if (!el) return setPill(null)
    // A tab in a growing slot shows only as much of itself as the slot does.
    const slot = el.parentElement?.classList.contains('tab-slot') ? el.parentElement : null
    const row = el.closest('[role="tablist"]')
    const measure = () =>
      setPill((p) => {
        // More tabs than fit: the row scrolls, and the active tab draws its own highlight.
        if (row && row.scrollWidth > row.clientWidth + 1) return null
        const next = { x: el.offsetLeft, w: slot ? Math.min(el.offsetWidth, slot.offsetWidth) : el.offsetWidth }
        return p && p.x === next.x && p.w === next.w ? p : next
      })
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    // While tabs open or close, neighbours move without changing size: follow them every frame.
    let raf = 0
    const follow = () => {
      measure()
      raf = requestAnimationFrame(follow)
    }
    if (moving) raf = requestAnimationFrame(follow)
    return () => {
      ro.disconnect()
      cancelAnimationFrame(raf)
      if (moving) measure()
    }
  }, [activeId, order, list, moving])
  return pill
}

/** A tab's slot: idle it is invisible to layout; opening it grows to the tab, closing it shrinks away. */
function TabSlot({
  phase,
  width,
  onFinish,
  children,
}: {
  phase: 'opening' | 'closing' | null
  width: number
  onFinish: () => void
  children: React.ReactNode
}) {
  const ref = useRef<HTMLDivElement>(null)
  useSlotMotion(phase, ref, onFinish)
  return (
    <div
      ref={ref}
      className={phase ? `tab-slot tab-${phase}` : 'contents'}
      data-collapsed={phase === 'opening' || undefined}
      inert={phase === 'closing' || undefined}
      aria-hidden={phase === 'closing' || undefined}
      style={phase === 'closing' ? ({ '--tab-slot-w': `${width}px` } as React.CSSProperties) : undefined}
    >
      {children}
    </div>
  )
}

function Tabs() {
  const running = useRunning()
  const { files, activeId } = useWorkspace(useShallow((s) => ({ files: s.tabs, activeId: s.activeId })))
  const ws = useWorkspace.getState()
  const selectFile = (id: string) => void ws.selectTab(id)
  const closeFile = (id: string) => void ws.closeTab(id)
  const newFile = () => void ws.newTab()
  const moveFile = ws.moveTab
  // With tabs from more than one project, each tab names its project too.
  const multi = new Set(files.map((f) => f.project.id)).size > 1
  const list = useRef<HTMLDivElement>(null)
  const tabDrag = useTabDrag(list, files.length, moveFile)
  // Opened tabs grow in and closed ones shrink away in their slots (a restored session just appears).
  const motion = useTabMotion(files)
  const strip = useRef<HTMLDivElement>(null)
  const order = files.map((f) => f.id).join(' ')
  const pill = useTabPill(strip, activeId, order, motion.moving)
  const settling = useTabSettle(list, order)
  // While a tab is dragged or the tabs settle, the active tab draws its own highlight.
  const pillShown = pill !== null && tabDrag.dragging === null && !settling
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new or closed tab moves the active one
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [activeId, order, motion.moving])
  return (
    <div ref={strip} className="relative flex h-full min-w-0 items-center gap-1" data-tauri-drag-region>
      {pill && pillShown && (
        <span
          aria-hidden
          className="tab-on tab-pill pointer-events-none absolute top-1/2 left-0 h-8 rounded-control"
          style={{ width: pill.w, transform: `translate(${pill.x}px, -50%)` }}
        />
      )}
      <Tip label="All projects">
        <button
          type="button"
          data-tab="home"
          aria-label="All projects"
          aria-pressed={activeId === null}
          onClick={() => void ws.goHome()}
          className={cx(
            'relative flex size-8 shrink-0 items-center justify-center rounded-control transition-colors motion',
            activeId === null ? 'text-ink' : 'text-ink-3 hover:bg-[var(--hover)] hover:text-ink',
            activeId === null && !pill && 'tab-on',
          )}
        >
          <I.home size={15} />
        </button>
      </Tip>
      <div
        ref={list}
        role="tablist"
        aria-label="Open files"
        className="tab-row flex min-w-0 items-center gap-1"
        onWheel={(e) => {
          if (!e.deltaX) e.currentTarget.scrollLeft += e.deltaY
        }}
      >
        {motion.displayed.map((entry) => {
          const f = entry.item
          const ghost = entry.closing
          // Drag and the keyboard count live tabs only; a closing ghost has no index.
          const i = ghost ? -1 : files.indexOf(f)
          const on = !ghost && f.id === activeId
          const phase = entry.closing ? 'closing' : entry.opening ? 'opening' : null
          return (
            <TabSlot key={f.id} phase={phase} width={entry.width} onFinish={() => motion.finish(f.id)}>
              <div
                ref={ghost ? undefined : motion.measure(f.id)}
                data-tab={ghost ? undefined : f.id}
                role="tab"
                data-ghost={ghost || undefined}
                aria-selected={on}
                aria-keyshortcuts="Control+W"
                tabIndex={on ? 0 : -1}
                data-dragging={tabDrag.dragging === i || undefined}
                style={
                  ghost || tabDrag.dragging === null ? undefined : { transform: `translateX(${tabDrag.shift(i)}px)` }
                }
                title={`${f.project.name} / ${f.title}`}
                onPointerDown={(e) => !ghost && tabDrag.onPointerDown(i, e)}
                onMouseDown={(e) => {
                  if (e.button === 1) {
                    e.preventDefault()
                    closeFile(f.id)
                  }
                }}
                onClick={() => !ghost && selectFile(f.id)}
                onKeyDown={(e) => {
                  if (e.ctrlKey && e.shiftKey && (e.key === 'PageUp' || e.key === 'PageDown')) {
                    // Moves the tab itself, as in browsers.
                    e.preventDefault()
                    const to = i + (e.key === 'PageDown' ? 1 : -1)
                    if (to >= 0 && to < files.length) {
                      moveFile(i, to)
                      requestAnimationFrame(() =>
                        document.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus(),
                      )
                    }
                    return
                  }
                  if (e.key === 'Enter' || e.key === ' ') selectFile(f.id)
                  if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
                    const n = files[(i + (e.key === 'ArrowRight' ? 1 : files.length - 1)) % files.length]
                    if (n) {
                      selectFile(n.id)
                      requestAnimationFrame(() =>
                        document.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus(),
                      )
                    }
                  }
                }}
                className={cx(
                  'tab group relative flex h-8 min-w-[112px] max-w-[240px] shrink items-center gap-2 rounded-control pr-1 pl-2.5 transition-colors motion',
                  on ? 'text-ink' : 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink',
                  // The dragged tab is a raised chip too, so it never passes bare over the labels it crosses.
                  (on || tabDrag.dragging === i) && !pillShown && 'tab-on',
                )}
              >
                {/* While an agent works in this tab's project, its mark takes the page icon's place (D-193). */}
                {(running[f.project.id] ?? 0) > 0 ? (
                  <AgentBusy
                    className="tab-part"
                    label={`${running[f.project.id]} agent${running[f.project.id] === 1 ? '' : 's'} working`}
                  />
                ) : (
                  <I.page size={14} className={cx('tab-part shrink-0', on ? 'text-accent' : 'text-ink-3')} />
                )}
                <span className="tab-part tab-label t-secondary min-w-0 flex-1 truncate font-medium tabular-nums">
                  {multi && <span className="font-normal text-ink-3">{f.project.name} / </span>}
                  {f.title}
                </span>
                {/* Like browser tabs: the close mark is a mouse affordance; the keyboard closes with Ctrl+W. */}
                <span
                  aria-hidden
                  title="Close"
                  onClick={(e) => {
                    e.stopPropagation()
                    closeFile(f.id)
                  }}
                  className={cx(
                    'tab-part flex size-5 shrink-0 items-center justify-center rounded-[5px] text-ink-3 transition-opacity motion hover:bg-[var(--press)] hover:text-ink',
                    on ? 'opacity-100' : 'opacity-0 group-hover:opacity-100',
                  )}
                >
                  <I.close size={12} />
                </span>
              </div>
            </TabSlot>
          )
        })}
      </div>
      <IconButton icon={I.plus} label="New file" keys="Ctrl T" className="size-7" onClick={newFile} />
    </div>
  )
}

function Caption({
  kind,
  onClick,
  label,
}: {
  kind: 'min' | 'max' | 'restore' | 'close'
  onClick: () => void
  label: string
}) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      className={cx(
        'flex h-11 w-[46px] items-center justify-center text-ink transition-colors motion focus-visible:outline-offset-[-2px]',
        kind === 'close' ? 'hover:bg-[#c42b1c] hover:text-white active:bg-[#c42b1c]/90' : 'hover:bg-[var(--hover)]',
      )}
    >
      <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1" aria-hidden>
        {kind === 'min' && <path d="M0 5.5h10" />}
        {kind === 'max' && <rect x="0.5" y="0.5" width="9" height="9" rx="1" />}
        {kind === 'restore' && (
          <>
            <rect x="0.5" y="2.5" width="7" height="7" rx="1" />
            <path d="M2.5 2.5V1.5a1 1 0 011-1h5a1 1 0 011 1v5a1 1 0 01-1 1h-1" />
          </>
        )}
        {kind === 'close' && <path d="M.5.5l9 9M9.5.5l-9 9" />}
      </svg>
    </button>
  )
}

function RoomPeers() {
  const projectId = useDoc((s) => s.project?.id ?? null)
  const room = useCollab((s) => (projectId ? s.rooms[projectId] : undefined))
  const followPeerId = useCollab((s) => s.followPeerId)
  const toggleFollow = useCollab((s) => s.toggleFollow)
  const stopFollow = useCollab((s) => s.stopFollow)

  if (!room || room.peers.length === 0) return null
  const followed = followPeerId ? room.peers.find((p) => p.peerId === followPeerId) : null

  return (
    <div className="mr-1.5 flex shrink-0 items-center gap-1.5" data-room-avatars>
      {followed && (
        <div
          data-following-peer={followed.peerId}
          className="flex h-6 items-center gap-1.5 rounded-full pr-1 pl-2.5 text-[11.5px] font-medium shadow-sm"
          style={{ background: followed.colour, color: inkOn(followed.colour) }}
        >
          <span className="max-w-[120px] truncate">Following {followed.name}</span>
          <button
            type="button"
            aria-label="Stop following"
            onClick={stopFollow}
            className="flex size-4 items-center justify-center rounded-full bg-black/15 hover:bg-black/25"
          >
            <I.close size={10} />
          </button>
        </div>
      )}
      <div className="flex items-center -space-x-1.5">
        {room.peers.slice(0, 6).map((p) => {
          const isSelf = p.peerId === room.localPeerId
          const following = followPeerId === p.peerId
          const tip = isSelf
            ? `${p.name} (you)`
            : following
              ? `${p.name} · Following (click to stop)`
              : `${p.name} · Click to follow`
          return (
            <Tip key={p.peerId} label={tip}>
              <button
                type="button"
                data-peer-avatar={p.peerId}
                aria-label={tip}
                aria-pressed={following}
                disabled={isSelf}
                onClick={() => !isSelf && toggleFollow(p.peerId)}
                className={cx(
                  'relative rounded-full ring-2 ring-[var(--window)] transition-transform motion',
                  !isSelf && 'cursor-pointer hover:z-10 hover:scale-105',
                  following && 'z-10 ring-offset-1 ring-offset-[var(--window)]',
                )}
                style={{ boxShadow: following ? `0 0 0 2px ${p.colour}` : undefined }}
              >
                <PeerAvatar colour={p.colour} />
              </button>
            </Tip>
          )
        })}
        {room.peers.length > 6 && (
          <span className="flex size-6 items-center justify-center rounded-full bg-surface-2 text-[10px] font-semibold text-ink-2 ring-2 ring-[var(--window)] tabular-nums">
            +{room.peers.length - 6}
          </span>
        )}
      </div>
    </div>
  )
}

export function TitleBar() {
  const [maximized, setMaximized] = useState(false)
  const setPaletteOpen = useUi((s) => s.setPaletteOpen)

  useEffect(() => {
    if (!inTauri) return
    const win = getCurrentWindow()
    win.isMaximized().then(setMaximized)
    const off = win.onResized(() => {
      win.isMaximized().then(setMaximized)
    })
    return () => {
      off.then((f) => f())
    }
  }, [])

  const win = inTauri ? getCurrentWindow() : null

  const atHome = useWorkspace((s) => s.activeId === null)
  return (
    <header data-tauri-drag-region className="flex h-11 shrink-0 items-center gap-1 bg-window pl-2">
      <ProjectSwitcher />
      <div className="w-2" />
      <Tabs />

      <div className="h-full min-w-6 flex-1" data-tauri-drag-region />

      <RoomPeers />

      {/* Home has its own search in the sidebar; the command search belongs to a project. */}
      {atHome ? null : (
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          aria-label="Search and run commands"
          aria-keyshortcuts="Control+K"
          className="field-search flex h-7 w-[240px] min-w-[148px] shrink items-center gap-2 rounded-control pr-2 pl-2.5 text-ink-3 hover:text-ink-2"
        >
          <I.search size={14} />
          <span className="t-secondary flex-1 truncate text-left">Search</span>
          <span className="t-secondary text-ink-3 @max-[900px]:hidden">Ctrl K</span>
        </button>
      )}

      <div className="h-full w-3" data-tauri-drag-region />

      <div className="flex h-full items-start">
        <Caption kind="min" label="Minimise" onClick={() => win?.minimize()} />
        <Caption
          kind={maximized ? 'restore' : 'max'}
          label={maximized ? 'Restore' : 'Maximise'}
          onClick={() => win?.toggleMaximize()}
        />
        <Caption kind="close" label="Close" onClick={() => win?.close()} />
      </div>
    </header>
  )
}
