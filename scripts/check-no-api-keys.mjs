// SPDX-License-Identifier: AGPL-3.0-only
// Beryl never uses API keys (BUILD §1). Fails on any API_KEY / apiKey / api_key in src/ or src-tauri/.
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative, sep } from 'node:path'

const ROOTS = ['src', 'src-tauri']
const SKIP = /(^|[\\/])(node_modules|target|gen|icons)([\\/]|$)/
const TEXT = /\.(ts|tsx|js|mjs|rs|toml|json|css|html|md)$/
const PATTERN = /api[_-]?key/i
// This file names the pattern; nothing else may.
const ALLOW = new Set(['scripts/check-no-api-keys.mjs'])

const hits = []
function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name)
    if (SKIP.test(path)) continue
    if (statSync(path).isDirectory()) walk(path)
    else if (TEXT.test(name)) {
      const rel = relative('.', path).split(sep).join('/')
      if (ALLOW.has(rel)) continue
      readFileSync(path, 'utf8')
        .split('\n')
        .forEach((line, i) => {
          if (PATTERN.test(line)) hits.push(`${rel}:${i + 1}: ${line.trim().slice(0, 120)}`)
        })
    }
  }
}
for (const r of ROOTS) walk(r)

if (hits.length) {
  console.error('API-key references are not allowed in Beryl (BUILD §1):')
  for (const h of hits) console.error(`  ${h}`)
  process.exit(1)
}
console.log('No API keys: ok')
