// SPDX-License-Identifier: AGPL-3.0-only
/** Step 11 (D-163): a frame's states switch from its label; dials tune a layer's values live. */

import { expect, type Page, test } from '@playwright/test'

type N = {
  id: string
  kind: string
  tag: string
  name?: string | null
  parent: string | null
  hidden?: boolean
  style: [string, string][]
}
type W = {
  __beryl: {
    useDoc: {
      getState: () => {
        nodes: Map<string, N>
        project: { id: string } | null
        ops: (frame: string, ops: unknown[]) => Promise<{ created?: string[] }>
      }
    }
    useSel: { getState: () => { set: (ids: string[]) => void } }
    useDesign: { getState: () => { load: (p: string) => Promise<unknown> } }
    previewDials: Map<string, Map<string, unknown>>
  }
}

async function open(page: Page) {
  await page.goto('/')
  await expect(page.getByRole('treeitem', { name: /Home — Desktop/ })).toBeVisible()
  await page.waitForTimeout(400)
}

const frameId = (page: Page) =>
  page.evaluate(
    () =>
      [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()].find(
        (n) => n.kind === 'frame' && n.name === 'Home — Desktop',
      )?.id ?? '',
  )

test('a frame switches between its states from the label (D-163)', async ({ page }) => {
  await open(page)
  const f = await frameId(page)
  await page.evaluate(async (f) => {
    const d = (window as unknown as W).__beryl.useDoc.getState()
    await d.ops(f, [
      {
        op: 'insert_html',
        parent: f,
        html: '<div style="display: contents"><p>Default</p></div><div style="display: contents"><p>Empty</p></div>',
        position: 'last',
      },
    ])
    const kids = [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()]
      .filter((n) => n.parent === f && n.tag === 'div')
      .slice(-2)
    await (window as unknown as W).__beryl.useDoc.getState().ops(f, [
      { op: 'set_link', ids: [kids[0]?.id], link: { 'screen-state': 'default' } },
      { op: 'set_link', ids: [kids[1]?.id], link: { 'screen-state': 'empty' } },
      { op: 'set_flags', id: kids[1]?.id, hidden: true },
    ])
  }, f)
  // The label sits in the aria-hidden overlay, so it is found by its data attributes.
  const tab = (name: string) => page.locator(`[aria-label="States"] [data-state="${name}"]`)
  await expect(tab('default')).toHaveAttribute('aria-selected', 'true')
  await tab('empty').click()
  await expect(tab('empty')).toHaveAttribute('aria-selected', 'true')
  const hidden = await page.evaluate(
    (f) =>
      [...(window as unknown as W).__beryl.useDoc.getState().nodes.values()]
        .filter((n) => n.parent === f && n.tag === 'div')
        .slice(-2)
        .map((n) => !!n.hidden),
    f,
  )
  expect(hidden).toEqual([true, false])
})

test('dials tune a value live and reset (D-163)', async ({ page }) => {
  await open(page)
  const f = await frameId(page)
  await page.evaluate(async (f) => {
    const w = (window as unknown as W).__beryl
    const project = w.useDoc.getState().project?.id ?? ''
    const panels = w.previewDials.get(project) ?? new Map()
    panels.set(f, {
      frame: f,
      dials: [
        {
          label: 'Corner radius',
          kind: 'slider',
          node: f,
          prop: 'border-radius',
          min: 0,
          max: 40,
          step: 1,
          unit: 'px',
          options: [],
        },
        { label: 'Accent', kind: 'color', node: f, prop: '--accent', unit: '', options: [] },
      ],
    })
    w.previewDials.set(project, panels)
    await w.useDesign.getState().load(project)
    w.useSel.getState().set([f])
  }, f)
  await page.keyboard.press('Control+Shift+;')
  const dials = page.getByRole('dialog', { name: 'Dials' })
  await expect(dials).toContainText('Dials · Home — Desktop')
  await dials.getByRole('slider', { name: 'Corner radius' }).fill('24')
  const radius = () =>
    page.evaluate(
      (f) =>
        (window as unknown as W).__beryl.useDoc
          .getState()
          .nodes.get(f)
          ?.style.find(([k]) => k === 'border-radius')?.[1] ?? null,
      f,
    )
  await expect.poll(radius).toBe('24px')
  await dials.getByRole('button', { name: 'Reset' }).click()
  await expect.poll(radius).toBeNull()
  await dials.getByRole('button', { name: 'Keep' }).click()
  await expect(dials).toBeHidden()
})
