// SPDX-License-Identifier: AGPL-3.0-only
/**
 * D-225: an agent at work on the canvas. A frame an agent is building carries a light in its
 * colour from the write's start until a moment after it lands; the agent's orb says what it is
 * doing and shows Done when its turn ends, then goes. Screens go to docs/screens/24-building/
 * when SCREENS=1.
 */

import { expect, type Page, test } from '@playwright/test'

const STEP = '24-building'
const COMBOS = [
  ['light', 'solid'],
  ['dark', 'solid'],
  ['light', 'glass'],
  ['dark', 'glass'],
] as const

type W = {
  __beryl: {
    useDoc: {
      getState: () => { project: { id: string } | null; pageId: string; nodes: Map<string, { name?: string }> }
    }
    applyActivity: (a: object) => void
    useAgentSession: { getState: () => Record<string, unknown>; setState: (s: object) => void }
    useUi: { getState: () => { setView: (v: { zoom: number; panX: number; panY: number }) => void } }
  }
}

async function open(page: Page, query = '') {
  await page.goto(`/?agents${query}`)
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
}

/** One call from `client`: `started` marks a design write that has begun. */
async function act(page: Page, client: string, tool: string, layer: string, extra: object = {}) {
  await page.evaluate(
    ({ client, tool, layer, extra }) => {
      const w = window as unknown as W
      const doc = w.__beryl.useDoc.getState()
      const id = [...doc.nodes.entries()].find(([, n]) => n.name === layer)?.[0] ?? ''
      w.__beryl.applyActivity({
        client,
        project: doc.project?.id ?? '',
        page: doc.pageId,
        tool,
        write: true,
        ok: true,
        ids: [id],
        created: [],
        changed: [],
        deleted: [],
        name: null,
        at: Date.now(),
        ...extra,
      })
    },
    { client, tool, layer, extra },
  )
}

/** A chat in this window whose turn is `client`, running or finished. */
async function turn(page: Page, client: string, state: 'running' | 'done') {
  await page.evaluate(
    ({ client, state }) => {
      const s = (window as unknown as W).__beryl.useAgentSession
      const st = s.getState() as { threads: Record<string, { messages: object[] }>; activeId: string }
      const t = st.threads[st.activeId]
      if (!t) return
      const others = t.messages.filter((m) => (m as { client?: string }).client !== client)
      const msg = { id: `m-${client}`, role: 'assistant', text: '', thought: '', tools: [], state, client }
      s.setState({ threads: { ...st.threads, [st.activeId]: { ...t, messages: [...others, msg] } } })
    },
    { client, state },
  )
}

const frameId = (page: Page, name: string) =>
  page.evaluate(
    (name) =>
      [...(window as unknown as W).__beryl.useDoc.getState().nodes.entries()].find(([, n]) => n.name === name)?.[0],
    name,
  )

test('a frame glows while an agent builds it, and stops a moment after the write lands', async ({ page }) => {
  await open(page)
  const frame = await frameId(page, 'Home — Desktop')
  await act(page, 'claude-a1b2c3', 'apply_ops', 'Hero', { started: true })
  const aura = page.locator(`[data-agent-aura="${frame}"]`)
  await expect(aura).toBeVisible()
  // The light is the agent's colour, around the frame it is building.
  const box = await aura.boundingBox()
  const tile = await page.locator('iframe[title="Home — Desktop"]').first().boundingBox()
  expect(box && tile && Math.abs(box.width - tile.width)).toBeLessThan(4)
  const orb = page.locator('[data-agent-cursor="claude-a1b2c3"]')
  await expect(orb).toHaveAttribute('data-phase', 'working')
  await expect(orb).toContainText('Editing Home — Desktop')
  // The write lands: the glow holds, then fades out and goes.
  await act(page, 'claude-a1b2c3', 'apply_ops', 'Hero', { changed: [] })
  await expect(aura).toBeVisible()
  await expect(aura).toHaveCount(0, { timeout: 6000 })
  // A read leaves frames dark.
  await act(page, 'claude-a1b2c3', 'get_screenshot', 'Home — Desktop', { write: false })
  await expect(orb).toContainText('Looking at Home — Desktop')
  await expect(page.locator('[data-agent-aura]')).toHaveCount(0)
})

