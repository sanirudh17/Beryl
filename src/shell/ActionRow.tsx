// SPDX-License-Identifier: AGPL-3.0-only
/** The top action row inside the canvas area (BUILD §12 Layout). */

import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Popover from '@radix-ui/react-popover'
import { type ReactNode, useCallback, useEffect, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { clientLabel, useAgents } from '../agents/bridge'
import { commands, type MirrorInfo } from '../bindings'
import { copySelectionForFigma, importDesignPicked, importPicked } from '../canvas/importing'
import { useSel } from '../canvas/selection'
import { canEditRole, useCollab } from '../collab/store'
import { useDoc } from '../doc/store'
import { ReviewButton } from '../review/ReviewButton'
import { inTauri, useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { Button, IconButton, Kbd, Tip } from '../ui/kit'
import { resolveTheme } from '../ui/theme'
import { useExportDialog } from './ExportDialog'
import { firstFrame, usePlayer } from './Player'
import { ShareButton } from './ShareDialog'
import { SavePill } from './Versions'
import { useWebImport } from './WebImportDialog'

function Item({
  icon: Icon,
  children,
  hint,
  checked,
  disabled,
  onSelect,
}: {
  icon?: IconType
  children: ReactNode
  hint?: ReactNode
  checked?: boolean
  disabled?: boolean
  onSelect?: () => void
}) {
  return (
    <Menu.Item onSelect={onSelect} disabled={disabled} className="menu-row">
      {Icon ? (
        <Icon size={16} className="text-ink-2" />
      ) : (
        <span className="flex size-4 items-center justify-center text-accent">{checked && <I.check size={14} />}</span>
      )}
      <span className="flex-1 whitespace-nowrap">{children}</span>
      {hint && <span className="t-secondary shrink-0 pl-4 whitespace-nowrap text-ink-3">{hint}</span>}
    </Menu.Item>
  )
}

function MenuButton({ icon, label, children }: { icon: IconType; label: string; children: ReactNode }) {
  return (
    <Menu.Root>
      {/* Icons only, so the bar stays quiet; the name shows on hover and is read out. */}
      <Tip label={label}>
        <Menu.Trigger asChild>
          <Button
            variant="ghost"
            size="sm"
            icon={icon}
            aria-label={label}
            className="data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
          />
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content align="end" sideOffset={8} className="pop glass-pop z-50 w-max min-w-64 max-w-[360px] p-1.5">
          {children}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

function ThemeMenu() {
  // Only what the menu shows, so other setting changes (the dock moving) skip it.
  const settings = useSettings(useShallow((s) => ({ theme: s.settings.theme, material: s.settings.material })))
  const env = useSettings((s) => s.env)
  const theme = useSettings((s) => resolveTheme(s.settings, s.env))
  const update = useSettings((s) => s.update)
  const openSettings = useUi((s) => s.openSettings)
  const Icon = settings.theme === 'system' ? I.system : theme === 'dark' ? I.moon : I.sun
  return (
    <Menu.Root>
      <Tip label="Appearance">
        <Menu.Trigger asChild>
          <Button variant="ghost" icon={Icon} aria-label="Appearance" className="data-[state=open]:bg-[var(--press)]" />
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content align="end" sideOffset={8} className="pop glass-pop z-50 w-max min-w-60 max-w-[320px] p-1.5">
          <Menu.Label className="menu-label">Theme</Menu.Label>
          <Item checked={settings.theme === 'light'} onSelect={() => update((s) => ({ ...s, theme: 'light' }))}>
            Light
          </Item>
          <Item checked={settings.theme === 'dark'} onSelect={() => update((s) => ({ ...s, theme: 'dark' }))}>
            Dark
          </Item>
          <Item checked={settings.theme === 'system'} onSelect={() => update((s) => ({ ...s, theme: 'system' }))}>
            Match Windows
          </Item>
          <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
          <Menu.Label className="menu-label">Material</Menu.Label>
          <Item checked={settings.material === 'solid'} onSelect={() => update((s) => ({ ...s, material: 'solid' }))}>
            Solid
          </Item>
          <Item
            checked={settings.material === 'glass'}
            onSelect={() => update((s) => ({ ...s, material: 'glass' }))}
            hint={env?.glassBlocker ? 'Unavailable here' : undefined}
          >
            Glass
          </Item>
          <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
          <Item icon={I.settings} hint={<Kbd>Ctrl ,</Kbd>} onSelect={() => openSettings('appearance')}>
            Appearance settings
          </Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

/** Who is working here besides you: shown only while agents are, so a solo page stays quiet. */
function Presence() {
  const status = useAgents((st) => st.status)
  const working = Object.entries(status).filter(([, line]) => line)
  if (!working.length) return null
  const [first] = working
  const label =
    working.length === 1 && first ? `${clientLabel(first[0])}: ${first[1]}` : `${working.length} agents working`
  return (
    <>
      <Tip label={working.map(([c, l]) => `${clientLabel(c)}: ${l}`).join(' · ')}>
        <div className="flex h-7 max-w-[260px] items-center gap-2 rounded-full pr-2.5 pl-2 text-ink-2">
          <span className="presence-dot size-[7px] shrink-0 rounded-full" />
          <span className="t-secondary truncate leading-none">{label}</span>
        </div>
      </Tip>
      <div className="mx-1 h-5 w-px bg-hairline" />
    </>
  )
}

/** Paper Mirror live loopback browser preview of the selected (or first) frame. */
function MirrorButton() {
  const [open, setOpen] = useState(false)
  const [mirror, setMirror] = useState<MirrorInfo | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)

  const startMirror = useCallback(async () => {
    setErr(null)
    const { project, pageId, nodes, children } = useDoc.getState()
    if (!project || !pageId) {
      setErr('Open a project page with at least one frame.')
      return
    }
    const sel = useSel.getState().ids[0]
    const selNode = sel ? nodes.get(sel) : null
    const frameId = selNode ? (selNode.frame ? selNode.id : selNode.root) : (children.get('') ?? [])[0]
    if (!frameId) {
      setErr('Draw or insert a frame first.')
      return
    }
    if (!inTauri) {
      setErr('Live browser mirror runs in the desktop app.')
      return
    }
    try {
      const info = await commands.mirrorFrame(project.id, pageId, frameId)
      setMirror(info)
    } catch (e) {
      setErr(String(e))
    }
  }, [])

  useEffect(() => {
    const onToggle = () => {
      setOpen((prev) => {
        const next = !prev
        if (next) void startMirror()
        return next
      })
    }
    window.addEventListener('beryl:mirror', onToggle)
    return () => window.removeEventListener('beryl:mirror', onToggle)
  }, [startMirror])

  return (
    <Popover.Root
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (next) void startMirror()
      }}
    >
      <Tip label="Live browser mirror" keys="Shift Space">
        <Popover.Trigger asChild>
          <Button
            variant="ghost"
            size="sm"
            icon={I.play}
            aria-label="Live browser mirror"
            className="data-[state=open]:bg-[var(--press)] data-[state=open]:text-ink"
          />
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content align="end" sideOffset={8} className="pop glass-pop z-50 w-72 p-3 outline-none">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-[12.5px] font-medium text-ink">
              <span className="status-dot status-dot-on" aria-hidden />
              Live mirror
            </span>
            {mirror && (
              <span className="t-num font-mono text-[11px] text-ink-3">
                {Math.round(mirror.width ?? 0)}×{Math.round(mirror.height ?? 0)}
              </span>
            )}
          </div>
          {err ? (
            <p className="mt-2 text-[12px] leading-4 text-ink-3">{err}</p>
          ) : mirror ? (
            <>
              <p className="mt-1 text-[11.5px] leading-4 text-ink-3">
                Read-only local preview that refreshes whenever you or an agent edits this frame.
              </p>
              <div className="field mt-2.5 flex h-7 items-center gap-1 rounded-control pr-0.5 pl-2">
                <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-ink-2" title={mirror.url}>
                  {mirror.url}
                </span>
                <IconButton
                  icon={copied ? I.check : I.copy}
                  label={copied ? 'Copied' : 'Copy mirror URL'}
                  iconSize={13}
                  className="size-6"
                  onClick={() => {
                    void navigator.clipboard.writeText(mirror.url).then(() => {
                      setCopied(true)
                      setTimeout(() => setCopied(false), 1400)
                    })
                  }}
                />
              </div>
              <div className="mt-2.5 flex justify-end">
                <Button
                  variant="secondary"
                  size="sm"
                  icon={I.web}
                  onClick={() => void commands.openMirrorUrl(mirror.url)}
                >
                  Open in browser
                </Button>
              </div>
            </>
          ) : (
            <p className="mt-2 text-[12px] text-ink-3">Starting local mirror…</p>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

export function ActionRow({ left, right, top }: { left: number; right: number; top: number }) {
  const projectId = useDoc((s) => s.project?.id ?? null)
  const projectName = useDoc((s) => s.project?.name ?? '')
  const pageName = useDoc((s) => s.pages.find((p) => p.id === s.pageId)?.name ?? '')
  const room = useCollab((s) => (projectId ? s.rooms[projectId] : undefined))
  const update = useSettings((s) => s.update)
  const dockOpen = useSettings((s) => s.settings.panels.dock.open)
  // Opens the agent docked; pressed again while it is open, closes it (like Ctrl+J).
  const openAgent = () =>
    update((s) => {
      const d = s.panels.dock
      const shown = d.open && d.mode !== 'bubble'
      return {
        ...s,
        panels: { ...s.panels, dock: shown ? { ...d, open: false } : { ...d, open: true, mode: 'docked' } },
      }
    })

  return (
    <div
      className="action-row @container pointer-events-none absolute z-20 flex h-9 items-center gap-2"
      style={{ left, right, top }}
    >
      <div className="island pointer-events-auto flex h-9 min-w-[96px] shrink items-center @max-[420px]:hidden gap-1.5 pr-1.5 pl-3">
        <span className="contents @max-[600px]:hidden">
          <span className="t-body max-w-[160px] truncate text-ink-2">{projectName}</span>
          <I.chevronRight size={12} className="shrink-0 text-ink-3" />
        </span>
        <span className="t-body min-w-[4ch] truncate font-semibold tracking-[-0.1px] text-ink">{pageName}</span>
        {room && !canEditRole(room.localRole) && (
          <span
            data-room-role={room.localRole}
            className="shrink-0 rounded-full bg-[var(--hover)] px-2 py-0.5 text-[11px] font-medium text-ink-2"
          >
            {room.localRole === 'comment' ? 'Comment only' : 'View only'}
          </span>
        )}
        <SavePill />
      </div>

      <div className="flex-1" />

      <div className="island pointer-events-auto flex h-9 shrink-0 items-center gap-0.5 px-1">
        <Presence />
        <MenuButton icon={I.import} label="Import">
          <Menu.Label className="menu-label">Bring in</Menu.Label>
          <Item
            icon={I.figma}
            hint=".fig · .pen · .sketch"
            disabled={!inTauri}
            onSelect={() => void importDesignPicked()}
          >
            Figma, .pen or .sketch…
          </Item>
          <Item icon={I.image} hint="PNG · JPG · SVG" disabled={!inTauri} onSelect={() => void importPicked()}>
            Image or SVG…
          </Item>
          <Item icon={I.web} hint="As layers" onSelect={() => useWebImport.getState().show()}>
            Web page…
          </Item>
        </MenuButton>
        <MenuButton icon={I.export} label="Export">
          <Menu.Label className="menu-label">Export as</Menu.Label>
          <Item
            icon={I.image}
            hint="PNG · JPG · WebP · AVIF"
            onSelect={() => useExportDialog.getState().show('picture')}
          >
            Picture
          </Item>
          <Item icon={I.page} hint="SVG · PDF" onSelect={() => useExportDialog.getState().show('vector')}>
            Vector
          </Item>
          <Item icon={I.code} hint="HTML · React · Storybook" onSelect={() => useExportDialog.getState().show('code')}>
            Code
          </Item>
          <Item
            icon={I.share}
            hint="One file · PowerPoint · Figma"
            onSelect={() => useExportDialog.getState().show('share')}
          >
            File to share
          </Item>
          <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
          <Item icon={I.figma} hint="Clipboard" disabled={!inTauri} onSelect={() => void copySelectionForFigma()}>
            Copy for Figma
          </Item>
        </MenuButton>
        <ShareButton />
        <ReviewButton />
        <Tip label="Play prototype">
          <Button
            variant="ghost"
            size="sm"
            icon={I.prototype}
            aria-label="Play prototype"
            onClick={() => {
              const { ids } = useSel.getState()
              const { nodes } = useDoc.getState()
              const sel = ids[0] ? nodes.get(ids[0]) : undefined
              const f = sel ? (sel.kind === 'frame' && !sel.parent ? sel.id : sel.root) : null
              const start = f ?? firstFrame()
              if (start) usePlayer.getState().play(start)
            }}
          />
        </Tip>
        <MirrorButton />
        <Button
          variant="ink"
          size="sm"
          icon={I.sparkles}
          className="mx-0.5"
          onClick={openAgent}
          aria-label="Connect AI"
          aria-pressed={dockOpen}
        >
          <span className="@max-[520px]:hidden">Connect AI</span>
        </Button>
        <ThemeMenu />
      </div>
    </div>
  )
}
