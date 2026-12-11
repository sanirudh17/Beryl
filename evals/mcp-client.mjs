// SPDX-License-Identifier: AGPL-3.0-only
/**
 * A minimal MCP client over Streamable HTTP, for evals and checks: initialize, list tools, call
 * tools. Responses may come as JSON or as an SSE stream; both are read.
 *
 * It uses node:http on one keep-alive socket with Nagle off: fetch on Windows adds a ~15 ms
 * floor per call, which would measure the client instead of Beryl.
 */

import http from 'node:http'

const agent = new http.Agent({ keepAlive: true, maxSockets: 1 })

function send(url, headers, body) {
  return new Promise((resolve, reject) => {
    const req = http.request(url, { method: 'POST', headers, agent }, (res) => {
      const chunks = []
      res.on('data', (c) => chunks.push(c))
      res.on('end', () =>
        resolve({ status: res.statusCode, headers: res.headers, text: Buffer.concat(chunks).toString('utf8') }),
      )
      res.on('error', reject)
    })
    req.on('socket', (s) => s.setNoDelay(true))
    req.on('error', reject)
    req.end(body)
  })
}

export async function connect(url, token) {
  let session = null
  let seq = 0
  const headers = () => ({
    'content-type': 'application/json',
    accept: 'application/json, text/event-stream',
    authorization: `Bearer ${token}`,
    'mcp-protocol-version': '2025-06-18',
    ...(session ? { 'mcp-session-id': session } : {}),
  })
  async function post(body) {
    const res = await send(url, headers(), JSON.stringify(body))
    session = res.headers['mcp-session-id'] ?? session
    if (res.status === 202) return null
    const text = res.text
    if (res.status < 200 || res.status >= 300) throw new Error(`HTTP ${res.status}: ${text}`)
    const ct = res.headers['content-type'] ?? ''
    const msgs = ct.includes('event-stream')
      ? text
          .split(/\r?\n/)
          .filter((l) => l.startsWith('data:'))
          .map((l) => l.slice(5).trim())
          .filter(Boolean)
          .map((l) => JSON.parse(l))
      : [JSON.parse(text)]
    const reply = msgs.find((m) => m.id === body.id)
    if (reply?.error) throw new Error(`${reply.error.code}: ${reply.error.message}`)
    return reply?.result
  }
  const request = (method, params) => post({ jsonrpc: '2.0', id: ++seq, method, params })
  const init = await request('initialize', {
    protocolVersion: '2025-06-18',
    capabilities: {},
    clientInfo: { name: 'beryl-evals', version: '0' },
  })
  await post({ jsonrpc: '2.0', method: 'notifications/initialized' })
  return {
    /** The server's instructions, as an agent sees them on connecting. */
    instructions: init?.instructions ?? '',
    close: () => agent.destroy(),
    listTools: async () => (await request('tools/list', {})).tools,
    /** Calls a tool; returns { text, json, images, isError, ms }. */
    async call(name, args = {}) {
      const t0 = performance.now()
      const r = await request('tools/call', { name, arguments: args })
      const ms = performance.now() - t0
      const text = r.content
        .filter((c) => c.type === 'text')
        .map((c) => c.text)
        .join('\n')
      let json = null
      try {
        json = JSON.parse(text)
      } catch {}
      return { text, json, images: r.content.filter((c) => c.type === 'image'), isError: !!r.isError, ms }
    },
  }
}
