// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The first-run welcome (BUILD §14 step 14): choose the look, then see which coding agents are on
 * this computer and signed in and pick the one the dock starts with. Apps run on their own (Claude
 * Code in a terminal, Cursor) are connected from Settings › Connect AI, linked from the last step.
 * Shown once; Skip or finishing sets `onboarded`. Steps slide and the card eases to each height.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
// The app icon itself (Lens open, D-191), so About and the welcome match the taskbar.
import mark from '../../assets/brand/beryl-app-icon.png'
import { commands } from '../bindings'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, cx, radioKeys } from '../ui/kit'
import { GLASS_BLOCKER_NOTE, resolveTheme } from '../ui/theme'
import { AgentMark, useAgents } from './agents'
import { Miniature, Row, Section, Tiles } from './SettingsDialog'

const STEPS = ['Appearance', 'Agents'] as const

function Look() {
  const { settings, env, update } = useSettings()
  const theme = resolveTheme(settings, env)
  const blocker = env?.glassBlocker ?? null
  return (
    <Section>
      <Row label="Colour mode">
        <Tiles
          label="Theme"
          value={settings.theme}
          onChange={(t) => update((s) => ({ ...s, theme: t }))}
          options={[
            { value: 'light', label: 'Light', art: <Miniature theme="light" /> },
            { value: 'dark', label: 'Dark', art: <Miniature theme="dark" /> },
            { value: 'system', label: 'Match Windows', art: <Miniature theme="split" /> },
          ]}
        />
      </Row>
      <Row label="Material" hint={blocker ? GLASS_BLOCKER_NOTE[blocker] : 'Glass lets your desktop show through.'}>
        <Tiles
          label="Material"
          value={settings.material}
          onChange={(material) => update((s) => ({ ...s, material }))}
          options={[
            { value: 'solid', label: 'Solid', art: <Miniature theme={theme} /> },
            { value: 'glass', label: 'Glass', art: <Miniature theme={theme} glass /> },
          ]}
        />
      </Row>
    </Section>
  )
}

function Agents() {
  const { list, chosen, load, choose } = useAgents()
  const [signing, setSigning] = useState<string | null>(null)
  useEffect(() => {
    void load()
  }, [load])
  if (!list) return <div className="h-40" aria-busy="true" />
  const installed = list.filter((a) => a.path)
  const missing = list.filter((a) => !a.path)

  return (
    <>
      {installed.length > 0 ? (
        <Section title="Found on this computer">
          <div role="radiogroup" aria-label="Default agent" onKeyDown={radioKeys} className="divide-y divide-hairline">
            {installed.map((a) => {
              const on = a.id === chosen
              const status = a.signedIn === true ? 'Signed in' : a.signedIn === false ? 'Not signed in' : 'Installed'
              return (
                <div key={a.id} className={cx('flex h-12 items-center gap-3 px-3.5', on && 'agent-row-on')}>
                  {/* biome-ignore lint/a11y/useSemanticElements: styled radio row with arrow-key support */}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={on}
                    tabIndex={on ? 0 : -1}
                    onClick={() => choose(a.id)}
                    className="flex min-w-0 flex-1 items-center gap-3 text-left"
                  >
                    <AgentMark id={a.id} size={28} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[12.5px] leading-[18px] font-medium text-ink">{a.name}</span>
                      <span className="flex items-center gap-1.5 text-[11.5px] leading-4 text-ink-3">
                        <span
                          className={cx(
                            'status-dot',
                            a.signedIn === true && 'status-dot-on',
                            a.signedIn == null && 'status-dot-ready',
                          )}
                          aria-hidden
                        />
                        {status}
                      </span>
                    </span>
                  </button>
                  {a.signedIn === false && (
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={signing === a.id}
                      onClick={() => {
                        setSigning(a.id)
                        void commands.agentSignIn(a.id).finally(() => setSigning(null))
                      }}
                    >
                      Sign in
                    </Button>
                  )}
                  {on && (
                    <span className="flex shrink-0 items-center gap-1.5 text-[11.5px] font-medium text-accent">
                      <span className="size-1.5 rounded-full bg-accent" aria-hidden />
                      Default
                    </span>
                  )}
                </div>
              )
            })}
          </div>
        </Section>
      ) : (
        <Section>
          <p className="px-3.5 py-3 text-[12.5px] leading-[18px] text-ink-2">
            No coding agents found on PATH. Beryl works with Claude Code, Codex, OpenCode, Pi, Grok Build and
            Antigravity, using your own sign-in. Install one, then open Settings › Agents.
          </p>
        </Section>
      )}
      {missing.length > 0 && (
        <p className="mt-3 px-1 text-[11.5px] leading-4 text-ink-3">
          Also supported: {missing.map((a) => a.name).join(', ')}.
        </p>
      )}
    </>
  )
}

