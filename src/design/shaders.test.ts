// SPDX-License-Identifier: AGPL-3.0-only
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { SHADER_PROGRAMS } from './shaders'

describe('shader presets', () => {
  it('every preset the Rust side accepts has a program, and no program is unlisted', () => {
    const rs = readFileSync('src-tauri/crates/core/src/material.rs', 'utf8')
    const line = rs.match(/pub const SHADERS: &\[&str\] = &\[([^\]]+)\]/)
    expect(line).not.toBeNull()
    const names = [...(line?.[1] ?? '').matchAll(/"([a-z]+)"/g)].map((m) => m[1])
    expect(names.length).toBeGreaterThanOrEqual(9)
    expect(Object.keys(SHADER_PROGRAMS).sort()).toEqual([...names].sort())
    for (const src of Object.values(SHADER_PROGRAMS)) expect(src).toMatch(/void main\(\)/)
  })
})
