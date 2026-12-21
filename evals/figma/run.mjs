// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 13 Figma fidelity corpus runner (BUILD §14 step 13, D-179).
 *
 * Modes:
 *   node evals/figma/run.mjs --check
 *     Verifies the corpus structure (>= 20 .fig cases + >= 6 .pen/.sketch peers). Used by `pnpm ci:release`
 *     alongside `cargo test --test figma_corpus`.
 *
 *   node evals/figma/run.mjs --url http://127.0.0.1:<port>/mcp --token <token> [--limit N]
 *     Runs live round-trip visual fidelity against a running Beryl MCP server:
 *       1. Imports each `.fig` via `import_figma` (or clipboard payload) and inspects `get_import_report`.
 *       2. Captures a PNG of the imported frame via `get_screenshot`.
 *       3. Exports the frame back to `.fig` via `export` (`format: "fig"`), re-imports it, and
 *          compares the rendered pixels (reporting exact % pixel diff; target < 1%).
 */

import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import zlib from 'node:zlib'
import { connect } from '../mcp-client.mjs'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const CASES_DIR = path.join(HERE, 'cases')
const PEERS_DIR = path.join(HERE, 'peers')

function listFiles(dir, exts) {
  if (!fs.existsSync(dir)) return []
  return fs
    .readdirSync(dir)
    .filter((f) => exts.some((e) => f.toLowerCase().endsWith(e)))
    .sort()
    .map((f) => path.join(dir, f))
}

/** Minimal pure-Node PNG decoder (8-bit RGB/RGBA, non-interlaced) for pixel diffing. */
function decodePng(buf) {
  let off = 8
  let width = 0
  let height = 0
  let colorType = 6
  const idat = []
  while (off + 8 <= buf.length) {
    const len = buf.readUInt32BE(off)
    const type = buf.subarray(off + 4, off + 8).toString('ascii')
    const data = buf.subarray(off + 8, off + 8 + len)
    off += 12 + len
    if (type === 'IHDR') {
      width = data.readUInt32BE(0)
      height = data.readUInt32BE(4)
      colorType = data[9]
    } else if (type === 'IDAT') {
      idat.push(data)
    } else if (type === 'IEND') {
      break
    }
  }
  const bpp = colorType === 6 ? 4 : colorType === 2 ? 3 : 4
  const raw = zlib.inflateSync(Buffer.concat(idat))
  const stride = width * bpp
  const out = Buffer.alloc(width * height * bpp)
  const paeth = (a, b, c) => {
    const p = a + b - c
    const pa = Math.abs(p - a)
    const pb = Math.abs(p - b)
    const pc = Math.abs(p - c)
    return pa <= pb && pa <= pc ? a : pb <= pc ? b : c
  }
  for (let y = 0; y < height; y++) {
    const f = raw[y * (stride + 1)]
    const rowIn = y * (stride + 1) + 1
    const rowOut = y * stride
    for (let x = 0; x < stride; x++) {
      const v = raw[rowIn + x]
      const a = x >= bpp ? out[rowOut + x - bpp] : 0
      const b = y > 0 ? out[rowOut - stride + x] : 0
      const c = x >= bpp && y > 0 ? out[rowOut - stride + x - bpp] : 0
      let r = v
      if (f === 1) r = (v + a) & 0xff
      else if (f === 2) r = (v + b) & 0xff
      else if (f === 3) r = (v + ((a + b) >> 1)) & 0xff
      else if (f === 4) r = (v + paeth(a, b, c)) & 0xff
      out[rowOut + x] = r
    }
  }
  return { width, height, bpp, pixels: out }
}

