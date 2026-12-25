// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from 'vitest'
import { weave } from './weave'

const say = (s: string) => s.split(' ').map((text, i) => ({ text, start: i * 0.4, end: i * 0.4 + 0.3 }))
const at = (name: string, t: number) => ({ id: name, name, at: t })

test('a click lands on the word that points', () => {
  expect(weave(say('Make this bigger and move it next to that.'), [at('Card', 0.9), at('Hero', 3.6)])).toBe(
    'Make this @Card bigger and move it next to that @Hero.',
  )
})
test('two clicks take two pointing words', () => {
  expect(weave(say('Swap this and this'), [at('A', 0.5), at('B', 1.0)])).toBe('Swap this @A and this @B')
})
test('without a pointing word it stands where it was clicked, and once', () => {
  expect(weave(say('Rounder corners please'), [at('Button', 0.5), at('Button', 0.9)])).toBe(
    'Rounder corners @Button please',
  )
  expect(weave(say('Fix the spacing'), [at('Nav', -0.2)])).toBe('@Nav Fix the spacing')
  expect(weave([], [at('Nav', 1)])).toBe('@Nav')
})
