// SPDX-License-Identifier: AGPL-3.0-only

import { StrictMode, useEffect, useRef, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { applyActivity, board, refreshBoard, usePresence } from './agents/presence'
import { buildContext, designLines, useAgentSession } from './agents/session'
import { useRunner } from './agents/taskRunner'
import { commands } from './bindings'
import { useMeasure } from './canvas/measure'
import { useSel } from './canvas/selection'
import { useCollab } from './collab/store'
import { componentsApi } from './design/components'
import { memoryApi, useMemory } from './design/memory'
import { designApi, previewDials, useDesign } from './design/system'
import { tasteApi } from './design/taste'
import { useDoc } from './doc/store'
import { previewDrafts } from './drafts/preview'
import { useDrafts } from './drafts/store'
import { useReview } from './review/store'
import { keepAlive } from './shell/background'
import { useImportReport } from './shell/importReportStore'
import { framesPainted, launched } from './shell/launch'
import { Shell } from './shell/Shell'
import { installKeys, useKeys } from './state/keys'
import { inTauri, lastSave, useSettings } from './state/settings'
import { useUi } from './state/ui'
import { useWorkspace } from './state/workspace'
import { applyAppearance, effectiveMaterial } from './ui/theme'
import './ui/base.css'
import { useAgents } from './agents/bridge'

if (inTauri) keepAlive()
// Before any other key handler, so a changed shortcut reaches them all.
installKeys()
// Until the window has shown and settled, nothing animates in (base.css).
document.documentElement.setAttribute('data-launching', '')

function App() {
  const settings = useSettings((s) => s.settings)
  const env = useSettings((s) => s.env)
  const loaded = useSettings((s) => s.loaded)

  useEffect(() => {
    const root = document.documentElement
    // Turning Glass on: keep the solid page until Windows has drawn Acrylic behind it, or the
    // window shows clear for a moment. Everything else applies at once.
    if (
      inTauri &&
      root.dataset.material &&
      root.dataset.material !== 'glass' &&
      effectiveMaterial(settings, env) === 'glass'
    ) {
      let live = true
      void lastSave.then(() =>
        setTimeout(() => {
          if (live) applyAppearance(root, settings, env)
        }, 90),
      )
      return () => {
        live = false
      }
    }
    applyAppearance(root, settings, env)
  }, [settings, env])

  // When following Windows in a browser preview, track the OS theme live.
  useEffect(() => {
    if (inTauri || settings.theme !== 'system') return
    const mq = matchMedia('(prefers-color-scheme: dark)')
    const on = () => applyAppearance(document.documentElement, settings, null)
    mq.addEventListener('change', on)
    return () => mq.removeEventListener('change', on)
  }, [settings])

  // Show the window once, when the app is whole (shell/launch.ts, after Ember): settings
  // applied, tabs restored, the frames on screen painted. Never a white window or a half-built one.
  const restored = useWorkspace((s) => s.restored)
  // A launch that never completes (a broken project folder) still shows the window.
  const [late, setLate] = useState(false)
  useEffect(() => {
    if (!loaded) return
    const t = setTimeout(() => setLate(true), 4000)
    return () => clearTimeout(t)
  }, [loaded])
  const shown = useRef(false)
  useEffect(() => {
    if (!loaded || !(restored || late) || shown.current) return
    let live = true
    void framesPainted(1500).then(() =>
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (!live || shown.current) return
          shown.current = true
          launched()
          if (inTauri) void commands.uiReady()
          // Entrance motion stays off until the window has settled on screen.
          setTimeout(() => document.documentElement.removeAttribute('data-launching'), 800)
        }),
      ),
    )
    return () => {
      live = false
    }
  }, [loaded, restored, late])

  return loaded ? <Shell /> : null
}

// Scrollbars show while an area scrolls or is hovered, and fade 3 s after it stops (base.css).
const scrollTimers = new WeakMap<Element, number>()
const showScrollbar = (el: Element, ms = 3000) => {
  el.setAttribute('data-scrolling', '')
  clearTimeout(scrollTimers.get(el))
  scrollTimers.set(
    el,
    window.setTimeout(() => el.removeAttribute('data-scrolling'), ms),
  )
}
document.addEventListener(
  'scroll',
  (e) => {
    const t = e.target
    showScrollbar(t instanceof Element ? t : document.documentElement)
  },
  true,
)
document.addEventListener(
  'pointerover',
  (e) => {
    let el = e.target instanceof Element ? e.target : null
    while (el && el !== document.body) {
      if (el.scrollHeight > el.clientHeight + 1 || el.scrollWidth > el.clientWidth + 1) {
        const o = getComputedStyle(el).overflowY
        if (o === 'auto' || o === 'scroll') return showScrollbar(el, 1200)
      }
      el = el.parentElement
    }
  },
  { passive: true },
)

// Show focus rings only after keyboard navigation (see base.css).
const NAV_KEYS = new Set([
  'Tab',
  'ArrowUp',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
  'Home',
  'End',
  'PageUp',
  'PageDown',
])
window.addEventListener('pointerdown', () => (document.documentElement.dataset.input = 'pointer'), true)
window.addEventListener(
  'keydown',
  (e) => {
    // Only keys that move focus count: a shortcut (Ctrl K, a screenshot hotkey) or typing must not
    // light a ring on whatever was last clicked.
    if (NAV_KEYS.has(e.key) && !e.ctrlKey && !e.altKey && !e.metaKey)
      document.documentElement.dataset.input = 'keyboard'
  },
  true,
)

if (!inTauri) {
  document.documentElement.dataset.preview = ''
  // Tests drive the preview's document directly (perf and stream simulations); never in the app.
  ;(window as unknown as { __beryl: unknown }).__beryl = {
    useAgents,
    useDoc,
    useWorkspace,
    useSettings,
    useAgentSession,
    usePresence,
    applyActivity,
    board,
    refreshBoard,
    useRunner,
    useCollab,
    useUi,
    useDesign,
    designApi,
    previewDials,
    useReview,
    useDrafts,
    previewDrafts,
    useSel,
    useMeasure,
    useMemory,
    memoryApi,
    designLines,
    buildContext,
    componentsApi,
    tasteApi,
    useImportReport,
    useKeys,
  }
}

const rootEl = document.getElementById('root')
if (!rootEl) throw new Error('missing #root')

useSettings
  .getState()
  .init()
  .catch((err: unknown) => console.error('could not load settings', err))
  .finally(() => {
    // One root for the life of the page: a hot reload of this file renders into it again instead of
    // mounting a second tree over the first (and leaking the old one).
    const holder = rootEl as HTMLElement & { berylRoot?: Root }
    holder.berylRoot ??= createRoot(rootEl)
    holder.berylRoot.render(
      <StrictMode>
        <App />
      </StrictMode>,
    )
  })
