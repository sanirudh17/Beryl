// SPDX-License-Identifier: AGPL-3.0-only
import { describe, expect, it } from 'vitest'
import { greeting, sortProjects } from './homePrefs'

describe('home sort and greeting', () => {
  const list = [
    { name: 'Project 10', openedAt: 3, editedAt: 1 },
    { name: 'alpha', openedAt: 1, editedAt: 9 },
    { name: 'Project 2', openedAt: 2, editedAt: null },
  ]
  it('sorts by last opened, last edited (opened when never edited) and name', () => {
    expect(sortProjects(list, 'opened').map((p) => p.name)).toEqual(['Project 10', 'Project 2', 'alpha'])
    expect(sortProjects(list, 'edited').map((p) => p.name)).toEqual(['alpha', 'Project 2', 'Project 10'])
    expect(sortProjects(list, 'name').map((p) => p.name)).toEqual(['alpha', 'Project 2', 'Project 10'])
  })
  it('greets by the hour', () => {
    expect(greeting(9)).toBe('Good morning')
    expect(greeting(14)).toBe('Good afternoon')
    expect(greeting(20)).toBe('Good evening')
    expect(greeting(2)).toBe('Good evening')
  })
})
