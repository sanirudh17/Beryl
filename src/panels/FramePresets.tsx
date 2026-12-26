// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Frame presets in the inspector (0.4.0). With the frame tool on and nothing selected, the
 * Design tab lists every preset by device: a click adds a frame of that size beside the others.
 * A selected frame's Frame section gets a Size menu (one submenu per device, so the list never
 * runs off the panel) and a button that turns it between portrait and landscape.
 */

import * as Menu from '@radix-ui/react-dropdown-menu'
import { commands } from '../bindings'
import { addPresetFrame } from '../canvas/commands'
import { deviceId, likelyDevice } from '../canvas/devices'
import { type FramePreset, matchPreset, PRESET_GROUPS, sizeLabel } from '../canvas/framePresets'
import { frameBox, useDoc } from '../doc/store'
import { type NodeData, type Op, styleOf } from '../doc/types'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { IconButton, SwitchRow } from '../ui/kit'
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

/** The name that marks the status bar's layer (`BAR` in devices.rs). */
const BAR = 'Status bar'
/** Frames up to a tablet's size can stand in a device. */
const DEVICE_MAX = 1100

const isDark = (hex: string | undefined) => {
  const m = hex?.trim().match(/^#([\da-f]{6})$/i)?.[1]
  if (!m) return false
  const [r, g, b] = [0, 2, 4].map((i) => Number.parseInt(m.slice(i, i + 2), 16)) as [number, number, number]
  return r * 0.299 + g * 0.587 + b * 0.114 < 110
}

/** A phone or tablet around the frame, and its status bar (D-280). */
export function DeviceRows({ node }: { node: NodeData }) {
  const b = frameBox(node)
  const device = deviceId(node)
  const bar = useDoc((s) => (s.children.get(node.id) ?? []).find((id) => s.nodes.get(id)?.name === BAR) ?? null)
  if (!device && !bar && Math.min(b.w, b.h) > DEVICE_MAX) return null
  const ops = (list: Op[]) => void useDoc.getState().ops(node.id, list)
  const kind = device ?? likelyDevice(b.w, b.h)
  const setBar = async (on: boolean) => {
    if (!on) return bar && ops([{ op: 'delete', ids: [bar] }])
    const st = styleOf(node)
    const html = await commands.deviceStatusBar(kind, b.w, b.h, isDark(st['background-color'] ?? st.background))
    ops([{ op: 'insert_html', parent: node.id, html, position: 'last' }])
  }
  return (
    <>
      <SwitchRow
        label="Show in a device"
        checked={!!device}
        onChange={(on) => ops([{ op: 'set_link', ids: [node.id], link: { device: on ? kind : null } }])}
      />
      {inTauri && <SwitchRow label="Status bar" checked={!!bar} onChange={(on) => void setBar(on)} />}
    </>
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
