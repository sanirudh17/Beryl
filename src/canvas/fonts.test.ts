// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { type Font, familiesIn, pickerFonts } from './fonts'

describe('familiesIn', () => {
  it('reads families from font-family and the font shorthand', () => {
    expect(familiesIn('"DM Sans", sans-serif')).toEqual(['DM Sans'])
    expect(familiesIn('600 60px/1.04 Inter, system-ui, sans-serif')).toEqual(['Inter'])
    expect(familiesIn('italic 400 18px Fraunces, serif')).toEqual(['Fraunces'])
    expect(familiesIn('Comic Sans MS, cursive')).toEqual([])
  })
})

describe('pickerFonts', () => {
  const f = (family: string, category: Font['category']): Font => ({ family, category, faces: [], stack: family })
  it('lists project fonts, then the library, then the bundled ones, once per family', () => {
    const list = pickerFonts(
      [f('Brand Sans', 'Project')],
      [f('brand sans', 'Library'), f('Satoshi', 'Library'), f('Inter', 'Library')],
      [f('Inter', 'Sans'), f('Fraunces', 'Serif')],
    )
    expect(list.map((x) => `${x.category}:${x.family}`)).toEqual([
      'Project:Brand Sans',
      'Library:Satoshi',
      'Library:Inter',
      'Serif:Fraunces',
    ])
  })
})
