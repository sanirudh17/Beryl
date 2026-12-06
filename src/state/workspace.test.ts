// SPDX-License-Identifier: AGPL-3.0-only
import { beforeAll, describe, expect, it } from 'vitest'
import { useDoc } from '../doc/store'
import { useWorkspace } from './workspace'

const ws = () => useWorkspace.getState()
const titles = () => ws().tabs.map((t) => t.title)

describe('workspace tabs', () => {
  beforeAll(async () => {
    localStorage.clear()
    await ws().init()
  })

  it('opens the sample project in the preview', () => {
    expect(ws().tabs).toHaveLength(1)
    expect(useDoc.getState().project?.name).toBe('Untitled project')
    expect(useDoc.getState().nodes.size).toBeGreaterThan(0)
  })

  it('Ctrl+T adds a page of the current project in a new tab and shows it', async () => {
    await ws().newTab()
    expect(titles()).toEqual(['Page 1', 'Page 2'])
    expect(useDoc.getState().pages.map((p) => p.name)).toEqual(['Page 1', 'Page 2'])
    expect(useDoc.getState().pageId).toBe(ws().tabs[1]?.pageId)
  })

  it('opening a project twice focuses its tab; a new project gets a unique name', async () => {
    await ws().newProject()
    await ws().newProject()
    const names = ws().tabs.map((t) => t.project.name)
    expect(names.slice(-2)).toEqual(['Untitled project 2', 'Untitled project 3'])
    const first = ws().tabs[0]
    await ws().openProject(first?.project.path ?? '')
    expect(ws().activeId).toBe(first?.id)
    expect(ws().tabs).toHaveLength(4)
  })

  it('Ctrl+9 selects the last tab and tabs reorder', async () => {
    ws().selectIndex(8)
    await new Promise((r) => setTimeout(r, 0))
    expect(ws().activeId).toBe(ws().tabs.at(-1)?.id)
    const order = ws().tabs.map((t) => t.id)
    ws().moveTab(3, 0)
    expect(ws().tabs[0]?.id).toBe(order[3])
  })

  it('closing the last tab goes home and remembers the session', async () => {
    for (const t of [...ws().tabs]) await ws().closeTab(t.id)
    expect(ws().activeId).toBeNull()
    expect(useDoc.getState().project).toBeNull()
    const saved = JSON.parse(localStorage.getItem('beryl.session') ?? '{}')
    expect(saved.tabs).toEqual([])
  })

  it('pins sort first in recents', async () => {
    const target = ws().recent.find((p) => p.name === 'Untitled project 3')
    await ws().pin(target?.path ?? '', true)
    expect(ws().recent[0]?.name).toBe('Untitled project 3')
  })
})
