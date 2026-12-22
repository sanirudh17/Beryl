// SPDX-License-Identifier: AGPL-3.0-only
/** Agent drafts (D-247): marked in Pages, compared, applied with a choice per conflict, discarded. */

import { expect, type Page, test } from '@playwright/test'

type N = {
  id: string
  tag: string
  name: string | null
  root: string
  text: { text: string }[]
  style: [string, string][]
}
type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        project: { id: string }
        pageId: string
        nodes: Map<string, N>
        ops: (f: string, ops: unknown[]) => Promise<unknown>
        switchPage: (id: string) => Promise<void>
        refreshPages: () => Promise<void>
      }
    }
    useDrafts: { getState: () => { load: (p: string) => Promise<void> } }
    previewDrafts: { start: (of: string, by: string, note?: string) => { page: string } }
  }
}

/** An agent drafts the page and turns the headline red; with `clash`, the user recolours it too. */
async function draft(page: Page, clash: boolean) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.evaluate(async (clash) => {
    const b = (window as unknown as W).__beryl
    const doc = () => b.useDoc.getState()
    const of = doc().pageId
    const h = [...doc().nodes.values()].find((n) => n.tag === 'h1') as N
    const paint = (color: string) => doc().ops(h.root, [{ op: 'set_styles', id: h.id, styles: { color } }])
    const d = b.previewDrafts.start(of, 'agent:claude-code', 'A warmer headline')
    if (clash) await paint('rgb(0, 0, 255)')
    await doc().refreshPages()
    await doc().switchPage(d.page)
    await paint('rgb(200, 30, 30)')
    await doc().switchPage(of)
    await b.useDrafts.getState().load(doc().project.id)
  }, clash)
}
const headline = (page: Page) =>
  page.locator('iframe[title="Home — Desktop"]').first().contentFrame().locator('h1').first()

test('a draft is compared with its page and applied', async ({ page }) => {
  await draft(page, false)
  const bar = page.getByRole('region', { name: 'Draft' })
  await expect(bar).toContainText('Draft by Claude Code')
  await bar.getByRole('button', { name: 'Compare' }).click()
  const dialog = page.locator('[data-compare-draft]')
  await expect(dialog).toContainText('Claude Code · A warmer headline')
  await expect(dialog.locator('[data-compare]')).toBeVisible()
  await dialog.getByRole('radio', { name: 'Side by side' }).click()
  await expect(dialog.getByRole('img', { name: 'Draft' })).toBeVisible()
  await expect(dialog.locator('[data-conflicts]')).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Apply draft' }).click()
  await expect(dialog).toBeHidden()
  await expect(headline(page)).toHaveCSS('color', 'rgb(200, 30, 30)')
  await expect(bar).toHaveCount(0)
})

test('where the page changed too, Apply waits for a choice', async ({ page }) => {
  await draft(page, true)
  await page.evaluate(async () => {
    const d = (window as unknown as W).__beryl.useDoc.getState() as unknown as {
      pages: { id: string; name: string }[]
      switchPage: (id: string) => Promise<void>
    }
    await d.switchPage(d.pages.find((p) => p.name.endsWith('draft'))?.id ?? '')
  })
  const bar = page.getByRole('region', { name: 'Draft' })
  await expect(bar).toContainText('Draft of Page 1')
  await bar.getByRole('button', { name: 'Apply' }).click()
  const dialog = page.locator('[data-compare-draft]')
  await expect(dialog.getByRole('button', { name: 'Choose 1 to apply' })).toBeDisabled()
  await dialog.locator('[data-conflict]').getByRole('button', { name: 'Page', exact: true }).click()
  await dialog.getByRole('button', { name: 'Apply draft' }).click()
  await expect(dialog).toBeHidden()
  await expect(headline(page)).toHaveCSS('color', 'rgb(0, 0, 255)')
})

test('discarding a draft asks once and leaves the page as it was', async ({ page }) => {
  await draft(page, false)
  await page.evaluate(async () => {
    const d = (window as unknown as W).__beryl.useDoc.getState() as unknown as {
      pages: { id: string; name: string }[]
      switchPage: (id: string) => Promise<void>
    }
    await d.switchPage(d.pages.find((p) => p.name.endsWith('draft'))?.id ?? '')
  })
  const bar = page.getByRole('region', { name: 'Draft' })
  await bar.getByRole('button', { name: 'Discard' }).click()
  await bar.getByRole('button', { name: 'Discard draft' }).click()
  await expect(bar).toHaveCount(0)
  await expect(headline(page)).not.toHaveCSS('color', 'rgb(200, 30, 30)')
})
