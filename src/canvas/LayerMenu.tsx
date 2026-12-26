// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The layer menu (0.4.0): a right-click on a layer or frame selects it (unless it is already in the
 * selection) and opens a short menu at the pointer: copy it as code, copy it for Figma, grab it for
 * an agent, duplicate, zoom to it, delete. Copy as code uses the same exporter as the Code panel
 * and `get_code`, so what lands on the clipboard is what an agent would get.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { useRef } from 'react'
import { create } from 'zustand'
import { commands } from '../bindings'
import { useDoc } from '../doc/store'
import { openData } from '../shell/DataDialog'
import { inTauri, useSettings } from '../state/settings'
import { I } from '../ui/icons'
import { Kbd } from '../ui/kit'
import { toggleAsk } from './AskBox'
import { deleteSelection, duplicateSelection, zoomToSelection } from './commands'
import { grabSelection } from './grab'
import { copySelectionForFigma } from './importing'
import { hitPath, pick, useSel } from './selection'
import { addVersion } from './VersionBar'

type MenuAt = { x: number; y: number } | null
export const useLayerMenu = create<{ at: MenuAt; set: (at: MenuAt) => void }>((set) => ({
  at: null,
  set: (at) => set({ at }),
}))

/** The canvas's right-click: `p` in world space, `client` where the menu opens. */
export function openLayerMenu(p: { x: number; y: number }, client: { x: number; y: number }) {
  const sel = useSel.getState()
  const path = hitPath(p.x, p.y)
  if (!path.length) return false
  if (!path.some((id) => sel.ids.includes(id))) {
    const target = pick(path, sel.ids, false)
    if (!target) return false
    sel.set([target])
  }
  useLayerMenu.getState().set(client)
  return true
}

export type CodeFormat = 'html' | 'jsx' | 'tailwind'
const FORMATS: { value: CodeFormat; label: string }[] = [
  { value: 'html', label: 'HTML' },
  { value: 'jsx', label: 'React' },
  { value: 'tailwind', label: 'Tailwind' },
]

/** The selection as code, one layer after another, on the clipboard. */
export async function copySelectionAsCode(format: CodeFormat) {
  const { project, pageId } = useDoc.getState()
  const ids = useSel.getState().ids
  if (!project || !pageId || !ids.length) return
  const doc = useDoc.getState()
  try {
    const parts = await Promise.all(ids.map((id) => commands.codeOf(project.id, pageId, id, format)))
    await navigator.clipboard.writeText(parts.join('\n\n'))
    const label = FORMATS.find((f) => f.value === format)?.label ?? format
    doc.say(`Copied as ${label}`)
  } catch (e) {
    doc.say(`Couldn't copy as code: ${String(e)}`)
  }
}

