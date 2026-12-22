// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from 'vitest'
import { joinSteps, stepOf, took } from './toolWords'

const ok = (name: string, summary = '') => stepOf({ name, summary, state: 'ok' }).text

test('tool calls read as plain words, through the wrappers agents use', () => {
  expect(ok('apply_ops', 'id=x')).toBe('Edited the design')
  expect(ok('mcp__beryl__get_screenshot')).toBe('Looked at the result')
  expect(ok('call_mcp_tool', 'ServerName=beryl ToolName=canvas_guide')).toBe('Read the design guide')
  expect(ok('call_tool', 'name=rename_project')).toBe('Renamed the project')
  expect(ok('read_file', 'C:\\x\\.gemini\\antigravity-cli\\mcp\\beryl\\a.json')).toBe('Read tool help')
  expect(ok('read_file', 'src/app.ts')).toBe('Read a file')
  expect(ok('some_new_tool')).toBe('Some new tool')
  expect(stepOf({ name: 'lint', summary: '', state: 'running' })).toMatchObject({
    phase: 'look',
    text: 'Checking for problems',
  })
})

test('the same step twice in a row is one line; a failed one stays its own', () => {
  const s = (text: string, state = 'ok') => ({ text, state })
  expect(joinSteps([s('A'), s('A'), s('B'), s('A', 'error'), s('A')]).map((x) => [x.text, x.times])).toEqual([
    ['A', 2],
    ['B', 1],
    ['A', 1],
    ['A', 1],
  ])
})

test('durations', () => {
  expect(took(300)).toBe('1 s')
  expect(took(14_200)).toBe('14 s')
  expect(took(72_000)).toBe('1 min 12 s')
  expect(took(120_000)).toBe('2 min')
})
