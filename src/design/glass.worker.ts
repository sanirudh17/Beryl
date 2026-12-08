// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Liquid glass displacement maps (D-165), made off the main thread. A map is the layer's
 * rounded-rect shape as a signed distance field: inside the bezel, each pixel's red and green
 * hold how far to bend what is behind (a convex lens profile, strongest at the rim, none in the
 * clear centre). Maps are cached by size and shape by the caller.
 */

export interface MapRequest {
  key: string
  w: number
  h: number
  r: number
  bezel: number
}

self.onmessage = async (e: MessageEvent<MapRequest>) => {
  const { key, w, h, r, bezel } = e.data
  // Maps are smooth: a quarter-size field stretched by the filter looks the same and costs less.
  const s = Math.min(1, 320 / Math.max(w, h, 1))
  const W = Math.max(2, Math.round(w * s))
  const H = Math.max(2, Math.round(h * s))
  const R = Math.min(r, w / 2, h / 2) * s
  const B = Math.max(1, bezel * s)
  const img = new ImageData(W, H)
  const bx = W / 2 - R
  const by = H / 2 - R
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const px = x + 0.5 - W / 2
      const py = y + 0.5 - H / 2
      const qx = Math.abs(px) - bx
      const qy = Math.abs(py) - by
      const ox = Math.max(qx, 0)
      const oy = Math.max(qy, 0)
      const d = Math.hypot(ox, oy) + Math.min(Math.max(qx, qy), 0) - R
      let nx = 0
      let ny = 0
      if (ox > 0 || oy > 0) {
        const l = Math.hypot(ox, oy) || 1
        nx = (ox / l) * Math.sign(px)
        ny = (oy / l) * Math.sign(py)
      } else if (qx > qy) nx = Math.sign(px)
      else ny = Math.sign(py)
      const t = -d
      let m = 0
      if (t >= 0 && t < B) {
        const u = 1 - t / B
        m = u * u * (3 - 2 * u)
      }
      const i = (y * W + x) * 4
      img.data[i] = Math.round(128 - nx * m * 127)
      img.data[i + 1] = Math.round(128 - ny * m * 127)
      img.data[i + 2] = 128
      img.data[i + 3] = 255
    }
  }
  const canvas = new OffscreenCanvas(W, H)
  const ctx = canvas.getContext('2d')
  ctx?.putImageData(img, 0, 0)
  const blob = await canvas.convertToBlob({ type: 'image/png' })
  const url = await new Promise<string>((done) => {
    const fr = new FileReader()
    fr.onload = () => done(String(fr.result))
    fr.readAsDataURL(blob)
  })
  ;(self as unknown as Worker).postMessage({ key, url })
}
