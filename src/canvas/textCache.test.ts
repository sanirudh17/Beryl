// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from 'vitest'
import { TextCache } from './textCache'

test('keeps what is used and lets the least recently used go', async () => {
  const cache = new TextCache(10)
  const loads: string[] = []
  const get = (k: string, text = 'xxxx') =>
    cache.get(k, async () => {
      loads.push(k)
      return text
    })
  await get('a')
  await get('b')
  await get('a')
  await get('c')
  await get('a')
  await get('c')
  expect(loads).toEqual(['a', 'b', 'c'])
  await get('b')
  expect(loads).toEqual(['a', 'b', 'c', 'b'])
  // One larger than the limit still loads, once.
  await get('big', 'x'.repeat(50))
  await get('big')
  expect(loads.filter((k) => k === 'big')).toHaveLength(1)
})
