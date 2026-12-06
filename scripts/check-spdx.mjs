// SPDX-License-Identifier: AGPL-3.0-only
// Fails when a source file lacks an SPDX licence header (BUILD §1, §13).
// Ported files keep their original header and add an SPDX line; vendored crates are
// checked for their own SPDX or licence header and listed in NOTICE.
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative, sep } from 'node:path'

const ROOTS = ['src', 'src-tauri/src', 'src-tauri/crates', 'scripts', 'e2e']
const EXT = /\.(ts|tsx|mjs|js|rs|css|html)$/
const SKIP = /(^|[\\/])(node_modules|target|gen|dist)([\\/]|$)/
const GENERATED = new Set(['src/bindings.ts'])
const HEADER = /SPDX-License-Identifier:\s*[A-Za-z0-9.+-]+/

const missing = []
function walk(dir) {
  let entries
  try {
    entries = readdirSync(dir)
  } catch {
    return
  }
  for (const name of entries) {
    const path = join(dir, name)
    if (SKIP.test(path)) continue
    if (statSync(path).isDirectory()) walk(path)
    else if (EXT.test(name)) {
      const rel = relative('.', path).split(sep).join('/')
      const head = readFileSync(path, 'utf8').slice(0, 600)
      if (!HEADER.test(head) && !GENERATED.has(rel)) missing.push(rel)
    }
  }
}
for (const r of ROOTS) walk(r)
for (const f of ['index.html', 'vite.config.ts', 'vitest.config.ts', 'playwright.config.ts']) {
  try {
    if (!HEADER.test(readFileSync(f, 'utf8').slice(0, 600))) missing.push(f)
  } catch {}
}
// The generated bindings must carry the header too (the exporter writes it).
if (!HEADER.test(readFileSync('src/bindings.ts', 'utf8').slice(0, 200))) missing.push('src/bindings.ts')

if (missing.length) {
  console.error(`Missing SPDX-License-Identifier header in ${missing.length} file(s):`)
  for (const f of missing) console.error(`  ${f}`)
  process.exit(1)
}
console.log('SPDX headers: ok')
