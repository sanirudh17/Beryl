// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Design memory as the views see it (BUILD §8, step 10; D-157): the brief, pinned references,
 * decisions, style guides and rules. The desktop app keeps them in the project doc; the browser
 * preview keeps an in-memory copy with the same rules (proposals from the distiller are Rust-only).
 */

import { create } from 'zustand'
import {
  type Brief_Serialize as Brief,
  commands,
  type Decision_Serialize as Decision,
  type Pin_Serialize as Pin,
  type Rule_Serialize as Rule,
  type RuleStatus,
  type StyleGuide_Serialize as StyleGuide,
} from '../bindings'
import { inTauri } from '../state/settings'

export type { Brief, Decision, Pin, Rule, RuleStatus, StyleGuide }

export interface DesignMemory {
  brief: Brief
  briefLine: string | null
  pins: Pin[]
  decisions: Decision[]
  guides: StyleGuide[]
  rules: Rule[]
}

export const BRIEF_TEMPLATE =
  '# Brief\n\n## Goals\n\n\n## Audience\n\n\n## Assumptions\n\n\n## Decisions\n\n\n## Open questions\n\n'

/** The one line of the brief every turn carries (as Rust's `brief_line`). */
export function briefLine(text: string): string | null {
  let inGoals = false
  let first: string | null = null
  const clip = (s: string) => (s.length <= 160 ? s : `${s.slice(0, 159).trimEnd()}…`)
  for (const raw of text.split('\n')) {
    const line = raw.trim()
    if (line.startsWith('#')) {
      inGoals = line.replace(/^#+/, '').trim().toLowerCase() === 'goals'
      continue
    }
    const item = line.replace(/^[-*•]+/, '').trim()
    if (!item) continue
    if (inGoals) return clip(item)
    first ??= clip(item)
  }
  return first
}

const EMPTY: DesignMemory = {
  brief: { text: '', updated: 0, by: null },
  briefLine: null,
  pins: [],
  decisions: [],
  guides: [],
  rules: [],
}

// ---------- the preview's copy ----------

const memory = new Map<string, DesignMemory>()
const mem = (p: string) => {
  let m = memory.get(p)
  if (!m) {
    m = structuredClone(EMPTY)
    memory.set(p, m)
  }
  return m
}
const stamp = () => Date.now()
const id = (prefix: string) => `${prefix}-${Math.random().toString(36).slice(2, 9)}`

type MemoryMap = 'pins' | 'decisions' | 'guidelines' | 'rules'

export const memoryApi = {
  async load(project: string): Promise<DesignMemory> {
    if (inTauri) return commands.designMemory(project)
    const m = mem(project)
    return { ...m, briefLine: briefLine(m.brief.text) }
  },
  async setBrief(project: string, text: string): Promise<Brief> {
    if (inTauri) return commands.briefSet(project, text)
    if (text.length > 20000) throw new Error('a brief is at most 20000 characters')
    const b = { text, updated: stamp(), by: 'user' }
    mem(project).brief = b
    return b
  },
  async pin(project: string, pin: Omit<Pin, 'id' | 'at' | 'by'>): Promise<Pin> {
    const full: Pin = { ...pin, id: `pin-${pin.frame}`, at: stamp(), by: null }
    if (inTauri) return commands.pinPut(project, full)
    const m = mem(project)
    m.pins = [...m.pins.filter((p) => p.id !== full.id), full]
    return full
  },
  async remove(project: string, map: MemoryMap, itemId: string) {
    if (inTauri) return commands.memoryRemove(project, map, itemId)
    const m = mem(project)
    if (map === 'pins') m.pins = m.pins.filter((p) => p.id !== itemId)
    if (map === 'decisions') m.decisions = m.decisions.filter((p) => p.id !== itemId)
    if (map === 'guidelines') m.guides = m.guides.filter((p) => p.id !== itemId)
    if (map === 'rules') m.rules = m.rules.filter((p) => p.id !== itemId)
  },
  async decide(project: string, what: string, why: string | null): Promise<Decision> {
    if (inTauri) return commands.decisionSave(project, what, why)
    if (!what.trim()) throw new Error('a decision says what was decided')
    const d = { id: id('d'), what: what.trim(), why: why?.trim() || null, by: 'user', at: stamp() }
    mem(project).decisions.push(d)
    return d
  },
  async putGuide(project: string, guide: Omit<StyleGuide, 'updated' | 'by'>): Promise<StyleGuide> {
    const g: StyleGuide = { ...guide, id: guide.id || id('g'), updated: stamp(), by: 'user' }
    if (inTauri) return commands.guidePut(project, g)
    if (!g.name.trim()) throw new Error('a style guide needs a name')
    const m = mem(project)
    m.guides = [...m.guides.filter((x) => x.id !== g.id), g].sort((a, b) => a.name.localeCompare(b.name))
    return g
  },
  async addRule(project: string, text: string): Promise<Rule> {
    if (inTauri) return commands.ruleAdd(project, text)
    if (!text.trim()) throw new Error('a rule is one line')
    const r: Rule = {
      id: id('r'),
      text: text.trim(),
      why: null,
      status: 'approved',
      source: 'user:local',
      evidence: [],
      count: 1,
      at: stamp(),
    }
    mem(project).rules.push(r)
    return r
  },
  async setRule(project: string, ruleId: string, status: RuleStatus, text?: string | null): Promise<Rule> {
    if (inTauri) return commands.ruleSet(project, ruleId, status, text ?? null)
    const r = mem(project).rules.find((x) => x.id === ruleId)
    if (!r) throw new Error(`no rule ${ruleId}`)
    r.status = status
    if (text?.trim()) r.text = text.trim()
    return r
  },
  async distill(project: string): Promise<Rule[]> {
    return inTauri ? commands.rulesDistill(project) : []
  },
  /** Preview only: what an agent's `propose_rule` would add (tests and screenshots). */
  previewPropose(project: string, rule: Omit<Rule, 'id' | 'at' | 'status'>): Rule {
    const r: Rule = { ...rule, id: id('r'), at: stamp(), status: 'proposed' }
    mem(project).rules.push(r)
    return r
  },
}

interface MemoryState {
  byProject: Record<string, DesignMemory>
  load: (project: string) => Promise<DesignMemory>
}

export const useMemory = create<MemoryState>((set) => ({
  byProject: {},
  async load(project) {
    const m = await memoryApi.load(project)
    set((s) => ({ byProject: { ...s.byProject, [project]: m } }))
    return m
  },
}))

/** Runs a change, then re-reads the project's memory so every view follows. */
export async function changeMemory<T>(project: string, f: () => Promise<T>): Promise<T> {
  const out = await f()
  await useMemory.getState().load(project)
  return out
}

export function useProjectMemory(project: string | null | undefined): DesignMemory {
  return useMemory((s) => (project ? (s.byProject[project] ?? EMPTY) : EMPTY))
}
