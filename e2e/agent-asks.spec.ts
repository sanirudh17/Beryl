// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Agents' permissions (D-232): "Always allow" on a question gives agents full access and answers
 * every waiting question; Settings › Agents › Permissions shows and changes the same choice.
 */

import { expect, test } from '@playwright/test'

type Ask = { id: number; client: string; title: string; detail: string }
type Hooks = {
  useAgents: { setState: (s: { asks: Ask[] }) => void; getState: () => { asks: Ask[] } }
  useSettings: { getState: () => { settings: { libraryWithoutAsking: boolean } } }
}

test('Always allow answers every waiting question and gives agents full access', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.evaluate(() => {
    const b = (window as unknown as { __beryl: Hooks }).__beryl
    b.useAgents.setState({
      asks: [
        { id: 1, client: 'claude-code', title: 'Import a file from this computer?', detail: 'C:\\a.png' },
        { id: 2, client: 'claude-code', title: 'Delete the page "Old"?', detail: 'Its frames go with it.' },
      ],
    })
  })
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByText('Import a file from this computer?')).toBeVisible()
  await dialog.getByRole('button', { name: 'Always allow' }).click()
  await expect(dialog).toHaveCount(0)
  const state = await page.evaluate(() => {
    const b = (window as unknown as { __beryl: Hooks }).__beryl
    return { left: b.useAgents.getState().asks.length, full: b.useSettings.getState().settings.libraryWithoutAsking }
  })
  expect(state).toEqual({ left: 0, full: true })

  // Settings › Agents shows the same choice, and turning it back asks again.
  await page.keyboard.press('Control+Comma')
  await page.getByRole('button', { name: 'Agents' }).first().click()
  const choice = page.getByRole('radiogroup', { name: 'Agents may' })
  await expect(choice.getByRole('radio', { name: 'Full access' })).toBeChecked()
  await choice.getByRole('radio', { name: 'Ask first' }).click()
  const after = await page.evaluate(
    () => (window as unknown as { __beryl: Hooks }).__beryl.useSettings.getState().settings.libraryWithoutAsking,
  )
  expect(after).toBe(false)
})
