// SPDX-License-Identifier: AGPL-3.0-only
import { readFileSync } from 'node:fs'
import { expect, type Page, test } from '@playwright/test'

/**
 * capture_component (D-200) runs src-tauri/src/capture.js in a hidden window on a live page; here
 * it runs on fixture pages in a real browser.
 */
const CAPTURE = readFileSync(new URL('../src-tauri/src/capture.js', import.meta.url), 'utf8')

type Captured = {
  html: string
  width: number
  height: number
  notes: string[]
  keyframes: number
  pseudo: number
  states: { state: string; name: string; styles: Record<string, string> }[]
  hasDark: boolean
  error?: string
}

async function capture(page: Page, body: string, args: { selector?: string; theme?: string } = {}): Promise<Captured> {
  await page.setContent(`<!doctype html><html><head></head><body style="margin:0">${body}</body></html>`)
  await page.evaluate(
    ([src, a]) => {
      // capture.js ends with `})(ARGS)`: give it ARGS as a parameter.
      ;(window as unknown as { __berylCapture: unknown }).__berylCapture = null
      new Function('ARGS', src as string)(a)
    },
    [CAPTURE, { selector: null, theme: null, ...args }] as const,
  )
  await page.waitForFunction(() => (window as unknown as { __berylCapture: unknown }).__berylCapture)
  return page.evaluate(() => JSON.parse((window as unknown as { __berylCapture: string }).__berylCapture))
}

test.describe('capture_component', () => {
  test('a pseudo-element becomes a real span and :hover becomes a state', async ({ page }) => {
    const c = await capture(
      page,
      `<style>.btn{display:inline-flex;gap:6px;padding:8px 14px;border-radius:8px;background:#111;color:#fff;font:500 14px sans-serif}
       .btn::before{content:"→";color:#7dd3fc}
       .btn:hover{background:#333}</style>
       <div id="demo" style="padding:24px;border:1px solid #ddd;border-radius:12px;width:300px"><button class="btn">Continue</button></div>`,
      { selector: '#demo' },
    )
    expect(c.html).toContain('data-b-name="::before"')
    expect(c.html).toContain('→')
    expect(c.pseudo).toBe(1)
    const hover = c.states.find((s) => s.state === 'hover')
    expect(hover?.styles['background-color']).toBe('rgb(51, 51, 51)')
    expect(c.html).toContain(`data-b-name="${hover?.name}"`)
  })

  test('keyframes the component uses are kept, with the animation on the element', async ({ page }) => {
    const c = await capture(
      page,
      `<style>@keyframes spin{to{transform:rotate(360deg)}} @keyframes unused{to{opacity:0}}
       .spinner{width:24px;height:24px;border:3px solid #ccc;border-top-color:#111;border-radius:50%;animation:spin .8s linear infinite}</style>
       <div id="demo" style="padding:24px;width:200px;border-radius:12px;border:1px solid #eee"><div class="spinner"></div></div>`,
      { selector: '#demo' },
    )
    expect(c.html).toContain('@keyframes spin')
    expect(c.html).not.toContain('unused')
    expect(c.html).toContain('animation-name: spin')
    expect(c.html).toContain('animation-iteration-count: infinite')
    expect(c.keyframes).toBe(1)
  })

  test('SVG drawn by CSS keeps its colours, as var(--token, value) for :root tokens', async ({ page }) => {
    const c = await capture(
      page,
      `<style>:root{--chart-1:#2563eb;--chart-2:oklch(0.7 0.15 150)} .bar{fill:var(--chart-1)} .line{stroke:var(--chart-2);stroke-width:2px;fill:none}</style>
       <div id="demo" style="padding:16px;width:320px;border:1px solid #eee;border-radius:12px">
       <svg viewBox="0 0 100 50" width="300" height="150"><rect class="bar" x="10" y="10" width="20" height="40"/><path class="line" d="M0 40 L50 10 L100 30"/></svg></div>`,
      { selector: '#demo' },
    )
    expect(c.html).toMatch(/fill="var\(--chart-1, rgb\(37, 99, 235\)\)"/)
    expect(c.html).toMatch(/stroke="var\(--chart-2, /)
    expect(c.html).not.toContain('class=')
  })

  test('a canvas becomes a still image, with a note', async ({ page }) => {
    const c = await capture(
      page,
      `<div id="demo" style="padding:16px;width:260px;border:1px solid #eee;border-radius:12px"><canvas id="cv" width="200" height="100"></canvas></div>
       <script>const x=document.getElementById('cv').getContext('2d');for(let i=0;i<40;i++){x.fillStyle='hsl('+i*9+',70%,50%)';x.fillRect(i*5,100-i*2,4,i*2)}</script>`,
      { selector: '#demo' },
    )
    expect(c.notes.join(' ')).toMatch(/canvas/)
    expect(c.html).toContain('src="data:image/png')
  })

  test('without a selector, the demo box is found; dark mode follows the html.dark switch', async ({ page }) => {
    const page1 = `<style>.dark .card{background:#0a0a0a;color:#fafafa} .card{background:#fff;color:#111}</style>
       <header style="height:60px">Docs</header><main><h1>Area chart</h1><p>Some prose about it.</p>
       <div class="preview card" style="padding:24px;width:480px;border:1px solid #ddd;border-radius:12px"><svg width="400" height="160"><rect width="40" height="80" y="80"/></svg></div></main>`
    const light = await capture(page, page1, { theme: 'light' })
    expect(light.hasDark).toBe(true)
    // The border box: 480 + 2 × 24 padding + 2 × 1 border.
    expect(light.width).toBe(530)
    expect(light.html).toContain('width: 530px; box-sizing: border-box')
    expect(light.html).toContain('background-color: rgb(255, 255, 255)')
    const dark = await capture(page, page1, { theme: 'dark' })
    expect(dark.html).toContain('background-color: rgb(10, 10, 10)')
  })

  test('nothing to capture says what to do', async ({ page }) => {
    const c = await capture(page, '<p>Just prose.</p>')
    expect(c.error).toMatch(/selector/)
  })
})
