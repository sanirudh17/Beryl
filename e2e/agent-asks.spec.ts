// SPDX-License-Identifier: AGPL-3.0-only
/** An agent's question: "Always allow" on an add lets agents add without asking from then on. */

import { expect, test } from '@playwright/test'

type Ask = { id: number; client: string; title: string; detail: string; add: boolean }
type Hooks = {
  useAgents: { setState: (s: { asks: Ask[] }) => void; getState: () => { asks: Ask[] } }
  useSettings: { getState: () => { settings: { libraryWithoutAsking: boolean } } }
}

test('Always allow answers every waiting add and turns on adding without asking', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.evaluate(() => {
    const b = (window as unknown as { __beryl: Hooks }).__beryl
    b.useAgents.setState({
      asks: [
        { id: 1, client: 'claude-code', title: 'Import a file from this computer?', detail: 'C:\\a.png', add: true },
        { id: 2, client: 'claude-code', title: 'Delete the page "Old"?', detail: 'Its frames go with it.', add: false },
        { id: 3, client: 'claude-code', title: 'Add font "Inter" (OFL)?', detail: 'https://x', add: true },
      ],
    })
  })
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByText('Import a file from this computer?')).toBeVisible()
  await dialog.getByRole('button', { name: 'Always allow' }).click()
  // Both adds are answered; the delete still waits, and offers no "Always allow".
  await expect(dialog.getByText('Delete the page "Old"?')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Always allow' })).toHaveCount(0)
  const state = await page.evaluate(() => {
    const b = (window as unknown as { __beryl: Hooks }).__beryl
    return {
      left: b.useAgents.getState().asks.map((a) => a.id),
      on: b.useSettings.getState().settings.libraryWithoutAsking,
    }
  })
  expect(state).toEqual({ left: [2], on: true })
})
