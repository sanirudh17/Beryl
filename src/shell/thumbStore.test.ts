// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { createThumbCache, type ThumbBackend, type ThumbRecord } from './thumbStore'

function memBackend(): { backend: ThumbBackend; map: Map<string, ThumbRecord> } {
  const map = new Map<string, ThumbRecord>()
  const backend: ThumbBackend = {
    async get(key) {
      return map.get(key) ?? null
    },
    async put(rec) {
      map.set(rec.key, rec)
    },
    async allKeysByAge() {
      return [...map.values()].map((r) => ({ key: r.key, at: r.at })).sort((a, b) => a.at - b.at)
    },
    async del(keys) {
      for (const k of keys) map.delete(k)
    },
  }
  return { backend, map }
}

describe('minimap persistent thumb cache', () => {
  it('reads back written blobs and evicts oldest entries past the limit', async () => {
    const { backend, map } = memBackend()
    const cache = createThumbCache(backend, 3)

    const b1 = new Blob(['one'], { type: 'image/png' })
    const b2 = new Blob(['two'], { type: 'image/png' })
    const b3 = new Blob(['three'], { type: 'image/png' })
    const b4 = new Blob(['four'], { type: 'image/png' })

    await cache.write('k1', b1)
    await new Promise((r) => setTimeout(r, 4))
    await cache.write('k2', b2)
    await new Promise((r) => setTimeout(r, 4))
    await cache.write('k3', b3)
    // Touch k1 so k2 becomes the oldest.
    await new Promise((r) => setTimeout(r, 4))
    expect(await cache.read('k1')).toBe(b1)
    await new Promise((r) => setTimeout(r, 4))
    await cache.write('k4', b4)

    expect(map.size).toBe(3)
    expect(map.has('k2')).toBe(false)
    expect(await cache.read('k1')).toBe(b1)
    expect(await cache.read('k3')).toBe(b3)
    expect(await cache.read('k4')).toBe(b4)
    expect(await cache.read('missing')).toBeNull()
  })

  it('degrades silently when the storage backend fails', async () => {
    const broken: ThumbBackend = {
      async get() {
        throw new Error('quota')
      },
      async put() {
        throw new Error('quota')
      },
      async allKeysByAge() {
        throw new Error('quota')
      },
      async del() {
        throw new Error('quota')
      },
    }
    const cache = createThumbCache(broken, 3)
    await expect(cache.write('k1', new Blob(['x']))).resolves.toBeUndefined()
    await expect(cache.read('k1')).resolves.toBeNull()
  })
})
