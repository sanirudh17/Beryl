// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The dock's `/` commands (BUILD §6): short words the composer expands into full instructions,
 * so a designer types `/variants 3` instead of a paragraph. Each expansion names the Beryl tools
 * to use, works on the selection when there is one, and says what not to touch.
 */

export interface SlashCommand {
  name: string
  /** What follows the name, shown in the menu (`/variants 3`). */
  args?: string
  hint: string
}

export const SLASH_COMMANDS: SlashCommand[] = [
  { name: 'variants', args: '3', hint: 'Distinct directions, side by side' },
  { name: 'critique', hint: 'A senior designer’s review, no edits' },
  { name: 'taste', hint: 'Restyle to the project’s taste' },
  { name: 'export', args: 'png', hint: 'Export the selection or page' },
  { name: 'fix-lint', hint: 'Fix lint issues, then recheck' },
]

const TARGET = 'the selected layers (or, with nothing selected, the frame in view)'

/**
 * Expands a message that starts with a `/` command into its instruction, keeping anything the
 * user wrote after it as extra direction. Messages that are not commands come back unchanged.
 */
export function expandSlash(text: string): { prompt: string; command: string | null } {
  const m = text.trim().match(/^\/([a-z-]+)(?:\s+(.*))?$/s)
  const cmd = m && SLASH_COMMANDS.find((c) => c.name === m[1])
  if (!m || !cmd) return { prompt: text, command: null }
  const rest = (m[2] ?? '').trim()
  const extra = (s: string) => (s ? `\n\nAlso: ${s}` : '')
  switch (cmd.name) {
    case 'variants': {
      const n = Math.min(8, Math.max(2, Number.parseInt(rest, 10) || 3))
      const note = rest.replace(/^\d+\s*/, '')
      return {
        command: `/variants ${n}`,
        prompt:
          `Make ${n} distinct design directions of ${TARGET}. Duplicate the frame for each one (duplicate_frames), ` +
          'place them side by side, and change layout, type and colour enough that each reads as its own idea. ' +
          'Name each frame after its direction and give a one-line rationale for each when done. ' +
          `Leave the original untouched.${extra(note)}`,
      }
    }
    case 'critique':
      return {
        command: '/critique',
        prompt:
          `Critique ${TARGET} as a senior product designer. Call inspect_frame and lint first, and look at a ` +
          'screenshot. Cover hierarchy, spacing rhythm, type, colour and contrast, accessibility and copy. ' +
          `List the issues by severity with the layer ids involved. Do not change anything.${extra(rest)}`,
      }
    case 'taste':
      return {
        command: '/taste',
        prompt:
          `Restyle ${TARGET} to follow this project's taste: read call_tool("get_guidelines") and the project's decisions, ` +
          'then apply their palette, type, spacing and rules. Keep the content and structure; change the ' +
          `styling. Screenshot, give a verdict, and fix what still drifts.${extra(rest)}`,
      }
    case 'export': {
      const format = (rest.match(/\b(png|jpg|jpeg|webp|avif|pdf|svg|html|jsx)\b/i)?.[1] ?? 'png').toLowerCase()
      return {
        command: `/export ${format}`,
        prompt:
          `Export ${TARGET} as ${format.toUpperCase()} with the export tool, into the project's exports folder, ` +
          `and tell me the file paths.${extra(rest.replace(/\b(png|jpg|jpeg|webp|avif|pdf|svg|html|jsx)\b/i, '').trim())}`,
      }
    }
    case 'fix-lint':
      return {
        command: '/fix-lint',
        prompt:
          `Run lint on ${TARGET}, fix every issue (fix_lint for the automatic ones, careful edits for the rest), ` +
          `then run lint again and report what changed and anything left.${extra(rest)}`,
      }
  }
  return { prompt: text, command: null }
}

/** Commands matching what the user has typed after `/`. */
export function matchSlash(query: string): SlashCommand[] {
  const q = query.toLowerCase()
  return SLASH_COMMANDS.filter((c) => c.name.startsWith(q) || c.name.includes(q))
}