export function LayerMenu() {
  const at = useLayerMenu((s) => s.at)
  const close = () => useLayerMenu.getState().set(null)
  const count = useSel((s) => s.ids.length)
  const onFrame = useSel((s) => useDoc.getState().nodes.get(s.ids[0] ?? '')?.kind === 'frame')
  // Only whole frames move to another page.
  const onlyFrames = useSel((s) => {
    const { nodes } = useDoc.getState()
    return s.ids.length > 0 && s.ids.every((id) => nodes.get(id)?.kind === 'frame')
  })
  const pages = useDoc((s) => s.pages)
  const pageId = useDoc((s) => s.pageId)
  const moveTo = (page: string | null) => {
    const ids = useSel.getState().ids
    useSel.getState().set([])
    void useDoc.getState().moveFrames(ids, page)
  }
  const asked = useRef(false)
  return (
    <Menu.Root open={!!at} onOpenChange={(o) => !o && close()} modal={false}>
      <Menu.Trigger asChild>
        <span aria-hidden className="pointer-events-none fixed size-0" style={{ left: at?.x ?? 0, top: at?.y ?? 0 }} />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content
          side="bottom"
          align="start"
          sideOffset={2}
          collisionPadding={8}
          className="pop glass-pop z-[60] w-64 p-1.5"
          data-layer-menu
          onCloseAutoFocus={(e) => {
            // Opened once the menu has let go of the keyboard, so the ask box can take it.
            if (!asked.current) return
            e.preventDefault()
            asked.current = false
            toggleAsk()
          }}
        >
          <Menu.Item
            className="menu-row"
            onSelect={() => {
              asked.current = true
            }}
          >
            <I.agent size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Ask an agent</span>
            <Kbd>Ctrl L</Kbd>
          </Menu.Item>
          <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
          <Menu.Sub>
            <Menu.SubTrigger className="menu-row" disabled={!inTauri}>
              <I.code size={15} className="shrink-0 text-ink-2" />
              <span className="min-w-0 flex-1 truncate">Copy as code</span>
              <I.chevronRight size={13} className="shrink-0 text-ink-3" />
            </Menu.SubTrigger>
            <Menu.Portal>
              <Menu.SubContent sideOffset={8} alignOffset={-6} className="pop glass-pop z-[61] w-40 p-1.5">
                {FORMATS.map((f) => (
                  <Menu.Item key={f.value} className="menu-row" onSelect={() => void copySelectionAsCode(f.value)}>
                    {f.label}
                  </Menu.Item>
                ))}
              </Menu.SubContent>
            </Menu.Portal>
          </Menu.Sub>
          <Menu.Item className="menu-row" disabled={!inTauri} onSelect={() => void copySelectionForFigma()}>
            <I.figma size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Copy for Figma</span>
          </Menu.Item>
          <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
          <Menu.Item
            className="menu-row"
            onSelect={() => {
              grabSelection()
              // The dock opens docked, as the inspector's Grab button does.
              useSettings.getState().update((s) => ({
                ...s,
                panels: { ...s.panels, dock: { ...s.panels.dock, open: true, mode: 'docked' } },
              }))
            }}
          >
            <I.sparkles size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Grab for agent</span>
            <Kbd>Ctrl Shift G</Kbd>
          </Menu.Item>
          <Menu.Item className="menu-row" onSelect={() => void duplicateSelection()}>
            <I.copy size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Duplicate</span>
            <Kbd>Ctrl D</Kbd>
          </Menu.Item>
          {onlyFrames && (
            <Menu.Sub>
              <Menu.SubTrigger className="menu-row">
                <I.page size={15} className="shrink-0 text-ink-2" />
                <span className="min-w-0 flex-1 truncate">Move to page</span>
                <I.chevronRight size={13} className="shrink-0 text-ink-3" />
              </Menu.SubTrigger>
              <Menu.Portal>
                <Menu.SubContent
                  sideOffset={8}
                  alignOffset={-6}
                  collisionPadding={8}
                  className="pop glass-pop z-[61] max-h-[min(320px,60vh)] w-52 overflow-y-auto p-1.5"
                  data-move-to-page
                >
                  {pages
                    .filter((p) => p.id !== pageId)
                    .map((p) => (
                      <Menu.Item key={p.id} className="menu-row" onSelect={() => moveTo(p.id)}>
                        <span className="min-w-0 flex-1 truncate">{p.name}</span>
                      </Menu.Item>
                    ))}
                  {pages.length > 1 && <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />}
                  <Menu.Item className="menu-row" onSelect={() => moveTo(null)}>
                    <I.plus size={15} className="shrink-0 text-ink-2" />
                    <span className="min-w-0 flex-1 truncate">New page</span>
                  </Menu.Item>
                </Menu.SubContent>
              </Menu.Portal>
            </Menu.Sub>
          )}
          <Menu.Item
            className="menu-row"
            disabled={!inTauri || count !== 1 || onFrame}
            onSelect={() => void addVersion()}
          >
            <I.layers size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Add a version</span>
          </Menu.Item>
          <Menu.Item
            className="menu-row"
            disabled={!inTauri || count !== 1 || onFrame}
            onSelect={() => openData(useSel.getState().ids[0])}
          >
            <I.table size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Fill with data…</span>
          </Menu.Item>
          <Menu.Item className="menu-row" onSelect={() => zoomToSelection()}>
            <I.search size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Zoom to {count > 1 ? 'selection' : 'layer'}</span>
          </Menu.Item>
          <Menu.Separator className="mx-1 my-1.5 h-px bg-hairline" />
          <Menu.Item className="menu-row" onSelect={() => void deleteSelection()}>
            <I.trash size={15} className="shrink-0 text-ink-2" />
            <span className="flex-1 whitespace-nowrap">Delete</span>
            <Kbd>Del</Kbd>
          </Menu.Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

/** A right-click on a Layers row: the row joins the selection unless it is in it, then the menu. */
export function openLayerMenuFor(id: string, client: { x: number; y: number }) {
  const sel = useSel.getState()
  if (!sel.ids.includes(id)) sel.set([id])
  useLayerMenu.getState().set(client)
}
