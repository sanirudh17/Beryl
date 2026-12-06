// SPDX-License-Identifier: AGPL-3.0-only
/** Document types as the webview sees them (generated from the Rust engine). */

import type {
  DocPatch_Serialize,
  FrameBox as FrameBoxRaw,
  NodeData_Serialize,
  Op_Deserialize,
  OpsResult,
  PageInfo,
  Run_Serialize,
} from '../bindings'

export type NodeData = NodeData_Serialize
export type DocPatch = DocPatch_Serialize
export type Op = Op_Deserialize
export type Run = Run_Serialize
export type { OpsResult, PageInfo }

export interface Box {
  x: number
  y: number
  w: number
  h: number
}

export const toBox = (f: FrameBoxRaw | null | undefined): Box => ({
  x: f?.x ?? 0,
  y: f?.y ?? 0,
  w: f?.w ?? 0,
  h: f?.h ?? 0,
})

/** A node's style as a lookup (declarations keep their written order in `node.style`). */
export function styleOf(n: NodeData | undefined): Record<string, string> {
  const out: Record<string, string> = {}
  for (const [k, v] of n?.style ?? []) out[k] = v
  return out
}

export function attrOf(n: NodeData | undefined, name: string): string | undefined {
  return n?.attrs.find(([k]) => k === name)?.[1]
}

export const runsText = (runs: Run[]) => runs.map((r) => (r.br ? '\n' : r.text)).join('')

/** Human name for a layer: its own name, else what it is. */
export function layerName(n: NodeData): string {
  if (n.name) return n.name
  if (n.kind === 'frame') return 'Frame'
  if (n.kind === 'text') {
    const t = runsText(n.text).trim().replace(/\s+/g, ' ')
    if (t) return t.length > 40 ? `${t.slice(0, 40)}…` : t
  }
  if (n.kind === 'svg') return 'Vector'
  const TAGS: Record<string, string> = {
    div: 'Box',
    section: 'Section',
    header: 'Header',
    footer: 'Footer',
    nav: 'Nav',
    main: 'Main',
    aside: 'Aside',
    article: 'Article',
    button: 'Button',
    a: 'Link',
    img: 'Image',
    ul: 'List',
    ol: 'List',
    li: 'Item',
    input: 'Input',
    form: 'Form',
    p: 'Text',
    span: 'Text',
    '#text': 'Text',
  }
  return TAGS[n.tag] ?? (/^h[1-6]$/.test(n.tag) ? `Heading ${n.tag[1]}` : n.tag)
}
