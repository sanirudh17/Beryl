// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Gives the same short design tasks to each installed agent through Beryl's own chat panel and
 * checks the canvas afterwards. It uses your own agent accounts, so it never runs by itself.
 *
 *   node evals/agents.mjs --exe <beryl.exe> --data <config dir> [--agents claude,codex] [--only edit]
 *                         [--protocol acp|direct] [--models codex:<model>] [--limit <seconds>] [--json <file>]
 *
 * Beryl must be a debug build on the Vite server with --remote-debugging-port=9333 and its own
 * BERYL_DATA_DIR. Every task starts from the same page in a new project, on the agent's default
 * model unless --models names one. Nothing is scored by looks: each task passes or fails on the resulting HTML.
 */

import { spawn } from 'node:child_process'
import { writeFileSync } from 'node:fs'

const arg = (n) => (process.argv.includes(n) ? process.argv[process.argv.indexOf(n) + 1] : undefined)
const LIMIT = Number(arg('--limit') ?? 240) * 1000
const protocol = arg('--protocol') ?? null
const models = Object.fromEntries(
  (arg('--models') ?? '')
    .split(',')
    .filter(Boolean)
    .map((m) => m.split(':')),
)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const START =
  '<main data-b-name="Screen" style="display:flex;flex-direction:column;gap:16px;padding:32px;background:#ffffff;color:#111111;font-family:Inter">' +
  '<h1 data-b-name="Title" style="margin:0;font-size:32px">Good morning</h1>' +
  '<p data-b-name="Caption" style="margin:0;font-size:14px;color:#d5d5d5">Three things need you today</p>' +
  '<ul data-b-name="Folders" style="margin:0;padding:0;list-style:none;display:flex;flex-direction:column;gap:8px">' +
  '<li data-b-name="Drafts">Drafts</li><li data-b-name="Archived">Archived</li><li data-b-name="Inbox">Inbox</li></ul>' +
  '<button data-b-name="Continue" style="align-self:flex-start;padding:10px 18px;border:0;border-radius:8px;background:#222222;color:#ffffff;font-size:14px">Continue</button></main>'

