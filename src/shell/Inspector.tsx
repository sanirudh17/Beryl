// SPDX-License-Identifier: AGPL-3.0-only
/** Right island: the inspector. With nothing selected it shows the page's own settings. */

import * as Tabs from '@radix-ui/react-tabs'
import { useShallow } from 'zustand/react/shallow'
import { grabSelection } from '../canvas/grab'
import { useSel } from '../canvas/selection'
import { CodePanel } from '../panels/Code'
import { Design } from '../panels/Design'
import { FrameToolPresets } from '../panels/FramePresets'
import { ColorField, Prop, Section } from '../panels/fields'
import { PrototypePanel } from '../panels/Prototype'
import { SystemPanel } from '../panels/System'
import { useSettings } from '../state/settings'
import { type RightTab, useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, Kbd, ResizeHandle, Segmented, SwitchRow } from '../ui/kit'
import { chromeVars, resolveTheme } from '../ui/theme'
import { IslandTabs } from './LeftIsland'

const TABS: { id: RightTab; label: string }[] = [
  { id: 'design', label: 'Design' },
  { id: 'prototype', label: 'Prototype' },
  { id: 'code', label: 'Code' },
]

export const RIGHT_MIN = 240
export const RIGHT_MAX = 400
export const RIGHT_DEFAULT = 264

/** The page's fill: the canvas colour behind the frames (Settings › Appearance › Canvas). Picking
 *  one sets a custom canvas; clearing it goes back to the theme's. */
function PageBackground() {
  const update = useSettings((s) => s.update)
  const canvasPage = useSettings(
    (s) => chromeVars(s.settings, resolveTheme(s.settings, s.env))['--canvas-page'] ?? '#f0f1f3',
  )
  const hex = (v: string) => {
    const m =
      /^#?([0-9a-f]{6})(?:[0-9a-f]{2})?$/i.exec(v.trim()) ?? /^#?([0-9a-f])([0-9a-f])([0-9a-f])$/i.exec(v.trim())
    if (!m) return null
    return `#${m.length === 4 ? `${m[1]}${m[1]}${m[2]}${m[2]}${m[3]}${m[3]}` : m[1]}`.toUpperCase()
  }
  const toHex = (v: string): string | null => {
    const direct = hex(v)
    if (direct) return direct
    // oklch() and other CSS colours from the picker: let the browser resolve them.
    const c = document.createElement('canvas').getContext('2d')
    if (!c) return null
    c.fillStyle = '#000'
    c.fillStyle = v
    return hex(String(c.fillStyle))
  }
  const set = (v: string | null) => {
    const h = v ? toHex(v) : null
    update((s) => ({ ...s, canvasBg: h ? { preset: 'custom', custom: h } : { ...s.canvasBg, preset: 'default' } }))
  }
  return <ColorField label="Page fill" value={canvasPage.toUpperCase()} onPreview={set} onCommit={set} />
}

export function Inspector() {
  const width = useSettings((s) => s.settings.panels.rightWidth)
  const update = useSettings((s) => s.update)
  const { rightTab, setRightTab, showGrid, toggleGrid, snapGrid, toggleSnapGrid } = useUi(
    useShallow((s) => ({
      rightTab: s.rightTab,
      setRightTab: s.setRightTab,
      showGrid: s.showGrid,
      snapGrid: s.snapGrid,
      toggleSnapGrid: s.toggleSnapGrid,
      toggleGrid: s.toggleGrid,
    })),
  )
  const hasSelection = useSel((s) => s.ids.length > 0)
  // With the frame tool on, the Design tab offers the preset sizes (0.4.0), whatever is selected.
  const frameTool = useUi((s) => s.tool === 'frame')
  return (
    <aside data-docked aria-label="Inspector" className="island relative flex flex-col" style={{ width }}>
      <Tabs.Root
        value={rightTab}
        onValueChange={(v) => setRightTab(v as RightTab)}
        className="flex min-h-0 flex-1 flex-col"
      >
        <IslandTabs tabs={TABS} value={rightTab} />
        <Tabs.Content value="design" className="min-h-0 flex-1 overflow-auto outline-none">
          {frameTool ? (
            <FrameToolPresets />
          ) : hasSelection ? (
            <>
              <div className="flex items-center justify-between gap-2 border-b border-hairline px-3 py-2">
                <Button
                  variant="secondary"
                  size="sm"
                  icon={I.sparkles}
                  className="w-full justify-between"
                  onClick={() => {
                    grabSelection()
                    update((s) => ({
                      ...s,
                      panels: { ...s.panels, dock: { ...s.panels.dock, open: true, mode: 'docked' } },
                    }))
                  }}
                >
                  <span className="flex-1 text-left">Grab for agent</span>
                  <Kbd>Ctrl Shift G</Kbd>
                </Button>
              </div>
              <Design />
            </>
          ) : (
            <>
              <Section title="Page">
                <Prop label="Fill">
                  <PageBackground />
                </Prop>
                <Prop label="Grid">
                  <Segmented
                    label="Dot grid"
                    size="sm"
                    stretch
                    value={showGrid ? 'on' : 'off'}
                    onChange={(v) => v === (showGrid ? 'off' : 'on') && toggleGrid()}
                    options={[
                      { value: 'on', label: 'Dots' },
                      { value: 'off', label: 'None' },
                    ]}
                  />
                </Prop>
                <SwitchRow label="Snap to grid" checked={snapGrid} onChange={toggleSnapGrid} />
              </Section>
              <SystemPanel />
            </>
          )}
        </Tabs.Content>
        <Tabs.Content value="prototype" className="min-h-0 flex-1 overflow-auto outline-none">
          <PrototypePanel />
        </Tabs.Content>
        <Tabs.Content value="code" className="min-h-0 flex-1 overflow-auto outline-none">
          <CodePanel />
        </Tabs.Content>
      </Tabs.Root>
      <ResizeHandle
        side="left"
        label="Resize inspector"
        width={width}
        min={RIGHT_MIN}
        max={RIGHT_MAX}
        fallback={RIGHT_DEFAULT}
        onResize={(w) => update((s) => ({ ...s, panels: { ...s.panels, rightWidth: w } }))}
      />
    </aside>
  )
}
