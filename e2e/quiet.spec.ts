// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The quieter home screen and title bar (D-109). Screens go to docs/screens/05-mcp/ when SCREENS=1.
 */

import { expect, test } from '@playwright/test'

const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

test('home and title bar stay quiet in every appearance', async ({ page }) => {
  for (const [theme, material] of COMBOS) {
    await page.goto(`/?home=1&theme=${theme}&material=${material}`)
    await expect(page.getByRole('heading', { name: /^(All projects|Good \w+)$/, level: 1 })).toBeVisible()
    await expect(page.getByText('switches projects from anywhere')).toHaveCount(0)
    await page.waitForTimeout(500)
    if (process.env.SCREENS) await page.screenshot({ path: `docs/screens/05-mcp/home-${theme}-${material}.png` })
    await page.getByRole('button', { name: 'Open Untitled project', exact: true }).click()
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    await expect(page.getByText('Just you')).toHaveCount(0)
    await page.keyboard.press('Control+k')
    await page.waitForTimeout(300)
    if (process.env.SCREENS) await page.screenshot({ path: `docs/screens/05-mcp/palette-${theme}-${material}.png` })
  }
})

test('settings opens on a serif heading, every section has content, thumbs sit evenly', async ({ page }) => {
  for (const [theme, material] of COMBOS) {
    await page.goto(`/?home=1&theme=${theme}&material=${material}`)
    await page.getByRole('button', { name: 'Open Untitled project', exact: true }).click()
    await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
    // The panel tabs' thumb has the same gap above and below.
    const gaps = await page.evaluate(() =>
      [...document.querySelectorAll('.seg-thumb')].map((t) => {
        const p = (t.parentElement as HTMLElement).getBoundingClientRect()
        const r = t.getBoundingClientRect()
        return [Math.round(r.top - p.top), Math.round(p.bottom - r.bottom)]
      }),
    )
    for (const [top, bottom] of gaps) expect(top).toBe(bottom)
    await page.keyboard.press('Control+,')
    const dialog = page.getByRole('dialog', { name: 'Settings' })
    await expect(dialog.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible()
    await page.waitForTimeout(400)
    if (process.env.SCREENS) await page.screenshot({ path: `docs/screens/05-mcp/settings-${theme}-${material}.png` })
    for (const section of ['Agents', 'Projects', 'About']) {
      await dialog.getByRole('button', { name: section }).click()
      await expect(dialog.getByRole('heading', { name: section, exact: true })).toBeVisible()
    }
    await expect(dialog.getByText('AGPL-3.0', { exact: true })).toBeVisible()
    await page.keyboard.press('Escape')
  }
})
