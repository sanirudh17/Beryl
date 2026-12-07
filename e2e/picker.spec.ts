// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from '@playwright/test'

test('the model picker shows agents as icons, searches, and offers each model its own effort levels', async ({
  page,
}) => {
  await page.goto('/?agents')
  await page.getByRole('button', { name: 'Connect AI' }).click()
  await expect(page.getByRole('region', { name: 'Agent' })).toBeVisible()
  const trigger = page.getByRole('button', { name: /Opus 5\.5/ })
  await trigger.click()
  const tabs = page.getByRole('tablist', { name: 'Agents' }).getByRole('tab')
  await expect(tabs).toHaveCount(3)
  await expect(tabs.first()).toHaveText('')

  // Claude reports levels but no default: the first stop is Auto.
  const slider = page.getByRole('slider', { name: 'Reasoning effort' })
  await expect(slider).toHaveAttribute('aria-valuetext', 'Auto')
  await slider.focus()
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('ArrowRight')
  await expect(slider).toHaveAttribute('aria-valuetext', 'Medium')
  await page.screenshot({ path: 'test-results/picker.png' })
  await page.locator('.effort-track').screenshot({ path: 'test-results/effort.png', scale: 'device' })

  // A model without levels says so instead of showing a slider.
  await page.getByRole('option', { name: 'Haiku 4.5' }).click()
  await expect(page.getByText('This model has no effort setting')).toBeVisible()

  // Search narrows the viewed agent's models; Codex knows its default level.
  await tabs.nth(1).click()
  await page.getByRole('textbox', { name: 'Search models' }).fill('5.6')
  await expect(page.getByRole('option')).toHaveCount(1)
  await page.getByRole('option', { name: 'GPT-5.6 Luna' }).click()
  await expect(slider).toHaveAttribute('aria-valuetext', 'Medium')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('button', { name: /GPT-5\.6 Luna/ })).toBeVisible()
})
