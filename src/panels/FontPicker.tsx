// SPDX-License-Identifier: AGPL-3.0-only
/** The font field: the library's families, each previewed in its own face, plus a written value. */

import * as Popover from '@radix-ui/react-popover'
import { useEffect, useMemo, useState } from 'react'
import { commands } from '../bindings'
import {
  FONTS,
  type Font,
  type FontCategory,
  familiesIn,
  loadInEditor,
  pickerFonts,
  useLibraryFonts,
  useProjectFonts,
} from '../canvas/fonts'
import { I } from '../ui/icons'

const ORDER: FontCategory[] = ['Project', 'Library', 'Sans', 'Display', 'Serif', 'Mono']

export function FontPicker({ value, onCommit }: { value: string | undefined; onCommit: (v: string | null) => void }) {
  const [open, setOpen] = useState(false)
  const [custom, setCustom] = useState('')
  const projectFonts = useProjectFonts((s) => s.fonts)
  const projectId = useProjectFonts((s) => s.projectId)
  const libraryFonts = useLibraryFonts((s) => s.fonts)
  const allFonts = useMemo(() => pickerFonts(projectFonts, libraryFonts, FONTS), [projectFonts, libraryFonts])
  /** A library family is copied into the project first, so the design keeps it (and exports embed it). */
  const choose = async (f: Font) => {
    setOpen(false)
    if (f.category === 'Library' && projectId) {
      try {
        await commands.libraryFontToProject(projectId, f.family)
      } catch {
        // Still applied: the family shows wherever the library has it.
      }
    }
    onCommit(f.stack)
  }
  const current = familiesIn(value ?? '')[0]
  const label = current ?? (value ? value.split(',')[0]?.replace(/["']/g, '').trim() : 'Default (Inter)')

  useEffect(() => {
    if (!open) return
    for (const f of allFonts) void loadInEditor(f.family)
  }, [open, allFonts])
  useEffect(() => {
    if (current) void loadInEditor(current)
  }, [current])

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          aria-label={`Font: ${label}`}
          className="col-span-2 flex h-[30px] w-full min-w-0 items-center gap-2 rounded-control bg-surface-2 pr-1.5 pl-2 text-left shadow-[inset_0_0_0_1px_var(--hairline)] hover:shadow-[inset_0_0_0_1px_var(--border)]"
        >
          <span className="t-secondary shrink-0 text-ink-3">Font</span>
          <span
            className="min-w-0 flex-1 truncate text-[12.5px] text-ink"
            style={{ fontFamily: current ? `"${current}"` : undefined }}
          >
            {label}
          </span>
          <I.chevronDown size={13} className="shrink-0 text-ink-3" />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="left"
          align="start"
          sideOffset={12}
          className="pop island z-50 flex max-h-[min(520px,70vh)] w-[260px] flex-col overflow-hidden p-1.5"
        >
          <div className="min-h-0 flex-1 overflow-auto">
            {ORDER.map((cat) => {
              const items = allFonts.filter((f) => f.category === cat)
              if (items.length === 0) return null
              return (
                <div key={cat} className="pb-1">
                  <div className="t-label px-2 pt-2 pb-1 text-ink-3">{cat}</div>
                  {items.map((f) => {
                    const on = f.family === current
                    return (
                      <button
                        key={`${cat}:${f.family}`}
                        type="button"
                        className={`menu-row flex h-9 w-full items-center gap-2 px-2 text-left ${on ? 'text-ink' : 'text-ink-2'}`}
                        onClick={() => void choose(f)}
                      >
                        <span className="min-w-0 flex-1 truncate text-[15px]" style={{ fontFamily: `"${f.family}"` }}>
                          {f.family}
                        </span>
                        {on && <I.check size={14} className="shrink-0 text-accent" />}
                      </button>
                    )
                  })}
                </div>
              )
            })}
          </div>
          <form
            className="border-t border-hairline p-1.5"
            onSubmit={(e) => {
              e.preventDefault()
              if (custom.trim()) onCommit(custom.trim())
              setCustom('')
              setOpen(false)
            }}
          >
            <input
              value={custom}
              onChange={(e) => setCustom(e.target.value)}
              placeholder="Any font-family value"
              aria-label="Custom font family"
              className="t-body h-8 w-full rounded-control bg-surface-2 px-2 text-[12px] text-ink shadow-[inset_0_0_0_1px_var(--hairline)] outline-none placeholder:text-ink-3 focus:shadow-[inset_0_0_0_1px_var(--selection)]"
            />
          </form>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
