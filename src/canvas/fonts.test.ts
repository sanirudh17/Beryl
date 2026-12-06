// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { familiesIn } from './fonts'

describe('familiesIn', () => {
  it('reads families from font-family and the font shorthand', () => {
    expect(familiesIn('"DM Sans", sans-serif')).toEqual(['DM Sans'])
    expect(familiesIn('600 60px/1.04 Inter, system-ui, sans-serif')).toEqual(['Inter'])
    expect(familiesIn('italic 400 18px Fraunces, serif')).toEqual(['Fraunces'])
    expect(familiesIn('Comic Sans MS, cursive')).toEqual([])
  })
})
