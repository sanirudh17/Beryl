// SPDX-License-Identifier: AGPL-3.0-only
/** Mermaid to an editable diagram (D-164): paste the source, get a frame of ordinary layers. */

import * as Dialog from '@radix-ui/react-dialog'
import { useState } from 'react'
import { create } from 'zustand'
import { commands } from '../bindings'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { Button } from '../ui/kit'

export const useDiagramDialog = create<{ open: boolean; set: (open: boolean) => void }>((set) => ({
  open: false,
  set: (open) => set({ open }),
}))

const EXAMPLE = `flowchart TD
  A[Open the app] --> B{Signed in?}
  B -->|yes| C(Home)
  B -->|no| D([Sign in])
  D --> C`

export function DiagramDialog() {
  const open = useDiagramDialog((s) => s.open)
  const [src, setSrc] = useState(EXAMPLE)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const make = async () => {
    const { project, pageId } = useDoc.getState()
    if (!project || !pageId) return
    setBusy(true)
    setError(null)
    try {
      const frame = await commands.diagramCreate(project.id, pageId, src, null)
      useSel.getState().set([frame])
      useDiagramDialog.getState().set(false)
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  return (
    <Dialog.Root open={open} onOpenChange={(o) => useDiagramDialog.getState().set(o)}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/20" />
        <Dialog.Content className="fixed top-1/2 left-1/2 z-[71] w-[520px] -translate-x-1/2 -translate-y-1/2 rounded-[14px] bg-surface p-5 text-ink shadow-[0_0_0_1px_var(--hairline),0_24px_64px_rgb(0_0_0/0.22)]">
          <Dialog.Title className="text-[15px] font-semibold">Diagram from Mermaid</Dialog.Title>
          <Dialog.Description className="mt-1 text-[12.5px] leading-[18px] text-ink-3">
            Flowcharts, sequence, state and journey diagrams become a frame of layers you can edit.
          </Dialog.Description>
          <textarea
            aria-label="Mermaid source"
            value={src}
            spellCheck={false}
            onChange={(e) => setSrc(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) void make()
            }}
            className="mt-4 h-[220px] w-full resize-none rounded-control bg-surface-2 p-3 font-mono text-[12.5px] leading-[19px] shadow-[inset_0_0_0_1px_var(--hairline)] outline-none"
          />
          {error && <p className="mt-2 text-[12px] text-[oklch(0.55_0.19_25)]">{error}</p>}
          <div className="mt-4 flex justify-end gap-2">
            <Dialog.Close asChild>
              <Button size="sm" variant="ghost">
                Cancel
              </Button>
            </Dialog.Close>
            <Button size="sm" variant="accent" disabled={busy || !src.trim()} onClick={() => void make()}>
              Draw diagram
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
