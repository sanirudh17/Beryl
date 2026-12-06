// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The command palette (Ctrl+K): every action in the shell, searchable, with its shortcut.
 * Actions here call the same store functions as the buttons, so the two never drift apart.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { Command } from 'cmdk'
import { useEffect } from 'react'
import { useSettings } from '../state/settings'
import { TOOLS, useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { Kbd } from '../ui/kit'
import { ACCENT_LABELS, ACCENT_PRESETS } from '../ui/theme'

interface Action {
  id: string
  label: string
  group: string
  icon: IconType
  keys?: string
  keywords?: string[]
  run: () => void
}

const TOOL_ICONS: Record<string, IconType> = {
  move: I.move,
  hand: I.hand,
  frame: I.frame,
  rect: I.rect,
  ellipse: I.ellipse,
  pen: I.pen,
  text: I.text,
  comment: I.comment,
  design: I.design,
}

function useActions(): Action[] {
  const ui = useUi()
  const { settings, update } = useSettings()
  const panels = settings.panels
  const setPanels = (patch: Partial<typeof panels>) => update((s) => ({ ...s, panels: { ...s.panels, ...patch } }))
  const setDock = (patch: Partial<typeof panels.dock>) =>
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, ...patch } } }))

  return [
    { id: 'new-file', group: 'File', label: 'New file', icon: I.plus, keys: 'Ctrl T', run: ui.newFile },
    {
      id: 'close-file',
      group: 'File',
      label: 'Close file',
      icon: I.close,
      keys: 'Ctrl W',
      run: () => ui.closeFile(ui.activeId),
    },
    { id: 'new-project', group: 'File', label: 'New project', icon: I.folderAdd, run: ui.newProject },
    ...ui.files
      .filter((f) => f.id !== ui.activeId)
      .map(
        (f): Action => ({
          id: `go-${f.id}`,
          group: 'Open files',
          label: `Go to ${f.name}`,
          keywords: [f.project],
          icon: I.page,
          run: () => ui.selectFile(f.id),
        }),
      ),

    ...TOOLS.map(
      (t): Action => ({
        id: `tool-${t.id}`,
        group: 'Tools',
        label: t.label,
        icon: TOOL_ICONS[t.id] ?? I.move,
        keys: t.key,
        run: () => ui.setTool(t.id),
      }),
    ),

    {
      id: 'agent',
      group: 'Agent',
      label: panels.dock.open ? 'Hide the agent' : 'Open the agent',
      icon: I.agent,
      keys: 'Ctrl J',
      keywords: ['chat', 'ai', 'dock'],
      run: () => setDock({ open: !panels.dock.open }),
    },
    {
      id: 'agent-float',
      group: 'Agent',
      label: 'Float the agent',
      icon: I.float,
      run: () => setDock({ open: true, mode: 'floating' }),
    },
    {
      id: 'agent-bottom',
      group: 'Agent',
      label: 'Dock the agent at the bottom',
      icon: I.dockBottom,
      run: () => setDock({ open: true, mode: 'docked', side: 'bottom' }),
    },
    {
      id: 'agent-right',
      group: 'Agent',
      label: 'Dock the agent on the right',
      icon: I.dockRight,
      run: () => setDock({ open: true, mode: 'docked', side: 'right' }),
    },

    {
      id: 'panels',
      group: 'View',
      label: panels.leftOpen || panels.rightOpen ? 'Hide panels' : 'Show panels',
      icon: I.panels,
      keys: 'Ctrl \\',
      run: () => {
        const open = !(panels.leftOpen || panels.rightOpen)
        setPanels({ leftOpen: open, rightOpen: open })
      },
    },
    {
      id: 'minimap',
      group: 'View',
      label: panels.minimap ? 'Hide minimap' : 'Show minimap',
      icon: I.minimap,
      run: () => setPanels({ minimap: !panels.minimap }),
    },
    {
      id: 'grid',
      group: 'View',
      label: ui.showGrid ? 'Hide dot grid' : 'Show dot grid',
      icon: I.assets,
      run: ui.toggleGrid,
    },
    {
      id: 'zoom-in',
      group: 'View',
      label: 'Zoom in',
      icon: I.plus,
      keys: 'Ctrl +',
      run: () => ui.setView({ zoom: ui.zoom * 1.25 }),
    },
    {
      id: 'zoom-out',
      group: 'View',
      label: 'Zoom out',
      icon: I.minus,
      keys: 'Ctrl -',
      run: () => ui.setView({ zoom: ui.zoom / 1.25 }),
    },
    {
      id: 'zoom-100',
      group: 'View',
      label: 'Zoom to 100%',
      icon: I.search,
      keys: 'Ctrl 0',
      run: () => ui.setView({ zoom: 1 }),
    },

    {
      id: 'theme-light',
      group: 'Appearance',
      label: 'Light theme',
      icon: I.sun,
      run: () => update((s) => ({ ...s, theme: 'light' })),
    },
    {
      id: 'theme-dark',
      group: 'Appearance',
      label: 'Dark theme',
      icon: I.moon,
      run: () => update((s) => ({ ...s, theme: 'dark' })),
    },
    {
      id: 'theme-system',
      group: 'Appearance',
      label: 'Match Windows theme',
      icon: I.system,
      run: () => update((s) => ({ ...s, theme: 'system' })),
    },
    {
      id: 'material',
      group: 'Appearance',
      label: settings.material === 'glass' ? 'Use Solid material' : 'Use Glass material',
      icon: I.paint,
      keywords: ['mica', 'transparent', 'blur'],
      run: () => update((s) => ({ ...s, material: s.material === 'glass' ? 'solid' : 'glass' })),
    },
    ...(Object.keys(ACCENT_PRESETS) as (keyof typeof ACCENT_PRESETS)[]).map(
      (p): Action => ({
        id: `accent-${p}`,
        group: 'Appearance',
        label: `${ACCENT_LABELS[p]} accent`,
        icon: I.paint,
        keywords: ['colour', 'color'],
        run: () => update((s) => ({ ...s, accent: { ...s.accent, preset: p } })),
      }),
    ),
    {
      id: 'accent-graphite',
      group: 'Appearance',
      label: 'Graphite accent',
      icon: I.paint,
      run: () => update((s) => ({ ...s, accent: { ...s.accent, preset: 'graphite' } })),
    },

    {
      id: 'settings',
      group: 'Beryl',
      label: 'Settings',
      icon: I.settings,
      keys: 'Ctrl ,',
      run: () => ui.openSettings('appearance'),
    },
    {
      id: 'shortcuts',
      group: 'Beryl',
      label: 'Keyboard shortcuts',
      icon: I.keyboard,
      run: () => ui.openSettings('shortcuts'),
    },
    {
      id: 'about',
      group: 'Beryl',
      label: 'About Beryl and licences',
      icon: I.info,
      run: () => ui.openSettings('about'),
    },
  ]
}

