// SPDX-License-Identifier: AGPL-3.0-only
import { readFileSync } from 'node:fs'
import { expect, type Page, test } from '@playwright/test'

/**
 * The anti-slop lint rules (D-196) run the same script the render window runs (src-tauri/src/mcp/lint.rs),
 * here on fixture frames in a real browser.
 */
const source = readFileSync(new URL('../src-tauri/src/mcp/lint.rs', import.meta.url), 'utf8')
const LINT = source.split('pub const LINT: &str = r#"')[1]?.split('"#;')[0] ?? ''
const RULES = Object.fromEntries(
  [
    'slop-purple-gradient',
    'slop-emoji',
    'slop-glow-text',
    'slop-button-glow',
    'slop-nested-glass',
    'slop-stock-name',
    'slop-feature-trio',
    'slop-eyebrow',
    'slop-card-soup',
  ].map((r) => [r, 'warning']),
)

async function lint(page: Page, html: string): Promise<string[]> {
  await page.setContent(`<!doctype html><html><body style="margin:0">${html}</body></html>`)
  return page.evaluate(
    ([body, rules]) => {
      const run = new Function('d', 'arg', body as string)
      const r = run(document, { rules, target: 24, scope: null }) as { findings: { rule: string }[] }
      return r.findings.map((f) => f.rule)
    },
    [LINT, RULES] as const,
  )
}

let n = 0
const id = () => `data-b-id="l${n++}"`
const frame = (inner: string) =>
  `<div ${id()} style="width:1200px;padding:40px;background:#fff;font-family:sans-serif">${inner}</div>`
const card = (t: string) =>
  `<div ${id()} style="width:300px;height:180px"><svg width="24" height="24"></svg><h3>${t}</h3><p>Short line about ${t}.</p></div>`

