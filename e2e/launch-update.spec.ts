// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Launch and the update card (D-209). The app arrives whole: entrance motion is off until it has
 * settled, then on. The update card (after Glint) wears the window's material and goes away when
 * dismissed. Screens with SCREENS=1.
 */

import { expect, test } from '@playwright/test'
import pkg from '../package.json' with { type: 'json' }

const STEP = '23-launch-update'

test('launch settles, then motion is back on', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await expect(page.locator('html')).not.toHaveAttribute('data-launching', { timeout: 6000 })
})

test('the update card offers the new version and dismisses', async ({ page }) => {
  await page.goto('/?update=0.2.0')
  const card = page.locator('[data-update-popup]')
  await expect(card).toBeVisible()
  // "You're on" is the app's real version, never a fixed one.
  await expect(card).toContainText(`Beryl 0.2.0 is ready to install. You're on ${pkg.version}.`)
  await expect(card.getByRole('button', { name: 'Update now' })).toBeVisible()
  await card.getByRole('button', { name: 'Dismiss' }).click()
  await expect(card).toHaveCount(0)
  expect(await page.evaluate(() => localStorage.getItem('beryl.dismissedUpdate'))).toBe('0.2.0')
})

for (const [theme, material] of [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const) {
  test(`screen: ${theme} ${material}`, async ({ page }) => {
    test.skip(!process.env.SCREENS)
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto(`/?theme=${theme}&material=${material}&update=0.2.0`)
    await expect(page.locator('[data-update-popup]')).toBeVisible()
    await expect(page.locator('html')).not.toHaveAttribute('data-launching', { timeout: 6000 })
    await page.screenshot({
      path: `docs/screens/${STEP}/update-${theme}-${material}.png`,
      clip: { x: 1040, y: 620, width: 400, height: 280 },
    })
  })
}
