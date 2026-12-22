// SPDX-License-Identifier: AGPL-3.0-only
/** Comments for an agent outside Beryl (D-245): chosen once, queued, taken back, answered. */

import { expect, type Page, test } from '@playwright/test'

type C = { id: string; status: string; to: string | null; agent: string | null; replies: unknown[] }
type W = { __beryl: { useReview: { getState: () => { comments: C[]; put: (c: unknown) => Promise<unknown> } } } }
const first = (page: Page) =>
  page.evaluate(() => (window as unknown as W).__beryl.useReview.getState().comments[0] as C)

async function comment(page: Page, text: string) {
  const box = await page.locator('iframe[title="Home — Desktop"]').first().boundingBox()
  if (!box) throw new Error('no frame')
  await page.keyboard.press('c')
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
  const composer = page.getByRole('dialog', { name: 'New comment' })
  await composer.getByRole('textbox', { name: 'Comment' }).fill(text)
  return composer
}

test('no choice is shown while no outside agent is connected', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  const composer = await comment(page, 'Tighter')
  await expect(composer.getByRole('button', { name: /^Send to:/ })).toHaveCount(0)
})

test('a comment is left for an outside agent, taken back and sent again', async ({ page }) => {
  await page.goto('/?agents')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  const composer = await comment(page, 'Make the button darker')
  await composer.getByRole('button', { name: 'Send to: Beryl’s agent' }).click()
  await page.getByRole('menuitemradio', { name: /Cursor/ }).click()
  await expect(composer.getByRole('textbox', { name: 'Comment' })).toHaveValue('Make the button darker')
  await composer.getByRole('button', { name: 'Send to agent' }).click()

  const thread = page.getByRole('dialog', { name: 'Comment 1' })
  await expect(thread.locator('[data-status]')).toHaveText('Queued')
  await expect(thread).toContainText('Waiting for Cursor. Tell it: “Watch my Beryl comments.”')
  expect(await first(page)).toMatchObject({ to: 'cursor', status: 'queued', agent: null })

  await thread.getByRole('button', { name: 'Take back' }).click()
  await expect(thread.locator('[data-status]')).toHaveText('Open')
  expect((await first(page)).to).toBeNull()

  // The choice is remembered: the thread offers it again.
  await expect(thread.getByRole('button', { name: 'Send to: Cursor' })).toBeVisible()
  await thread.getByRole('button', { name: 'Send to agent' }).click()
  await expect(thread.locator('[data-status]')).toHaveText('Queued')

  // The agent takes it, then hands it back.
  const c = await first(page)
  await page.evaluate((x) => (window as unknown as W).__beryl.useReview.getState().put(x), {
    ...c,
    status: 'working',
    agent: 'cursor',
  })
  await expect(thread).toContainText('Cursor is on it.')
  await page.evaluate((x) => (window as unknown as W).__beryl.useReview.getState().put(x), {
    ...c,
    status: 'review',
    agent: 'cursor',
    before: 'a',
    after: 'b',
    replies: [{ author: 'agent:cursor', text: 'Darkened it.', at: Date.now() }],
  })
  await expect(thread).toContainText('Cursor Darkened it.')
  await expect(thread.getByRole('button', { name: 'Accept' })).toBeVisible()
  // A follow-up goes back to the same agent.
  await thread.getByRole('textbox', { name: 'Reply' }).fill('A little more')
  await page.keyboard.press('Enter')
  await expect(thread.locator('[data-status]')).toHaveText('Queued')
})
