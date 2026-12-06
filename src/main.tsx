// SPDX-License-Identifier: AGPL-3.0-only
import { StrictMode, useEffect } from 'react'
import { createRoot } from 'react-dom/client'
import { commands } from './bindings'
import { Shell } from './shell/Shell'
import { inTauri, useSettings } from './state/settings'
import { applyAppearance } from './ui/theme'
import './ui/base.css'

function App() {
  const settings = useSettings((s) => s.settings)
  const env = useSettings((s) => s.env)
  const loaded = useSettings((s) => s.loaded)

  useEffect(() => {
    applyAppearance(document.documentElement, settings, env)
  }, [settings, env])

  // When following Windows in a browser preview, track the OS theme live.
  useEffect(() => {
    if (inTauri || settings.theme !== 'system') return
    const mq = matchMedia('(prefers-color-scheme: dark)')
    const on = () => applyAppearance(document.documentElement, settings, null)
    mq.addEventListener('change', on)
    return () => mq.removeEventListener('change', on)
  }, [settings])

  // Show the window only after the first themed paint, so launch never flashes.
  useEffect(() => {
    if (!loaded || !inTauri) return
    requestAnimationFrame(() => requestAnimationFrame(() => void commands.uiReady()))
  }, [loaded])

  return loaded ? <Shell /> : null
}

if (!inTauri) document.documentElement.dataset.preview = ''

const rootEl = document.getElementById('root')
if (!rootEl) throw new Error('missing #root')

useSettings
  .getState()
  .init()
  .catch((err: unknown) => console.error('could not load settings', err))
  .finally(() => {
    createRoot(rootEl).render(
      <StrictMode>
        <App />
      </StrictMode>,
    )
  })
