// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import type { Token_Serialize as Token } from '../bindings'
import { usedTokenFamilies } from './system'

const fontToken = (name: string, light: string): Token => ({
  name,
  kind: 'font',
  light,
  dark: null,
  group: null,
  description: null,
  typography: null,
  modes: {},
  updated: 0,
  by: 'user:local',
})

const typeToken = (name: string, family: string): Token => ({
  name,
  kind: 'typography',
  light: `600 24px/1.2 "${family}", sans-serif`,
  dark: null,
  group: null,
  description: null,
  typography: { family, size: '24px', weight: '600', lineHeight: '1.2', tracking: '' },
  modes: {},
  updated: 0,
  by: 'user:local',
})

describe('usedTokenFamilies', () => {
  const tokens = [
    fontToken('font-sans', 'Manrope, sans-serif'),
    fontToken('font-mono', '"JetBrains Mono", monospace'),
    fontToken('font-alias', 'var(--font-sans)'),
    typeToken('heading-1', 'Fraunces'),
  ]

  it('returns only token font families referenced by the frame nodes', () => {
    const nodes = [
      { style: [['font-family', 'var(--font-mono)']] as [string, string][], attrs: [], text: [], svg: null },
      { style: [['color', 'var(--accent)']] as [string, string][], attrs: [], text: [], svg: null },
    ]
    expect(usedTokenFamilies(nodes, tokens)).toEqual(['JetBrains Mono'])
  })

  it('follows token aliases, rich-text span marks and inline SVG references', () => {
    const nodes = [
      {
        style: [] as [string, string][],
        attrs: [],
        text: [{ marks: { span: 'font-family: var(--font-alias)' } }],
        svg: '<svg><text style="font: var(--heading-1)">hi</text></svg>',
      },
    ]
    expect(new Set(usedTokenFamilies(nodes, tokens))).toEqual(new Set(['Manrope', 'Fraunces']))
  })

  it('returns empty when no nodes reference var(--...)', () => {
    const nodes = [
      { style: [['font-family', 'Inter, sans-serif']] as [string, string][], attrs: [], text: [], svg: null },
    ]
    expect(usedTokenFamilies(nodes, tokens)).toEqual([])
  })

  it('terminates on cyclic token aliases', () => {
    const cyclic = [fontToken('a', 'var(--b)'), fontToken('b', 'var(--a)'), fontToken('c', 'Inter')]
    const nodes = [{ style: [['font-family', 'var(--a)']] as [string, string][], attrs: [], text: [], svg: null }]
    expect(usedTokenFamilies(nodes, cyclic)).toEqual([])
  })
})
