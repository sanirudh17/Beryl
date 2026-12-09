// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The Code tab (D-168): the selected layer as Tailwind JSX, JSX or HTML, made in Rust (the same
 * code agents get from `get_code`), with a copy button; and the linked repo (D-167) below.
 */

import { useEffect, useState } from 'react'
import { commands } from '../bindings'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, Segmented } from '../ui/kit'
import { RepoSection } from './Repo'

type Format = 'tailwind' | 'jsx' | 'html'

export function CodePanel() {
  const id = useSel((s) => (s.ids.length === 1 ? s.ids[0] : null))
  const project = useDoc((s) => s.project?.id)
  const pageId = useDoc((s) => s.pageId)
  // The code follows edits to the document.
  const nodes = useDoc((s) => s.nodes)
  const [format, setFormat] = useState<Format>('tailwind')
  const [code, setCode] = useState<string>('')
  const [error, setError] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    setCopied(false)
    if (!id || !project || !pageId || !inTauri || !nodes.has(id)) {
      setCode('')
      return
    }
    let gone = false
    const t = setTimeout(() => {
      commands.codeOf(project, pageId, id, format).then(
        (c) => {
          if (!gone) {
            setCode(c)
            setError(null)
          }
        },
        (e) => !gone && setError(String(e)),
      )
    }, 120)
    return () => {
      gone = true
      clearTimeout(t)
    }
  }, [id, project, pageId, format, nodes])

  return (
    <div className="flex min-h-full flex-col divide-y divide-[var(--hairline)]">
      <section className="px-4 py-4">
        <div className="mb-3 flex h-6 items-center justify-between gap-2">
          <h3 className="t-label font-medium text-ink-2">Copy as code</h3>
          {id && inTauri && (
            <Button
              size="sm"
              variant="ghost"
              icon={copied ? I.check : I.copy}
              disabled={!code}
              onClick={() =>
                void navigator.clipboard.writeText(code).then(
                  () => setCopied(true),
                  () => setError('The clipboard refused the copy.'),
                )
              }
            >
              {copied ? 'Copied' : 'Copy'}
            </Button>
          )}
        </div>
        {!id ? (
          <p className="t-secondary leading-[18px] text-ink-2">
            Select a layer to copy it as Tailwind, React, or HTML.
          </p>
        ) : !inTauri ? (
          <p className="t-secondary leading-[18px] text-ink-2">Code export runs in the desktop app.</p>
        ) : (
          <div className="space-y-3" data-code-panel>
            <Segmented
              label="Format"
              size="sm"
              stretch
              value={format}
              options={[
                { value: 'tailwind', label: 'Tailwind' },
                { value: 'jsx', label: 'JSX' },
                { value: 'html', label: 'HTML' },
              ]}
              onChange={setFormat}
            />
            {/* Long lines scroll sideways: a focusable region, so the keyboard can scroll it too. */}
            <section
              // biome-ignore lint/a11y/noNoninteractiveTabindex: a scrollable region must take focus
              tabIndex={0}
              aria-label="Generated code"
              className="max-h-[280px] overflow-auto rounded-[9px] bg-surface-2 shadow-[inset_0_0_0_1px_var(--hairline)] outline-none focus-visible:shadow-[inset_0_0_0_1px_var(--selection)]"
            >
              <pre data-code className="w-max p-3 font-mono text-[11px] leading-[17px] whitespace-pre text-ink">
                {error ?? code}
              </pre>
            </section>
          </div>
        )}
      </section>
      <RepoSection />
    </div>
  )
}
