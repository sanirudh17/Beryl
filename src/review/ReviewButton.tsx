// SPDX-License-Identifier: AGPL-3.0-only
/** The action row's Review button (D-166): opens the review panel; a dot says comments are open. */

import { useEffect } from 'react'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { Button, Tip } from '../ui/kit'
import { hookOutsideReplies, hookReviewTurns } from './send'
import { listenReview, useReview } from './store'

export function ReviewButton() {
  const project = useDoc((s) => s.project?.id)
  const open = useReview((s) => s.comments.filter((c) => c.status !== 'resolved').length)
  const panel = useReview((s) => s.panel)
  useEffect(() => {
    hookReviewTurns()
    const off = hookOutsideReplies()
    void listenReview()
    return off
  }, [])
  useEffect(() => {
    if (project) void useReview.getState().load(project)
  }, [project])
  return (
    <Tip label={open ? `Review · ${open} open` : 'Review'}>
      {/* An accent dot, not a number, says comments wait: the bar stays a row of icons. */}
      <span className="relative inline-flex">
        <Button
          variant="ghost"
          size="sm"
          icon={I.comment}
          aria-label="Review"
          aria-description={open ? `${open} open` : undefined}
          aria-pressed={panel}
          className="aria-pressed:bg-[var(--press)] aria-pressed:text-ink"
          onClick={() => useReview.getState().set({ panel: !panel })}
        />
        {open > 0 && (
          <span
            aria-hidden
            data-review-dot
            className="pointer-events-none absolute top-[5px] right-[5px] size-[7px] rounded-full bg-accent shadow-[0_0_0_2px_var(--island-bg,var(--surface))]"
          />
        )}
      </span>
    </Tip>
  )
}
