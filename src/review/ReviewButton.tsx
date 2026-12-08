// SPDX-License-Identifier: AGPL-3.0-only
/** The action row's Review button (D-166): opens the review panel, with the open count. */

import { useEffect } from 'react'
import { useDoc } from '../doc/store'
import { I } from '../ui/icons'
import { Button, Tip } from '../ui/kit'
import { hookReviewTurns } from './send'
import { listenReview, useReview } from './store'

export function ReviewButton() {
  const project = useDoc((s) => s.project?.id)
  const open = useReview((s) => s.comments.filter((c) => c.status !== 'resolved').length)
  const panel = useReview((s) => s.panel)
  useEffect(() => {
    hookReviewTurns()
    void listenReview()
  }, [])
  useEffect(() => {
    if (project) void useReview.getState().load(project)
  }, [project])
  return (
    <Tip label="Review (comments and annotations)">
      <Button
        variant="ghost"
        size="sm"
        icon={I.comment}
        aria-label="Review"
        aria-pressed={panel}
        onClick={() => useReview.getState().set({ panel: !panel })}
      >
        {open > 0 ? String(open) : undefined}
      </Button>
    </Tip>
  )
}
