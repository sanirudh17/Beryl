// SPDX-License-Identifier: AGPL-3.0-only
/** Token modes (D-246): add one, give a token its value, show a page and a frame in it, rename. */

import { expect, test } from '@playwright/test'

type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        project: { id: string }
        nodes: Map<string, { id: string; kind: string; parent: string | null; name: string; style: [string, string][] }>
        ops: (f: string, ops: unknown[]) => Promise<unknown>
      }
    }
    useDesign: { getState: () => { byProject: Record<string, { css: string; tokens: { name: string }[] }> } }
  }
}

test('a mode gets its own token values, and pages and frames switch to it', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  const panel = page.locator('[data-system-panel]')
  await panel.getByRole('button', { name: 'Add a mode' }).click()
  await panel.getByRole('textbox', { name: 'Mode name' }).fill('High contrast')
  await page.keyboard.press('Enter')
  const row = panel.locator('[data-mode="high-contrast"]')
  await expect(row).toHaveText(/High contrast/)

  await panel.getByRole('button', { name: 'Add a token' }).click()
  const editor = page.locator('[data-token-editor]')
  await editor.getByRole('textbox', { name: 'Token name' }).fill('ink')
  await editor.getByRole('textbox', { name: 'Value', exact: true }).fill('#333333')
  await editor.getByRole('textbox', { name: 'High contrast value' }).fill('#ff0000')
  await editor.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(editor).toBeHidden()

  // A heading that uses the token.
  const h1 = await page.evaluate(async () => {
    const d = (window as unknown as W).__beryl.useDoc.getState()
    const frame = [...d.nodes.values()].find((n) => n.name === 'Home — Desktop')
    const h = [...d.nodes.values()].find((n) => (n as unknown as { tag: string }).tag === 'h1')
    if (!frame || !h) throw new Error('no heading')
    await d.ops(frame.id, [{ op: 'apply_token', id: h.id, property: 'color', token: 'ink' }])
    return h.id
  })
  const heading = page.locator('iframe[title="Home — Desktop"]').first().contentFrame().locator('h1').first()
  await expect(heading).toHaveCSS('color', 'rgb(51, 51, 51)')
  await row.click()
  await expect(heading).toHaveCSS('color', 'rgb(255, 0, 0)')
  await expect(row).toHaveAttribute('aria-pressed', 'true')

  // One frame back to light, from the inspector.
  await page.getByRole('treeitem', { name: /Home — Desktop/ }).click()
  await page.getByRole('button', { name: 'Frame mode: High contrast' }).click()
  await page.getByRole('menuitemradio', { name: 'Light' }).click()
  await expect(heading).toHaveCSS('color', 'rgb(51, 51, 51)')
  await page.keyboard.press('Escape')

  // Renaming the token keeps the layer on it.
  await page.evaluate(() =>
    (window as unknown as { __beryl: { useSel: { getState: () => { set: (x: string[]) => void } } } }).__beryl.useSel
      .getState()
      .set([]),
  )
  await panel.locator('[data-token="ink"]').click()
  await editor.getByRole('textbox', { name: 'Token name' }).fill('text-strong')
  await editor.getByRole('button', { name: 'Save' }).click()
  await expect(panel.locator('[data-token="text-strong"]')).toBeVisible()
  await expect(heading).toHaveCSS('color', 'rgb(51, 51, 51)')
  const style = await page.evaluate(
    (id) =>
      (window as unknown as W).__beryl.useDoc
        .getState()
        .nodes.get(id)
        ?.style.find(([k]) => k === 'color')?.[1],
    h1,
  )
  expect(style).toBe('var(--text-strong)')

  // Removing the mode puts its values away.
  await row.hover()
  await panel.getByRole('button', { name: 'Remove High contrast' }).click()
  await expect(row).toHaveCount(0)
  await expect
    .poll(() =>
      page.evaluate(() => {
        const b = (window as unknown as W).__beryl
        return b.useDesign.getState().byProject[b.useDoc.getState().project.id]?.css.includes('high-contrast')
      }),
    )
    .toBe(false)
})