/** Percentage of pixels whose max RGB channel delta exceeds `tol` (0..255). */
export function pngDiffPercent(aBuf, bBuf, tol = 8) {
  const a = decodePng(aBuf)
  const b = decodePng(bBuf)
  const w = Math.min(a.width, b.width)
  const h = Math.min(a.height, b.height)
  if (w === 0 || h === 0) return 100
  let diff = Math.abs(a.width * a.height - b.width * b.height)
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const ai = (y * a.width + x) * a.bpp
      const bi = (y * b.width + x) * b.bpp
      const dr = Math.abs(a.pixels[ai] - b.pixels[bi])
      const dg = Math.abs(a.pixels[ai + 1] - b.pixels[bi + 1])
      const db = Math.abs(a.pixels[ai + 2] - b.pixels[bi + 2])
      if (dr > tol || dg > tol || db > tol) diff++
    }
  }
  return (diff / Math.max(a.width * a.height, b.width * b.height)) * 100
}

function argOf(flag) {
  const i = process.argv.indexOf(flag)
  return i >= 0 ? process.argv[i + 1] : null
}

async function main() {
  const cases = listFiles(CASES_DIR, ['.fig'])
  const peers = listFiles(PEERS_DIR, ['.pen', '.sketch'])

  if (process.argv.includes('--check')) {
    if (cases.length < 20) {
      console.error(`Expected >= 20 .fig cases in evals/figma/cases, found ${cases.length}`)
      process.exit(1)
    }
    if (peers.length < 6) {
      console.error(`Expected >= 6 peer fixtures in evals/figma/peers, found ${peers.length}`)
      process.exit(1)
    }
    console.log(`Figma corpus verified: ${cases.length} .fig cases, ${peers.length} peer (.pen/.sketch) fixtures`)
    return
  }

  const url = argOf('--url')
  const token = argOf('--token')
  if (!url || !token) {
    console.error('Usage: node evals/figma/run.mjs --check | --url <mcp-url> --token <bearer> [--limit N]')
    process.exit(2)
  }
  const limit = Number(argOf('--limit') ?? cases.length)
  const mcp = await connect(url, token)
  try {
    const selected = cases.slice(0, limit)
    let totalNodes = 0
    let totalExact = 0
    const results = []

    for (const file of selected) {
      const name = path.basename(file)
      const imp = await mcp.call('call_tool', { name: 'import_figma', arguments: { path: file } })
      if (imp.isError || !imp.json) {
        results.push({ name, ok: false, error: imp.text })
        continue
      }
      const { reportId, frameIds, summary, elapsedMs } = imp.json
      totalNodes += summary.total
      totalExact += summary.exact

      let diffPct = null
      if (frameIds?.[0]) {
        const shot1 = await mcp.call('get_screenshot', { id: frameIds[0], scale: 1 })
        const exp = await mcp.call('call_tool', { name: 'export', arguments: { id: frameIds[0], format: 'fig' } })
        if (!exp.isError && exp.json?.files?.[0] && shot1.images?.[0]) {
          const imp2 = await mcp.call('call_tool', { name: 'import_figma', arguments: { path: exp.json.files[0] } })
          if (!imp2.isError && imp2.json?.frameIds?.[0]) {
            const shot2 = await mcp.call('get_screenshot', { id: imp2.json.frameIds[0], scale: 1 })
            if (shot2.images?.[0]) {
              diffPct = Number(
                pngDiffPercent(
                  Buffer.from(shot1.images[0].data, 'base64'),
                  Buffer.from(shot2.images[0].data, 'base64'),
                ).toFixed(3),
              )
            }
          }
        }
      }
      results.push({
        name,
        ok: summary.failed === 0,
        reportId,
        exact: summary.exact,
        total: summary.total,
        elapsedMs,
        diffPct,
      })
    }

    const ratio = totalNodes ? (totalExact / totalNodes) * 100 : 100
    console.log(JSON.stringify({ cases: results.length, exactPct: Number(ratio.toFixed(2)), results }, null, 2))
  } finally {
    mcp.close()
  }
}

if (path.resolve(process.argv[1] ?? '') === path.resolve(fileURLToPath(import.meta.url))) {
  main().catch((err) => {
    console.error(err)
    process.exit(1)
  })
}
