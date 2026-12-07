// SPDX-License-Identifier: AGPL-3.0-only
/** Floating extras: zoom control, minimap, task board and activity feed (BUILD §12). */

import * as Menu from '@radix-ui/react-dropdown-menu'
import * as Popover from '@radix-ui/react-popover'
import { useShallow } from 'zustand/react/shallow'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { Empty, IconButton, IconTile, Kbd, Tip } from '../ui/kit'

function Minimap() {
  const { panX, panY, zoom } = useUi()
  // The viewport against an empty page: centred, shrinking as you zoom in.
  const w = Math.max(14, Math.min(120, 84 / zoom))
  const h = w * 0.6
  return (
    <div aria-label="Minimap" role="img" className="island relative h-[96px] w-[160px] overflow-hidden">
      <div className="minimap-grid absolute inset-0" aria-hidden />
      <div
        className="absolute rounded-[4px]"
        style={{
          width: w,
          height: h,
          left: 80 - w / 2 - panX / 40,
          top: 48 - h / 2 - panY / 40,
          boxShadow: '0 0 0 1.5px var(--selection)',
          background: 'color-mix(in oklab, var(--selection) 8%, transparent)',
        }}
      />
    </div>
  )
}

function PanelPop({
  label,
  icon,
  art,
  title,
  children,
}: {
  label: string
  icon: IconType
  art: IconType
  title: string
  children: React.ReactNode
}) {
  return (
    <Popover.Root>
      <Tip label={label} side="top">
        <Popover.Trigger asChild>
          <button
            type="button"
            aria-label={label}
            className="inline-flex size-8 items-center justify-center rounded-control text-ink-2 transition-colors motion hover:bg-[var(--hover)] hover:text-ink data-[state=open]:bg-accent-subtle data-[state=open]:text-accent"
          >
            {(() => {
              const Icon = icon
              return <Icon size={16} />
            })()}
          </button>
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content side="top" align="end" sideOffset={10} className="pop glass-pop z-50 w-80 outline-none">
          <div className="flex h-11 items-center border-b border-hairline px-3.5">
            <h2 className="t-panel-title text-ink">{label}</h2>
          </div>
          <Empty art={<IconTile icon={art} />} title={title}>
            {children}
          </Empty>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

const ZOOMS = [0.25, 0.5, 1, 2, 4]

export function CanvasExtras() {
  const { zoom, setView } = useUi(useShallow((s) => ({ zoom: s.zoom, setView: s.setView })))
  const minimap = useSettings((s) => s.settings.panels.minimap)
  const update = useSettings((s) => s.update)
  const zoomTo = (z: number) => setView({ zoom: z })
  return (
    <div className="pointer-events-none flex flex-col items-end gap-2">
      {minimap && (
        <div className="minimap-reveal pointer-events-auto">
          <Minimap />
        </div>
      )}
      <div className="pointer-events-auto flex items-center gap-2">
        <div className="island flex h-10 items-center gap-0.5 px-1">
          <PanelPop label="Task board" icon={I.tasks} art={I.tasks} title="No tasks queued">
            Queue work like “pricing page, dark” and idle agents pick it up.
          </PanelPop>
          <PanelPop label="Activity" icon={I.activity} art={I.activity} title="Nothing has happened yet">
            What you and your agents change on this page shows up here.
          </PanelPop>
          <IconButton
            icon={I.minimap}
            label={minimap ? 'Hide minimap' : 'Show minimap'}
            active={minimap}
            tipSide="top"
            onClick={() => update((s) => ({ ...s, panels: { ...s.panels, minimap: !s.panels.minimap } }))}
          />
        </div>
        <div className="island flex h-10 items-center gap-0.5 px-1">
          <IconButton icon={I.minus} label="Zoom out" keys="Ctrl -" tipSide="top" onClick={() => zoomTo(zoom / 1.25)} />
          <Menu.Root>
            <Menu.Trigger asChild>
              <button
                type="button"
                aria-label={`Zoom ${Math.round(zoom * 100)}%`}
                className="t-num h-8 w-[60px] pt-[0.5px] rounded-control text-[12px] font-medium text-ink transition-colors motion hover:bg-[var(--hover)] data-[state=open]:bg-[var(--press)]"
              >
                {Math.round(zoom * 100)}%
              </button>
            </Menu.Trigger>
            <Menu.Portal>
              <Menu.Content side="top" align="end" sideOffset={10} className="pop glass-pop z-50 w-48 p-1.5">
                {ZOOMS.map((z) => (
                  <Menu.Item key={z} onSelect={() => zoomTo(z)} className="menu-row">
                    <span className="t-num flex-1">{z * 100}%</span>
                    {z === 1 && <Kbd>Ctrl 0</Kbd>}
                  </Menu.Item>
                ))}
              </Menu.Content>
            </Menu.Portal>
          </Menu.Root>
          <IconButton icon={I.plus} label="Zoom in" keys="Ctrl +" tipSide="top" onClick={() => zoomTo(zoom * 1.25)} />
        </div>
      </div>
    </div>
  )
}
