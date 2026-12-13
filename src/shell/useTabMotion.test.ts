// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { withGhosts } from './useTabMotion'

describe('withGhosts', () => {
  it('puts a closed tab back after the tab it followed', () => {
    expect(withGhosts(['a', 'b', 'c'], ['a', 'c'], new Set(['b']))).toEqual(['a', 'b', 'c'])
  })
  it('keeps a closed first tab first', () => {
    expect(withGhosts(['a', 'b'], ['b'], new Set(['a']))).toEqual(['a', 'b'])
  })
  it('handles two neighbours closing together and a new tab opening', () => {
    expect(withGhosts(['a', 'b', 'c', 'd'], ['a', 'd', 'e'], new Set(['b', 'c']))).toEqual(['a', 'b', 'c', 'd', 'e'])
  })
})