/** Eases its height to fit what it holds, so the card grows and shrinks between steps. */
function AutoHeight({ children }: { children: React.ReactNode }) {
  const inner = useRef<HTMLDivElement>(null)
  const [h, setH] = useState<number | null>(null)
  useLayoutEffect(() => {
    const el = inner.current
    if (!el) return
    const ro = new ResizeObserver(() => setH(el.offsetHeight))
    ro.observe(el)
    setH(el.offsetHeight)
    return () => ro.disconnect()
  }, [])
  return (
    <div className="onboard-height" style={h == null ? undefined : { height: h }}>
      <div ref={inner}>{children}</div>
    </div>
  )
}

export function Onboarding() {
  const onboarded = useSettings((s) => s.settings.onboarded)
  const update = useSettings((s) => s.update)
  const [step, setStep] = useState(0)
  // Which way the last move went, so the new step slides in from that side.
  const [dir, setDir] = useState<1 | -1>(1)
  const open = !onboarded
  const finish = () => update((s) => ({ ...s, onboarded: true }))
  const last = step === STEPS.length - 1
  const go = (to: number) => {
    setDir(to > step ? 1 : -1)
    setStep(to)
  }
  const connectApps = () => {
    finish()
    useUi.getState().openSettings('connect')
  }

  const titles = ['Welcome to Beryl', 'Your coding agents']
  const leads = [
    'A canvas where you and your coding agents design together. Pick how it looks; you can change it any time in Settings.',
    'The agent dock runs these with your own sign-in; Beryl never asks for an API key. Choose the one it starts with.',
  ]

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && finish()}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content
          aria-describedby="onboarding-lead"
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100vh-64px)] w-[min(560px,calc(100vw-64px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-dialog outline-none"
        >
          <AutoHeight>
            <div key={step} className={dir === 1 ? 'onboard-step-next' : 'onboard-step-back'}>
              <header className="px-6 pt-6 pb-4">
                {step === 0 && <img src={mark} alt="" className="mb-4 size-11" draggable={false} />}
                <Dialog.Title className="font-display text-[22px] leading-7 tracking-[-0.4px] text-ink">
                  {titles[step]}
                </Dialog.Title>
                <p id="onboarding-lead" className="mt-1.5 max-w-[52ch] text-[12.5px] leading-[19px] text-ink-2">
                  {leads[step]}
                </p>
              </header>
              <div className="px-6 pb-2">
                {step === 0 && <Look />}
                {step === 1 && (
                  <>
                    <Agents />
                    <div className="mt-3 flex items-center gap-3 rounded-[10px] bg-[var(--hover)] px-3.5 py-2.5">
                      <I.plug size={16} className="shrink-0 text-ink-2" />
                      <p className="min-w-0 flex-1 text-[12px] leading-[17px] text-ink-2">
                        Use Claude Code in a terminal, or Cursor? They can work on the canvas too.
                      </p>
                      <Button size="sm" variant="secondary" onClick={connectApps}>
                        Connect apps
                      </Button>
                    </div>
                  </>
                )}
              </div>
            </div>
          </AutoHeight>
          <footer className="flex items-center gap-2 px-6 pt-3 pb-5">
            <ol className="flex flex-1 items-center gap-1.5" aria-label={`Step ${step + 1} of ${STEPS.length}`}>
              {STEPS.map((s, i) => (
                <li
                  key={s}
                  aria-current={i === step ? 'step' : undefined}
                  className={cx(
                    'h-1.5 rounded-full transition-[width,background-color] motion',
                    i === step ? 'w-5 bg-accent' : 'w-1.5 bg-[var(--text-3)] opacity-45',
                  )}
                >
                  <span className="sr-only">{s}</span>
                </li>
              ))}
            </ol>
            {!last && (
              <Button variant="ghost" size="md" onClick={finish}>
                Skip
              </Button>
            )}
            {step > 0 && (
              <Button variant="secondary" size="md" onClick={() => go(step - 1)}>
                Back
              </Button>
            )}
            <Button
              variant="ink"
              size="md"
              icon={last ? I.check : undefined}
              onClick={() => (last ? finish() : go(step + 1))}
            >
              {last ? 'Start designing' : 'Continue'}
            </Button>
          </footer>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
