// SPDX-License-Identifier: AGPL-3.0-only
/** What was said and what was pointed at, as one message (D-270). */

export interface Word {
  text: string
  /** Seconds from the start. */
  start: number
  end: number
}
export interface Pointed {
  id: string
  name: string
  at: number
}

/** Words that stand for the thing being pointed at. */
const POINTS = /^(this|that|these|those|here|there|it|one)$/i
const bare = (s: string) => s.replace(/[^\p{L}\p{N}']/gu, '')

/**
 * "Make this bigger" with a click on the card reads "Make this @Card bigger". A mention goes after
 * the pointing word nearest the click (people click up to a second or two around it), else after
 * the word being said. Two clicks never share a pointing word while another is free.
 */
export function weave(words: Word[], points: Pointed[]): string {
  const after = new Map<number, string[]>()
  const taken = new Set<number>()
  // Clicking the same layer again while talking about it says nothing new.
  const clicks = points.filter((p, i) => p.id !== points[i - 1]?.id)
  for (const p of clicks) {
    let best = -1
    let far = 2.5
    words.forEach((w, i) => {
      const d = p.at < w.start ? w.start - p.at : p.at > w.end ? p.at - w.end : 0
      if (POINTS.test(bare(w.text)) && !taken.has(i) && d < far) {
        best = i
        far = d
      }
    })
    if (best >= 0) taken.add(best)
    else {
      best = words.findLastIndex((w) => w.start <= p.at)
      // Mid-sentence the name waits for the end of the word; before any word it leads.
    }
    after.set(best, [...(after.get(best) ?? []), `@${p.name}`])
  }
  const out: string[] = [...(after.get(-1) ?? [])]
  words.forEach((w, i) => {
    const names = after.get(i)
    const t = w.text.trim()
    if (!names) {
      out.push(t)
      return
    }
    // The name stands before the comma or stop that ends the word.
    const tail = /[.,!?;:]+$/.exec(t)?.[0] ?? ''
    out.push(`${t.slice(0, t.length - tail.length)} ${names.join(' ')}${tail}`)
  })
  return out.filter(Boolean).join(' ')
}
