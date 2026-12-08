// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { animationValue, parseAnimation } from './motion'

const names = ['rise', 'pulse']

describe('animation shorthand (D-160)', () => {
  it('reads and writes the fields the inspector shows', () => {
    expect(parseAnimation('rise 320ms ease-out both', names)).toEqual({
      name: 'rise',
      duration: 320,
      delay: 0,
      easing: 'ease-out',
      repeat: 'once',
    })
    expect(parseAnimation('pulse 2s cubic-bezier(.2, .8, .2, 1) 100ms infinite', names)).toEqual({
      name: 'pulse',
      duration: 2000,
      delay: 100,
      easing: 'cubic-bezier(.2, .8, .2, 1)',
      repeat: 'loop',
    })
    expect(parseAnimation('1s var(--ease) infinite alternate pulse', names)?.repeat).toBe('alternate')
    expect(parseAnimation('none', names)).toBeNull()
    expect(animationValue({ name: 'rise', duration: 1000, delay: 0, easing: 'ease', repeat: 'alternate' })).toBe(
      'rise 1s ease infinite alternate both',
    )
    const a = { name: 'pulse', duration: 1600, delay: 250, easing: 'ease-in-out', repeat: 'loop' as const }
    expect(parseAnimation(animationValue(a), names)).toEqual(a)
  })
})
