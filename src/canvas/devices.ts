// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The device around a frame (D-280): a frame linked to one is drawn inside its body, live, on the
 * canvas and in exported pictures. The design itself does not change: the body is not a layer.
 * `src-tauri/src/devices.rs` draws the same shapes from the same numbers (`devices.json`).
 */

import type { NodeData } from '../doc/types'
import list from './devices.json'

export type DeviceId = keyof typeof list
export interface Device {
  id: DeviceId
  name: string
  /** All in frame px, for this frame's size. */
  bezel: number
  radius: number
  hole: { x: number; y: number; w: number; h: number } | null
  bar: number
}

export const DEVICES = (Object.keys(list) as DeviceId[]).map((id) => ({ id, name: list[id].name }))

export const deviceId = (n: NodeData | undefined): DeviceId | null => {
  const v = n?.link?.find(([k]) => k === 'device')?.[1]
  return v && v in list ? (v as DeviceId) : null
}

/** The device's shapes for a frame of this size; turned on its side when the frame is wide. */
export function deviceFor(id: DeviceId, w: number, h: number): Device {
  const d = list[id]
  const k = Math.min(w, h) / d.screen
  const wide = w > h
  const hole = d.hole && { w: d.hole.w * k, h: d.hole.h * k, top: d.hole.top * k }
  return {
    id,
    name: d.name,
    bezel: d.bezel * k,
    radius: d.radius * k,
    bar: d.bar * k,
    hole: hole
      ? wide
        ? { x: hole.top, y: (h - hole.w) / 2, w: hole.h, h: hole.w }
        : { x: (w - hole.w) / 2, y: hole.top, w: hole.w, h: hole.h }
      : null,
  }
}

/** What a frame of this size most likely is. */
export const likelyDevice = (w: number, h: number): DeviceId => {
  const short = Math.min(w, h)
  if (short >= 600) return 'tablet'
  return short === 412 || short === 360 ? 'android' : 'iphone'
}
