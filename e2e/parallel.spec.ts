// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Step 9: parallel work against the browser preview (`?agents` fakes installed agents): the task
 * board and its variants, agents' cursors, claims and ghost frames on the canvas, the activity
 * feed, roles, pinned and searched chats, and the agents-at-once setting. Screens go to
 * docs/screens/09-parallel/ when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '09-parallel'
const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

async function shot(page: Page, name: string) {
  if (process.env.SCREENS) await page.screenshot({ path: `docs/screens/${STEP}/${name}` })
}

type W = {
  __beryl: {
    useDoc: {
      getState: () => { project: { id: string } | null; pageId: string; nodes: Map<string, { name?: string }> }
    }
    usePresence: { getState: () => Record<string, Record<string, unknown>>; setState: (s: object) => void }
    applyActivity: (a: object) => void
    board: { put: (project: string, t: object) => Promise<unknown> }
    refreshBoard: (project: string) => Promise<void>
    useRunner: { getState: () => { paused: string[]; togglePaused: (p: string) => void } }
    useAgentSession: { getState: () => Record<string, unknown>; setState: (s: object) => void }
  }
}

async function open(page: Page, query = '') {
  await page.goto(`/?agents${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

/** Two agents at work: one changed the hero and claimed it, one is building a task card's frame. */
async function seedAgents(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as W
    const doc = w.__beryl.useDoc.getState()
    const project = doc.project?.id ?? ''
    // Paused, so the seeded queued card stays queued.
    const runner = w.__beryl.useRunner.getState()
    if (!runner.paused.includes(project)) runner.togglePaused(project)
    const page = doc.pageId
    const hero = [...doc.nodes.entries()].find(([, n]) => n.name === 'Hero')?.[0] ?? ''
    // Where the board would place cards: right of every frame.
    const right = Math.max(
      ...[...doc.nodes.values()]
        .map((n) => (n as { frame?: { x: number; w: number } | null }).frame)
        .filter((f): f is { x: number; w: number } => !!f)
        .map((f) => f.x + f.w),
    )
    const frame = [...doc.nodes.entries()].find(([, n]) => n.name === 'Home — Desktop')?.[0] ?? ''
    const base = {
      project,
      page,
      write: true,
      ok: true,
      ids: [],
      created: [],
      changed: [],
      deleted: [],
      name: null,
      at: Date.now(),
    }
    w.__beryl.applyActivity({ ...base, client: 'claude-a1b2c3', tool: 'apply_ops', changed: [hero] })
    w.__beryl.applyActivity({ ...base, client: 'codex-d4e5f6', tool: 'get_screenshot', write: false, ids: [frame] })
    w.__beryl.usePresence.setState({
      claims: { [project]: [{ node: hero, owner: 'agent:claude-a1b2c3', until: Date.now() + 60_000 }] },
    })
    const cards = [
      {
        id: 'k1',
        title: 'Pricing page, dark',
        brief: '',
        status: 'running',
        page,
        agent: null,
        role: 'Designer',
        group: null,
        assignee: 'agent:codex-d4e5f6',
        owner: null,
        slot: { x: right + 120, y: 0, w: 1440, h: 1024 },
        result: [],
        note: null,
        attempts: 1,
        created: 1,
        updated: 1,
      },
      {
        id: 'k2',
        title: 'Onboarding, mobile',
        brief: '',
        status: 'queued',
        page,
        agent: null,
        role: null,
        group: null,
        assignee: null,
        owner: null,
        slot: { x: right + 1680, y: 0, w: 390, h: 844 },
        result: [],
        note: null,
        attempts: 0,
        created: 2,
        updated: 2,
      },
    ]
    return Promise.all(cards.map((c) => w.__beryl.board.put(project, c))).then(() => w.__beryl.refreshBoard(project))
  })
}

test('the board queues variants; in the preview they fail with a reason and can be retried or removed', async ({
  page,
}) => {
  await open(page)
  await page.getByRole('button', { name: /^Task board/ }).click()
  const panel = page.getByRole('dialog', { name: 'Task board' })
  await expect(panel).toContainText('No tasks queued')
  await panel.getByRole('textbox', { name: 'New task' }).fill('Hero section')
  await panel.getByRole('radio', { name: '×3' }).click()
  await panel.getByRole('button', { name: 'Queue 3 variants' }).click()
  // The preview cannot run agents: each card fails with the reason, ready for a retry.
  const failed = panel.getByRole('region', { name: 'Failed' })
  await expect(failed.getByRole('listitem')).toHaveCount(3)
  await expect(failed).toContainText('Hero section · 1 of 3')
  await expect(failed).toContainText('runs inside the Beryl desktop app')
  await expect(failed.getByRole('button', { name: 'Retry Hero section · 2 of 3' })).toBeVisible()
  await failed.getByRole('button', { name: 'Remove Hero section · 3 of 3' }).click()
  await expect(failed.getByRole('listitem')).toHaveCount(2)
  // Paused, a new card waits in the queue.
  await panel.getByRole('button', { name: 'Pause the board' }).click()
  await panel.getByRole('textbox', { name: 'New task' }).fill('Footer')
  await panel.getByRole('radio', { name: '×1' }).click()
  await panel.getByRole('button', { name: 'Queue task' }).click()
  await expect(panel.getByRole('region', { name: 'Queued' })).toContainText('Footer')
  await expect(panel).toContainText('Paused')
  // The feed says who queued what.
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /^Activity/ }).click()
  await expect(page.getByRole('list', { name: 'Activity' })).toContainText('You queued “Footer”')
  await expect(page.getByRole('list', { name: 'Activity' })).toContainText('You queued 3 variants of “Hero section”')
})

test('agents show as named orbs in their own colours, with claims, ghost frames and feed lines', async ({
  page,
}) => {
  await open(page)
  await seedAgents(page)
  const claude = page.locator('[data-agent-cursor="claude-a1b2c3"]')
  const codex = page.locator('[data-agent-cursor="codex-d4e5f6"]')
  await expect(claude).toBeVisible()
  await expect(codex).toBeVisible()
  const colours = await page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>('[data-agent-cursor]')].map((e) => e.style.getPropertyValue('--agent')),
  )
  expect(new Set(colours).size).toBe(2)
  await expect(page.locator('[data-claim]')).toHaveCount(1)
  await expect(page.locator('[data-ghost="k1"]')).toBeVisible()
  await expect(page.locator('[data-ghost="k2"]')).toContainText('queued')
  // A ghost sits right of the frames, where the card's slot says.
  const slot = await page.locator('[data-ghost="k2"]').boundingBox()
  expect(slot && slot.width / slot.height).toBeCloseTo(390 / 844, 1)
  // The feed lists the write (not the screenshot), and a click selects what changed.
  await page.getByRole('button', { name: /^Activity/ }).click()
  const feed = page.getByRole('list', { name: 'Activity' })
  await expect(feed.getByRole('listitem')).toHaveCount(1)
  await expect(feed).toContainText('changed 1 layer in Home — Desktop')
  await feed.getByRole('button').first().click()
  await expect(page.getByRole('treeitem', { name: /^Hero/ })).toHaveAttribute('aria-selected', 'true')
})

test('a chat can take a role; chats can be pinned and searched, and a side chat starts from the reply', async ({
  page,
}) => {
  await open(page)
  const connect = page.getByRole('button', { name: 'Connect AI' })
  if ((await connect.getAttribute('aria-pressed')) !== 'true') await connect.click()
  await page.getByRole('button', { name: 'Role: none' }).click()
  await page.getByRole('menuitemradio', { name: /Critic/ }).click()
  await expect(page.getByRole('button', { name: 'Role: Critic' })).toBeVisible()
  // Seven chats, one with a reply.
  await page.evaluate(() => {
    const w = window as unknown as W
    const st = w.__beryl.useAgentSession.getState() as {
      activeId: string
      threads: Record<string, object>
      projectId: string
    }
    const threads = { ...st.threads }
    for (let i = 0; i < 7; i++) {
      const id = `t-seed-${i}`
      threads[id] = {
        ...threads[st.activeId],
        id,
        title: i === 3 ? 'Checkout review' : `Chat ${i}`,
        updated: Date.now() - i * 1000,
        messages: [
          { id: `u${i}`, role: 'user', text: 'Look', thought: '', tools: [], state: 'done' },
          { id: `a${i}`, role: 'assistant', text: `Reply ${i}`, thought: '', tools: [], state: 'done' },
        ],
      }
    }
    w.__beryl.useAgentSession.setState({ threads, activeId: 't-seed-3' })
  })
  const trigger = page.getByRole('button', { name: /^Chats:/ })
  await trigger.click()
  const menu = page.getByRole('dialog', { name: 'Chats' })
  const rows = menu.locator('.group')
  await menu.getByRole('textbox', { name: 'Search chats' }).fill('checkout')
  await expect(rows).toHaveCount(1)
  await expect(rows.first()).toContainText('Checkout review')
  // Row actions show on hover, like the delete button.
  await rows.first().hover()
  await menu.getByRole('button', { name: 'Pin Checkout review' }).click()
  await menu.getByRole('textbox', { name: 'Search chats' }).fill('')
  await expect(rows).toHaveCount(7)
  // Pinned comes first.
  await expect(rows.first()).toContainText('Checkout review')
  await expect(menu.getByRole('button', { name: 'Unpin Checkout review', includeHidden: true })).toBeAttached()
  await menu.getByRole('button', { name: 'Side chat from this one' }).click()
  await expect(trigger).toHaveAttribute('aria-label', 'Chats: Side: Checkout review')
  await expect(page.getByRole('region', { name: 'Agent' })).toContainText('Reply 3')
})

test('Settings sets how many agents run at once', async ({ page }) => {
  await open(page)
  await page.keyboard.press('Control+Comma')
  await page.getByRole('dialog').getByRole('button', { name: 'Agents', exact: true }).click()
  const seg = page.getByRole('radiogroup', { name: 'Agents at once' })
  await expect(seg.getByRole('radio', { name: '4' })).toHaveAttribute('aria-checked', 'true')
  await seg.getByRole('radio', { name: '2' }).click()
  await expect(seg.getByRole('radio', { name: '2' })).toHaveAttribute('aria-checked', 'true')
})

test('screens: board, activity and agents on the canvas in all four appearances', async ({ page }) => {
  test.skip(!process.env.SCREENS, 'screens only')
  for (const [theme, material] of COMBOS) {
    await open(page, `&theme=${theme}&material=${material}`)
    await seedAgents(page)
    await page.evaluate(() => (window as unknown as { __beryl: { useAgents?: unknown } }).__beryl)
    // Frame the frames and both ghosts between the side panels.
    await page.evaluate(() => {
      const w = window as unknown as {
        __beryl: { useUi: { getState: () => { setView: (v: { zoom: number; panX: number; panY: number }) => void } } }
      }
      w.__beryl.useUi.getState().setView({ zoom: 0.2, panX: 340, panY: 160 })
    })
    await page.waitForTimeout(500)
    await shot(page, `canvas-${theme}-${material}.png`)
    await page.getByRole('button', { name: /^Task board/ }).click()
    await page.waitForTimeout(300)
    await shot(page, `board-${theme}-${material}.png`)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: /^Activity/ }).click()
    await page.waitForTimeout(300)
    await shot(page, `activity-${theme}-${material}.png`)
    await page.keyboard.press('Escape')
  }
})
