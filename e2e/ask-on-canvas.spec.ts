// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Asking where the work is: the "What should change?" box under the selection, Alt-click to
 * point at layers, and an agent's pointer that follows what it touches.
 */

import { expect, type Page, test } from '@playwright/test'

type W = {
  __beryl: {
    useDoc: {
      getState: () => { project: { id: string } | null; pageId: string; nodes: Map<string, { name?: string }> }
    }
    applyActivity: (a: object) => void
  }
}

async function open(page: Page) {
  await page.goto('/?agents')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

test('the ask box sits under the selection and offers the agents', async ({ page }) => {
  await open(page)
  await expect(page.locator('[data-ask-box]')).toHaveCount(0)
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()
  const box = page.locator('[data-ask-box]')
  await expect(box).toBeVisible()
  await box.getByRole('textbox', { name: 'What should change?' }).click()
  await expect(box.getByRole('button', { name: /^Ask / }).first()).toBeVisible()
  await expect(box.getByRole('button', { name: 'Send' })).toBeDisabled()
  await box.getByRole('textbox').fill('Make the hero calmer')
  await expect(box.getByRole('button', { name: 'Send' })).toBeEnabled()
})

test('Alt-click points at a layer, and again lets it go', async ({ page }) => {
  await open(page)
  const tile = await page.locator('iframe[title="Home — Desktop"]').first().boundingBox()
  if (!tile) throw new Error('no frame')
  const x = tile.x + tile.width / 2
  const y = tile.y + Math.min(tile.height / 4, 120)
  await page.keyboard.down('Alt')
  await page.mouse.click(x, y)
  await page.keyboard.up('Alt')
  await expect(page.locator('[data-pointed]')).toHaveCount(1)
  await page.keyboard.down('Alt')
  await page.mouse.click(x, y)
  await page.keyboard.up('Alt')
  await expect(page.locator('[data-pointed]')).toHaveCount(0)
})

test("an agent's pointer goes to the layer it touched", async ({ page }) => {
  await open(page)
  await page.evaluate(() => {
    const w = window as unknown as W
    const doc = w.__beryl.useDoc.getState()
    const id = [...doc.nodes.entries()].find(([, n]) => n.name === 'Hero')?.[0] ?? ''
    w.__beryl.applyActivity({
      client: 'claude-a1b2c3',
      project: doc.project?.id ?? '',
      page: doc.pageId,
      tool: 'apply_ops',
      write: true,
      ok: true,
      ids: [id],
      created: [],
      changed: [],
      deleted: [],
      name: null,
      at: Date.now(),
      started: true,
    })
  })
  await expect(page.locator('[data-agent-pointer="claude-a1b2c3"]')).toBeVisible()
  await expect(page.locator('[data-agent-cursor="claude-a1b2c3"]')).toContainText('Editing')
})
