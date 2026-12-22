// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 8: the agent dock against the browser preview (`?agents` fakes installed agents): `/`
 * commands and `@` layers in the composer, design-mode picks, queued follow-ups, plans, turn
 * cards and the chat menu. Screens go to docs/screens/08-dock/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '08-dock'
const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

async function shot(page: Page, name: string) {
  if (process.env.SCREENS) await page.screenshot({ path: `docs/screens/${STEP}/${name}` })
}

async function openDock(page: Page, query = '') {
  await page.goto(`/?agents${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  // Connect AI toggles, and the dock's open state persists across reloads.
  const connect = page.getByRole('button', { name: 'Connect AI' })
  if ((await connect.getAttribute('aria-pressed')) !== 'true') await connect.click()
  await expect(page.getByRole('textbox', { name: 'Message the agent' })).toBeVisible()
  // Hit tests and boxes mean nothing while the dock is still sliding in.
  await expect(page.locator('main[data-dock-moving]')).toHaveCount(0)
}

/** Fills the open chat with a finished turn (with its card) and a running one (with a plan and a queued follow-up). */
async function seedConversation(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as {
      __beryl: {
        useAgentSession: { getState: () => Record<string, never>; setState: (s: object) => void }
        useDoc: {
          getState: () => {
            project: { id: string } | null
            nodes: Map<string, { name?: string }>
            children: Map<string, string[]>
          }
        }
      }
    }
    const doc = w.__beryl.useDoc.getState()
    const hero = [...doc.nodes.entries()].find(([, n]) => n.name === 'Hero')?.[0] ?? 'x'
    const ids: [string][] = [[hero], [doc.children.get(hero)?.[0] ?? 'y']]
    const st = w.__beryl.useAgentSession.getState() as unknown as {
      activeId: string
      threads: Record<string, object>
    }
    const t = st.threads[st.activeId]
    w.__beryl.useAgentSession.setState({
      threads: {
        ...st.threads,
        [st.activeId]: {
          ...t,
          title: 'Tighten the hero',
          messages: [
            {
              id: 'u1',
              role: 'user',
              text: 'Tighten @Hero and make the heading bolder.',
              thought: '',
              tools: [],
              state: 'done',
              mentions: [{ id: ids[0]?.[0] ?? 'x', name: 'Hero' }],
            },
            {
              id: 'a1',
              turnId: 't1',
              role: 'assistant',
              agentId: 'claude',
              modelLabel: 'Opus 5.5',
              text: 'Tightened the hero padding to 48 px and set the heading to 700. Verdict: balanced, nothing to fix.',
              thought: '',
              tools: [
                { id: 'x1', name: 'get_tree_summary', summary: 'Home — Desktop', state: 'ok' },
                { id: 'x2', name: 'apply_ops', summary: 'set_styles id=hero', state: 'ok' },
              ],
              state: 'done',
              card: {
                project: doc.project?.id ?? '',
                page: 'p',
                before: 'c1',
                after: 'c2',
                changes: ids.map(([id], i) => ({ id, group: i ? 'text' : 'layout' })),
              },
            },
            { id: 'u2', role: 'user', text: '/critique', command: '/critique', thought: '', tools: [], state: 'done' },
            {
              id: 'a2',
              turnId: 't2',
              role: 'assistant',
              agentId: 'claude',
              modelLabel: 'Opus 5.5',
              text: '',
              thought: '',
              statusLine: 'Running lint…',
              tools: [{ id: 'x3', name: 'lint', summary: 'Home — Desktop', state: 'running' }],
              state: 'running',
              plan: [
                { content: 'Inspect the frame and run lint', status: 'completed' },
                { content: 'Look at a screenshot', status: 'in_progress' },
                { content: 'List the issues by severity', status: 'pending' },
              ],
            },
          ],
          activeTurnId: 't2',
          queue: [
            {
              id: 'q1',
              text: 'Then fix the contrast issues it finds.',
              agentId: 'claude',
              modelId: null,
              modelLabel: 'Opus 5.5',
              effort: null,
              protocol: null,
              chips: [],
              images: [],
              files: [],
              mentions: [],
            },
          ],
        },
      },
    })
  })
}

test('`/` lists commands and Enter completes one; `@` lists layers and adds a mention', async ({ page }) => {
  await openDock(page)
  const box = page.getByRole('textbox', { name: 'Message the agent' })
  await box.pressSequentially('/va')
  const commands = page.getByRole('listbox', { name: 'Commands' })
  await expect(commands).toContainText('/variants')
  // On screen, just above the composer, not clipped by the dock.
  const listBox = await commands.boundingBox()
  const composerBox = await page.locator('[aria-label="Message composer"]').boundingBox()
  expect(listBox && composerBox && listBox.y + listBox.height <= composerBox.y + 1).toBeTruthy()
  expect(listBox && listBox.y > 0).toBeTruthy()
  const hit = await page.evaluate(
    ([x, y]: [number, number]) => !!document.elementFromPoint(x, y)?.closest('[role=listbox]'),
    [(listBox?.x ?? 0) + 20, (listBox?.y ?? 0) + 12] as [number, number],
  )
  expect(hit).toBe(true)
  await box.press('Enter')
  await expect(commands).toBeHidden()
  await expect(box).toHaveValue('/variants 3 ')
  await box.fill('')
  await box.pressSequentially('Tighten @He')
  const layers = page.getByRole('listbox', { name: 'Layers' })
  await expect(layers.getByRole('option').first()).toContainText('Hero')
  await box.press('Enter')
  await expect(box).toHaveValue('Tighten @Hero ')
  await expect(page.getByRole('button', { name: 'Remove @Hero' })).toBeVisible()
  // Escape closes the list without clearing the draft.
  await box.pressSequentially('@')
  await expect(layers).toBeVisible()
  await box.press('Escape')
  await expect(layers).toBeHidden()
  await expect(box).toHaveValue('Tighten @Hero @')
})

test('design mode: a click picks the layer under the pointer as numbered pick 1, without moving it', async ({
  page,
}) => {
  await openDock(page)
  await page.getByRole('button', { name: /^Design mode: pick layers/ }).click()
  const hero = page.getByRole('treeitem', { name: /^Know the water/ })
  const canvas = page.locator('[aria-label="Canvas"]')
  const before = await page.evaluate(() => {
    const w = window as unknown as { __beryl: { useDoc: { getState: () => { nodes: Map<string, unknown> } } } }
    return JSON.stringify([...w.__beryl.useDoc.getState().nodes.values()])
  })
  const p = await canvas.evaluate((c) => {
    const world = document.querySelector<HTMLElement>('.canvas-world')
    const m = new DOMMatrix(getComputedStyle(world as HTMLElement).transform)
    const r = c.getBoundingClientRect()
    return { x: r.left + m.e + 200 * m.a, y: r.top + m.f + 300 * m.a }
  })
  await page.mouse.click(p.x, p.y)
  await expect(hero).toHaveAttribute('aria-selected', 'true')
  const pick = page.locator('[aria-label="Message composer"]').getByRole('button', { name: /^1 "Know the water/ })
  await expect(pick).toContainText('1')
  const after = await page.evaluate(() => {
    const w = window as unknown as { __beryl: { useDoc: { getState: () => { nodes: Map<string, unknown> } } } }
    return JSON.stringify([...w.__beryl.useDoc.getState().nodes.values()])
  })
  expect(after).toBe(before)
})

test('a working agent shows what it does in plain words; a finished turn folds to a line that opens', async ({
  page,
}) => {
  await openDock(page)
  await seedConversation(page)
  await page.evaluate(() => {
    type T = { messages: { id: string; tools: object[] }[] }
    type S = { activeId: string; threads: Record<string, T> }
    const s = (
      window as never as { __beryl: { useAgentSession: { getState: () => S; setState: (s: object) => void } } }
    ).__beryl.useAgentSession
    const st = s.getState()
    const t = st.threads[st.activeId] as T
    const messages = t.messages.map((m) =>
      m.id === 'a1'
        ? {
            ...m,
            text: 'Renamed **Untitled** to `Hello`.\n\n- One\n- Two',
            thought: 'The user wants a calmer hero.',
            startedAt: 1_000,
            endedAt: 15_000,
            tools: [
              { id: 'r1', name: 'read_file', summary: 'C:\\x\\mcp\\beryl\\a.json', state: 'ok' },
              { id: 'r2', name: 'read_file', summary: 'C:\\x\\mcp\\beryl\\b.json', state: 'ok' },
              { id: 'r3', name: 'call_mcp_tool', summary: 'ServerName=beryl ToolName=get_tree_summary', state: 'ok' },
              ...m.tools.slice(1),
            ],
          }
        : m.id === 'a2'
          ? { ...m, startedAt: Date.now() - 4_000 }
          : m,
    )
    s.setState({ threads: { ...st.threads, [st.activeId]: { ...t, messages } } })
  })
  const dock = page.getByRole('region', { name: 'Agent', exact: true })
  const live = dock.locator('[data-activity="live"]')
  await expect(live.getByRole('status')).toHaveText('Checking for problems')
  await expect(live.locator('[data-work-dots="look"]')).toBeVisible()
  await expect(live.getByText(/^\d+ s$/)).toBeVisible()
  const done = dock.locator('[data-activity="done"]')
  await expect(done.getByRole('listitem')).toHaveCount(0)
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/chat.png` })
  await done.getByRole('button', { name: '4 steps · 14 s' }).click()
  await expect(done.getByRole('listitem')).toHaveText(['Read tool help×2', 'Read the layers', 'Edited the design'])
  await expect(done.locator('[data-thought]')).toHaveText('The user wants a calmer hero.')
  // Replies read as text, not as Markdown marks.
  await expect(dock.locator('strong', { hasText: 'Untitled' })).toBeVisible()
  await expect(dock.getByText('**')).toHaveCount(0)
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/chat-open.png` })
})

test('a running turn shows its plan; follow-ups queue and can be removed; a finished turn has its card', async ({
  page,
}) => {
  await openDock(page)
  await seedConversation(page)
  const dock = page.getByRole('region', { name: 'Agent' })
  await expect(dock.getByRole('region', { name: 'Plan' })).toContainText('1 of 3')
  await expect(dock.getByRole('region', { name: 'Plan' })).toContainText('Look at a screenshot')
  const card = dock.getByRole('region', { name: 'Turn changes' })
  await expect(card).toContainText('2 layers changed')
  await expect(card.getByRole('button', { name: 'Undo turn' })).toBeEnabled()
  await expect(card.getByRole('button', { name: 'Restore to here' })).toBeEnabled()
  await card.getByRole('button', { name: /layers changed/ }).click()
  await expect(page.getByRole('treeitem', { name: /^Hero/ })).toHaveAttribute('aria-selected', 'true')
  // The command shows as typed, not as its expansion.
  await expect(dock.getByText('/critique', { exact: true })).toBeVisible()
  // While a turn runs, Enter queues.
  const box = page.getByRole('textbox', { name: 'Message the agent' })
  await expect(box).toHaveAttribute('placeholder', 'Queue a follow-up…')
  await box.fill('And check the mobile frame.')
  await expect(page.getByRole('button', { name: 'Queue message' })).toBeVisible()
  await box.press('Enter')
  const queue = page.getByRole('list', { name: 'Queued messages' })
  await expect(queue.getByRole('listitem')).toHaveCount(2)
  await queue.getByRole('button', { name: 'Remove queued message' }).first().click()
  await expect(queue.getByRole('listitem')).toHaveCount(1)
  await expect(queue).toContainText('And check the mobile frame.')
})

test('the chat menu lists this project’s chats and starts a new one', async ({ page }) => {
  await openDock(page)
  await seedConversation(page)
  const trigger = page.getByRole('button', { name: /^Chats:/ })
  await expect(trigger).toHaveAttribute('aria-label', 'Chats: Tighten the hero')
  await trigger.click()
  const menu = page.getByRole('dialog', { name: 'Chats' })
  await expect(menu).toContainText('Tighten the hero')
  await expect(menu.getByRole('img', { name: 'Working' })).toBeVisible()
  await menu.getByRole('button', { name: 'New chat' }).click()
  await expect(trigger).toHaveAttribute('aria-label', 'Chats: New chat')
  await trigger.click()
  await menu.getByText('Tighten the hero').click()
  await expect(page.getByRole('region', { name: 'Plan' })).toBeVisible()
})

test('screens: the dock in all four appearances', async ({ page }) => {
  test.skip(!process.env.SCREENS, 'screens only')
  for (const [theme, material] of COMBOS) {
    await openDock(page, `&theme=${theme}&material=${material}`)
    await seedConversation(page)
    await page.waitForTimeout(300)
    await shot(page, `conversation-${theme}-${material}.png`)
    const box = page.getByRole('textbox', { name: 'Message the agent' })
    await box.pressSequentially('/')
    await page.waitForTimeout(200)
    await shot(page, `commands-${theme}-${material}.png`)
    await box.fill('')
    await box.pressSequentially('Make @')
    await page.waitForTimeout(200)
    await shot(page, `mentions-${theme}-${material}.png`)
    await box.press('Escape')
    await page.getByRole('button', { name: /^Chats:/ }).click()
    await page.waitForTimeout(250)
    await shot(page, `chats-${theme}-${material}.png`)
    await page.keyboard.press('Escape')
  }
})

test('a floating dock minimizes to a pill in place and comes back where it was (D-194)', async ({ page }) => {
  await openDock(page)
  await page.getByRole('button', { name: 'Agent layout' }).click()
  await page.getByRole('menuitem', { name: 'Float' }).click()
  // The docked dock slides away while the floating one appears.
  const dock = page.getByRole('region', { name: 'Agent' })
  await expect(dock).toHaveCount(1)
  await expect(dock).toBeVisible()
  const before = await dock.boundingBox()
  await page.getByRole('button', { name: 'Minimize' }).click()
  const pill = page.getByRole('button', { name: /^Agent, minimized/ })
  await expect(pill).toBeVisible()
  await expect(page.getByRole('textbox', { name: 'Message the agent' })).toHaveCount(0)
  const box = await pill.boundingBox()
  expect(Math.round(box?.x ?? 0)).toBe(Math.round(before?.x ?? -1))
  expect(Math.round(box?.y ?? 0)).toBe(Math.round(before?.y ?? -1))
  // Dragging moves the pill and does not restore it.
  if (!box) throw new Error('pill not visible')
  await page.mouse.move(box.x + 40, box.y + 20)
  await page.mouse.down()
  await page.mouse.move(box.x + 100, box.y + 60, { steps: 5 })
  await page.mouse.up()
  await expect(pill).toBeVisible()
  const moved = await pill.boundingBox()
  expect(Math.round(moved?.x ?? 0)).toBe(Math.round(box.x + 60))
  // Ctrl+J restores it, at the place it was dragged to.
  await page.keyboard.press('Control+j')
  await expect(page.getByRole('textbox', { name: 'Message the agent' })).toBeVisible()
  // Measured once the window has finished growing back in (D-203).
  await expect
    .poll(async () => Math.round((await page.getByRole('region', { name: 'Agent' }).boundingBox())?.x ?? 0))
    .toBe(Math.round(box.x + 60))
  // A click on the pill restores it too.
  await page.getByRole('button', { name: 'Minimize' }).click()
  await pill.click()
  await expect(page.getByRole('textbox', { name: 'Message the agent' })).toBeVisible()
})
