// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 11 review layer (D-166): comments pin to layers and follow them, threads take replies and
 * resolve, drawn annotations and sticky notes live on their own layer (Shift+C), the review panel
 * moves with J/K and opens with Enter, an agent's question takes a quick reply, and a comment on
 * a deleted layer stays, marked.
 */

import { expect, type Page, test } from '@playwright/test'

type N = { id: string; kind: string; tag: string; name?: string | null; parent: string | null }
type C = { id: string; number: number; status: string; text: string; replies: { text: string }[] }
type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        nodes: Map<string, N>
        pageId: string
        ops: (frame: string, ops: unknown[]) => Promise<unknown>
      }
    }
    useReview: { getState: () => { comments: C[]; put: (c: unknown) => Promise<unknown> } }
  }
}

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(500)
}

/** The screen point at the centre of a layer inside the Home frame. */
async function centreOf(page: Page, tag: string) {
  const frame = page.locator('iframe[title="Home — Desktop"]').first()
  const box = await frame.contentFrame().locator(tag).first().boundingBox()
  const fb = await frame.boundingBox()
  if (!box || !fb) throw new Error('no layer')
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

const comments = (page: Page) => page.evaluate(() => (window as unknown as W).__beryl.useReview.getState().comments)

test('a comment pins to a layer, takes replies, resolves, and follows the layer (D-166)', async ({ page }) => {
  await open(page)
  await page.keyboard.press('c')
  const p = await centreOf(page, 'h1')
  await page.mouse.click(p.x, p.y)
  const composer = page.getByRole('dialog', { name: 'New comment' })
  await expect(composer).toContainText('On ')
  await composer.getByRole('textbox', { name: 'Comment' }).fill('Make the headline tighter')
  await composer.getByRole('button', { name: 'Comment', exact: true }).click()
  const thread = page.getByRole('dialog', { name: 'Comment 1' })
  await expect(thread).toContainText('Make the headline tighter')
  await expect(thread.locator('[data-status]')).toHaveText('Open')
  const [c] = await comments(page)
  expect(c?.text).toBe('Make the headline tighter')

  // The context was captured with it.
  const ctx = await page.evaluate(
    () =>
      (
        window as unknown as {
          __beryl: {
            useReview: { getState: () => { comments: { context: string; anchor: { kind: string; node: string } }[] } }
          }
        }
      ).__beryl.useReview.getState().comments[0],
  )
  expect(ctx?.anchor.kind).toBe('node')
  expect(ctx?.context).toContain('Layer:')

  await thread.getByRole('textbox', { name: 'Reply' }).fill('Maybe 48 px')
  await thread.getByRole('textbox', { name: 'Reply' }).press('Enter')
  await expect(thread).toContainText('Maybe 48 px')

  // The pin follows its layer when the layer moves.
  const pin = page.locator('[data-pin="1"]')
  const before = await pin.boundingBox()
  await page.evaluate(async (node) => {
    const d = (window as unknown as W).__beryl.useDoc.getState()
    const n = d.nodes.get(node)
    const frame = [...d.nodes.values()].find((x) => x.kind === 'frame' && x.name === 'Home — Desktop')?.id ?? ''
    if (n) await d.ops(frame, [{ op: 'set_styles', id: node, styles: { 'margin-top': '120px' } }])
  }, ctx?.anchor.node ?? '')
  await expect.poll(async () => (await pin.boundingBox())?.y ?? 0).toBeGreaterThan((before?.y ?? 0) + 20)

  await thread.getByRole('button', { name: 'Resolve' }).click()
  await expect(thread.locator('[data-status]')).toHaveText('Resolved')
  // A resolved pin stays while its thread is open, and goes when it closes.
  await thread.getByRole('button', { name: 'Close comment' }).click()
  await expect(pin).toBeHidden()
  await page.getByRole('button', { name: 'Review', exact: true }).click()
  const panel = page.getByRole('complementary', { name: 'Review' })
  await expect(panel).toContainText('No comments here')
  await panel.getByRole('radio', { name: 'All', exact: true }).click()
  await expect(panel.getByRole('list', { name: 'Comments' })).toContainText('Make the headline tighter')
})

test('annotations and sticky notes draw on their own layer; Shift+C hides it (D-166)', async ({ page }) => {
  await open(page)
  await page.keyboard.press('c')
  const tools = page.getByRole('toolbar', { name: 'Review tools' })
  await tools.getByRole('button', { name: 'Arrow' }).click()
  const p = await centreOf(page, 'h1')
  await page.mouse.move(p.x - 80, p.y + 60)
  await page.mouse.down()
  await page.mouse.move(p.x - 20, p.y + 20, { steps: 4 })
  await page.mouse.move(p.x, p.y, { steps: 4 })
  await page.mouse.up()
  const composer = page.getByRole('dialog', { name: 'New comment' })
  await expect(composer).toContainText('Drawing · arrow')
  await composer.getByRole('textbox', { name: 'Comment' }).fill('Point here')
  await composer.getByRole('button', { name: 'Comment', exact: true }).click()
  await expect(page.locator('[data-annotations] line')).toHaveCount(1)

  await page.getByRole('button', { name: 'Close comment' }).click()
  await tools.getByRole('button', { name: 'Sticky note' }).click()
  await page.mouse.click(p.x - 150, p.y + 100)
  await composer.getByRole('textbox', { name: 'Comment' }).fill('Ask about the copy')
  await composer.getByRole('button', { name: 'Add note' }).click()
  await expect(page.locator('[data-sticky]')).toHaveText('Ask about the copy')

  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
  await page.keyboard.press('Shift+C')
  await expect(page.locator('[data-annotations]')).toHaveCount(0)
  await expect(page.locator('[data-sticky]')).toHaveCount(0)
  await page.keyboard.press('Shift+C')
  await expect(page.locator('[data-sticky]')).toHaveCount(1)
})

test('the review panel moves with J/K, a question takes a quick reply, a removed layer keeps its comment (D-166)', async ({
  page,
}) => {
  await open(page)
  const ids = await page.evaluate(async () => {
    const w = (window as unknown as W).__beryl
    const d = w.useDoc.getState()
    const frame = [...d.nodes.values()].find((x) => x.kind === 'frame' && x.name === 'Home — Desktop')?.id ?? ''
    const h1 = [...d.nodes.values()].find((x) => x.tag === 'h1')?.id ?? ''
    const base = {
      page: d.pageId,
      author: 'user:local',
      status: 'open',
      replies: [],
      created: 0,
      updated: 0,
      number: 0,
      agent: null,
      thread: null,
      before: null,
      after: null,
      crop: null,
      afterCrop: null,
      context: null,
      handoff: false,
      drawing: null,
      choices: [],
      answer: null,
      color: null,
      removed: false,
    }
    await w.useReview.getState().put({
      ...base,
      id: 'q1',
      kind: 'question',
      author: 'agent:Claude',
      text: 'Warm or cool palette?',
      choices: ['Warm', 'Cool'],
      anchor: { kind: 'point', frame, node: null, x: 40, y: 40, w: 0, h: 0 },
    })
    await w.useReview.getState().put({
      ...base,
      id: 'c2',
      kind: 'comment',
      text: 'Second',
      anchor: { kind: 'node', frame, node: h1, x: 0, y: 0, w: 10, h: 10 },
    })
    return { frame, h1 }
  })
  await page.getByRole('button', { name: 'Review', exact: true }).click()
  const list = page.getByRole('list', { name: 'Comments' })
  await expect(list.getByRole('button')).toHaveCount(2)
  await expect(list.getByRole('button').nth(0)).toHaveAttribute('aria-current', 'true')
  await page.locator('body').press('j')
  await expect(list.getByRole('button').nth(1)).toHaveAttribute('aria-current', 'true')
  await page.locator('body').press('k')
  await page.locator('body').press('Enter')
  const q = page.getByRole('dialog', { name: 'Comment 1' })
  await expect(q).toContainText('Warm or cool palette?')
  await q.getByRole('button', { name: 'Cool' }).click()
  await expect(q.locator('[data-status]')).toHaveText('Resolved')
  expect((await comments(page)).find((c) => c.id === 'q1')?.replies.map((r) => r.text)).toEqual(['Cool'])

  // Delete the commented layer: the comment stays, marked.
  await page.evaluate(async ({ frame, h1 }) => {
    await (window as unknown as W).__beryl.useDoc.getState().ops(frame, [{ op: 'delete', ids: [h1] }])
  }, ids)
  await expect(list).toContainText('Layer removed')
})
