// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The line at the top of the canvas about drafts (D-247). On a draft's page: what it is a draft of
 * and by whom, with Compare, Discard and Apply. On a page with a draft waiting: who made it, with
 * Compare. Nothing at all otherwise.
 */

import { useEffect, useState } from 'react'
import { useDoc } from '../doc/store'
import { followLiveFiles } from '../panels/LiveFiles'
import { Button } from '../ui/kit'
import { applyOrCompare, discardDraft, draftAuthor, listenDrafts, useDrafts } from './store'

export function DraftBar() {
  const project = useDoc((s) => s.project?.id ?? null)
  const pageId = useDoc((s) => s.pageId)
  const pages = useDoc((s) => s.pages)
  const { drafts, compare } = useDrafts()
  const [sure, setSure] = useState(false)
  useEffect(() => void listenDrafts(), [])
  useEffect(() => void followLiveFiles(), [])
  // biome-ignore lint/correctness/useExhaustiveDependencies: another page starts over
  useEffect(() => setSure(false), [pageId])
  if (!project || !pageId) return null
  const own = drafts.find((d) => d.page === pageId)
  const waiting = own ? [] : drafts.filter((d) => d.of === pageId)
  const d = own ?? waiting[waiting.length - 1]
  if (!d) return null
  const name = pages.find((p) => p.id === d.of)?.name ?? 'the page'
  return (
    <section
      aria-label="Draft"
      data-draft-bar={own ? 'draft' : 'page'}
      title={d.note ?? undefined}
      className="island pointer-events-auto mx-auto flex h-9 max-w-full items-center gap-1 pr-1 pl-3.5 text-[12px]"
    >
      <span className="min-w-0 truncate text-ink">{own ? `Draft of ${name}` : `Draft by ${draftAuthor(d)}`}</span>
      {own && <span className="shrink-0 pl-1 text-ink-3">{draftAuthor(d)}</span>}
      {waiting.length > 1 && <span className="shrink-0 pl-1 text-ink-3">+{waiting.length - 1}</span>}
      <span className="w-2" />
      {own && sure ? (
        <>
          <Button size="sm" variant="ghost" onClick={() => setSure(false)}>
            Keep
          </Button>
          <Button size="sm" variant="ghost" className="text-danger" onClick={() => void discardDraft(project, d)}>
            Discard draft
          </Button>
        </>
      ) : (
        <>
          {own && (
            <Button size="sm" variant="ghost" onClick={() => setSure(true)}>
              Discard
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => compare(d.id)}>
            Compare
          </Button>
          {own && (
            <Button size="sm" variant="accent" onClick={() => void applyOrCompare(project, d)}>
              Apply
            </Button>
          )}
        </>
      )}
    </section>
  )
}
