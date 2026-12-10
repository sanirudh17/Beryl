// SPDX-License-Identifier: AGPL-3.0-only
/**
 * An agent at work: a short arc travelling round a faint ring, in the theme's own inks (D-193).
 * It takes an icon's place, like a browser's loading mark over a tab's favicon, so it never
 * changes a width and never reads as a control ("more" dots, a drag grip). No colour, halo or
 * pulse; reduced motion shows the ring still.
 */

import { cx } from './kit'

export function AgentBusy({ label, className }: { label: string; className?: string }) {
  return (
    <span role="img" aria-label={label} title={label} className={cx('agent-busy shrink-0', className)}>
      <svg viewBox="0 0 14 14" width="14" height="14" fill="none" aria-hidden>
        <circle cx="7" cy="7" r="5.25" stroke="currentColor" strokeOpacity="0.18" strokeWidth="1.5" />
        {/* A quarter of the ring (2π × 5.25 ≈ 33): 9 drawn, the rest a gap. */}
        <circle
          className="agent-busy-arc"
          cx="7"
          cy="7"
          r="5.25"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeDasharray="9 24"
        />
      </svg>
    </span>
  )
}
