// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Asking where the work is: Ctrl+L's "What should change?" box under the selection, Alt-click to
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

test('Ctrl+L opens the ask box under the selection; a click alone does not', async ({ page }) => {
  await open(page)
  await expect(page.locator('[data-ask-box]')).toHaveCount(0)
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()
  const box = page.locator('[data-ask-box]')
  await page.waitForTimeout(300)
  await expect(box).toHaveCount(0)
  await page.keyboard.press('Control+l')
  await expect(box).toBeVisible()
  await expect(box.getByRole('textbox', { name: 'What should change?' })).toBeFocused()
  // One agent shows; the others are in its menu, and picking one puts the keyboard back in the box.
  await box.getByRole('button', { name: 'Agent: Claude Code' }).click()
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/ask-menu.png` })
  await page.getByRole('menuitemradio', { name: /Codex/ }).click()
  await expect(box.getByRole('button', { name: 'Agent: Codex' })).toBeVisible()
  await expect(box.getByRole('textbox')).toBeFocused()
  // Esc in the menu closes only the menu.
  await box.getByRole('button', { name: 'Agent: Codex' }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('menuitemradio')).toHaveCount(0)
  await expect(box).toBeVisible()
  // The whole box is on screen, whatever the size of the selection.
  const at = await box.boundingBox()
  expect(at && at.y > 0 && at.y + at.height < 900 - 50).toBe(true)
  await expect(box.getByRole('button', { name: 'Send' })).toBeDisabled()
  await box.getByRole('textbox').fill('Make the hero calmer')
  await expect(box.getByRole('button', { name: 'Send' })).toBeEnabled()
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/ask-box.png` })
  // Esc closes it and keeps the selection; Ctrl+L brings it back; another selection closes it for good.
  await page.keyboard.press('Escape')
  await expect(box).toHaveCount(0)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Control+l')
  await expect(box).toBeVisible()
  await page.keyboard.press('Control+l')
  await expect(box).toHaveCount(0)
  await page.keyboard.press('Control+l')
  await page.getByRole('treeitem', { name: /Today — Mobile/ }).click()
  await expect(box).toHaveCount(0)
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()
  await page.waitForTimeout(300)
  await expect(box).toHaveCount(0)
})

test('the layer menu opens the ask box with the keyboard in it', async ({ page }) => {
  await open(page)
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /Ask an agent/ }).click()
  await expect(page.getByRole('textbox', { name: 'What should change?' })).toBeFocused()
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

test('a request from the ask box is the chat the panel opens on', async ({ page }) => {
  await open(page)
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()
  await page.keyboard.press('Control+l')
  await page.getByRole('textbox', { name: 'What should change?' }).fill('Make the hero calmer')
  await page.keyboard.press('Enter')
  await expect(page.locator('[data-ask-box]')).toHaveCount(0)
  // The panel was never open; opening it must not start an empty chat over the request.
  await page.getByRole('button', { name: 'Connect AI' }).first().click()
  await expect(page.getByRole('region', { name: 'Agent', exact: true })).toContainText('Make the hero calmer')
})
