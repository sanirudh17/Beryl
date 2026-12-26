// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The command palette (Ctrl+K): every action in the shell, searchable, with its shortcut.
 * Actions here call the same store functions as the buttons, so the two never drift apart.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { Command } from 'cmdk'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useShallow } from 'zustand/react/shallow'
import { zoomIn, zoomOut, zoomTo100 } from '../canvas/commands'
import { copySelectionForFigma, importDesignPicked, importPicked } from '../canvas/importing'
import { rootOf, useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { createComponentFromSelection } from '../panels/ComponentPanel'
import { inTauri, useSettings } from '../state/settings'
import { TOOLS, useUi } from '../state/ui'
import { useWorkspace } from '../state/workspace'
import { I, type IconType } from '../ui/icons'
import { Kbd } from '../ui/kit'
import { ACCENT_LABELS, ACCENT_PRESETS } from '../ui/theme'
import { toggled } from './AgentDock'
import { useAgents } from './agents'
import { useBackups } from './Backups'
import { isOnTop, toggleOnTop } from './background'
import { useDiagramDialog } from './DiagramDialog'
import { useExportDialog } from './ExportDialog'
import { matchScore, SEP } from './paletteMatch'
import { openVersions } from './Versions'
import { useWebImport } from './WebImportDialog'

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

/** Renders the selected frame off screen and puts the PNG on the clipboard. */
async function copyFramePng() {
  const doc = useDoc.getState()
  const first = useSel.getState().ids[0] ?? doc.children.get('')?.[0]
  const frame = first ? rootOf(doc.nodes, first) : null
  if (!frame) return doc.say('Select a frame to copy', 'error')
  try {
    const { renderFrame } = await import('../canvas/render')
    const png = await renderFrame(frame, 2)
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': png })])
    doc.say('Copied as PNG')
  } catch (e) {
    doc.say(`Could not render: ${(e as Error).message ?? e}`, 'error')
  }
}

function useActions(): Action[] {
  const ui = useUi()
  const ws = useWorkspace()
  const { settings, update } = useSettings()
  const panels = settings.panels
  const setPanels = (patch: Partial<typeof panels>) => update((s) => ({ ...s, panels: { ...s.panels, ...patch } }))
  const setDock = (patch: Partial<typeof panels.dock>) =>
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, ...patch } } }))
  // Every installed agent can be opened straight from here (D-203): it becomes the dock's agent
  // and the dock comes into view, wherever it was.
  const agents = useAgents((s) => s.list)
  useEffect(() => {
    if (!agents) void useAgents.getState().load()
  }, [agents])
  const showDock = () => {
    const d = panels.dock
    if (!(d.open && d.mode !== 'bubble' && !d.minimized)) setDock(toggled(d))
  }

  return [
    {
      id: 'new-file',
      group: 'File',
      label: 'New page in a new tab',
      keywords: ['file', 'tab', 'page'],
      icon: I.plus,
      keys: 'Ctrl T',
      run: () => void ws.newTab(),
    },
    {
      id: 'close-file',
      group: 'File',
      label: 'Close tab',
      icon: I.close,
      keys: 'Ctrl W',
      run: () => ws.beginClose(ws.activeId),
    },
    { id: 'new-project', group: 'File', label: 'New project', icon: I.folderAdd, run: () => void ws.newProject() },
    ...(inTauri
      ? [
          {
            id: 'open-project',
            group: 'File',
            label: 'Open a project folder…',
            icon: I.folderOpen,
            run: () => void ws.openFolder(),
          } satisfies Action,
        ]
      : []),
    {
      id: 'home',
      group: 'File',
      label: 'All projects',
      keywords: ['home', 'recent'],
      icon: I.home,
      run: () => void ws.goHome(),
    },
    ...(ws.activeId
      ? [
          {
            id: 'versions',
            group: 'File',
            label: 'Version history',
            keywords: ['history', 'restore', 'save version', 'checkpoint'],
            icon: I.clock,
            run: () => openVersions(),
          } satisfies Action,
        ]
      : []),
    ...ws.recent
      .filter((p) => p.exists && !ws.tabs.some((t) => t.project.path === p.path))
      .slice(0, 8)
      .map(
        (p): Action => ({
          id: `open-${p.path}`,
          group: 'Projects',
          label: `Open ${p.name}`,
          icon: I.folder,
          run: () => void ws.openProject(p.path),
        }),
      ),
    ...(inTauri
      ? [
          {
            id: 'copy-png',
            group: 'File',
            label: 'Copy frame as PNG',
            keywords: ['render', 'image', 'screenshot', 'export'],
            icon: I.image,
            run: () => void copyFramePng(),
          } satisfies Action,
          {
            id: 'copy-figma',
            group: 'File',
            label: 'Copy for Figma',
            keywords: ['figma', 'clipboard', 'export', 'fig'],
            icon: I.figma,
            run: () => void copySelectionForFigma(),
          } satisfies Action,
        ]
      : []),
    ...ws.tabs
      .filter((t) => t.id !== ws.activeId)
      .map(
        (t): Action => ({
          id: `go-${t.id}`,
          group: 'Open tabs',
          label: `Go to ${t.title}`,
          keywords: [t.project.name],
          icon: I.page,
          run: () => void ws.selectTab(t.id),
        }),
      ),

    {
      id: 'create-component',
      group: 'Tools',
      label: 'Create component from selection',
      icon: I.component,
      keys: 'Ctrl Alt K',
      keywords: ['main', 'symbol', 'reuse'],
      run: () => void createComponentFromSelection(),
    },
    ...(inTauri
      ? [
          {
            id: 'diagram',
            group: 'Tools',
            label: 'Diagram from Mermaid…',
            icon: I.diagram,
            keywords: ['mermaid', 'flowchart', 'sequence', 'state', 'journey'],
            run: () => useDiagramDialog.getState().set(true),
          } satisfies Action,
          {
            id: 'export',
            group: 'Tools',
            label: 'Export…',
            icon: I.export,
            keywords: [
              'png',
              'svg',
              'pdf',
              'html',
              'react',
              'pptx',
              'powerpoint',
              'storybook',
              'figma',
              'share',
              'download',
            ],
            run: () => useExportDialog.getState().show(),
          } satisfies Action,
          {
            id: 'import-design',
            group: 'Tools',
            label: 'Import Figma, .pen or .sketch…',
            icon: I.figma,
            keywords: ['figma', 'fig', 'pen', 'sketch', 'import', 'file'],
            run: () => void importDesignPicked(),
          } satisfies Action,
          {
            id: 'import-images',
            group: 'Tools',
            label: 'Import image or SVG…',
            icon: I.image,
            keywords: ['picture', 'photo', 'png', 'jpg', 'svg', 'icon', 'file'],
            run: () => void importPicked(),
          } satisfies Action,
          {
            id: 'import-web',
            group: 'Tools',
            label: 'Import web page…',
            icon: I.web,
            keywords: ['website', 'url', 'site', 'html', 'page', 'capture'],
            run: () => useWebImport.getState().show(),
          } satisfies Action,
        ]
      : []),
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
      label:
        panels.dock.open && panels.dock.mode !== 'bubble' && !panels.dock.minimized
          ? 'Hide the agent'
          : 'Open the agent',
      icon: I.agent,
      keys: 'Ctrl J',
      keywords: ['chat', 'ai', 'dock'],
      run: () => setDock(toggled(panels.dock)),
    },
    ...(agents ?? [])
      .filter((a) => a.path)
      .map<Action>((a) => ({
        id: `agent-open-${a.id}`,
        group: 'Agent',
        label: `Open ${a.name}`,
        icon: I.agent,
        keywords: ['agent', 'chat', 'ai', a.id],
        run: () => {
          useAgents.getState().choose(a.id)
          showDock()
        },
      })),
    {
      id: 'on-top',
      group: 'Agent',
      label: isOnTop() ? 'Stop keeping Beryl on top' : 'Keep Beryl on top of other windows',
      icon: I.float,
      keywords: ['pin', 'always on top', 'multitask', 'background'],
      run: () => void toggleOnTop(),
    },
    {
      id: 'agent-float',
      group: 'Agent',
      label: 'Float the agent',
      icon: I.float,
      run: () => setDock({ open: true, mode: 'floating', minimized: false, fromBubble: false }),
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
      id: 'tools-position',
      group: 'View',
      label: panels.tools === 'left' ? 'Tools at the bottom' : 'Tools on the left',
      icon: panels.tools === 'left' ? I.dockBottom : I.dockLeft,
      run: () => setPanels({ tools: panels.tools === 'left' ? 'bottom' : 'left' }),
    },
    {
      id: 'canvas-mode',
      group: 'View',
      label: panels.canvas === 'full' ? 'Framed canvas' : 'Full-screen canvas',
      icon: I.expand,
      run: () => setPanels({ canvas: panels.canvas === 'full' ? 'framed' : 'full' }),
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
      id: 'snap-grid',
      group: 'View',
      label: ui.snapGrid ? 'Stop snapping to the grid' : 'Snap to the grid',
      icon: I.grid,
      run: ui.toggleSnapGrid,
    },
    {
      id: 'zoom-in',
      group: 'View',
      label: 'Zoom in',
      icon: I.plus,
      keys: 'Ctrl +',
      run: zoomIn,
    },
    {
      id: 'zoom-out',
      group: 'View',
      label: 'Zoom out',
      icon: I.minus,
      keys: 'Ctrl -',
      run: zoomOut,
    },
    {
      id: 'zoom-100',
      group: 'View',
      label: 'Zoom to 100%',
      icon: I.search,
      keys: 'Ctrl 0',
      run: zoomTo100,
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

    // Settings (D-204): every section of the Settings window, and the choices people reach for.
    {
      id: 'settings',
      group: 'Settings',
      label: 'Settings',
      icon: I.settings,
      keys: 'Ctrl ,',
      run: () => ui.openSettings('appearance'),
    },
    ...(
      [
        ['appearance', 'Appearance', I.paint, ['theme', 'glass', 'solid', 'accent', 'transparency', 'dark', 'light']],
        ['agents', 'Agents', I.agent, ['acp', 'model', 'claude', 'codex', 'turns']],
        ['connect', 'Connect AI apps (Claude Code, Codex, Cursor…)', I.plug, ['mcp', 'connect']],
        ['library', 'Library', I.library, ['skills', 'fonts', 'icons', 'kits']],
        ['projects', 'Projects and backups', I.folder, ['folder', 'backup', 'recent', 'storage']],
        ['shortcuts', 'Keyboard shortcuts', I.keyboard, ['keys', 'hotkeys']],
        ['about', 'About Beryl and licences', I.info, ['version', 'licence', 'license']],
      ] as const
    ).map(([section, label, icon, keywords]) => ({
      id: section === 'connect' || section === 'shortcuts' || section === 'about' ? section : `settings-${section}`,
      group: 'Settings',
      label: section === 'connect' || section === 'shortcuts' || section === 'about' ? label : `Settings: ${label}`,
      icon,
      keywords: [...keywords, 'settings', 'preferences'],
      run: () => ui.openSettings(section),
    })),
    ...(['never', 'daily', 'weekly'] as const).map((v) => ({
      id: `auto-backup-${v}`,
      group: 'Settings',
      label: `Automatic backups: ${v === 'never' ? 'Never' : v === 'daily' ? 'Daily' : 'Weekly'}`,
      icon: I.backup,
      keywords: ['backup', 'automatic', 'settings'],
      run: () => update((st) => ({ ...st, autoBackup: v })),
    })),
    {
      id: 'backups',
      group: 'Settings',
      label: 'Backups…',
      icon: I.backups,
      keywords: ['backup', 'restore', 'deleted project', 'copy'],
      run: () => useBackups.getState().show(),
    },
  ]
}

