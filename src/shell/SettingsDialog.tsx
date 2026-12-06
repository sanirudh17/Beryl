// SPDX-License-Identifier: AGPL-3.0-only
/** Settings: Appearance is complete in step 1; the other sections fill in as their steps land. */

import * as Dialog from '@radix-ui/react-dialog'
import * as Slider from '@radix-ui/react-slider'
import type { ReactNode } from 'react'
import type { AccentPreset, CanvasBgPreset } from '../bindings'
import { useSettings } from '../state/settings'
import { type SettingsSection, TOOLS, useUi } from '../state/ui'
import { contrast, customAccent } from '../ui/color'
import { I, type IconType } from '../ui/icons'
import { cx, Empty, IconButton, IconTile, Kbd, radioKeys, Segmented } from '../ui/kit'
import { ACCENT_LABELS, ACCENT_PRESETS, GLASS_BLOCKER_NOTE, resolveTheme } from '../ui/theme'

const SECTIONS: { id: SettingsSection; label: string; icon: IconType }[] = [
  { id: 'appearance', label: 'Appearance', icon: I.paint },
  { id: 'agents', label: 'Agents', icon: I.agent },
  { id: 'projects', label: 'Projects', icon: I.folder },
  { id: 'shortcuts', label: 'Shortcuts', icon: I.keyboard },
  { id: 'about', label: 'About and licences', icon: I.info },
]

function Row({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[160px_1fr] items-start gap-4 py-3">
      <div className="pt-1.5">
        <div className="t-body font-medium text-ink">{label}</div>
      </div>
      <div className="min-w-0">
        {children}
        {hint && <p className="t-secondary mt-2 text-ink-2">{hint}</p>}
      </div>
    </div>
  )
}

const CANVAS_SWATCHES: { id: CanvasBgPreset; label: string; colour?: string }[] = [
  { id: 'default', label: 'Match theme' },
  { id: 'lightGrey', label: 'Light grey', colour: '#e6e7e9' },
  { id: 'white', label: 'White', colour: '#ffffff' },
  { id: 'dark', label: 'Dark', colour: '#1b1c1e' },
  { id: 'black', label: 'Black', colour: '#000000' },
]

/** A tick that reads on any swatch: white on dark colours, ink on light ones. */
function tickOn(hex: string) {
  return contrast(hex, '#ffffff') >= contrast(hex, '#111315') ? '#ffffff' : '#111315'
}

function Swatch({
  colour,
  label,
  on,
  onClick,
  children,
}: {
  colour?: string
  label: string
  on: boolean
  onClick: () => void
  children?: ReactNode
}) {
  return (
    // biome-ignore lint/a11y/useSemanticElements: a styled radio button; radioKeys gives it arrow-key movement
    <button
      type="button"
      role="radio"
      aria-checked={on}
      tabIndex={on ? 0 : -1}
      aria-label={label}
      title={label}
      onClick={onClick}
      className={cx(
        'relative flex size-8 items-center justify-center rounded-full transition-shadow motion',
        on
          ? 'shadow-[0_0_0_2px_var(--surface),0_0_0_4px_var(--text)]'
          : 'shadow-[0_0_0_1px_color-mix(in_oklab,var(--text)_22%,transparent)] hover:shadow-[0_0_0_1px_var(--text-3)]',
      )}
      style={{ background: colour }}
    >
      {children}
      {on && colour && (
        <I.check
          size={14}
          strokeWidth={2}
          className="relative"
          style={{ color: colour.startsWith('#') ? tickOn(colour) : 'var(--text)' }}
        />
      )}
    </button>
  )
}