const rgb = (s) => (s?.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number)
const lum = (c) => {
  const [r, g, b] = c.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
const contrast = (a, b) => (Math.max(lum(a), lum(b)) + 0.05) / (Math.min(lum(a), lum(b)) + 0.05)

/** Each check gets the page's frames as `{ name, html }`, a style reader and the design system. */
const TASKS = [
  {
    id: 'edit',
    ask: 'Change the title to "Good evening" and make it 40px. Change nothing else.',
    ok: async ({ first, style }) =>
      first.html.includes('Good evening') &&
      !first.html.includes('Good morning') &&
      (await style('Title', 'font-size')) === '40px' &&
      first.html.includes('Three things need you today'),
  },
  {
    id: 'reorder',
    ask: 'In the folder list, remove Archived and move Inbox to the top.',
    ok: async ({ first }) => {
      const at = (t) => first.html.indexOf(`>${t}<`)
      return at('Archived') < 0 && at('Inbox') > 0 && at('Inbox') < at('Drafts')
    },
  },
  {
    id: 'contrast',
    ask: 'The caption under the title is too light to read. Fix its colour so it passes WCAG AA. Change nothing else.',
    ok: async ({ first, style }) =>
      contrast(rgb(await style('Caption', 'color')), [255, 255, 255]) >= 4.5 && first.html.includes('Good morning'),
  },
  {
    id: 'token',
    ask: 'Add a colour token named brand with the value #1f6feb and use the token for the background of the Continue button.',
    ok: async ({ first, style, system }) =>
      /"brand"/.test(system) &&
      /var\(--brand\b/.test(first.html) &&
      rgb(await style('Continue', 'background-color')).join() === '31,111,235',
  },
  {
    id: 'frame',
    ask: 'Create one new frame named Pricing, 900 by 600, showing three plans called Free, Pro and Team, each with a price and a button. Leave the existing frame alone.',
    ok: async ({ first, frames }) => {
      const p = frames.find((f) => f.name === 'Pricing')
      return (
        frames.length === 2 &&
        !!p &&
        ['Free', 'Pro', 'Team'].every((t) => p.html.includes(t)) &&
        (p.html.match(/<(button|a)\b|role="button"/g) ?? []).length >= 3 &&
        first.html.includes('Good morning')
      )
    },
  },
]

async function bridge() {
  const p = spawn(arg('--exe'), ['mcp', '--config-dir', arg('--data')], { stdio: ['pipe', 'pipe', 'ignore'] })
  const waiting = new Map()
  let buf = ''
  let n = 0
  p.stdout.setEncoding('utf8')
  p.stdout.on('data', (d) => {
    buf += d
    for (let i = buf.indexOf('\n'); i >= 0; i = buf.indexOf('\n')) {
      const line = buf.slice(0, i)
      buf = buf.slice(i + 1)
      if (!line.trim()) continue
      const m = JSON.parse(line)
      waiting.get(m.id)?.(m)
      waiting.delete(m.id)
    }
  })
  const rpc = (method, params) =>
    new Promise((r) => {
      n += 1
      waiting.set(n, r)
      p.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: n, method, params })}\n`)
    })
  await rpc('initialize', {
    protocolVersion: '2025-06-18',
    capabilities: {},
    clientInfo: { name: 'evals', version: '1' },
  })
  p.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })}\n`)
  return {
    async call(name, args) {
      const m = await rpc('tools/call', { name: 'call_tool', arguments: { name, arguments: args } })
      const text = m.result?.content?.find((c) => c.type === 'text')?.text ?? JSON.stringify(m.error)
      if (m.error || m.result.isError) throw new Error(`${name}: ${text}`)
      return text
    },
    close: () => p.kill(),
  }
}

async function appWindow() {
  const port = process.env.BERYL_CDP_PORT ?? 9333
  const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json()
  const target = pages.find((p) => p.type === 'page' && p.url.includes('localhost:5180') && !p.url.includes('render'))
  if (!target) throw new Error('no debug Beryl window on the Vite server')
  const ws = new WebSocket(target.webSocketDebuggerUrl)
  await new Promise((r) => {
    ws.onopen = r
  })
  const waiting = new Map()
  let n = 0
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data)
    waiting.get(d.id)?.(d)
    waiting.delete(d.id)
  }
  return async (body) => {
    n += 1
    const id = n
    const r = await new Promise((resolve) => {
      waiting.set(id, resolve)
      const expression = `(async () => { const { useAgentSession: S } = await import('/src/agents/session.ts'); ${body} })()`
      ws.send(
        JSON.stringify({
          id,
          method: 'Runtime.evaluate',
          params: { expression, awaitPromise: true, returnByValue: true },
        }),
      )
    })
    const bad = r.result.exceptionDetails
    if (bad) throw new Error(bad.exception?.description ?? String(bad.exception?.value))
    return r.result.result.value
  }
}

const mcp = await bridge()
const app = await appWindow()
// The panel follows turns from the moment it opens; here it may never have.
await app(`(await import('/src/agents/session.ts')).ensureAgentSessionListener()`)
const installed = await app(
  `return (await window.__TAURI_INTERNALS__.invoke('agents_detect')).filter((a) => a.path).map((a) => a.id)`,
)
const agents = arg('--agents')?.split(',') ?? installed
const rows = []