/**
 * One highlight behind the rows that slides to the selected one (keys or pointer), instead of each
 * row lighting up on its own. It watches cmdk's `data-selected` and places itself by the row's
 * offset in the list, so filtering and scrolling need nothing extra.
 */
function PaletteHighlight() {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const me = ref.current
    const list = me?.parentElement
    if (!me || !list) return
    let shown = false
    const place = () => {
      const row = list.querySelector<HTMLElement>('[cmdk-item][data-selected="true"]')
      if (!row) {
        me.style.opacity = '0'
        shown = false
        return
      }
      // The first placement (and the one after the list empties) appears in place, without a slide.
      if (!shown) me.dataset.still = ''
      me.style.height = `${row.offsetHeight}px`
      me.style.transform = `translateY(${row.offsetTop}px)`
      me.style.opacity = '1'
      if (!shown) {
        shown = true
        requestAnimationFrame(() => {
          delete me.dataset.still
        })
      }
    }
    place()
    const mo = new MutationObserver(place)
    mo.observe(list, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-selected'] })
    return () => mo.disconnect()
  }, [])
  return <div ref={ref} aria-hidden className="palette-highlight" />
}

export function CommandPalette() {
  const { paletteOpen, setPaletteOpen } = useUi(
    useShallow((s) => ({ paletteOpen: s.paletteOpen, setPaletteOpen: s.setPaletteOpen })),
  )
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setPaletteOpen(!useUi.getState().paletteOpen)
      }
      // Ctrl+Alt+K: the selection becomes a main component (D-158).
      if (e.ctrlKey && e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        void createComponentFromSelection()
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
          <PaletteBody close={() => setPaletteOpen(false)} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/**
 * The palette's list. It mounts only while the palette is open, so the actions (which follow the
 * UI, settings and workspace stores) are not rebuilt on every pan, zoom or setting change (D-203).
 */
function PaletteBody({ close }: { close: () => void }) {
  const actions = useActions()
  const groups = [...new Set(actions.map((a) => a.group))]
  // While searching, one list ranked by match; grouped headings only for browsing (D-204).
  const [query, setQuery] = useState('')
  const searching = query.trim() !== ''
  const row = (a: Action) => (
    <Command.Item
      key={a.id}
      value={`${a.label}${SEP}${a.group}`}
      keywords={a.keywords}
      onSelect={() => {
        close()
        // Let the dialog close before an action opens another one.
        requestAnimationFrame(a.run)
      }}
      className="palette-row"
    >
      <span className="palette-icon">
        <a.icon size={15} />
      </span>
      <span className="flex-1 truncate">{a.label}</span>
      {a.keys && <Kbd className="palette-keys">{a.keys}</Kbd>}
    </Command.Item>
  )
  return (
    <Command label="Command palette" loop shouldFilter={!searching}>
      <div className="flex h-14 items-center gap-3 border-b border-hairline px-5">
        <I.search size={18} className="text-ink-3" />
        <Command.Input
          value={query}
          onValueChange={setQuery}
          placeholder="Search or run a command"
          className="h-full flex-1 bg-transparent text-[15px] text-ink outline-none placeholder:text-ink-3"
        />
      </div>
      <Command.List className="max-h-[min(440px,60vh)] overflow-auto px-2 pt-1 pb-2">
        <PaletteHighlight />
        <Command.Empty className="t-secondary px-3 py-8 text-center text-ink-3">No command matches that.</Command.Empty>
        {searching
          ? actions
              .map((a, i) => ({ a, i, s: matchScore(`${a.label}${SEP}${a.group}`, query, a.keywords) }))
              .filter((m) => m.s > 0)
              .sort((x, y) => y.s - x.s || x.i - y.i)
              .map((m) => row(m.a))
          : groups.map((g) => (
              <Command.Group key={g} heading={g} className="palette-group">
                {actions.filter((a) => a.group === g).map(row)}
              </Command.Group>
            ))}
      </Command.List>
      <div className="flex h-11 items-center justify-end gap-3 border-t border-hairline px-3 text-[12px] text-ink-2">
        <span className="flex items-center gap-2">
          Run <Kbd>Enter</Kbd>
        </span>
        <span className="h-4 w-px bg-hairline" aria-hidden />
        <span className="flex items-center gap-2">
          Move <Kbd>Up Down</Kbd>
        </span>
        <span className="h-4 w-px bg-hairline" aria-hidden />
        <span className="flex items-center gap-2">
          Close <Kbd>Esc</Kbd>
        </span>
      </div>
    </Command>
  )
}