function Appearance() {
  const { settings, env, update } = useSettings()
  const theme = resolveTheme(settings, env)
  const blocker = env?.glassBlocker ?? null
  const custom = customAccent(settings.accent.customHue ?? 255)
  const presets = Object.keys(ACCENT_PRESETS) as (keyof typeof ACCENT_PRESETS)[]
  const setAccent = (preset: AccentPreset) => update((s) => ({ ...s, accent: { ...s.accent, preset } }))

  return (
    <div className="divide-y divide-hairline">
      <Row
        label="Material"
        hint={
          blocker
            ? GLASS_BLOCKER_NOTE[blocker]
            : 'Glass shows your desktop through the window frame. The canvas always stays solid and colour-accurate.'
        }
      >
        <Segmented
          label="Material"
          value={settings.material}
          onChange={(material) => update((s) => ({ ...s, material }))}
          options={[
            { value: 'solid', label: 'Solid' },
            { value: 'glass', label: 'Glass' },
          ]}
        />
      </Row>

      <Row label="Theme">
        <Segmented
          label="Theme"
          value={settings.theme}
          onChange={(t) => update((s) => ({ ...s, theme: t }))}
          options={[
            { value: 'light', label: 'Light', icon: I.sun },
            { value: 'dark', label: 'Dark', icon: I.moon },
            { value: 'system', label: 'Match Windows', icon: I.system },
          ]}
        />
      </Row>

      <Row
        label="Accent"
        hint={
          settings.accent.preset === 'graphite'
            ? 'Graphite uses ink for buttons and tabs. Selection on the canvas stays blue so you can always see it.'
            : settings.accent.preset === 'custom' && !custom.reachable
              ? 'This hue cannot reach readable contrast in both themes, so Beryl uses the closest readable shade.'
              : 'Colours Beryl’s own controls only, never your designs.'
        }
      >
        <div
          role="radiogroup"
          aria-label="Accent"
          onKeyDown={radioKeys}
          className="flex flex-wrap items-center gap-2.5"
        >
          {presets.map((p) => (
            <Swatch
              key={p}
              colour={ACCENT_PRESETS[p][theme]}
              label={ACCENT_LABELS[p]}
              on={settings.accent.preset === p}
              onClick={() => setAccent(p)}
            />
          ))}
          <Swatch
            colour={theme === 'light' ? '#111315' : '#ecedef'}
            label="Graphite"
            on={settings.accent.preset === 'graphite'}
            onClick={() => setAccent('graphite')}
          />
          <Swatch
            label="Custom"
            on={settings.accent.preset === 'custom'}
            onClick={() => setAccent('custom')}
            colour={settings.accent.preset === 'custom' ? custom[theme] : undefined}
          >
            {settings.accent.preset !== 'custom' && (
              <span
                aria-hidden
                className="absolute inset-0 rounded-full"
                style={{
                  background: 'conic-gradient(from 0deg in oklch longer hue, oklch(0.62 0.15 0), oklch(0.62 0.15 359))',
                }}
              />
            )}
          </Swatch>
          <span className="t-secondary ml-1 text-ink-2">{ACCENT_LABELS[settings.accent.preset]}</span>
        </div>
        {settings.accent.preset === 'custom' && (
          <div className="mt-3 flex items-center gap-3">
            <Slider.Root
              className="relative flex h-5 flex-1 touch-none items-center"
              min={0}
              max={359}
              step={1}
              value={[Math.round(settings.accent.customHue ?? 255)]}
              onValueChange={([h]) => update((s) => ({ ...s, accent: { preset: 'custom', customHue: h ?? 255 } }))}
              aria-label="Accent hue"
            >
              <Slider.Track
                className="relative h-2 flex-1 rounded-full"
                style={{
                  background: 'linear-gradient(90deg in oklch longer hue, oklch(0.6 0.15 0), oklch(0.6 0.15 359))',
                }}
              >
                <Slider.Range className="absolute h-full" />
              </Slider.Track>
              <Slider.Thumb
                aria-label="Accent hue"
                className="block size-4 rounded-full bg-surface shadow-[0_0_0_1px_var(--border),0_1px_3px_rgb(0_0_0/0.2)]"
              />
            </Slider.Root>
            <span className="t-num w-10 text-right text-[12px] text-ink-2">
              {Math.round(settings.accent.customHue ?? 255)}°
            </span>
          </div>
        )}
      </Row>

      <Row label="Chrome tone" hint="Leans the greys of panels and the title bar slightly cool or warm.">
        <Segmented
          label="Chrome tone"
          value={settings.tone}
          onChange={(tone) => update((s) => ({ ...s, tone }))}
          options={[
            { value: 'neutral', label: 'Neutral' },
            { value: 'cool', label: 'Cool' },
            { value: 'warm', label: 'Warm' },
          ]}
        />
      </Row>

      <Row label="Canvas background" hint="The default for new pages. Each page can override it in the inspector.">
        <div
          role="radiogroup"
          aria-label="Canvas background"
          onKeyDown={radioKeys}
          className="flex flex-wrap items-center gap-2.5"
        >
          {CANVAS_SWATCHES.map((c) => (
            <Swatch
              key={c.id}
              colour={c.colour ?? 'var(--canvas)'}
              label={c.label}
              on={settings.canvasBg.preset === c.id}
              onClick={() => update((s) => ({ ...s, canvasBg: { ...s.canvasBg, preset: c.id } }))}
            />
          ))}
          <label className="ml-1 flex h-8 items-center gap-2 rounded-control bg-surface-2 px-2 shadow-[0_0_0_1px_var(--border)] focus-within:shadow-[0_0_0_1px_var(--selection)]">
            <span className="t-secondary text-ink-3">Custom</span>
            <input
              aria-label="Custom canvas colour"
              defaultValue={settings.canvasBg.custom.replace('#', '')}
              maxLength={6}
              spellCheck={false}
              onChange={(e) => {
                const v = e.target.value.trim()
                if (/^[0-9a-f]{6}$/i.test(v)) update((s) => ({ ...s, canvasBg: { preset: 'custom', custom: `#${v}` } }))
              }}
              className="t-num w-16 bg-transparent text-[12px] text-ink uppercase outline-none"
            />
          </label>
        </div>
      </Row>
    </div>
  )
}

