// SPDX-License-Identifier: AGPL-3.0-only
/**
 * A person in a room: a circle in their colour with a person icon, centred by layout rather than
 * by glyph metrics (initials sat off-centre in the circle; user report, 2026-12-08).
 */

import { inkOn } from '../ui/color'
import { I } from '../ui/icons'

export function PeerAvatar({ colour, size = 24, className }: { colour: string; size?: number; className?: string }) {
  return (
    <span
      className={`flex shrink-0 items-center justify-center rounded-full ${className ?? ''}`}
      style={{ width: size, height: size, background: colour, color: inkOn(colour) }}
      aria-hidden
    >
      <I.user size={Math.round(size * 0.58)} />
    </span>
  )
}
