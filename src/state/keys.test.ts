// SPDX-License-Identifier: AGPL-3.0-only
import { beforeEach, describe, expect, it } from 'vitest'
import { ACTIONS, chord, refused, shownKeys, takenBy, useKeys } from './keys'

const ev = (key: string, code: string, mods = '') => ({
  key,
  code,
  ctrlKey: mods.includes('c'),
  metaKey: false,
  altKey: mods.includes('a'),
  shiftKey: mods.includes('s'),
})
const all = ACTIONS.flatMap((g) => g.rows)
const by = (id: string) => all.find((a) => a.id === id) ?? { id, label: '', keys: '' }

describe('shortcuts', () => {
  beforeEach(() => useKeys.setState({ custom: {} }))
  it('names a key press the way it is written', () => {
    expect(chord(ev('z', 'KeyZ', 'cs'))).toBe('Ctrl Shift Z')
    expect(chord(ev('+', 'Equal', 'cs'))).toBe('Ctrl Shift =')
    expect(chord(ev('!', 'Digit1', 's'))).toBe('Shift 1')
    expect(chord(ev(' ', 'Space', 's'))).toBe('Shift Space')
    expect(chord(ev('я', 'KeyZ', 'c'))).toBe('Ctrl Z')
    expect(chord(ev('Shift', 'ShiftLeft', 's'))).toBeNull()
  })
  it('has no two defaults alike', () => {
    expect(new Set(all.map((a) => a.keys)).size).toBe(all.length)
    for (const a of all) expect(refused(a.keys, a)).toBeNull()
  })
  it('takes keys from the action that had them, and gives a default back', () => {
    useKeys.getState().bind('edit.duplicate', 'Ctrl K')
    expect(takenBy('Ctrl K')?.id).toBe('edit.duplicate')
    expect(shownKeys(useKeys.getState().custom, 'Ctrl K')).toBe('')
    expect(shownKeys(useKeys.getState().custom, 'Ctrl D')).toBe('Ctrl K')
    useKeys.getState().reset('view.palette')
    expect(takenBy('Ctrl K')?.id).toBe('view.palette')
    expect(useKeys.getState().custom).toEqual({ 'edit.duplicate': '' })
    useKeys.getState().reset()
    expect(takenBy('Ctrl D')?.id).toBe('edit.duplicate')
  })
  it('refuses keys that must stay', () => {
    expect(refused('Ctrl C', by('edit.undo'))).toBeTruthy()
    expect(refused('Z', by('tool.pen'))).toBeTruthy()
    expect(refused('Q', by('file.new'))).toBeTruthy()
    expect(refused('Q', by('tool.pen'))).toBeNull()
  })
  it('shows other keys as they are', () => {
    useKeys.getState().bind('view.notes', 'Alt N')
    const { custom } = useKeys.getState()
    expect(shownKeys(custom, 'Shift+C')).toBe('Alt N')
    expect(shownKeys(custom, 'Up Down')).toBe('Up Down')
    expect(shownKeys(custom, 'Ctrl +')).toBe('Ctrl +')
    useKeys.getState().bind('view.in', 'Ctrl U')
    expect(shownKeys(useKeys.getState().custom, 'Ctrl +')).toBe('Ctrl U')
  })
})
