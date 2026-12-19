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
  await composer.getByRole('button', { name: 'Save without sending' }).click()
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
  await expect(panel).toContainText('Nothing here')
  await panel.getByRole('radio', { name: 'All', exact: true }).click()
  await expect(panel.getByRole('list', { name: 'Comments' })).toContainText('Make the headline tighter')
})

test('marks and sticky notes draw on their own layer; Shift+C hides it (D-166, D-220)', async ({ page }) => {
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
  // The first mark starts a comment on the area around it.
  const composer = page.getByRole('dialog', { name: 'New comment' })
  await expect(composer).toContainText('Area')
  await expect(composer.locator('[data-mark-count]')).toHaveText('1 mark')
  await composer.getByRole('textbox', { name: 'Comment' }).fill('Point here')
  await composer.getByRole('button', { name: 'Save without sending' }).click()
  await expect(page.locator('[data-annotations] [data-mark-tool="arrow"]')).toHaveCount(1)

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

test('marks are drawn, moved, recoloured, undone and kept with the layers under them (D-220)', async ({ page }) => {
  await open(page)
  await page.keyboard.press('c')
  const h1 = await centreOf(page, 'h1')
  // An area for the comment, then marks on it from the mark bar.
  await page.mouse.move(h1.x - 160, h1.y - 50)
  await page.mouse.down()
  await page.mouse.move(h1.x + 160, h1.y + 50, { steps: 6 })
  await page.mouse.up()
  const composer = page.getByRole('dialog', { name: 'New comment' })
  await expect(composer).toContainText('Area')
  const bar = page.getByRole('toolbar', { name: 'Marks' })
  await expect(bar).toBeVisible()

  const draw = async (tool: string, from: { x: number; y: number }, to: { x: number; y: number }) => {
    await bar.getByRole('button', { name: tool, exact: true }).click()
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    await page.mouse.move((from.x + to.x) / 2, (from.y + to.y) / 2 + 6, { steps: 3 })
    await page.mouse.move(to.x, to.y, { steps: 3 })
    await page.mouse.up()
  }
  await draw('Ellipse', { x: h1.x - 60, y: h1.y - 20 }, { x: h1.x + 60, y: h1.y + 20 })
  await draw('Box', { x: h1.x - 140, y: h1.y - 40 }, { x: h1.x - 90, y: h1.y + 30 })
  await draw('Pen', { x: h1.x + 80, y: h1.y + 30 }, { x: h1.x + 140, y: h1.y + 36 })
  await expect(composer.locator('[data-mark-count]')).toHaveText('3 marks')
  await expect(page.locator('[data-draft-marks] [data-mark-tool="ellipse"]')).toHaveCount(1)

  // Text goes where it is clicked.
  await bar.getByRole('button', { name: 'Text', exact: true }).click()
  await page.mouse.click(h1.x + 90, h1.y - 40)
  await page.getByRole('textbox', { name: 'Mark text' }).fill('Hear it')
  await page.getByRole('textbox', { name: 'Mark text' }).press('Enter')
  await expect(page.locator('[data-draft-marks] text')).toHaveText('Hear it')

  // Undo takes the text away, redo brings it back.
  await bar.getByRole('button', { name: 'Undo mark' }).click()
  await expect(page.locator('[data-draft-marks] text')).toHaveCount(0)
  await bar.getByRole('button', { name: 'Redo mark' }).click()
  await expect(page.locator('[data-draft-marks] text')).toHaveCount(1)

  // Pick the ellipse up by its outline: move it and make it blue.
  await bar.getByRole('button', { name: 'Move marks' }).click()
  const ellipse = page.locator('[data-draft-marks] [data-mark-tool="ellipse"]')
  const eb = await ellipse.boundingBox()
  if (!eb) throw new Error('no ellipse')
  await page.mouse.move(eb.x + 1, eb.y + eb.height / 2)
  await page.mouse.down()
  await page.mouse.move(eb.x + 21, eb.y + eb.height / 2 + 10, { steps: 4 })
  await page.mouse.up()
  await expect(page.locator('.mark-picked')).toHaveCount(1)
  const moved = await ellipse.boundingBox()
  expect(Math.round((moved?.x ?? 0) - eb.x)).toBe(20)
  await bar.getByRole('button', { name: 'Mark colour' }).click()
  await page.getByRole('button', { name: 'Blue' }).click()
  await expect(ellipse).toHaveAttribute('stroke', '#2f6feb')
  await bar.getByRole('button', { name: 'Thicker stroke' }).click()
  // Widths are in frame pixels (drawn at the zoom): 3 px steps up to 4 px.
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (
            window as unknown as {
              __beryl: { useReview: { getState: () => { draft: { marks: { tool: string; width: number }[] } | null } } }
            }
          ).__beryl.useReview
            .getState()
            .draft?.marks.find((m) => m.tool === 'ellipse')?.width,
      ),
    )
    .toBe(4)

  // Delete takes the picked mark away; the canvas selection is left alone.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
  await page.mouse.move(h1.x - 140, h1.y - 40)
  await page.mouse.down()
  await page.mouse.up()
  await page.keyboard.press('Delete')
  await expect(composer.locator('[data-mark-count]')).toHaveText('3 marks')
  await expect(page.locator('[data-draft-marks] [data-mark-tool="box"]')).toHaveCount(0)
  await expect(page.locator('iframe[title="Home — Desktop"]').first().contentFrame().locator('h1')).toHaveCount(1)

  await composer.getByRole('textbox', { name: 'Comment' }).fill('Add a sound preview here')
  await composer.getByRole('button', { name: 'Save without sending' }).click()
  const [c] = (await page.evaluate(
    () =>
      (
        window as unknown as {
          __beryl: {
            useReview: {
              getState: () => { comments: { marks: { tool: string; color: string; layers: string[] }[] }[] }
            }
          }
        }
      ).__beryl.useReview.getState().comments,
  )) as { marks: { tool: string; color: string; layers: string[] }[] }[]
  expect(c?.marks.map((m) => m.tool)).toEqual(['ellipse', 'pen', 'text'])
  expect(c?.marks[0]?.color).toBe('#2f6feb')
  // Each mark knows the layers under it, so the agent knows what it points at.
  const h1Id = await page.evaluate(
    () => [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()].find((x) => x.tag === 'h1')?.id,
  )
  expect(c?.marks[0]?.layers).toContain(h1Id)
  // Saved marks stay on the canvas with the comment.
  await expect(page.locator('[data-comment-marks="1"] [data-mark-tool="ellipse"]')).toHaveCount(1)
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

test('a comment sent to the embedded agent carries its words, layer, marks and instructions', async ({ page }) => {
  await page.goto('/?agents')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(500)
  await page.keyboard.press('c')
  const h1 = await centreOf(page, 'h1')
  await page.mouse.click(h1.x, h1.y)
  const composer = page.getByRole('dialog', { name: 'New comment' })
  const bar = page.getByRole('toolbar', { name: 'Marks' })
  await bar.getByRole('button', { name: 'Ellipse', exact: true }).click()
  await page.mouse.move(h1.x - 60, h1.y - 20)
  await page.mouse.down()
  await page.mouse.move(h1.x + 60, h1.y + 20, { steps: 4 })
  await page.mouse.up()
  await composer.getByRole('textbox', { name: 'Comment' }).fill('Make this heading quieter')
  await composer.getByRole('button', { name: 'Send to agent' }).click()
  // The turn's message (the preview stops short of running the agent) holds everything it needs.
  const sentText = () =>
    page.evaluate(() => {
      type S = { threads: Record<string, { messages: { role: string; text: string }[] }> }
      const st = (
        window as unknown as { __beryl: { useAgentSession: { getState: () => S } } }
      ).__beryl.useAgentSession.getState()
      return (
        Object.values(st.threads)
          .flatMap((t) => t.messages)
          .find((m) => m.role === 'user' && m.text.includes('Make this heading quieter'))?.text ?? ''
      )
    })
  await expect.poll(sentText).toContain('Make this heading quieter')
  const text = await sentText()
  const h1Id = await page.evaluate(
    () => [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()].find((x) => x.tag === 'h1')?.id,
  )
  expect(text).toContain(`layer ${h1Id}`)
  expect(text).toMatch(/Layer: Home — Desktop › .+/)
  expect(text).toContain('The user marked the design')
  expect(text).toMatch(/ellipse/i)
  expect(text).toContain(`Claim ${h1Id} first`)
  expect(text).toContain('reply_comment')
  // The comment is with the agent.
  await expect.poll(async () => (await comments(page))[0]?.status).toMatch(/queued|working/)
  // With the comment open, a message from the dock carries it too: “this” means that comment.
  const ctx = await page.evaluate(() => {
    const b = (
      window as unknown as {
        __beryl: {
          useReview: { getState: () => { comments: { id: string }[]; set: (p: object) => void } }
          buildContext: (i: { mentions: [] }) => string
        }
      }
    ).__beryl
    b.useReview.getState().set({ active: b.useReview.getState().comments[0]?.id ?? null })
    return b.buildContext({ mentions: [] })
  })
  expect(ctx).toMatch(/Comment open in view: 1 \(id .+\) “Make this heading quieter” on layer .+, with 1 mark\./)
})
