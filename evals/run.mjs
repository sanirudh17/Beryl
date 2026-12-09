// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Runs the eval tasks against a running Beryl and checks the speed budgets (BUILD §7).
 *
 *   node evals/run.mjs [--project <id> | --path <folder.beryl>] [--client <name>] [--only <substring>]
 *
 * The client's token comes from <config>/mcp-clients.json (connect it in Beryl first). Every
 * task writes to its own frames on the project's current page. Exit code 1 on any failure.
 */

import { readFileSync } from 'node:fs'
import { connect } from './mcp-client.mjs'
import { expect, TASKS } from './tasks.mjs'

const arg = (n) => {
  const i = process.argv.indexOf(n)
  return i > 0 ? process.argv[i + 1] : undefined
}
// An isolated instance (BERYL_DATA_DIR) keeps its config there.
const dir = process.env.BERYL_DATA_DIR ?? `${process.env.APPDATA ?? `${process.env.HOME}/.config`}/app.beryl.desktop`
const { url } = JSON.parse(readFileSync(`${dir}/mcp.json`, 'utf8'))
const client = arg('--client') ?? 'evals'
const token = JSON.parse(readFileSync(`${dir}/mcp-clients.json`, 'utf8'))[client]
if (!token) throw new Error(`no token for ${client}: connect it in Beryl first`)
const project = arg('--project')
const path = arg('--path')
const only = arg('--only')

const c = await connect(url, token)
const opened = await c.call('open_canvas', project ? { project } : path ? { path } : {})
if (opened.isError) throw new Error(opened.text)
const page = opened.json.page

const READS = new Set(['get_tree_summary', 'get_node_info', 'find_nodes', 'get_selection'])
const WRITES = new Set(['apply_ops', 'write_html'])
const times = { reads: [], writes: [] }
const budgets = []
let x = 0

/** @typedef {ReturnType<typeof ctx>} Ctx */
function ctx() {
  const t = {
    page,
    async call(name, args) {
      const r = await c.call(name, { project: opened.json.project, ...args })
      if (READS.has(name)) times.reads.push(r.ms)
      if (WRITES.has(name)) times.writes.push(r.ms)
      return r
    },
    /** A new frame holding `html`, placed in its own column. */
    async frame(html, { w = 720, h = 480 } = {}) {
      x += 1600
      const r = await t.call('create_frame', { name: 'Eval', x, y: 0, w, h, html })
      expect(!r.isError, `create_frame: ${r.text}`)
      return r.json.id
    },
    async id(frame, name) {
      const r = await t.call('find_nodes', { name, frame })
      const m = r.text.match(/#([A-Za-z0-9_-]{6,})/)
      expect(m, `no layer named ${name}`)
      return m[1]
    },
    async html(id) {
      return (await t.call('get_html', { id })).text
    },
    async ops(frame, ops) {
      const r = await t.call('apply_ops', { frame, ops })
      expect(!r.isError, `apply_ops: ${r.text}`)
      return r.json
    },
    /**
     * Calls an ask-first tool and answers its prompt in the app like a user would: clicks Allow
     * over CDP (the app must run with --remote-debugging-port=9333, as `tauri dev` does here).
     */
    async allowed(name, args) {
      const { chromium } = await import('@playwright/test')
      const b = await chromium.connectOverCDP(`http://127.0.0.1:${process.env.BERYL_CDP_PORT ?? 9333}`)
      const pg = b
        .contexts()[0]
        .pages()
        .find((p) => !p.url().includes('render.html'))
      const call = t.call(name, args)
      const allow = pg.getByRole('dialog').getByRole('button', { name: 'Allow', exact: true })
      const click = allow.click({ timeout: 10000 }).catch(() => {})
      const r = await call
      await click
      await b.close()
      return r
    },
    budget(name, ms, max, { soft = false } = {}) {
      budgets.push({ name, ms, max, soft })
    },
  }
  return t
}

const pct = (a, p) => {
  const s = [...a].sort((m, n) => m - n)
  return s.length ? s[Math.min(s.length - 1, Math.floor((p / 100) * s.length))] : 0
}

let failed = 0
for (const task of TASKS.filter((k) => !only || k.name.includes(only))) {
  const t0 = performance.now()
  try {
    await task.run(ctx())
    console.log(`ok    ${task.name} (${Math.round(performance.now() - t0)} ms)`)
  } catch (e) {
    failed++
    console.log(`FAIL  ${task.name}: ${e.message}`)
  }
}

const line = (label, a, p50, p95) => {
  const ok = pct(a, 50) < p50 && pct(a, 95) < p95
  if (!ok) failed++
  console.log(
    `${ok ? 'ok  ' : 'SLOW'}  ${label}: p50 ${pct(a, 50).toFixed(1)} ms, p95 ${pct(a, 95).toFixed(1)} ms over ${a.length} calls (budget ${p50}/${p95})`,
  )
}
console.log('')
line('reads', times.reads, 15, 50)
line('writes', times.writes, 30, 100)
for (const b of budgets) {
  const ok = b.ms < b.max
  if (!ok && !b.soft) failed++
  console.log(
    `${ok ? 'ok  ' : b.soft ? 'over' : 'SLOW'}  ${b.name}: ${Math.round(b.ms)} ms (budget ${b.max}${b.soft ? ', tracked' : ''})`,
  )
}
console.log(`\n${TASKS.length} tasks, ${failed} failing`)
c.close()
process.exit(failed ? 1 : 0)
