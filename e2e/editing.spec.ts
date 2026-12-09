// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 11 (D-161): advanced editing in the inspector and on the canvas: alignment, gradient fills,
 * effects, padding handles and rich text marks.
 */

import { expect, type Page, test } from '@playwright/test'

type N = {
  id: string
  kind: string
  tag: string
  parent: string | null
  style: [string, string][]
  text?: { text: string; marks?: Record<string, string> }[]
}
type W = {
  __beryl: {
    useDoc: { getState: () => { nodes: Map<string, N> } }
    useSel: { getState: () => { set: (ids: string[]) => void; setEditing: (id: string | null) => void } }
  }
}

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
}

/** Selects the first layer matching, returns its id. */
async function pick(page: Page, test: string) {
  return page.evaluate((src) => {
    const w = (window as unknown as W).__beryl
    const ok = new Function('n', `return ${src}`) as (n: N) => boolean
    const n = [...w.useDoc.getState().nodes.values()].find(ok)
    w.useSel.getState().set([n?.id ?? ''])
    return n?.id ?? ''
  }, test)
}

const style = (page: Page, id: string, prop: string) =>
  page.evaluate(
    ([id, prop]) =>
      new Map((window as unknown as W).__beryl.useDoc.getState().nodes.get(id)?.style ?? []).get(prop) ?? null,
    [id, prop] as const,
  )

test('alignment, gradient fill and effects write styles (D-161)', async ({ page }) => {
  await open(page)
  const id = await pick(page, "n.kind === 'el' && (new Map(n.style).get('display') ?? '').includes('flex')")
  await page.getByRole('group', { name: 'Alignment grid' }).getByRole('button', { name: 'Align center center' }).click()
  await expect.poll(() => style(page, id, 'align-items')).toBe('center')
  await expect.poll(() => style(page, id, 'justify-content')).toBe('center')
  await page.getByRole('button', { name: 'Space between' }).click()
  await expect.poll(() => style(page, id, 'justify-content')).toBe('space-between')

  await page.getByRole('radiogroup', { name: 'Fill type' }).getByRole('radio', { name: 'Linear' }).click()
  await expect.poll(() => style(page, id, 'background')).toMatch(/^linear-gradient\(180deg, .+ 0%, #000000 100%\)$/)
  await page.locator('[data-gradient]').getByRole('button', { name: 'Add stop' }).click()
  await expect.poll(async () => ((await style(page, id, 'background')) ?? '').split('%').length - 1).toBe(3)

  await page.getByRole('button', { name: /^Effects/ }).click()
  await page.getByRole('button', { name: 'Shadow: None' }).click()
  await page.getByRole('menuitemradio', { name: 'Medium' }).click()
  await expect.poll(() => style(page, id, 'box-shadow')).toContain('0 4px 12px')
  await page.getByRole('button', { name: 'Blend mode: Normal' }).click()
  await page.getByRole('menuitemradio', { name: 'Multiply' }).click()
  await expect.poll(() => style(page, id, 'mix-blend-mode')).toBe('multiply')
})

test('dragging a padding handle writes the padding (D-161)', async ({ page }) => {
  await open(page)
  const id = await pick(page, "n.kind === 'el' && (new Map(n.style).get('display') ?? '').includes('flex') && n.parent")
  const handle = page.locator('[data-spacing-handles]').getByRole('slider', { name: 'Padding left' })
  await expect(handle).toBeVisible()
  const box = (await handle.boundingBox()) as { x: number; y: number; width: number; height: number }
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width / 2 + 40, box.y + box.height / 2, { steps: 4 })
  await page.mouse.up()
  await expect.poll(async () => (await style(page, id, 'padding')) ?? '').toMatch(/^\d+px \d+px \d+px \d+px$/)
})

test('the text bar makes the selection bold (D-161)', async ({ page }) => {
  await open(page)
  // A body paragraph (a heading is already bold, so the command would unbold it).
  const id = await pick(page, "n.kind === 'text' && (n.text ?? []).some((r) => r.text.startsWith('Harbor reads'))")
  // (The preview store may give the text a new id when marks change it; look it up by its words.)
  await page.evaluate((i) => (window as unknown as W).__beryl.useSel.getState().setEditing(i), id)
  const bar = page.getByRole('toolbar', { name: 'Text' })
  await expect(bar).toBeVisible()
  // The edit starts with all text selected.
  await expect(page.frameLocator('iframe').first().locator('[contenteditable]')).toHaveCount(1)
  await page.waitForTimeout(150)
  await bar.getByRole('button', { name: 'Bold' }).click()
  await expect(
    page.frameLocator('iframe').first().locator('[contenteditable] b, [contenteditable] strong'),
  ).toHaveCount(1)
  await page.keyboard.press('Escape')
  await expect
    .poll(() =>
      page.evaluate(() =>
        [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()].some((n) =>
          (n.text ?? []).some((r) => r.text.startsWith('Harbor reads') && r.marks && 'b' in r.marks),
        ),
      ),
    )
    .toBe(true)
})
