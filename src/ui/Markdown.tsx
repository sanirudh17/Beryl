// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The Markdown agents write in chat (D-255): bold, italic, code, headings, lists and code blocks.
 * It builds React nodes, never HTML, so a reply cannot inject markup; a half-written reply still
 * reads while it streams.
 */

import type { ReactNode } from 'react'

const INLINE = /(`[^`\n]+`)|\*\*([^*\n]+?)\*\*|(?<![\w*])\*([^*\s][^*\n]*?)\*(?![\w*])|\[([^\]\n]+)\]\(([^)\s]+)\)/g

function inline(text: string): ReactNode[] {
  const out: ReactNode[] = []
  let last = 0
  for (const m of text.matchAll(INLINE)) {
    const at = m.index ?? 0
    if (at > last) out.push(text.slice(last, at))
    if (m[1])
      out.push(
        <code key={at} className="rounded-[4px] bg-[var(--hover)] px-1 py-px font-mono text-[11.5px]">
          {m[1].slice(1, -1)}
        </code>,
      )
    else if (m[2])
      out.push(
        <strong key={at} className="font-semibold">
          {inline(m[2])}
        </strong>,
      )
    else if (m[3]) out.push(<em key={at}>{m[3]}</em>)
    // The app opens no links from replies, so the address stays readable.
    else out.push(m[4] === m[5] ? m[5] : `${m[4]} (${m[5]})`)
    last = at + m[0].length
  }
  if (last < text.length) out.push(text.slice(last))
  return out
}

const BULLET = /^\s*[-*•]\s+/
const NUMBER = /^\s*(\d+)[.)]\s+/

export function Markdown({ text }: { text: string }) {
  const lines = text.replace(/\r\n/g, '\n').split('\n')
  const out: ReactNode[] = []
  for (let i = 0; i < lines.length; ) {
    const line = lines[i] as string
    const key = i
    if (!line.trim()) {
      i++
    } else if (line.trimStart().startsWith('```')) {
      const code: string[] = []
      for (i++; i < lines.length && !(lines[i] as string).trimStart().startsWith('```'); i++)
        code.push(lines[i] as string)
      i++
      out.push(
        <pre
          key={key}
          className="overflow-x-auto rounded-[8px] bg-surface-2 px-2.5 py-2 font-mono text-[11.5px] leading-[17px] [scrollbar-width:none]"
        >
          {code.join('\n')}
        </pre>,
      )
    } else if (/^#{1,6}\s/.test(line)) {
      out.push(
        <p key={key} className="pt-1 font-semibold">
          {inline(line.replace(/^#+\s+/, ''))}
        </p>,
      )
      i++
    } else if (BULLET.test(line) || NUMBER.test(line)) {
      const re = BULLET.test(line) ? BULLET : NUMBER
      const start = Number(line.match(NUMBER)?.[1] ?? 1)
      const items: { at: number; text: string }[] = []
      for (; i < lines.length && re.test(lines[i] as string); i++)
        items.push({ at: i, text: (lines[i] as string).replace(re, '') })
      const List = re === BULLET ? 'ul' : 'ol'
      out.push(
        <List
          key={key}
          start={re === NUMBER ? start : undefined}
          className={`space-y-1 pl-4 marker:text-ink-3 ${re === BULLET ? 'list-disc' : 'list-decimal'}`}
        >
          {items.map((it) => (
            <li key={it.at}>{inline(it.text)}</li>
          ))}
        </List>,
      )
    } else {
      const para: string[] = []
      for (
        ;
        i < lines.length &&
        (lines[i] as string).trim() &&
        !/^(\s*```|#{1,6}\s)/.test(lines[i] as string) &&
        !(para.length && (BULLET.test(lines[i] as string) || NUMBER.test(lines[i] as string)));
        i++
      )
        para.push(lines[i] as string)
      out.push(
        <p key={key} className="whitespace-pre-wrap">
          {inline(para.join('\n'))}
        </p>,
      )
    }
  }
  return <div className="flex flex-col gap-2 text-[12.5px] leading-[19px] break-words text-ink">{out}</div>
}
