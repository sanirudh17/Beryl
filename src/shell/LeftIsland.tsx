// SPDX-License-Identifier: AGPL-3.0-only
/** Left island: Pages, Layers, Assets and Code. Their content arrives with the document model (step 2). */

import * as Tabs from '@radix-ui/react-tabs'
import { useLayoutEffect, useRef, useState } from 'react'
import { useSettings } from '../state/settings'
import { type LeftTab, useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Empty, IconButton, IconTile, Kbd, ResizeHandle } from '../ui/kit'

const TABS: { id: LeftTab; label: string }[] = [
  { id: 'pages', label: 'Pages' },
  { id: 'layers', label: 'Layers' },
  { id: 'assets', label: 'Assets' },
  { id: 'code', label: 'Code' },
]

export const LEFT_MIN = 220
export const LEFT_MAX = 420
export const LEFT_DEFAULT = 248

/** Island tabs: a segmented strip whose thumb slides to the active tab. */
export function IslandTabs<T extends string>({ tabs, value }: { tabs: { id: T; label: string }[]; value: T }) {
  const list = useRef<HTMLDivElement>(null)
  const [thumb, setThumb] = useState<{ x: number; w: number } | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the active tab changes
  useLayoutEffect(() => {
    const el = list.current?.querySelector<HTMLElement>('[data-state="active"]')
    if (el) setThumb({ x: el.offsetLeft, w: el.offsetWidth })
  }, [value])
  return (
    <div className="px-2 pt-2 pb-1.5">
      <Tabs.List ref={list} className="seg relative flex h-8 p-0.5" aria-label="Panel">
        {thumb && (
          <span
            aria-hidden
            className="seg-thumb absolute top-0.5 bottom-0.5 left-0 transition-[transform,width] duration-200 ease-out"
            style={{ width: thumb.w, transform: `translateX(${thumb.x}px)` }}
          />
        )}
        {tabs.map((t) => (
          <Tabs.Trigger
            key={t.id}
            value={t.id}
            className="relative z-[1] flex-1 rounded-[6px] text-[12px] font-medium text-ink-2 transition-colors motion hover:text-ink data-[state=active]:text-ink"
          >
            {t.label}
          </Tabs.Trigger>
        ))}
      </Tabs.List>
    </div>
  )
}

/** Three stacked frames, drawn: the empty-layers picture. */
function FramesArt() {
  return (
    <svg width="88" height="64" viewBox="0 0 88 64" fill="none" aria-hidden className="text-ink-3">
      <rect
        x="22.5"
        y="4.5"
        width="52"
        height="34"
        rx="5"
        fill="var(--surface-2)"
        stroke="currentColor"
        strokeOpacity=".35"
      />
      <rect
        x="15.5"
        y="12.5"
        width="52"
        height="34"
        rx="5"
        fill="var(--surface-2)"
        stroke="currentColor"
        strokeOpacity=".5"
      />
      <rect
        x="8.5"
        y="20.5"
        width="52"
        height="34"
        rx="5"
        fill="var(--surface)"
        stroke="var(--selection)"
        strokeWidth="1.25"
      />
      <rect x="15" y="28" width="22" height="3" rx="1.5" fill="currentColor" fillOpacity=".45" />
      <rect x="15" y="35" width="34" height="3" rx="1.5" fill="currentColor" fillOpacity=".25" />
      <rect x="15" y="42" width="14" height="6" rx="3" fill="var(--selection)" fillOpacity=".9" />
      <rect x="6.5" y="18.5" width="4" height="4" rx="1" fill="var(--surface)" stroke="var(--selection)" />
      <rect x="58.5" y="52.5" width="4" height="4" rx="1" fill="var(--surface)" stroke="var(--selection)" />
    </svg>
  )
}

export function LeftIsland() {
  const width = useSettings((s) => s.settings.panels.leftWidth)
  const update = useSettings((s) => s.update)
  const { leftTab, setLeftTab, setTool } = useUi()

  return (
    <aside aria-label="Pages and layers" className="island relative flex flex-col" style={{ width }}>
      <Tabs.Root
        value={leftTab}
        onValueChange={(v) => setLeftTab(v as LeftTab)}
        className="flex min-h-0 flex-1 flex-col"
      >
        <IslandTabs tabs={TABS} value={leftTab} />

        <Tabs.Content value="pages" className="min-h-0 flex-1 overflow-auto px-1.5 pb-1.5 outline-none">
          <div className="flex h-8 items-center justify-between pr-0.5 pl-2">
            <span className="t-label text-ink-3">1 page</span>
            <IconButton icon={I.plus} label="Add page" className="size-7" />
          </div>
          <button
            type="button"
            aria-current="page"
            className="flex h-8 w-full items-center gap-2.5 rounded-row bg-accent-subtle px-2 text-left text-[13px] font-medium text-ink"
          >
            <I.page size={15} className="text-accent" />
            <span className="flex-1">Page 1</span>
          </button>
        </Tabs.Content>

        <Tabs.Content value="layers" className="flex min-h-0 flex-1 flex-col outline-none">
          <div className="min-h-0 flex-1 overflow-auto">
            <Empty art={<FramesArt />} title="No layers yet">
              Draw a frame with <Kbd>F</Kbd> or let an agent start one. Its layers appear here.
            </Empty>
            <div className="-mt-4 flex justify-center">
              <button
                type="button"
                onClick={() => setTool('frame')}
                className="btn-secondary flex h-7 items-center gap-1.5 rounded-control px-2.5 text-[12px] font-medium text-ink"
              >
                <I.frame size={14} />
                Pick the frame tool
              </button>
            </div>
          </div>
          <div className="p-2">
            <label className="flex h-8 items-center gap-2 rounded-control bg-surface-2 px-2.5 text-ink-3 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
              <I.search size={14} />
              <input
                placeholder="Search layers"
                aria-label="Search layers"
                className="t-body w-full bg-transparent text-ink outline-none placeholder:text-ink-3"
              />
            </label>
          </div>
        </Tabs.Content>

        <Tabs.Content value="assets" className="min-h-0 flex-1 overflow-auto outline-none">
          <Empty art={<IconTile icon={I.assets} />} title="No components yet">
            Components, icons and images you add to this project collect here.
          </Empty>
        </Tabs.Content>

        <Tabs.Content value="code" className="min-h-0 flex-1 overflow-auto outline-none">
          <Empty art={<IconTile icon={I.code} />} title="Nothing to show">
            Select a frame to read its HTML and CSS.
          </Empty>
        </Tabs.Content>
      </Tabs.Root>

      <ResizeHandle
        side="right"
        label="Resize layers panel"
        width={width}
        min={LEFT_MIN}
        max={LEFT_MAX}
        fallback={LEFT_DEFAULT}
        onResize={(w) => update((s) => ({ ...s, panels: { ...s.panels, leftWidth: w } }))}
      />
    </aside>
  )
}
