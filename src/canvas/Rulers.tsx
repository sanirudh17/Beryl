// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Rulers along the top and left of the free canvas area (between the islands), in world units.
 * The selection's extent is shaded on both. Toggle with Shift+R.
 */

import { useShallow } from 'zustand/react/shallow'
import { useDoc } from '../doc/store'
import { useUi } from '../state/ui'
import { rulerStep, union } from './geometry'
import { useLive } from './live'
import { useMeasure } from './measure'
import { useSel, worldRect } from './selection'

const T = 20

export function Rulers({
  left,
  right,
  top,
  width,
  height,
}: {
  left: number
  right: number
  top: number
  width: number
  height: number
}) {
  const { zoom, panX, panY } = useUi(useShallow((s) => ({ zoom: s.zoom, panX: s.panX, panY: s.panY })))
  useMeasure((s) => s.v)
  useDoc((s) => s.version)
  const ids = useSel((s) => s.ids)
  const boxes = useLive((s) => s.boxes)
  const sel = union(ids.map((id) => boxes.get(id) ?? worldRect(id)).filter((r) => !!r) as never[])

  const step = rulerStep(zoom)
  const hLen = Math.max(0, width - left - right)
  const vLen = Math.max(0, height - top)
  const ticks = (from: number, to: number) => {
    const out: number[] = []
    for (let v = Math.floor(from / step) * step; v <= to; v += step) out.push(v)
    return out
  }
  // World range visible on each ruler.
  const xs = ticks((left + T - panX) / zoom, (width - right - panX) / zoom)
  const ys = ticks((top + T - panY) / zoom, (height - panY) / zoom)

  return (
    <div className="pointer-events-none absolute inset-0" aria-hidden>
      <div className="ruler absolute" style={{ left: left + T, top, width: Math.max(0, hLen - T), height: T }}>
        {sel && (
          <div
            className="ruler-span absolute top-0 bottom-0"
            style={{ left: panX + sel.x * zoom - left - T, width: sel.w * zoom }}
          />
        )}
        {xs.map((v) => (
          <span key={v} className="ruler-tick absolute top-0 bottom-0" style={{ left: panX + v * zoom - left - T }}>
            <span className="ruler-num">{v}</span>
          </span>
        ))}
      </div>
      <div className="ruler ruler-v absolute" style={{ left, top: top + T, width: T, height: Math.max(0, vLen - T) }}>
        {sel && (
          <div
            className="ruler-span absolute right-0 left-0"
            style={{ top: panY + sel.y * zoom - top - T, height: sel.h * zoom }}
          />
        )}
        {ys.map((v) => (
          <span key={v} className="ruler-tick-v absolute right-0 left-0" style={{ top: panY + v * zoom - top - T }}>
            <span className="ruler-num-v">{v}</span>
          </span>
        ))}
      </div>
      <div className="ruler ruler-corner absolute" style={{ left, top, width: T, height: T }} />
    </div>
  )
}
