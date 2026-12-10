// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Working beside other apps: Beryl keeps going while it is minimised or covered (the WebView2
 * flags in `BROWSER_ARGS` stop timer throttling; a held Web Lock stops the page being frozen),
 * can stay on top of other windows, and flashes in the taskbar when an agent finishes while
 * you are elsewhere.
 */
import { getCurrentWindow, UserAttentionType } from '@tauri-apps/api/window'
import { inTauri } from '../state/settings'

/** Holds a Web Lock for the life of the page: a page holding one is never frozen. */
export function keepAlive() {
  void navigator.locks?.request('beryl-keep-alive', () => new Promise<void>(() => {}))
}

let onTop = false

export const isOnTop = () => onTop

/** Keeps Beryl above other windows, or stops. */
export async function toggleOnTop(): Promise<boolean> {
  if (!inTauri) return false
  onTop = !onTop
  await getCurrentWindow().setAlwaysOnTop(onTop)
  return onTop
}

/** A gentle taskbar flash when something finished while Beryl is not the window in front. */
export async function notifyDone() {
  if (!inTauri) return
  const w = getCurrentWindow()
  if (await w.isFocused().catch(() => true)) return
  await w.requestUserAttention(UserAttentionType.Informational).catch(() => {})
}
