// SPDX-License-Identifier: AGPL-3.0-only
/**
 * A minimal MCP client over Streamable HTTP, for evals and checks: initialize, list tools, call
 * tools. Responses may come as JSON or as an SSE stream; both are read.
 */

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
    const res = await fetch(url, { method: 'POST', headers: headers(), body: JSON.stringify(body) })
    session = res.headers.get('mcp-session-id') ?? session
    if (res.status === 202) return null
    const text = await res.text()
    if (!res.ok) throw new Error(`HTTP ${res.status}: ${text}`)
    const ct = res.headers.get('content-type') ?? ''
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
  await request('initialize', {
    protocolVersion: '2025-06-18',
    capabilities: {},
    clientInfo: { name: 'beryl-evals', version: '0' },
  })
  await post({ jsonrpc: '2.0', method: 'notifications/initialized' })
  return {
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