test.describe('anti-slop lint rules', () => {
  test('script was found', () => expect(LINT.length).toBeGreaterThan(1000))

  test('purple gradient: flagged; a warm gradient and a pure blue one are not', async ({ page }) => {
    const g = (a: string, b: string) =>
      `<div ${id()} style="height:80px;background:linear-gradient(90deg,${a},${b})"></div>`
    expect(await lint(page, frame(g('#6366f1', '#a855f7')))).toContain('slop-purple-gradient')
    expect(await lint(page, frame(g('#3b82f6', '#8b5cf6')))).toContain('slop-purple-gradient')
    expect(await lint(page, frame(g('#f97316', '#facc15')))).not.toContain('slop-purple-gradient')
    expect(await lint(page, frame(g('#0ea5e9', '#2563eb')))).not.toContain('slop-purple-gradient')
    expect(await lint(page, frame(g('#f5f5f5', '#e5e5e5')))).not.toContain('slop-purple-gradient')
  })

  test('emoji: flagged in headings and buttons, not in body copy', async ({ page }) => {
    expect(await lint(page, frame(`<h2 ${id()}>🚀 Ship faster</h2>`))).toContain('slop-emoji')
    expect(await lint(page, frame(`<button ${id()}>Get started ✨</button>`))).toContain('slop-emoji')
    expect(await lint(page, frame(`<p ${id()}>We shipped it 🎉 last week.</p>`))).not.toContain('slop-emoji')
    expect(await lint(page, frame(`<h2 ${id()}>Ship faster</h2>`))).not.toContain('slop-emoji')
  })

  test('glow text: a centred blurred shadow is flagged; an offset shadow is not', async ({ page }) => {
    expect(await lint(page, frame(`<h1 ${id()} style="text-shadow:0 0 24px #8b5cf6">Glow</h1>`))).toContain(
      'slop-glow-text',
    )
    expect(await lint(page, frame(`<h1 ${id()} style="text-shadow:0 2px 4px rgba(0,0,0,.2)">Lift</h1>`))).not.toContain(
      'slop-glow-text',
    )
  })

  test('stock names and lorem ipsum: flagged; real names are not', async ({ page }) => {
    expect(await lint(page, frame(`<p ${id()}>"Changed how we work." — Sarah Chen, CTO</p>`))).toContain(
      'slop-stock-name',
    )
    expect(await lint(page, frame(`<p ${id()}>Lorem ipsum dolor sit amet</p>`))).toContain('slop-stock-name')
    expect(await lint(page, frame(`<p ${id()}>Ines Okafor, head of ops at Tallow</p>`))).not.toContain(
      'slop-stock-name',
    )
    expect(await lint(page, frame(`<p ${id()}>Sarah Chenoweth</p>`))).not.toContain('slop-stock-name')
  })

  test('feature trio: three identical icon-title-line cards are flagged; mixed cards are not', async ({ page }) => {
    const row = (inner: string) => `<div ${id()} style="display:flex;gap:24px">${inner}</div>`
    expect(await lint(page, frame(row(card('Fast') + card('Secure') + card('Simple'))))).toContain('slop-feature-trio')
    const lead = `<div ${id()} style="width:520px;height:180px"><h3>Fast</h3><p>One big lead card.</p></div>`
    expect(await lint(page, frame(row(lead + card('Secure') + card('Simple'))))).not.toContain('slop-feature-trio')
  })

  test('card soup: boxes in boxes, or boxes everywhere, are flagged; one grid of cards is not', async ({ page }) => {
    const box = (t: string, inner = '') =>
      `<div ${id()} style="width:320px;padding:20px;border:1px solid #e5e5e5;border-radius:12px"><h3 ${id()}>${t}</h3><p ${id()}>About ${t}.</p>${inner}</div>`
    const plain = (t: string) =>
      `<div ${id()} style="width:320px;padding:20px"><h3 ${id()}>${t}</h3><p ${id()}>About ${t}.</p></div>`
    const row = (inner: string) =>
      `<section ${id()} style="display:flex;gap:24px;margin-bottom:32px">${inner}</section>`
    // A box inside a box.
    expect(await lint(page, frame(row(box('Plan', box('Inner')))))).toContain('slop-card-soup')
    // Boxes in every section.
    const soup = row(box('A') + box('B')) + row(box('C') + box('D')) + row(box('E') + box('F'))
    expect(await lint(page, frame(`<h1 ${id()}>Title</h1>` + soup))).toContain('slop-card-soup')
    // One grid of six products under open sections is fine.
    const grid = row(box('One') + box('Two') + box('Three') + box('Four') + box('Five') + box('Six'))
    const open = row(plain('Story') + plain('Craft')) + row(plain('Team') + plain('Visit'))
    expect(await lint(page, frame(`<h1 ${id()}>Shop</h1>` + open + grid))).not.toContain('slop-card-soup')
    // The same layout without boxes.
    expect(
      await lint(
        page,
        frame(row(plain('A') + plain('B')) + row(plain('C') + plain('D')) + row(plain('E') + plain('F'))),
      ),
    ).not.toContain('slop-card-soup')
  })

  test('eyebrow: a short tracked uppercase label right above a heading is flagged', async ({ page }) => {
    const eyebrow = `<span ${id()} style="display:block;text-transform:uppercase;letter-spacing:.12em;font-size:12px">Why us</span>`
    expect(await lint(page, frame(`<div ${id()}>${eyebrow}<h2 ${id()}>Built for teams</h2></div>`))).toContain(
      'slop-eyebrow',
    )
    expect(await lint(page, frame(`<div ${id()}>${eyebrow}<p ${id()}>Body text here.</p></div>`))).not.toContain(
      'slop-eyebrow',
    )
  })

  test('button glow: a coloured or light halo is flagged; elevation and focus rings are not', async ({ page }) => {
    const btn = (shadow: string) =>
      frame(`<button ${id()} style="padding:10px 16px;box-shadow:${shadow}">Save</button>`)
    expect(await lint(page, btn('0 0 24px rgba(124,58,237,.55)'))).toContain('slop-button-glow')
    expect(await lint(page, btn('0 0 18px 4px rgba(255,255,255,.5)'))).toContain('slop-button-glow')
    expect(await lint(page, btn('0 2px 12px rgba(0,0,0,.08)'))).not.toContain('slop-button-glow')
    expect(await lint(page, btn('0 1px 2px rgba(15,23,42,.12), 0 4px 16px rgba(15,23,42,.08)'))).not.toContain(
      'slop-button-glow',
    )
    expect(await lint(page, btn('0 0 0 3px rgba(59,130,246,.45)'))).not.toContain('slop-button-glow')
    expect(await lint(page, btn('inset 0 1px 0 rgba(255,255,255,.4)'))).not.toContain('slop-button-glow')
  })

  test('nested glass: glass inside a glass shell is flagged; a quiet button on glass is not', async ({ page }) => {
    const shell = (inner: string, mat = 'preset: regular') =>
      frame(`<div ${id()} data-b-material="${mat}" style="padding:24px">${inner}</div>`)
    expect(await lint(page, shell(`<button ${id()} style="backdrop-filter:blur(12px)">Save</button>`))).toContain(
      'slop-nested-glass',
    )
    expect(await lint(page, shell(`<div ${id()} data-b-material="preset: frosted">Panel</div>`))).toContain(
      'slop-nested-glass',
    )
    expect(
      await lint(page, shell(`<button ${id()} style="background:rgba(255,255,255,.08)">Save</button>`)),
    ).not.toContain('slop-nested-glass')
    expect(
      await lint(page, shell(`<div ${id()} data-b-material="kind: shader; shader: warp">Wave</div>`, 'preset: clear')),
    ).not.toContain('slop-nested-glass')
  })
})
