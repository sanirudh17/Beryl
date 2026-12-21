// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Frame presets (0.4.0): the sizes a screen is usually made for, by device. The frame tool lists
 * them in the inspector, the Frame section resizes to one, and agents name one in
 * `create_frame(preset)`; the Rust list in `mcp/tools.rs` (FRAME_PRESETS) holds the same ids and
 * sizes, and a test keeps the two in step.
 */

export interface FramePreset {
  id: string
  name: string
  w: number
  h: number
}

export interface PresetGroup {
  label: string
  presets: FramePreset[]
}

export const PRESET_GROUPS: PresetGroup[] = [
  {
    label: 'Desktop',
    presets: [
      { id: 'desktop', name: 'Desktop', w: 1440, h: 1024 },
      { id: 'desktop-hd', name: 'Desktop HD', w: 1920, h: 1080 },
      { id: 'macbook-air', name: 'MacBook Air', w: 1280, h: 832 },
      { id: 'macbook-pro-14', name: 'MacBook Pro 14″', w: 1512, h: 982 },
      { id: 'surface-laptop', name: 'Surface Laptop', w: 1440, h: 960 },
    ],
  },
  {
    label: 'Phone',
    presets: [
      { id: 'iphone-16', name: 'iPhone 16', w: 393, h: 852 },
      { id: 'iphone-16-pro-max', name: 'iPhone 16 Pro Max', w: 440, h: 956 },
      { id: 'iphone-se', name: 'iPhone SE', w: 375, h: 667 },
      { id: 'android', name: 'Android', w: 360, h: 800 },
      { id: 'pixel-9', name: 'Pixel 9', w: 412, h: 923 },
    ],
  },
  {
    label: 'Tablet',
    presets: [
      { id: 'ipad-mini', name: 'iPad mini', w: 744, h: 1133 },
      { id: 'ipad-pro-11', name: 'iPad Pro 11″', w: 834, h: 1194 },
      { id: 'ipad-pro-13', name: 'iPad Pro 13″', w: 1032, h: 1376 },
      { id: 'surface-pro', name: 'Surface Pro', w: 1440, h: 960 },
    ],
  },
  {
    label: 'Watch',
    presets: [
      { id: 'apple-watch-46', name: 'Apple Watch 46mm', w: 208, h: 248 },
      { id: 'apple-watch-42', name: 'Apple Watch 42mm', w: 187, h: 223 },
    ],
  },
  {
    label: 'Social and print',
    presets: [
      { id: 'og-image', name: 'Open Graph', w: 1200, h: 630 },
      { id: 'instagram-post', name: 'Instagram post', w: 1080, h: 1350 },
      { id: 'story', name: 'Story', w: 1080, h: 1920 },
      { id: 'x-post', name: 'X post', w: 1600, h: 900 },
      { id: 'slide-16-9', name: 'Slide 16:9', w: 1920, h: 1080 },
      { id: 'a4', name: 'A4', w: 595, h: 842 },
    ],
  },
]

export const PRESETS: FramePreset[] = PRESET_GROUPS.flatMap((g) => g.presets)

/** The preset a size matches, either way round; `turned` when it is the landscape of a portrait one. */
export function matchPreset(w: number, h: number): { preset: FramePreset; turned: boolean } | null {
  const rw = Math.round(w)
  const rh = Math.round(h)
  for (const p of PRESETS) if (p.w === rw && p.h === rh) return { preset: p, turned: false }
  for (const p of PRESETS) if (p.w === rh && p.h === rw && p.w !== p.h) return { preset: p, turned: true }
  return null
}

/** "393 × 852". */
export const sizeLabel = (w: number, h: number) => `${Math.round(w)} × ${Math.round(h)}`
