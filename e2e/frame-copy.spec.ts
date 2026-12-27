// SPDX-License-Identifier: AGPL-3.0-only
/** A frame's copy keeps its theme: duplicates of dark frames used to come out light. */

import { expect, type Page, test } from '@playwright/test'

type N = { id: string; name?: string | null; kind: string; parent: string | null; link?: [string, string][] }
type W = {
  __beryl: {
    useDoc: { getState: () => { nodes: Map<string, N>; ops: (f: string, o: object[]) => Promise<unknown> } }
    useSel: { getState: () => { set: (ids: string[]) => void } }
  }
}

const themes = (page: Page) =>
  page.evaluate(() =>
    [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()]
      .filter((n) => n.kind === 'frame' && !n.parent && n.name?.startsWith('Today'))
      .map((n) => n.link?.find(([k]) => k === 'theme')?.[1] ?? 'light'),
  )

test('duplicating and pasting a dark frame keeps it dark', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Today — Mobile/ })).toBeVisible()
  await page.waitForTimeout(400)
  await page.evaluate(async () => {
    const b = (window as unknown as W).__beryl
    const f = [...b.useDoc.getState().nodes.values()].find((n) => n.name === 'Today — Mobile')
    if (!f) throw new Error('no frame')
    await b.useDoc.getState().ops(f.id, [{ op: 'set_link', ids: [f.id], link: { theme: 'dark' } }])
    b.useSel.getState().set([f.id])
  })
  await page.keyboard.press('Control+d')
  await expect.poll(() => themes(page)).toEqual(['dark', 'dark'])
  await page.keyboard.press('Control+c')
  await page.keyboard.press('Control+v')
  await expect.poll(() => themes(page)).toEqual(['dark', 'dark', 'dark'])
})

test('a paste pressed before the copy is done pastes the copy, not what the clipboard held', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Today — Mobile/ })).toBeVisible()
  await page.waitForTimeout(400)
  await page.evaluate(() => {
    const b = (window as unknown as W).__beryl
    const f = [...b.useDoc.getState().nodes.values()].find((n) => n.name === 'Today — Mobile')
    if (!f) throw new Error('no frame')
    b.useSel.getState().set([f.id])
    const old = new DataTransfer()
    old.setData('text/plain', 'Older words')
    document.dispatchEvent(new ClipboardEvent('copy', { cancelable: true }))
    document.dispatchEvent(new ClipboardEvent('paste', { clipboardData: old, cancelable: true }))
  })
  await expect.poll(() => themes(page)).toHaveLength(2)
  const texts = await page.evaluate(() =>
    JSON.stringify([...(window as unknown as W).__beryl.useDoc.getState().nodes.values()]),
  )
  expect(texts).not.toContain('Older words')
})
