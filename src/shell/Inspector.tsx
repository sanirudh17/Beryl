// SPDX-License-Identifier: AGPL-3.0-only
/** Right island: the inspector. With nothing selected it shows the page's own settings. */

import * as Tabs from '@radix-ui/react-tabs'
import { useShallow } from 'zustand/react/shallow'
import { useSel } from '../canvas/selection'
import { Design } from '../panels/Design'
import { Prop, Section } from '../panels/fields'
import { useSettings } from '../state/settings'
import { type RightTab, useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Empty, IconTile, ResizeHandle, Segmented } from '../ui/kit'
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

function PageBackground() {
  const settings = useSettings((s) => s.settings)
  const env = useSettings((s) => s.env)
  const canvasPage = chromeVars(settings, resolveTheme(settings, env))['--canvas-page'] ?? '#f0f1f3'
  return (
    <div className="flex h-[30px] items-center gap-2 rounded-control bg-surface-2 pr-2 pl-1 shadow-[inset_0_0_0_1px_var(--hairline)]">
      <span
        className="size-5 rounded-[5px] shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--text)_14%,transparent)]"
        style={{ background: canvasPage }}
        aria-hidden
      />
      <span className="t-num flex-1 text-[12px] text-ink uppercase">{canvasPage.replace('#', '')}</span>
      <span className="t-num text-[12px] text-ink-3">100%</span>
    </div>
  )
}

export function Inspector() {
  const width = useSettings((s) => s.settings.panels.rightWidth)
  const update = useSettings((s) => s.update)
  const { rightTab, setRightTab, showGrid, toggleGrid } = useUi(
    useShallow((s) => ({
      rightTab: s.rightTab,
      setRightTab: s.setRightTab,
      showGrid: s.showGrid,
      toggleGrid: s.toggleGrid,
    })),
  )
  const hasSelection = useSel((s) => s.ids.length > 0)
  return (
    <aside data-docked aria-label="Inspector" className="island relative flex flex-col" style={{ width }}>
      <Tabs.Root
        value={rightTab}
        onValueChange={(v) => setRightTab(v as RightTab)}
        className="flex min-h-0 flex-1 flex-col"
      >
        <IslandTabs tabs={TABS} value={rightTab} />
        <Tabs.Content value="design" className="min-h-0 flex-1 overflow-auto outline-none">
          {hasSelection ? (
            <Design />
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
              </Section>
              <div className="border-t border-hairline">
                <Empty art={<IconTile icon={I.move} />} title="Nothing selected">
                  Select a layer to edit its layout, fill and type.
                </Empty>
              </div>
            </>
          )}
        </Tabs.Content>
        <Tabs.Content value="prototype" className="min-h-0 flex-1 overflow-auto outline-none">
          <Empty art={<IconTile icon={I.prototype} />} title="No interactions">
            Select a layer to link it to another frame or add a hover state.
          </Empty>
        </Tabs.Content>
        <Tabs.Content value="code" className="min-h-0 flex-1 overflow-auto outline-none">
          <Empty art={<IconTile icon={I.code} />} title="Nothing selected">
            Select a layer to copy it as HTML, Tailwind or React.
          </Empty>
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
