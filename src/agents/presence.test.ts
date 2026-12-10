// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import {
  type AgentActivity,
  addFeed,
  feedLine,
  markSeen,
  pruneQuiet,
  STALE_MS,
  unseenCount,
  usePresence,
} from './presence'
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

describe('the Activity dot', () => {
  it('counts agent lines since you last looked, and opening clears it', () => {
    const line = (client: string | null, at: number) => ({
      client,
      who: 'x',
      colour: null,
      text: 't',
      ids: [],
      page: 'pg',
      at,
    })
    addFeed('dot', line('claude-1', 1000))
    addFeed('dot', line(null, 2000))
    addFeed('dot', line('claude-1', Date.now() + 5))
    expect(unseenCount(usePresence.getState(), 'dot')).toBe(2)
    markSeen('dot')
    usePresence.setState((s) => ({ seen: { ...s.seen, dot: Date.now() + 10 } }))
    expect(unseenCount(usePresence.getState(), 'dot')).toBe(0)
    expect(unseenCount(usePresence.getState(), undefined)).toBe(0)
  })

  it('drops agents that have gone quiet', () => {
    const now = 1_000_000
    const agent = (client: string, at: number) => ({
      client,
      agentId: 'a',
      label: 'A',
      colour: '#000',
      threadId: null,
      project: 'p',
      page: 'pg',
      focus: [],
      at,
    })
    usePresence.setState({ agents: { old: agent('old', now - STALE_MS - 1), live: agent('live', now - 1000) } })
    pruneQuiet(now)
    expect(Object.keys(usePresence.getState().agents)).toEqual(['live'])
  })
})
