// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Persistent LRU cache for minimap frame thumbnails, backed by IndexedDB so reopening Beryl
 * reuses already-rendered minimap pictures without spinning up the hidden render window.
 * Keys are content fingerprints (`wxh@scale sha256(html)`), so any edit invalidates naturally.
 * Fails silently when IndexedDB is unavailable or blocked.
 */

const DB_NAME = 'beryl-minimap-thumbs'
const STORE = 'thumbs'
const VERSION = 1
export const MAX_PERSISTED = 240

export interface ThumbRecord {
  key: string
  blob: Blob
  at: number
}

export interface ThumbBackend {
  get: (key: string) => Promise<ThumbRecord | null>
  put: (rec: ThumbRecord) => Promise<void>
  allKeysByAge: () => Promise<{ key: string; at: number }[]>
  del: (keys: string[]) => Promise<void>
}

let dbPromise: Promise<IDBDatabase | null> | null = null

function openDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === 'undefined') return Promise.resolve(null)
  if (!dbPromise) {
    dbPromise = new Promise((resolve) => {
      try {
        const req = indexedDB.open(DB_NAME, VERSION)
        req.onupgradeneeded = () => {
          const db = req.result
          if (!db.objectStoreNames.contains(STORE)) db.createObjectStore(STORE, { keyPath: 'key' })
        }
        req.onsuccess = () => resolve(req.result)
        req.onerror = () => resolve(null)
      } catch {
        resolve(null)
      }
    })
  }
  return dbPromise
}

function idbBackend(): ThumbBackend {
  return {
    async get(key) {
      const db = await openDb()
      if (!db) return null
      return new Promise((resolve) => {
        try {
          const tx = db.transaction(STORE, 'readonly')
          const req = tx.objectStore(STORE).get(key)
          req.onsuccess = () => resolve((req.result as ThumbRecord | undefined) ?? null)
          req.onerror = () => resolve(null)
        } catch {
          resolve(null)
        }
      })
    },
    async put(rec) {
      const db = await openDb()
      if (!db) return
      await new Promise<void>((resolve) => {
        try {
          const tx = db.transaction(STORE, 'readwrite')
          tx.objectStore(STORE).put(rec)
          tx.oncomplete = () => resolve()
          tx.onerror = () => resolve()
        } catch {
          resolve()
        }
      })
    },
    async allKeysByAge() {
      const db = await openDb()
      if (!db) return []
      return new Promise((resolve) => {
        try {
          const tx = db.transaction(STORE, 'readonly')
          const req = tx.objectStore(STORE).getAll()
          req.onsuccess = () => {
            const rows = ((req.result as ThumbRecord[] | undefined) ?? []).map((r) => ({ key: r.key, at: r.at }))
            rows.sort((a, b) => a.at - b.at)
            resolve(rows)
          }
          req.onerror = () => resolve([])
        } catch {
          resolve([])
        }
      })
    },
    async del(keys) {
      if (!keys.length) return
      const db = await openDb()
      if (!db) return
      await new Promise<void>((resolve) => {
        try {
          const tx = db.transaction(STORE, 'readwrite')
          const store = tx.objectStore(STORE)
          for (const k of keys) store.delete(k)
          tx.oncomplete = () => resolve()
          tx.onerror = () => resolve()
        } catch {
          resolve()
        }
      })
    },
  }
}

export function createThumbCache(backend: ThumbBackend, max = MAX_PERSISTED) {
  let writes = 0
  return {
    async read(key: string): Promise<Blob | null> {
      try {
        const rec = await backend.get(key)
        if (!rec) return null
        // Touch access timestamp lazily so frequently revisited projects stay warm.
        void backend.put({ key: rec.key, blob: rec.blob, at: Date.now() }).catch(() => {})
        return rec.blob
      } catch {
        return null
      }
    },
    async write(key: string, blob: Blob): Promise<void> {
      try {
        await backend.put({ key, blob, at: Date.now() })
        writes += 1
        // Prune periodically rather than scanning all records on every write.
        if (writes % 16 === 0 || max < 16) {
          const all = await backend.allKeysByAge()
          if (all.length > max) {
            await backend.del(all.slice(0, all.length - max).map((r) => r.key))
          }
        }
      } catch {
        // Persistence is best-effort; memory cache still holds the thumbnail.
      }
    },
  }
}

const persisted = createThumbCache(idbBackend())

export const readPersistedThumb = (key: string) => persisted.read(key)
export const writePersistedThumb = (key: string, blob: Blob) => persisted.write(key, blob)
