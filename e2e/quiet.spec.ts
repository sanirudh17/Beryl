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
    await expect(page.getByRole('heading', { name: 'Projects', exact: true })).toBeVisible()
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
