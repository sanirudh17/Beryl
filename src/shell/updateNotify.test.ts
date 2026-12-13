// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { compareVersions, shouldNotify } from './updateNotify'

describe('update popup rule', () => {
  it('compares versions by number, ignoring v and suffixes', () => {
    expect(compareVersions('v0.10.0', '0.9.9')).toBe(1)
    expect(compareVersions('0.1', '0.1.0')).toBe(0)
    expect(compareVersions('0.2.0-rc.1', '0.2.0')).toBe(0)
    expect(compareVersions('0.1.0', '0.1.1')).toBe(-1)
  })
  it('shows a newer release once, until a later one', () => {
    expect(shouldNotify('0.2.0', '0.1.0', null)).toBe(true)
    expect(shouldNotify('0.2.0', '0.1.0', '0.2.0')).toBe(false)
    expect(shouldNotify('0.3.0', '0.1.0', '0.2.0')).toBe(true)
    expect(shouldNotify('0.1.0', '0.1.0', null)).toBe(false)
    expect(shouldNotify('0.0.9', '0.1.0', null)).toBe(false)
  })
})
