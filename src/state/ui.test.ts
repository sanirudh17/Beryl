// SPDX-License-Identifier: AGPL-3.0-only
import { beforeEach, describe, expect, it } from 'vitest'
import { activeFile, useUi } from './ui'

const initial = useUi.getState()
beforeEach(() => useUi.setState(initial, true))

describe('tabs', () => {
  it('opens new files with unique names and selects them', () => {
    const ui = useUi.getState()
    ui.newFile()
    ui.newFile()
    const s = useUi.getState()
    expect(s.files.map((f) => f.name)).toEqual(['Untitled', 'Untitled 2', 'Untitled 3'])
    expect(activeFile(s)?.name).toBe('Untitled 3')
  })

  it('closing the active tab selects its neighbour; closing the last opens a fresh one', () => {
    const ui = useUi.getState()
    ui.newFile()
    ui.newFile()
    useUi.getState().selectIndex(1)
    useUi.getState().closeFile(useUi.getState().activeId)
    expect(activeFile(useUi.getState())?.name).toBe('Untitled 3')
    for (const f of [...useUi.getState().files]) useUi.getState().closeFile(f.id)
    const s = useUi.getState()
    expect(s.files).toHaveLength(1)
    expect(activeFile(s)?.name).toBe('Untitled')
  })

  it('keeps each tab’s zoom and pan', () => {
    useUi.getState().setView({ zoom: 2, panX: 40 })
    useUi.getState().newFile()
    expect(useUi.getState().zoom).toBe(1)
    useUi.getState().selectIndex(0)
    expect(useUi.getState().zoom).toBe(2)
    expect(useUi.getState().panX).toBe(40)
  })

  it('Ctrl+9 goes to the last tab', () => {
    for (let i = 0; i < 3; i++) useUi.getState().newFile()
    useUi.getState().selectIndex(0)
    useUi.getState().selectIndex(8)
    expect(activeFile(useUi.getState())?.name).toBe('Untitled 4')
  })

  it('reorders tabs', () => {
    useUi.getState().newFile()
    useUi.getState().moveFile(1, 0)
    expect(useUi.getState().files.map((f) => f.name)).toEqual(['Untitled 2', 'Untitled'])
  })
})

describe('projects', () => {
  it('a new project gets its own tab and becomes current', () => {
    useUi.getState().newProject()
    const s = useUi.getState()
    expect(s.project).toBe('Untitled project 2')
    expect(s.projects).toContain('Untitled project')
    expect(activeFile(s)?.project).toBe('Untitled project 2')
  })

  it('switching back selects that project’s open tab', () => {
    const first = useUi.getState().activeId
    useUi.getState().newProject()
    useUi.getState().switchProject('Untitled project')
    expect(useUi.getState().activeId).toBe(first)
  })
})
