// SPDX-License-Identifier: AGPL-3.0-only
// The eval harness parses and its task list is complete (at least 30 tasks). Run by `pnpm ci:release`.
import { execFileSync } from 'node:child_process'

for (const f of ['evals/run.mjs', 'evals/tasks.mjs', 'evals/figma/run.mjs']) {
  execFileSync(process.execPath, ['--check', f], { stdio: 'inherit' })
}
const { TASKS } = await import('../evals/tasks.mjs')
if (!Array.isArray(TASKS) || TASKS.length < 30) {
  console.error(`Eval tasks: expected at least 30, found ${Array.isArray(TASKS) ? TASKS.length : 'none'}`)
  process.exit(1)
}
console.log('Eval tasks verified:', TASKS.length)