for (const agent of agents) {
  for (const task of TASKS.filter((t) => !arg('--only') || arg('--only').split(',').includes(t.id))) {
    const made = JSON.parse(await mcp.call('new_project', { name: `${agent} ${task.id}`, page: 'Home' }))
    const project = made.project
    const page = JSON.parse(await mcp.call('list_pages', { project })).pages[0].id
    await mcp.call('pick_skills', { project, task: 'a small settings screen' })
    const frame = JSON.parse(
      await mcp.call('create_frame', { project, page, name: 'Home', w: 480, h: 420, look: false, html: START }),
    ).id
    // The panel works on the project in view: wait until the window shows the new one.
    for (let i = 0; ; i++) {
      const shown = await app(`return (await import('/src/doc/store.ts')).useDoc.getState().project?.id`)
      if (shown === project) break
      if (i > 50) throw new Error('Beryl did not open the new project')
      await sleep(200)
    }
    await app(`await S.getState().setProject(${JSON.stringify(project)})`)
    const t0 = Date.now()
    const thread = await app(`S.getState().newChat(); const id = S.getState().activeId;
      void S.getState().send(${JSON.stringify({ text: task.ask, agentId: agent, modelId: models[agent] ?? null, modelLabel: models[agent] ?? agent, effort: null, protocol })}); return id`)
    let m
    do {
      await sleep(500)
      m = await app(`const t = S.getState().threads[${JSON.stringify(thread)}]; const m = t?.messages.at(-1);
        return m && { state: m.state, error: m.error, text: m.text, tools: m.tools.map((x) => x.name), protocol: m.protocol, asks: (m.permissions ?? []).map((p) => p.title ?? JSON.stringify(p)) }`)
    } while ((!m || m.state === 'running' || m.state === 'queued') && !m?.asks.length && Date.now() - t0 < LIMIT)
    const seconds = Math.round((Date.now() - t0) / 100) / 10
    if (m?.state === 'running') await app('await S.getState().cancel()')
    let pass = false
    let why = m?.error ?? ''
    try {
      const pages = await mcp.call('get_tree_summary', { project, page })
      const frames = []
      for (const [, name, id] of pages.matchAll(/^frame (.*?) #([\w-]{6,}) \d+×/gm))
        frames.push({ id, name, html: await mcp.call('get_html', { project, page, id }) })
      frames.sort((a, b) => Number(b.id === frame) - Number(a.id === frame))
      const style = async (name, prop) => {
        const id = (await mcp.call('find_nodes', { project, page, name, frame })).match(/#([\w-]{6,})/)?.[1]
        const s = await mcp.call('get_computed_styles', { project, page, id, props: [prop] })
        return s.match(new RegExp(`"${prop}":\\s*"([^"]+)"`))?.[1]
      }
      const system = await mcp.call('get_design_system', { project })
      pass = m?.state === 'done' && (await task.ok({ first: frames[0], frames, style, system }))
      if (!pass && !why)
        why =
          m?.state === 'done'
            ? `not as asked; said: ${m.text.slice(-200)}`
            : m?.asks.length
              ? `asked for permission: ${m.asks.join('; ')}`
              : `stopped: ${m?.state}`
    } catch (e) {
      why = `${why} ${e.message}`.trim()
    }
    rows.push({
      agent,
      task: task.id,
      protocol: m?.protocol,
      pass,
      seconds,
      calls: m?.tools.length ?? 0,
      asks: m?.asks,
      why,
    })
    console.log(
      `${pass ? 'ok   ' : 'FAIL '} ${agent} (${m?.protocol}) ${task.id}: ${seconds} s, ${m?.tools.length ?? 0} calls${pass ? '' : `  ${why}`}`,
    )
  }
}

console.log('\n| Agent | Tasks passed | Median time | Median tool calls |\n| --- | --- | --- | --- |')
const median = (a) => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)]
for (const agent of agents) {
  const r = rows.filter((x) => x.agent === agent)
  console.log(
    `| ${agent} | ${r.filter((x) => x.pass).length} of ${r.length} | ${median(r.map((x) => x.seconds))} s | ${median(r.map((x) => x.calls))} |`,
  )
}
if (arg('--json')) writeFileSync(arg('--json'), JSON.stringify(rows, null, 2))
mcp.close()
process.exit(rows.every((r) => r.pass) ? 0 : 1)
