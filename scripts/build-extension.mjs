// SPDX-License-Identifier: AGPL-3.0-only
// The Chrome extension reads a page with the same script the app uses for Import a web page.
// Run after changing src-tauri/src/pull.js; `--check` only reports whether the copy is current.
import { readFileSync, writeFileSync } from 'node:fs'

const from = new URL('../src-tauri/src/pull.js', import.meta.url)
const to = new URL('../extension/capture.js', import.meta.url)
const text = readFileSync(from, 'utf8')
  .replaceAll('\r\n', '\n')
  .replace(
    /^\/\/ Runs in the hidden[\s\S]*?\n(?=;)/m,
    '// Generated from src-tauri/src/pull.js by scripts/build-extension.mjs. Do not edit.\n',
  )
  .replace('(SELECTOR)', "(globalThis.__berylSelector ?? 'body')")
if (process.argv.includes('--check')) {
  if (readFileSync(to, 'utf8').replaceAll('\r\n', '\n') !== text) {
    console.error('extension/capture.js is out of date: run node scripts/build-extension.mjs')
    process.exit(1)
  }
} else writeFileSync(to, text)
