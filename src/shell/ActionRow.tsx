// SPDX-License-Identifier: AGPL-3.0-only
/** The top action row inside the canvas area (BUILD §12 Layout). */

import * as Menu from '@radix-ui/react-dropdown-menu'
import type { ReactNode } from 'react'
import { clientLabel, useAgents } from '../agents/bridge'
import { useDoc } from '../doc/store'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { Button, Kbd, Tip } from '../ui/kit'
import { resolveTheme } from '../ui/theme'
import { SavePill } from './Versions'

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
      <span className="flex-1">{children}</span>
      {hint && <span className="t-secondary text-ink-3">{hint}</span>}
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
        <Menu.Content align="end" sideOffset={8} className="pop glass-pop z-50 w-64 p-1.5">
          {children}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

function ThemeMenu() {
  const { settings, env, update } = useSettings()
  const openSettings = useUi((s) => s.openSettings)
  const theme = resolveTheme(settings, env)
  const Icon = settings.theme === 'system' ? I.system : theme === 'dark' ? I.moon : I.sun
  return (
    <Menu.Root>
      <Tip label="Appearance">
        <Menu.Trigger asChild>
          <Button variant="ghost" icon={Icon} aria-label="Appearance" className="data-[state=open]:bg-[var(--press)]" />
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content align="end" sideOffset={8} className="pop glass-pop z-50 w-60 p-1.5">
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

export function ActionRow({ left, right, top }: { left: number; right: number; top: number }) {
  const projectName = useDoc((s) => s.project?.name ?? '')
  const pageName = useDoc((s) => s.pages.find((p) => p.id === s.pageId)?.name ?? '')
  const update = useSettings((s) => s.update)
  const openAgent = () =>
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, open: true, mode: 'docked' } } }))

  return (
    <div
      className="@container pointer-events-none absolute z-20 flex h-9 items-center gap-2"
      style={{ left, right, top }}
    >
      <div className="island pointer-events-auto flex h-9 min-w-[96px] shrink items-center @max-[420px]:hidden gap-1.5 pr-1.5 pl-3">
        <span className="contents @max-[600px]:hidden">
          <span className="t-body max-w-[160px] truncate text-ink-2">{projectName}</span>
          <I.chevronRight size={12} className="shrink-0 text-ink-3" />
        </span>
        <span className="t-body min-w-[4ch] truncate font-semibold tracking-[-0.1px] text-ink">{pageName}</span>
        <SavePill />
      </div>

      <div className="flex-1" />

      <div className="island pointer-events-auto flex h-9 shrink-0 items-center gap-0.5 px-1">
        <Presence />
        <MenuButton icon={I.import} label="Import">
          <Menu.Label className="menu-label">Bring in</Menu.Label>
          <Item icon={I.figma} disabled hint="Not yet">
            Figma file
          </Item>
          <Item icon={I.image} disabled hint="Not yet">
            Image or SVG
          </Item>
          <Item icon={I.web} disabled hint="Not yet">
            Web page
          </Item>
        </MenuButton>
        <MenuButton icon={I.export} label="Export">
          <Menu.Label className="menu-label">Export as</Menu.Label>
          <Item icon={I.image} disabled hint="Not yet">
            PNG, WebP or SVG
          </Item>
          <Item icon={I.page} disabled hint="Not yet">
            PDF
          </Item>
          <Item icon={I.code} disabled hint="Not yet">
            HTML, Tailwind or React
          </Item>
        </MenuButton>
        <MenuButton icon={I.share} label="Share">
          <div className="px-2 pt-2 pb-1.5">
            <p className="t-body font-medium text-ink">Share this file</p>
            <p className="t-secondary mt-1 text-ink-2">
              Rooms on your network and invite links arrive with multiplayer. Files stay on this computer until you
              share them.
            </p>
          </div>
        </MenuButton>
        <Tip label="Play prototype" keys="Shift Space">
          <Button variant="ghost" size="sm" icon={I.play} aria-label="Play prototype" />
        </Tip>
        <Button
          variant="ink"
          size="sm"
          icon={I.sparkles}
          className="mx-0.5"
          onClick={openAgent}
          aria-label="Connect AI"
        >
          <span className="@max-[520px]:hidden">Connect AI</span>
        </Button>
        <ThemeMenu />
      </div>
    </div>
  )
}
