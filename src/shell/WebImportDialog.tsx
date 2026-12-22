// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Import → Web page (step 13, D-174). The user types an address and a width; Beryl opens the
 * page in a hidden window, reads what it renders into editable layers (computed styles inlined,
 * images copied) and places it as a new frame. The dialog says what happens before it happens,
 * and pressing Import is the consent. Needs online features on (Settings).
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useState } from 'react'
import { create } from 'zustand'
import { commands } from '../bindings'
import { placeWebpage } from '../canvas/importing'
import { useDoc } from '../doc/store'
import { inTauri, useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I } from '../ui/icons'
import { Button, Segmented } from '../ui/kit'

export const useWebImport = create<{ open: boolean; show: () => void; close: () => void }>((set) => ({
  open: false,
  show: () => set({ open: true }),
  close: () => set({ open: false }),
}))

type Width = '1440' | '768' | '390'
const WIDTHS: { value: Width; label: string }[] = [
  { value: '1440', label: 'Desktop' },
  { value: '768', label: 'Tablet' },
  { value: '390', label: 'Phone' },
]

/** A typed address as a URL, adding https:// when it is left out; null when it is not one. */
export function webAddress(text: string): URL | null {
  const t = text.trim()
  if (!t || /\s/.test(t)) return null
  try {
    const u = new URL(/^https?:\/\//i.test(t) ? t : `https://${t}`)
    return u.hostname.includes('.') || u.hostname === 'localhost' ? u : null
  } catch {
    return null
  }
}

/** Pages behind a sign-in, or as you see them now: the Chrome extension copies those (D-253). */
function Extension() {
  const [folder, setFolder] = useState<string | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  if (!folder)
    return (
      <p className="t-secondary text-ink-3">
        Behind a sign-in?{' '}
        <button
          type="button"
          className="text-ink-2 underline underline-offset-2 hover:text-ink"
          onClick={() => void commands.extensionFolder().then(setFolder, (e) => setFailed(String(e)))}
        >
          Copy it from Chrome instead
        </button>
        {failed && <span className="block text-danger">{failed}</span>}
      </p>
    )
  return (
    <ol className="t-secondary list-decimal space-y-1 pl-4 text-ink-2" data-extension-steps>
      <li>
        In Chrome, open <span className="font-mono text-ink">chrome://extensions</span> and turn on Developer mode.
      </li>
      <li>Drag the folder that just opened onto that page.</li>
      <li>On any page, press the Beryl button, then Copy page. Paste here with Ctrl V.</li>
    </ol>
  )
}

export function WebImportDialog() {
  const { open, close } = useWebImport()
  const online = useSettings((s) => s.settings.onlineAssets)
  const [text, setText] = useState('')
  const [width, setWidth] = useState<Width>('1440')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const url = webAddress(text)

  const run = async () => {
    const project = useDoc.getState().project?.id
    if (!project || !url || busy) return
    setBusy(true)
    setError(null)
    try {
      const w = await commands.importWebpage(project, url.href, Number(width))
      await placeWebpage(w)
      const extra = [
        w.images ? `${w.images} ${w.images === 1 ? 'image' : 'images'}` : '',
        w.colorsAsTokens ? `${w.colorsAsTokens} colours as tokens` : '',
      ].filter(Boolean)
      useDoc.getState().say(`Imported ${w.title || url.host}${extra.length ? ` · ${extra.join(' · ')}` : ''}`)
      setText('')
      close()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(o) => {
        if (o || busy) return
        setError(null)
        close()
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.32)]" />
        <Dialog.Content
          data-web-import
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 w-[min(460px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-dialog text-ink outline-none"
          onOpenAutoFocus={(e) => {
            e.preventDefault()
            ;(e.currentTarget as HTMLElement).querySelector<HTMLInputElement>('input')?.focus()
          }}
        >
          <div className="flex items-center justify-between gap-3 px-5 pt-4 pb-1">
            <Dialog.Title className="t-dialog-title">Import a web page</Dialog.Title>
            <Dialog.Close asChild>
              <Button variant="ghost" size="sm" icon={I.close} aria-label="Close" disabled={busy} />
            </Dialog.Close>
          </div>
          <Dialog.Description className="t-secondary px-5 text-ink-3">
            Beryl opens the page in a hidden window and copies what it shows into a new frame: layout, text, colours and
            images. Scripts, hover states and <span className="font-mono">::before</span> content stay behind.
          </Dialog.Description>

          <form
            className="space-y-3 px-5 pt-4"
            onSubmit={(e) => {
              e.preventDefault()
              void run()
            }}
          >
            <label className="flex h-9 items-center gap-2 rounded-control bg-surface-2 px-2.5 shadow-[inset_0_0_0_1px_var(--hairline)] focus-within:shadow-[inset_0_0_0_1px_var(--selection)]">
              <I.web size={15} className="shrink-0 text-ink-3" />
              <input
                aria-label="Address"
                value={text}
                disabled={busy}
                placeholder="example.com/pricing"
                spellCheck={false}
                autoComplete="off"
                onChange={(e) => {
                  setText(e.currentTarget.value)
                  setError(null)
                }}
                className="t-body h-full min-w-0 flex-1 bg-transparent text-ink outline-none placeholder:text-ink-3"
              />
            </label>
            <div className="flex items-center gap-3">
              <span className="t-label w-14 shrink-0 text-ink-2">Width</span>
              <Segmented<Width> label="Width" size="sm" value={width} onChange={setWidth} options={WIDTHS} />
              <span className="t-secondary font-mono text-ink-3 tabular-nums">{width} px</span>
            </div>
            {!online && (
              <p className="t-secondary text-ink-2" role="status">
                Online features are off.{' '}
                <button
                  type="button"
                  className="text-accent underline-offset-2 hover:underline"
                  onClick={() => {
                    close()
                    useUi.getState().openSettings('agents')
                  }}
                >
                  Turn them on in Settings
                </button>
              </p>
            )}
            <Extension />
            {error && (
              <p className="t-secondary text-danger" role="alert">
                {error}
              </p>
            )}
            {/* Enter submits; the buttons live in the footer below. */}
            <button type="submit" hidden aria-hidden tabIndex={-1} />
          </form>

          <div className="mt-5 flex items-center gap-3 border-t border-[var(--hairline)] px-5 py-3">
            <p className="t-secondary min-w-0 flex-1 truncate text-ink-3" aria-live="polite">
              {busy ? (
                <span className="flex items-center gap-2 text-ink-2">
                  <I.spinner size={13} className="animate-spin" />
                  Reading {url?.host}…
                </span>
              ) : !inTauri ? (
                'Import needs the desktop app'
              ) : url ? (
                url.host
              ) : (
                ''
              )}
            </p>
            <Dialog.Close asChild>
              <Button size="sm" variant="ghost" disabled={busy}>
                Cancel
              </Button>
            </Dialog.Close>
            <Button size="sm" variant="ink" disabled={!url || busy || !online || !inTauri} onClick={() => void run()}>
              Import page
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
