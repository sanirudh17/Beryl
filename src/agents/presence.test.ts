// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { type AgentActivity, feedLine } from './presence'
import { taskPrompt } from './taskRunner'

const act = (o: Partial<AgentActivity>): AgentActivity => ({
  client: 'claude-abc123',
  project: 'p',
  page: 'pg',
  tool: 'apply_ops',
  write: true,
  ok: true,
  ids: [],
  created: [],
  changed: [],
  deleted: [],
  name: null,
  at: 1,
  ...o,
})

describe('feed lines', () => {
  it('says what a write did, and skips reads, failures and quiet tools', () => {
    expect(feedLine(act({ created: ['a', 'b'], changed: ['c'] }))).toBe('added 2 layers, changed 1 layer')
    expect(feedLine(act({ tool: 'create_frame', name: 'Pricing', created: ['f'] }))).toBe('created frame “Pricing”')
    expect(feedLine(act({ tool: 'delete_frames', ids: ['a'] }))).toBe('deleted 1 frame')
    expect(feedLine(act({ tool: 'claim_nodes', ids: ['a', 'b', 'c'] }))).toBe('claimed 3 layers')
    expect(feedLine(act({ tool: 'get_screenshot', write: false, ids: ['a'] }))).toBeNull()
    expect(feedLine(act({ ok: false, changed: ['a'] }))).toBeNull()
    expect(feedLine(act({ tool: 'release_nodes', ids: ['a'] }))).toBeNull()
    expect(feedLine(act({}))).toBeNull()
  })
})

describe('task prompts', () => {
  it('name the card, its slot and the tools to report with', () => {
    const p = taskPrompt({
      id: 'k1',
      title: 'Pricing page, dark',
      brief: 'Three tiers.',
      status: 'running',
      page: 'pg',
      agent: null,
      role: 'Designer',
      group: null,
      assignee: null,
      owner: null,
      ownerPeer: null,
      runner: null,
      slot: { x: 1560, y: 0, w: 1440, h: 1024 },
      result: [],
      note: null,
      attempts: 1,
      created: 1,
      updated: 1,
    })
    expect(p).toContain('“Pricing page, dark”')
    expect(p).toContain('Three tiers.')
    expect(p).toContain('x 1560, y 0, 1440×1024 on page pg')
    expect(p).toContain('claim_task("k1")')
    expect(p).toContain('complete_task("k1"')
  })
})