export function CommandPalette() {
  const { paletteOpen, setPaletteOpen } = useUi()
  const actions = useActions()
  const groups = [...new Set(actions.map((a) => a.group))]

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setPaletteOpen(!useUi.getState().paletteOpen)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [setPaletteOpen])

  return (
    <Dialog.Root open={paletteOpen} onOpenChange={setPaletteOpen}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.18)]" />
        <Dialog.Content
          aria-describedby={undefined}
          className="pop glass-pop palette fixed top-[14vh] left-1/2 z-50 w-[620px] max-w-[calc(100vw-48px)] -translate-x-1/2 overflow-hidden rounded-dialog outline-none"
        >
          <Dialog.Title className="sr-only">Command palette</Dialog.Title>
          <Command label="Command palette" loop>
            <div className="flex h-12 items-center gap-2.5 border-b border-hairline px-4">
              <I.search size={18} className="text-ink-3" />
              <Command.Input
                placeholder="Search or run a command"
                className="t-body h-full flex-1 bg-transparent text-[14px] text-ink outline-none placeholder:text-ink-3"
              />
              <Kbd>Esc</Kbd>
            </div>
            <Command.List className="max-h-[min(420px,60vh)] overflow-auto p-1.5">
              <Command.Empty className="t-secondary px-3 py-8 text-center text-ink-3">
                No command matches that.
              </Command.Empty>
              {groups.map((g) => (
                <Command.Group key={g} heading={g} className="palette-group">
                  {actions
                    .filter((a) => a.group === g)
                    .map((a) => (
                      <Command.Item
                        key={a.id}
                        value={`${a.label} ${a.group}`}
                        keywords={a.keywords}
                        onSelect={() => {
                          setPaletteOpen(false)
                          // Let the dialog close before an action opens another one.
                          requestAnimationFrame(a.run)
                        }}
                        className="menu-row"
                      >
                        <a.icon size={16} className="text-ink-2" />
                        <span className="flex-1 truncate">{a.label}</span>
                        {a.keys && <Kbd>{a.keys}</Kbd>}
                      </Command.Item>
                    ))}
                </Command.Group>
              ))}
            </Command.List>
            <div className="flex h-9 items-center gap-4 border-t border-hairline bg-surface-2 px-4 text-ink-3">
              <span className="t-secondary flex items-center gap-1.5">
                <Kbd>↑ ↓</Kbd> to move
              </span>
              <span className="t-secondary flex items-center gap-1.5">
                <Kbd>Enter</Kbd> to run
              </span>
            </div>
          </Command>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