test("an agent's orb says Done when its turn ends, then goes", async ({ page }) => {
  await open(page)
  await turn(page, 'claude-a1b2c3', 'running')
  await act(page, 'claude-a1b2c3', 'apply_ops', 'Hero', { started: true })
  const orb = page.locator('[data-agent-cursor="claude-a1b2c3"]')
  await expect(orb).toHaveAttribute('data-phase', 'working')
  await turn(page, 'claude-a1b2c3', 'done')
  await expect(orb).toHaveAttribute('data-phase', 'done')
  await expect(orb).toContainText('Done')
  // Done ends the glow at once.
  await expect(page.locator('[data-agent-aura]:not([data-leaving])')).toHaveCount(0)
  await expect(orb).toHaveCount(0, { timeout: 5000 })
})

test('two agents keep their own colours on their own frames', async ({ page }) => {
  await open(page)
  await act(page, 'claude-a1b2c3', 'apply_ops', 'Hero', { started: true })
  await act(page, 'codex-d4e5f6', 'write_html', 'Today — Mobile', { started: true })
  const colours = await page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>('[data-agent-aura]')].map((e) => e.style.getPropertyValue('--agent')),
  )
  expect(colours).toHaveLength(2)
  expect(new Set(colours).size).toBe(2)
})

test('the Activity panel lists the agents at work, with what each is doing (after Elyx)', async ({ page }) => {
  await open(page)
  await turn(page, 'claude-a1b2c3', 'running')
  await act(page, 'claude-a1b2c3', 'apply_ops', 'Hero', { started: true })
  await act(page, 'codex-d4e5f6', 'get_screenshot', 'Today — Mobile', { write: false })
  const button = page.getByRole('button', { name: /^Activity, 2 working/ })
  await expect(button).toBeVisible()
  await button.click()
  const list = page.getByRole('list', { name: 'Working' })
  await expect(list.getByRole('listitem')).toHaveCount(2)
  await expect(list.locator('[data-working="claude-a1b2c3"]')).toContainText('Editing Home — Desktop')
  await expect(list.locator('[data-working="codex-d4e5f6"]')).toContainText('Looking at Today — Mobile')
  await expect(page.getByRole('dialog', { name: 'Activity' })).toContainText('2 working')
  // The turn ends: its row says Done, and the count drops.
  await turn(page, 'claude-a1b2c3', 'done')
  await expect(list.locator('[data-working="claude-a1b2c3"]')).toContainText('Done')
  await expect(page.getByRole('dialog', { name: 'Activity' })).toContainText('1 working')
})

test('screens: agents building frames in all four appearances', async ({ page }) => {
  test.skip(!process.env.SCREENS, 'screens only')
  for (const [theme, material] of COMBOS) {
    await open(page, `&theme=${theme}&material=${material}`)
    await page.evaluate(() =>
      (window as unknown as W).__beryl.useUi.getState().setView({ zoom: 0.42, panX: 300, panY: 150 }),
    )
    await turn(page, 'codex-d4e5f6', 'running')
    await act(page, 'claude-a1b2c3', 'apply_ops', 'Hero', { started: true })
    await act(page, 'codex-d4e5f6', 'write_html', 'Today — Mobile', { started: true })
    await page.waitForTimeout(900)
    await page.screenshot({ path: `docs/screens/${STEP}/building-${theme}-${material}.png` })
    await page.getByRole('button', { name: /^Activity/ }).click()
    await page.waitForTimeout(300)
    await page.screenshot({ path: `docs/screens/${STEP}/working-${theme}-${material}.png` })
    await page.keyboard.press('Escape')
    await turn(page, 'codex-d4e5f6', 'done')
    await page.waitForTimeout(500)
    await page.screenshot({ path: `docs/screens/${STEP}/done-${theme}-${material}.png` })
  }
})
