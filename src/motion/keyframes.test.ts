// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from 'vitest'
import {
  dropKey,
  independent,
  moveKey,
  parseSteps,
  setKey,
  shown,
  stepsCss,
  stretch,
  tracksOf,
  typed,
  valueAt,
} from './keyframes'

const rise = 'from{opacity:0;transform:translateY(12px)}to{opacity:1;transform:none}'

test('a built-in motion becomes tracks of its own', () => {
  const s = independent(parseSteps(rise))
  expect(tracksOf(s)).toEqual([
    {
      prop: 'opacity',
      keys: [
        { at: 0, value: '0' },
        { at: 100, value: '1' },
      ],
    },
    {
      prop: 'translate',
      keys: [
        { at: 0, value: '0px 12px' },
        { at: 100, value: '0px 0px' },
      ],
    },
  ])
  expect(stepsCss(s)).toBe('0%{opacity:0;translate:0px 12px}100%{opacity:1;translate:0px 0px}')
  // One it cannot take apart stays whole.
  expect(stepsCss(independent(parseSteps('to{transform:skewX(4deg)}')))).toBe('100%{transform:skewX(4deg)}')
})
test('keys are set, moved and dropped by property', () => {
  let s = independent(parseSteps(rise))
  s = setKey(s, 'opacity', 50, '0.8')
  expect(tracksOf(s)[0]?.keys).toHaveLength(3)
  expect(tracksOf(s)[1]?.keys).toHaveLength(2)
  s = moveKey(s, 'translate', 100, 60)
  expect(stepsCss(s)).toBe('0%{opacity:0;translate:0px 12px}50%{opacity:0.8}60%{translate:0px 0px}100%{opacity:1}')
  s = dropKey(dropKey(s, 'translate', 0), 'translate', 60)
  expect(tracksOf(s).map((t) => t.prop)).toEqual(['opacity'])
})
test('an easing goes with the key it leaves from', () => {
  const s = moveKey(parseSteps('0%{opacity:0;animation-timing-function:linear}100%{opacity:1}'), 'opacity', 0, 20)
  expect(stepsCss(s)).toBe('20%{opacity:0;animation-timing-function:linear}100%{opacity:1}')
})
test('values between keys, and a longer duration', () => {
  const t = tracksOf(independent(parseSteps(rise)))
  expect(valueAt(t[1]?.keys ?? [], 25, '')).toBe('0px 9px')
  expect(valueAt([{ at: 50, value: '0.5' }], 25, '1')).toBe('0.75')
  expect(stretch(parseSteps('0%{opacity:0}100%{opacity:1}'), 400, 800).map((s) => s.at)).toEqual([0, 50])
})
test('values as people write them', () => {
  for (const [p, css, text] of [
    ['opacity', '0.4', '40%'],
    ['translate', '0px 12px', '0, 12'],
    ['scale', '0.94', '94%'],
    ['rotate', '8deg', '8°'],
    ['filter', 'blur(4px)', '4'],
  ] as const) {
    expect(shown(p, css)).toBe(text)
    expect(typed(p, text)).toBe(css)
  }
  expect(typed('background-color', 'tomato')).toBe('tomato')
})
