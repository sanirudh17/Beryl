// SPDX-License-Identifier: AGPL-3.0-only
/**
 * How the command palette matches what is typed (D-204). cmdk's own match took any letters in
 * order, wherever they fell ("se" found "Copy frame as PNG" and "Close tab"), so the list looked
 * random. Here a command matches by its words: the label starting with the text first, then a
 * word starting with it, then the text anywhere in the label, then its keywords, its group and
 * the first letters of its words. Each typed word has to match; scattered letters never do.
 */

/** Joins a label and its group into one cmdk value; `matchScore` splits them again. */
export const SEP = ' • '

const words = (s: string) =>
  s
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)

/** How well one typed word matches; 0 for not at all. */
function termScore(term: string, label: string, keywords: string[], group: string): number {
  const l = label.toLowerCase()
  const lw = words(label)
  if (l.startsWith(term)) return 1
  if (lw.some((w) => w.startsWith(term))) return 0.85
  if (term.length >= 4 && l.includes(term)) return 0.65
  if (keywords.some((k) => words(k).some((w) => w.startsWith(term)))) return 0.55
  if (words(group).some((w) => w.startsWith(term))) return 0.4
  // Initials: "kbs" for "Keyboard shortcuts"? Only as a whole run of word starts.
  if (
    term.length >= 2 &&
    lw
      .map((w) => w[0])
      .join('')
      .startsWith(term)
  )
    return 0.35
  return 0
}

/** cmdk filter: 0 hides the command; higher sorts it nearer the top. */
export function matchScore(value: string, search: string, keywords: string[] = []): number {
  const terms = words(search)
  if (!terms.length) return 1
  const at = value.lastIndexOf(SEP)
  const label = at < 0 ? value : value.slice(0, at)
  const group = at < 0 ? '' : value.slice(at + SEP.length)
  let total = 0
  for (const t of terms) {
    const s = termScore(t, label, keywords, group)
    if (!s) return 0
    total += s
  }
  return total / terms.length
}
