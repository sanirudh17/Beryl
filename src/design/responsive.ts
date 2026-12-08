// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Breakpoints (D-162): a layer's `bp-<width>` link holds declarations for frames narrower than the
 * width. Frames are containers, so a frame resized to a phone width, or its phone mirror, takes
 * them. The frame runtime builds the same CSS itself; this is for static documents.
 */

export function responsiveCss(nodes: Iterable<{ id: string; link?: [string, string][] | null }>): string {
  const by = new Map<number, string>()
  for (const n of nodes)
    for (const [k, v] of n.link ?? []) {
      if (!k.startsWith('bp-')) continue
      const w = Number(k.slice(3))
      const decls = v
        .split(';')
        .filter(Boolean)
        .map((d) => `${d}!important`)
        .join(';')
      by.set(w, `${by.get(w) ?? ''}[data-b-id="${n.id}"]{${decls}}`)
    }
  return [...by]
    .sort((a, b) => b[0] - a[0])
    .map(([w, r]) => `@container (max-width: ${w}px){${r}}`)
    .join('')
}

/** `a:1;b:2` as a map, and back. */
export const parseDecls = (v: string | undefined) =>
  new Map(
    (v ?? '')
      .split(';')
      .map((d) => d.trim())
      .filter(Boolean)
      .map((d) => [d.slice(0, d.indexOf(':')).trim(), d.slice(d.indexOf(':') + 1).trim()] as [string, string]),
  )
export const declsText = (m: Map<string, string>) => [...m].map(([k, v]) => `${k}:${v}`).join(';')
