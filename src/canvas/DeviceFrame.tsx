// SPDX-License-Identifier: AGPL-3.0-only
/** The device body behind a frame and its camera cut-out in front (D-280). See `devices.ts`. */

import { memo } from 'react'
import { frameBox, useDoc } from '../doc/store'
import { useUi } from '../state/ui'
import { inView } from './budget'
import { viewport } from './commands'
import { deviceFor, deviceId } from './devices'
import { useLive } from './live'

export const DeviceFrame = memo(function DeviceFrame({ id, part }: { id: string; part: 'body' | 'front' }) {
  const on = useDoc((s) => {
    const n = s.nodes.get(id)
    return !n?.hidden && !!deviceId(n)
  })
  return on ? <Active id={id} part={part} /> : null
})

function Active({ id, part }: { id: string; part: 'body' | 'front' }) {
  const node = useDoc((s) => s.nodes.get(id))
  const live = useLive((s) => s.boxes.get(id))
  const box = live ?? frameBox(node)
  // Off screen it paints nothing, like the frame it holds (D-256).
  const seen = useUi((s) => inView(box, s, viewport))
  const which = deviceId(node)
  if (!which || !seen) return null
  const d = deviceFor(which, box.w, box.h)
  const at = (x: number, y: number) => ({
    left: 0,
    top: 0,
    transform: `translate3d(${box.x + x}px, ${box.y + y}px, 0)`,
  })
  if (part === 'body')
    return (
      <div
        className="device-body pointer-events-none absolute"
        data-device={which}
        style={{
          ...at(-d.bezel, -d.bezel),
          width: box.w + d.bezel * 2,
          height: box.h + d.bezel * 2,
          borderRadius: d.radius + d.bezel,
        }}
      />
    )
  if (!d.hole) return null
  return (
    <div
      className="device-hole pointer-events-none absolute"
      style={{
        ...at(d.hole.x, d.hole.y),
        width: d.hole.w,
        height: d.hole.h,
        borderRadius: Math.min(d.hole.w, d.hole.h),
      }}
    />
  )
}
