// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The D-203 polish pass: in bubble mode Minimize goes back to the bubble and Close closes; the
 * palette opens a chosen agent; Page fill works with nothing selected; the prototype player never
 * shows before its frame has drawn. Screens in the four appearances with SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '19-polish'
const message = (page: Page) => page.getByRole('textbox', { name: 'Message the agent' })

async function open(page: Page, query = '') {
  await page.goto(`/?agents${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

test('in bubble mode, Minimize goes back to the bubble and Close closes the agent (D-203)', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: 'Connect AI' }).click()
  await expect(message(page)).toBeVisible()
  await page.getByRole('button', { name: 'Agent layout' }).click()
  await page.getByRole('menuitem', { name: 'Collapse to a bubble' }).click()
  const bubble = page.getByRole('button', { name: 'Open agent' })
  await expect(bubble).toBeVisible()
  await expect(message(page)).toHaveCount(0)

  await bubble.click()
  await expect(message(page)).toBeVisible()
  await page.getByRole('button', { name: 'Minimize to the bubble' }).click()
  await expect(bubble).toBeVisible()
  await expect(message(page)).toHaveCount(0)
  await expect(page.getByRole('button', { name: /^Agent, minimized/ })).toHaveCount(0)

  await bubble.click()
  await expect(message(page)).toBeVisible()
  await page.getByRole('region', { name: 'Agent' }).getByRole('button', { name: 'Close', exact: true }).click()
  await expect(message(page)).toHaveCount(0)
  await expect(bubble).toHaveCount(0)
  await page.keyboard.press('Control+j')
  await expect(message(page)).toBeVisible()
})

test('the palette opens a chosen agent (D-203)', async ({ page }) => {
  await open(page)
  await page.keyboard.press('Control+k')
  const palette = page.getByRole('dialog', { name: 'Command palette' })
  await expect(palette.getByRole('option', { name: 'Open Claude Code' })).toBeVisible()
  await palette.getByRole('combobox').fill('open codex')
  await expect(palette.getByRole('option', { name: 'Open Codex' })).toHaveAttribute('data-selected', 'true')
  await page.keyboard.press('Enter')
  await expect(message(page)).toBeVisible()
  // The dock's model picker now shows Codex's default model.
  await expect(page.getByRole('region', { name: 'Agent' }).getByRole('button', { name: /GPT-6 Luna/ })).toBeVisible()
})

test('Page fill sets the canvas colour with nothing selected, and clearing restores it (D-203)', async ({ page }) => {
  await open(page)
  await page.keyboard.press('Escape')
  const ground = page.locator('.canvas-ground').first()
  const before = await ground.evaluate((e) => getComputedStyle(e).backgroundColor)
  const fill = page.getByRole('textbox', { name: 'Page fill' })
  await fill.fill('#1E2A3A')
  await fill.press('Enter')
  await expect(ground).toHaveCSS('background-color', 'rgb(30, 42, 58)')
  await fill.fill('')
  await fill.press('Enter')
  await expect(ground).toHaveCSS('background-color', before)
})

test('the prototype player shows only once its frame has drawn (D-203)', async ({ page }) => {
  await open(page)
  // Record, every frame, whether the player is showing and whether its frame is there yet.
  await page.evaluate(() => {
    const w = window as unknown as { seen: string[] }
    w.seen = []
    const tick = () => {
      const p = document.querySelector<HTMLElement>('[data-player]')
      if (p && Number(getComputedStyle(p).opacity) > 0.01) {
        const f = p.querySelector<HTMLIFrameElement>('iframe[title="Current frame"]')
        w.seen.push(f?.contentDocument?.body?.childElementCount ? 'drawn' : 'empty')
      }
      if (w.seen.length < 20) requestAnimationFrame(tick)
    }
    requestAnimationFrame(tick)
  })
  await page.getByRole('button', { name: 'Play prototype' }).click()
  const player = page.getByRole('dialog', { name: 'Prototype' })
  await expect(player).toHaveAttribute('data-ready', 'true')
  await expect.poll(() => page.evaluate(() => (window as unknown as { seen: string[] }).seen.length)).toBe(20)
  const seen = await page.evaluate(() => (window as unknown as { seen: string[] }).seen)
  expect(seen.filter((s) => s === 'empty')).toEqual([])
  await page.keyboard.press('Escape')
  await expect(player).toBeHidden()
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`screen: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS)
    await open(page, `&theme=${theme}&material=${material}`)
    await page.keyboard.press('Control+k')
    await page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox').fill('agent')
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/palette-agents-${theme}-${material}.png` })
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Connect AI' }).click()
    await page.getByRole('button', { name: 'Agent layout' }).click()
    await page.getByRole('menuitem', { name: 'Collapse to a bubble' }).click()
    await page.getByRole('button', { name: 'Open agent' }).click()
    await expect(message(page)).toBeVisible()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/bubble-window-${theme}-${material}.png` })
    await page.getByRole('button', { name: 'Minimize to the bubble' }).click()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/bubble-${theme}-${material}.png` })
    await page.keyboard.press('Control+,')
    await page.getByRole('button', { name: 'About' }).click()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/about-${theme}-${material}.png` })
  })
}
