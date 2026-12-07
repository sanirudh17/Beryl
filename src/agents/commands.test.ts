// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { expandSlash, matchSlash } from './commands'

describe('slash commands', () => {
  it('leaves ordinary messages alone', () => {
    expect(expandSlash('Make the hero bolder')).toEqual({ prompt: 'Make the hero bolder', command: null })
    expect(expandSlash('/unknown thing').command).toBeNull()
  })

  it('expands /variants with a count, clamped, and keeps extra direction', () => {
    const r = expandSlash('/variants 4 try a darker palette')
    expect(r.command).toBe('/variants 4')
    expect(r.prompt).toContain('Make 4 distinct design directions')
    expect(r.prompt).toContain('Also: try a darker palette')
    expect(expandSlash('/variants 40').command).toBe('/variants 8')
    expect(expandSlash('/variants').command).toBe('/variants 3')
  })

  it('critique changes nothing; export picks the format', () => {
    expect(expandSlash('/critique').prompt).toContain('Do not change anything')
    expect(expandSlash('/export svg').command).toBe('/export svg')
    expect(expandSlash('/export').command).toBe('/export png')
  })

  it('matches by prefix', () => {
    expect(matchSlash('va').map((c) => c.name)).toEqual(['variants'])
    expect(matchSlash('').length).toBe(5)
  })
})
