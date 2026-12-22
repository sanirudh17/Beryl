// SPDX-License-Identifier: AGPL-3.0-only
/** The pages panel: the project's pages; click to open, double-click to rename, + to add, the
 * bin on a row to delete (after a confirm in the row; the last page stays). */

import { useState } from 'react'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { draftAuthor, useDrafts } from '../drafts/store'
import { I } from '../ui/icons'
import { IconButton } from '../ui/kit'

export function Pages() {
  const pages = useDoc((s) => s.pages)
  const pageId = useDoc((s) => s.pageId)
  const drafts = useDrafts((s) => s.drafts)
  const { switchPage, addPage, renamePage, deletePage } = useDoc.getState()
  const [renaming, setRenaming] = useState<string | null>(null)
  const [deleting, setDeleting] = useState<string | null>(null)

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
        const draft = drafts.find((d) => d.page === p.id)
        if (deleting === p.id) {
          return (
            <div
              key={p.id}
              role="alertdialog"
              aria-label={`Delete ${p.name}?`}
              className="flex h-8 w-full items-center gap-1.5 rounded-row bg-surface-2 pr-1 pl-2 text-[13px]"
            >
              <span className="min-w-0 flex-1 truncate text-ink-2">Delete “{p.name}”?</span>
              <button
                type="button"
                // biome-ignore lint/a11y/noAutofocus: the confirm takes focus so Enter deletes and Escape keeps
                autoFocus
                className="h-6 rounded-control bg-danger px-2 font-medium text-[12px] text-white"
                onClick={() => {
                  setDeleting(null)
                  void deletePage(p.id)
                }}
                onKeyDown={(e) => e.key === 'Escape' && setDeleting(null)}
              >
                Delete
              </button>
              <button
                type="button"
                className="h-6 rounded-control px-2 text-[12px] text-ink-2 hover:bg-surface-3"
                onClick={() => setDeleting(null)}
              >
                Cancel
              </button>
            </div>
          )
        }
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
          <div key={p.id} className="group relative">
            <button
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
              <span className={draft ? 'min-w-0 truncate' : 'flex-1 truncate pr-6'}>{p.name}</span>
              {draft && (
                <span
                  data-draft-tag
                  title={`Draft by ${draftAuthor(draft)}`}
                  className="mr-auto shrink-0 rounded-[5px] px-1.5 text-[11px] leading-[17px] font-normal text-ink-3 shadow-[inset_0_0_0_1px_var(--hairline)]"
                >
                  Draft
                </span>
              )}
            </button>
            {pages.length > 1 && (
              <IconButton
                icon={I.trash}
                label={`Delete ${p.name}`}
                className="absolute top-1 right-1 size-6 opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
                onClick={() => setDeleting(p.id)}
              />
            )}
          </div>
        )
      })}
    </div>
  )
}
