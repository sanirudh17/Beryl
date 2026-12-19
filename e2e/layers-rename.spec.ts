// SPDX-License-Identifier: AGPL-3.0-only
/** Renaming in Layers: a double-click on the name renames; two quick clicks on the arrow do not. */

import { expect, test } from '@playwright/test'

test('opening and closing a group quickly does not start a rename', async ({ page }) => {
  await page.goto('/')
  const frame = page.getByRole('treeitem', { name: /Home — Desktop/ })
  await expect(frame).toBeVisible()
  const arrow = frame.getByRole('button', { name: /^(Expand|Collapse)$/ })
  await arrow.dblclick()
  await expect(page.getByRole('textbox', { name: 'Layer name' })).toHaveCount(0)
  // The name itself still renames on a double-click.
  await frame.dblclick({ position: { x: 120, y: 10 } })
  await expect(page.getByRole('textbox', { name: 'Layer name' })).toBeVisible()
})
