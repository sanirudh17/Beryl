// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The first-run welcome and Settings › Connect AI (BUILD §14 step 14), in all four appearance
 * combinations. Screenshots go to docs/screens/14-connect/ when SCREENS=1.
 */
import AxeBuilder from '@axe-core/playwright'
import { expect, type Page, test } from '@playwright/test'

const COMBOS = [
  { theme: 'light', material: 'solid' },
  { theme: 'dark', material: 'solid' },
  { theme: 'light', material: 'glass' },
  { theme: 'dark', material: 'glass' },
] as const

async function shot(page: Page, name: string) {
  if (!process.env.SCREENS) return
  await page.waitForTimeout(450)
  await page.screenshot({ path: `docs/screens/14-connect/${name}` })
}

test('the welcome walks through the look and the agents, and does not come back', async ({ page }) => {
  await page.goto('/?onboarding')
  const dialog = page.getByRole('dialog', { name: 'Welcome to Beryl' })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('radio', { name: 'Dark' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await dialog.getByRole('button', { name: 'Continue' }).click()
  await expect(page.getByRole('dialog', { name: 'Your coding agents' })).toBeVisible()
  await page.getByRole('button', { name: 'Back' }).click()
  await expect(page.getByRole('dialog', { name: 'Welcome to Beryl' })).toBeVisible()
  await page.getByRole('button', { name: 'Continue' }).click()
  const last = page.getByRole('dialog', { name: 'Your coding agents' })
  await expect(last).toBeVisible()
  // Apps run on their own are a link to Settings, not a step of their own.
  await expect(last.getByRole('button', { name: 'Connect apps' })).toBeVisible()
  await expect(last.getByRole('button', { name: 'Skip' })).toHaveCount(0)
  await last.getByRole('button', { name: 'Start designing' }).click()
  await expect(last).toBeHidden()
  // Finished: a reload without the flag keeps it closed.
  await page.goto('/')
  await expect(page.getByRole('dialog')).toHaveCount(0)
})

test('Skip closes the welcome', async ({ page }) => {
  await page.goto('/?onboarding')
  await page.getByRole('button', { name: 'Skip' }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
})

for (const c of COMBOS) {
  test(`welcome and Connect AI in ${c.theme} ${c.material}`, async ({ page }) => {
    await page.goto(`/?onboarding&theme=${c.theme}&material=${c.material}`)
    const dialog = page.getByRole('dialog', { name: 'Welcome to Beryl' })
    await expect(dialog).toBeVisible()
    const a11y = await new AxeBuilder({ page }).include('[role=dialog]').analyze()
    expect(a11y.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical')).toEqual([])
    await shot(page, `welcome-${c.theme}-${c.material}.png`)
    await page.getByRole('button', { name: 'Skip' }).click()

    await page.keyboard.press('Control+K')
    await page.getByRole('option', { name: /Connect AI apps/ }).click()
    const settings = page.getByRole('dialog', { name: 'Settings' })
    await expect(settings.getByRole('heading', { name: 'AI apps' })).toBeVisible()
    await expect(settings.getByText('Connecting apps works in the desktop app.')).toBeVisible()
  })
}
