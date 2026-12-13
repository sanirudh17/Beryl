// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { matchScore, SEP } from './paletteMatch'

const v = (label: string, group: string) => `${label}${SEP}${group}`

describe('palette matching', () => {
  it('never matches scattered letters', () => {
    expect(matchScore(v('Copy frame as PNG', 'File'), 'se')).toBe(0)
    expect(matchScore(v('Close tab', 'File'), 'se')).toBe(0)
    expect(matchScore(v('Version history', 'File'), 'se')).toBe(0)
  })
  it('ranks a label that starts with the text above a word inside it', () => {
    const start = matchScore(v('Settings: Appearance', 'Settings'), 'se')
    const word = matchScore(v('Select all', 'Edit'), 'sel')
    expect(start).toBe(1)
    expect(word).toBe(1)
    expect(matchScore(v('Copy selection for Figma', 'Edit'), 'sel')).toBeLessThan(1)
  })
  it('needs every word, in any order', () => {
    expect(matchScore(v('Automatic backups: Weekly', 'Settings'), 'backups weekly')).toBeGreaterThan(0)
    expect(matchScore(v('Automatic backups: Weekly', 'Settings'), 'backups monthly')).toBe(0)
  })
  it('uses keywords, the group and initials, below the label', () => {
    expect(matchScore(v('Backups…', 'Settings'), 'restore', ['restore'])).toBeGreaterThan(0)
    expect(matchScore(v('Settings: Library', 'Settings'), 'fonts', ['fonts'])).toBeGreaterThan(0)
    expect(matchScore(v('Keyboard shortcuts', 'Settings'), 'ks')).toBeGreaterThan(0)
    expect(matchScore(v('Keyboard shortcuts', 'Settings'), 'ks')).toBeLessThan(
      matchScore(v('Keyboard shortcuts', 'Settings'), 'key'),
    )
  })
})
