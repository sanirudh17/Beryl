// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Builds the icon and logo indexes agents search offline (`search_icons`, `search_logos`).
 *
 *   node scripts/build-icons.mjs
 *
 * Reads the open-licence packages in node_modules and writes one zlib-compressed JSON per set to
 * src-tauri/assets/icons/. Each set: { id, name, license, url, viewBox, attrs, icons: [[name, tags, body]] }
 * where body is the SVG's inner markup. Rerun after updating a package.
 */

import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { deflateSync } from 'node:zlib'

const NM = 'node_modules'
const OUT = 'src-tauri/assets/icons'
mkdirSync(OUT, { recursive: true })

/** The inner markup of an SVG file: no comments, no root element, whitespace collapsed. */
const inner = (svg) =>
  svg
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/^[\s\S]*?<svg[^>]*>/, '')
    .replace(/<\/svg>\s*$/, '')
    .replace(/<title>[\s\S]*?<\/title>/g, '')
    .replace(/\s+/g, ' ')
    .replace(/>\s+</g, '><')
    .replace(/\s*\/>/g, '/>')
    .trim()

const STROKE = {
  fill: 'none',
  stroke: 'currentColor',
  'stroke-width': '2',
  'stroke-linecap': 'round',
  'stroke-linejoin': 'round',
}

function write(set) {
  const json = JSON.stringify(set)
  const z = deflateSync(Buffer.from(json), { level: 9 })
  writeFileSync(join(OUT, `${set.id}.json.z`), z)
  console.log(
    `${set.id}: ${set.icons.length} icons, ${(json.length / 1024).toFixed(0)} KB → ${(z.length / 1024).toFixed(0)} KB`,
  )
}

// Lucide (ISC)
{
  const tags = JSON.parse(readFileSync(`${NM}/lucide-static/tags.json`, 'utf8'))
  const dir = `${NM}/lucide-static/icons`
  const icons = readdirSync(dir)
    .filter((f) => f.endsWith('.svg'))
    .map((f) => {
      const name = f.slice(0, -4)
      return [name, (tags[name] ?? []).join(' '), inner(readFileSync(join(dir, f), 'utf8'))]
    })
  write({
    id: 'lucide',
    name: 'Lucide',
    license: 'ISC',
    url: 'https://lucide.dev',
    viewBox: '0 0 24 24',
    attrs: STROKE,
    icons,
  })
}

// Tabler, outline (MIT)
{
  const meta = JSON.parse(readFileSync(`${NM}/@tabler/icons/icons.json`, 'utf8'))
  const dir = `${NM}/@tabler/icons/icons/outline`
  const icons = readdirSync(dir)
    .filter((f) => f.endsWith('.svg'))
    .map((f) => {
      const name = f.slice(0, -4)
      const m = meta[name]
      const body = inner(readFileSync(join(dir, f), 'utf8')).replace(
        /<path stroke="none" d="M0 0h24v24H0z" fill="none"\/>/,
        '',
      )
      return [name, [...(m?.tags ?? []), m?.category ?? ''].join(' ').trim(), body]
    })
  write({
    id: 'tabler',
    name: 'Tabler Icons',
    license: 'MIT',
    url: 'https://tabler.io/icons',
    viewBox: '0 0 24 24',
    attrs: STROKE,
    icons,
  })
}

// Phosphor, regular (MIT)
{
  const { icons: meta } = await import('@phosphor-icons/core')
  const dir = `${NM}/@phosphor-icons/core/assets/regular`
  const icons = meta.map((m) => [
    m.name,
    [...m.tags.filter((t) => !t.startsWith('*')), ...m.categories].join(' '),
    inner(readFileSync(join(dir, `${m.name}.svg`), 'utf8')),
  ])
  write({
    id: 'phosphor',
    name: 'Phosphor',
    license: 'MIT',
    url: 'https://phosphoricons.com',
    viewBox: '0 0 256 256',
    attrs: { fill: 'currentColor' },
    icons,
  })
}

// Simple Icons: brand logos (CC0 data; the marks are their owners' trademarks)
{
  const si = await import('simple-icons')
  const icons = Object.values(si)
    .filter((v) => v && typeof v === 'object' && v.slug && v.path)
    .map((v) => [v.slug, [v.title, ...(v.aliases?.aka ?? [])].join(' | '), v.path, v.hex])
  write({
    id: 'simple-icons',
    name: 'Simple Icons',
    license: 'CC0-1.0 (logos are trademarks of their owners)',
    url: 'https://simpleicons.org',
    viewBox: '0 0 24 24',
    attrs: {},
    icons,
  })
}
