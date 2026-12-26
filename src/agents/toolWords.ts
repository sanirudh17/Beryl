// SPDX-License-Identifier: AGPL-3.0-only
/**
 * An agent's tool calls in plain words (D-255): "Read the layers", not
 * `call_mcp_tool ServerName=beryl ToolName=get_tree_summary`. Pure, so it is unit tested.
 */

/** What the agent is doing, for the working mark's pattern. */
export type Phase = 'think' | 'read' | 'look' | 'edit' | 'run' | 'write' | 'wait'

/** Phase, words while it runs, words once done. */
type Words = [Phase, string, string]

const WORDS: Record<string, Words> = {
  canvas_guide: ['read', 'Reading the design guide', 'Read the design guide'],
  pick_skills: ['read', 'Picking design skills', 'Picked design skills'],
  find_tools: ['read', 'Finding the right tool', 'Found the right tool'],
  toolsearch: ['read', 'Finding the right tool', 'Found the right tool'],
  get_tree_summary: ['read', 'Reading the layers', 'Read the layers'],
  get_html: ['read', 'Reading the design', 'Read the design'],
  get_node_info: ['read', 'Reading a layer', 'Read a layer'],
  get_design_system: ['read', 'Reading the design system', 'Read the design system'],
  get_guidelines: ['read', 'Reading the style guides', 'Read the style guides'],
  get_selection: ['read', 'Reading the selection', 'Read the selection'],
  find_nodes: ['read', 'Finding layers', 'Found layers'],
  query_nodes: ['read', 'Finding layers', 'Found layers'],
  list_pages: ['read', 'Reading the pages', 'Read the pages'],
  list_projects: ['read', 'Reading the projects', 'Read the projects'],
  search_assets: ['read', 'Looking for assets', 'Looked for assets'],
  search_icons: ['read', 'Looking for icons', 'Looked for icons'],
  get_screenshot: ['look', 'Looking at the result', 'Looked at the result'],
  inspect_frame: ['look', 'Checking the frame', 'Checked the frame'],
  lint: ['look', 'Checking for problems', 'Checked for problems'],
  apply_ops: ['edit', 'Editing the design', 'Edited the design'],
  create_frame: ['edit', 'Making a frame', 'Made a frame'],
  update_frame: ['edit', 'Changing a frame', 'Changed a frame'],
  duplicate_frames: ['edit', 'Copying frames', 'Copied frames'],
  move_frames: ['edit', 'Moving frames to another page', 'Moved frames to another page'],
  device_frame: ['edit', 'Putting a frame in a device', 'Put a frame in a device'],
  search_registry: ['look', 'Searching a component registry', 'Searched a component registry'],
  add_from_registry: ['edit', 'Adding a ready-made component', 'Added a ready-made component'],
  delete_frames: ['edit', 'Removing frames', 'Removed frames'],
  write_html: ['edit', 'Building the design', 'Built the design'],
  stream_html: ['edit', 'Building the design', 'Built the design'],
  fix_lint: ['edit', 'Fixing problems', 'Fixed problems'],
  insert_asset: ['edit', 'Placing an asset', 'Placed an asset'],
  set_tokens: ['edit', 'Setting tokens', 'Set tokens'],
  create_page: ['edit', 'Making a page', 'Made a page'],
  rename_project: ['edit', 'Renaming the project', 'Renamed the project'],
  rename_page: ['edit', 'Renaming the page', 'Renamed the page'],
  undo: ['edit', 'Undoing a change', 'Undid a change'],
  ask_user: ['wait', 'Asking you', 'Asked you'],
  read: ['read', 'Reading a file', 'Read a file'],
  read_file: ['read', 'Reading a file', 'Read a file'],
  view_file: ['read', 'Reading a file', 'Read a file'],
  grep: ['read', 'Searching the files', 'Searched the files'],
  glob: ['read', 'Searching the files', 'Searched the files'],
  bash: ['run', 'Running a command', 'Ran a command'],
  run_command: ['run', 'Running a command', 'Ran a command'],
  edit: ['edit', 'Editing a file', 'Edited a file'],
  write: ['edit', 'Writing a file', 'Wrote a file'],
}

export interface Step {
  phase: Phase
  text: string
  /** The Beryl tool behind a wrapper, or the tool itself. */
  tool: string
}

/** One tool call as a step. Wrappers (`call_mcp_tool`, `call_tool`) name the tool inside them. */
export function stepOf(t: { name: string; summary: string; state: 'running' | 'ok' | 'error' }): Step {
  let tool = t.name.replace(/^(mcp__beryl__|beryl[_:/.])/, '')
  if (tool === 'call_mcp_tool') tool = t.summary.match(/ToolName=([\w-]+)/)?.[1] ?? tool
  if (tool === 'call_tool') tool = t.summary.match(/\bname=([\w-]+)/)?.[1] ?? tool
  const running = t.state === 'running'
  // Some agents keep each tool's instructions in a file and read it before the first call.
  if (/^(read|read_file|view_file)$/i.test(tool) && /[\\/]mcp[\\/]/.test(t.summary))
    return { phase: 'read', text: running ? 'Reading tool help' : 'Read tool help', tool }
  const w = WORDS[tool.toLowerCase()]
  if (w) return { phase: w[0], text: running ? w[1] : w[2], tool }
  if (tool === 'call_tool' || tool === 'call_mcp_tool')
    return { phase: 'run', text: running ? 'Using a tool' : 'Used a tool', tool }
  const plain = tool
    .replace(/^mcp__/, '')
    .replace(/[_-]+/g, ' ')
    .trim()
  return { phase: 'run', text: plain.charAt(0).toUpperCase() + plain.slice(1), tool }
}

/** Steps with neighbours that say the same joined into one, with how many there were. */
export function joinSteps<T extends { text: string; state: string }>(steps: T[]): (T & { times: number })[] {
  const out: (T & { times: number })[] = []
  for (const s of steps) {
    const last = out[out.length - 1]
    if (last && last.text === s.text && last.state === 'ok' && s.state === 'ok')
      out[out.length - 1] = { ...s, times: last.times + 1 }
    else out.push({ ...s, times: 1 })
  }
  return out
}

/** "4 s", "1 min 12 s". */
export function took(ms: number): string {
  const s = Math.max(1, Math.round(ms / 1000))
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60 ? `${s % 60} s` : ''}`.trim()
}