function Shortcuts() {
  const rows: [string, string][] = [
    ...TOOLS.map((t): [string, string] => [t.label, t.key]),
    ['Command palette', 'Ctrl K'],
    ['Switch project', 'Ctrl P'],
    ['New file', 'Ctrl T'],
    ['Close file', 'Ctrl W'],
    ['Go to file 1–9', 'Ctrl 1–9'],
    ['Agent', 'Ctrl J'],
    ['Hide or show panels', 'Ctrl \\'],
    ['Zoom to 100%', 'Ctrl 0'],
    ['Settings', 'Ctrl ,'],
  ]
  return (
    <ul className="divide-y divide-hairline">
      {rows.map(([label, keys]) => (
        <li key={label} className="flex h-9 items-center justify-between">
          <span className="t-body text-ink">{label}</span>
          <Kbd>{keys}</Kbd>
        </li>
      ))}
    </ul>
  )
}

function About() {
  return (
    <div className="t-body space-y-3 text-ink-2">
      <p>
        <span className="font-medium text-ink">Beryl 0.1.0.</span> A local-first design canvas. Your files stay on this
        computer; Beryl has no account, server or telemetry.
      </p>
      <p>
        Beryl is free software under the GNU Affero General Public License, version 3 only. It includes work from Doop,
        Straye, Zeron, Synara, OpenPencil and ibelick/skills, credited in the NOTICE file. Geist and Geist Mono are used
        under the SIL Open Font License 1.1; icons are Hugeicons’ free set (MIT).
      </p>
    </div>
  )
}

export function SettingsDialog() {
  const { settingsOpen, setSettingsOpen, settingsSection: section, setSettingsSection: setSection } = useUi()
  const current = SECTIONS.find((s) => s.id === section)
  return (
    <Dialog.Root open={settingsOpen} onOpenChange={setSettingsOpen}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.24)]" />
        <Dialog.Content
          aria-describedby={undefined}
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 flex h-[560px] max-h-[calc(100vh-64px)] w-[760px] max-w-[calc(100vw-64px)] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-dialog outline-none"
        >
          <nav aria-label="Settings sections" className="flex w-[200px] shrink-0 flex-col gap-0.5 bg-surface-2 p-2">
            <Dialog.Title className="t-dialog-title px-2 pt-2 pb-3 text-ink">Settings</Dialog.Title>
            {SECTIONS.map((s) => (
              <button
                key={s.id}
                type="button"
                aria-current={section === s.id ? 'page' : undefined}
                onClick={() => setSection(s.id)}
                className={cx(
                  'flex h-8 items-center gap-2 rounded-row px-2 text-left text-[13px] transition-colors motion',
                  section === s.id
                    ? 'bg-[var(--press)] font-medium text-ink'
                    : 'text-ink-2 hover:bg-[var(--hover)] hover:text-ink',
                )}
              >
                <s.icon size={16} />
                {s.label}
              </button>
            ))}
          </nav>
          <div className="flex min-w-0 flex-1 flex-col bg-surface">
            <div className="flex h-14 shrink-0 items-center justify-between pr-3 pl-6">
              <h2 className="t-dialog-title text-ink">{current?.label}</h2>
              <Dialog.Close asChild>
                <IconButton icon={I.close} label="Close settings" />
              </Dialog.Close>
            </div>
            <div className="min-h-0 flex-1 overflow-auto px-6 pb-6">
              {section === 'appearance' && <Appearance />}
              {section === 'shortcuts' && <Shortcuts />}
              {section === 'about' && <About />}
              {section === 'agents' && (
                <Empty art={<IconTile icon={I.agent} />} title="No agents detected yet">
                  Beryl will find Claude Code, Codex, Grok, Gemini CLI and others you have installed, and show how each
                  one signs in.
                </Empty>
              )}
              {section === 'projects' && (
                <Empty art={<IconTile icon={I.folder} />} title="Projects are saved on this computer">
                  Where new projects go and how long version history is kept will be set here.
                </Empty>
              )}
            </div>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
