// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Frame presets in the inspector (0.4.0). With the frame tool on and nothing selected, the
 * Design tab lists every preset by device: a click adds a frame of that size beside the others.
 * A selected frame's Frame section gets a Size menu (one submenu per device, so the list never
 * runs off the panel) and a button that turns it between portrait and landscape.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { addPresetFrame } from '../canvas/commands'
import { type FramePreset, matchPreset, PRESET_GROUPS, sizeLabel } from '../canvas/framePresets'
import { frameBox, useDoc } from '../doc/store'
import type { NodeData } from '../doc/types'
import { I } from '../ui/icons'
import { IconButton } from '../ui/kit'
import { Prop, Section } from './fields'

const resize = (node: NodeData, w: number, h: number) =>
  void useDoc.getState().updateFrame(node.id, { ...frameBox(node), w, h })

/** The Frame section's Size line: the preset menu and the orientation button. */
export function FramePresetRow({ node }: { node: NodeData }) {
  const b = frameBox(node)
  const match = matchPreset(b.w, b.h)
  const pick = (p: FramePreset) => resize(node, p.w, p.h)
  return (
    <Prop label="Size">
      <div className="flex min-w-0 items-center gap-1.5">
        <Menu.Root>
          <Menu.Trigger asChild>
            <button
              type="button"
              aria-label={`Frame size: ${match ? match.preset.name : 'Custom'}`}
              className="flex h-[30px] min-w-0 flex-1 items-center gap-2 rounded-control bg-surface-2 pr-1.5 pl-2 text-left shadow-[inset_0_0_0_1px_var(--hairline)] outline-none hover:shadow-[inset_0_0_0_1px_var(--border)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)] data-[state=open]:shadow-[inset_0_0_0_1px_var(--selection)]"
            >
              <span className={`min-w-0 flex-1 truncate text-[12px] ${match ? 'text-ink' : 'text-ink-3'}`}>
                {match ? match.preset.name : 'Custom'}
              </span>
              <Chevron />
            </button>
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Content side="bottom" align="start" sideOffset={6} className="pop glass-pop z-[60] min-w-48 p-1.5">
              {PRESET_GROUPS.map((g) => (
                <Menu.Sub key={g.label}>
                  <Menu.SubTrigger className="menu-row">
                    <span className="min-w-0 flex-1 truncate">{g.label}</span>
                    <I.chevronRight size={13} className="shrink-0 text-ink-3" />
                  </Menu.SubTrigger>
                  <Menu.Portal>
                    <Menu.SubContent sideOffset={8} alignOffset={-6} className="pop glass-pop z-[61] min-w-60 p-1.5">
                      {g.presets.map((p) => (
                        <Menu.Item key={p.id} className="menu-row" onSelect={() => pick(p)}>
                          <span className="min-w-0 flex-1 truncate">{p.name}</span>
                          <span className="t-num shrink-0 text-[11px] text-ink-3">{sizeLabel(p.w, p.h)}</span>
                        </Menu.Item>
                      ))}
                    </Menu.SubContent>
                  </Menu.Portal>
                </Menu.Sub>
              ))}
            </Menu.Content>
          </Menu.Portal>
        </Menu.Root>
        <IconButton
          icon={I.orientation}
          label={b.w > b.h ? 'Make portrait' : 'Make landscape'}
          iconSize={15}
          className="size-[30px]!"
          disabled={Math.round(b.w) === Math.round(b.h)}
          onClick={() => resize(node, b.h, b.w)}
        />
      </div>
    </Prop>
  )
}

/** The frame tool's list: every preset, by device. */
export function FrameToolPresets() {
  return (
    <div className="pb-3" data-frame-presets>
      {PRESET_GROUPS.map((g) => (
        <Section key={g.label} title={g.label}>
          <ul className="-mx-2 -mt-1 flex flex-col">
            {g.presets.map((p) => (
              <li key={p.id}>
                <button
                  type="button"
                  className="flex h-8 w-full items-center gap-3 rounded-[var(--r-row)] px-2 text-left text-[12.5px] text-ink outline-none transition-[background-color] motion hover:bg-[var(--hover)] focus-visible:shadow-[inset_0_0_0_1px_var(--selection)] active:bg-[var(--press)]"
                  onClick={() => void addPresetFrame(p)}
                >
                  <span className="min-w-0 flex-1 truncate">{p.name}</span>
                  <span className="t-num shrink-0 text-[11px] text-ink-3">{sizeLabel(p.w, p.h)}</span>
                </button>
              </li>
            ))}
          </ul>
        </Section>
      ))}
    </div>
  )
}

function Chevron() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden className="shrink-0 text-ink-3">
      <path d="M2.5 3.75L5 6.25l2.5-2.5" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
    </svg>
  )
}
