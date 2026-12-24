// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Loaded text (pictures as data: URLs) by key, up to a total length: past it the least recently
 * used go first (D-258). What a frame already shows is not affected; it is read again if needed.
 */
export class TextCache {
  private items = new Map<string, { value: Promise<string | null>; size: number }>()
  private total = 0

  constructor(private readonly max: number) {}

  get(key: string, load: () => Promise<string | null>): Promise<string | null> {
    const had = this.items.get(key)
    if (had) {
      this.items.delete(key)
      this.items.set(key, had)
      return had.value
    }
    const item = { value: load(), size: 0 }
    this.items.set(key, item)
    void item.value.then(
      (s) => this.loaded(key, item, s?.length ?? 0),
      () => this.items.delete(key),
    )
    return item.value
  }

  private loaded(key: string, item: { size: number }, size: number) {
    if (this.items.get(key) !== item) return
    item.size = size
    this.total += size
    for (const [k, old] of this.items) {
      if (this.total <= this.max) break
      if (old === item || !old.size) continue
      this.total -= old.size
      this.items.delete(k)
    }
  }
}
