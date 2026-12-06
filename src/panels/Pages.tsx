// SPDX-License-Identifier: AGPL-3.0-only
/** The pages panel: the project's pages; click to open, double-click to rename, + to add. */

import { useState } from 'react'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { IconButton } from '../ui/kit'

export function Pages() {
  const pages = useDoc((s) => s.pages)
  const pageId = useDoc((s) => s.pageId)
  const { switchPage, addPage, renamePage } = useDoc.getState()
  const [renaming, setRenaming] = useState<string | null>(null)

  return (
    <div className="px-1.5 pb-1.5">
      <div className="flex h-8 items-center justify-between pr-0.5 pl-2">
        <span className="t-label text-ink-3">
          {pages.length} {pages.length === 1 ? 'page' : 'pages'}
        </span>
        <IconButton icon={I.plus} label="Add page" className="size-7" onClick={() => void addPage()} />
      </div>
      {pages.map((p) => {
        const current = p.id === pageId
        return renaming === p.id ? (
          <input
            key={p.id}
            // biome-ignore lint/a11y/noAutofocus: rename starts from a double-click on this row
            autoFocus
            defaultValue={p.name}
            aria-label="Page name"
            className="t-body h-8 w-full rounded-row bg-surface px-2 text-ink shadow-[inset_0_0_0_1px_var(--selection)] outline-none"
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur()
              if (e.key === 'Escape') setRenaming(null)
            }}
            onBlur={(e) => {
              void renamePage(p.id, e.currentTarget.value)
              setRenaming(null)
            }}
          />
        ) : (
          <button
            key={p.id}
            type="button"
            aria-current={current ? 'page' : undefined}
            className={`flex h-8 w-full items-center gap-2.5 rounded-row px-2 text-left text-[13px] ${
              current ? 'bg-accent-subtle font-medium text-ink' : 'text-ink-2 hover:bg-surface-2 hover:text-ink'
            }`}
            onClick={() => {
              useSel.getState().set([])
              void switchPage(p.id)
            }}
            onDoubleClick={() => setRenaming(p.id)}
          >
            <I.page size={15} className={current ? 'text-accent' : 'text-ink-3'} />
            <span className="flex-1 truncate">{p.name}</span>
          </button>
        )
      })}
    </div>
  )
}
