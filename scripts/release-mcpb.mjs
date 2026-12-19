// SPDX-License-Identifier: AGPL-3.0-only
// Builds the MCP bundle for the MCP Registry (BUILD §14 step 14) after `pnpm tauri build`:
// beryl.mcpb (a zip of manifest.json and beryl.exe) beside the installers, then writes its
// version and SHA-256 into server.json. Publishing it stays a manual step for the repo owner:
//   mcp-publisher login github && mcp-publisher publish
// Usage: node scripts/release-mcpb.mjs
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const version = JSON.parse(readFileSync('package.json', 'utf8')).version
const exe = 'target/release/beryl.exe'
if (!existsSync(exe)) {
  console.error(`No ${exe}: run pnpm tauri build first.`)
  process.exit(1)
}
const out = 'target/release/bundle/mcpb'
const stage = join(out, 'stage')
rmSync(out, { recursive: true, force: true })
mkdirSync(stage, { recursive: true })
copyFileSync(exe, join(stage, 'beryl.exe'))
writeFileSync(
  join(stage, 'manifest.json'),
  `${JSON.stringify(
    {
      manifest_version: '0.2',
      name: 'beryl',
      display_name: 'Beryl',
      version,
      description:
        'Design canvas for coding agents: read, write, lint and export real HTML/CSS screens in the Beryl app.',
      author: { name: 'Sanirudh' },
      license: 'AGPL-3.0-only',
      server: {
        type: 'binary',
        entry_point: 'beryl.exe',
        // MCPB placeholders, filled in by the client that installs the bundle.
        // biome-ignore lint/suspicious/noTemplateCurlyInString: literal MCPB placeholders
        mcp_config: { command: '${__dirname}/beryl.exe', args: ['mcp', '--client', '${user_config.client}'] },
      },
      user_config: {
        client: {
          type: 'string',
          title: 'Client id',
          description:
            'Your app as set up in Beryl › Settings › Connect AI (claude-code, codex, cursor…). Beryl must be open.',
          required: true,
          default: 'claude-code',
        },
      },
      compatibility: { platforms: ['win32'] },
    },
    null,
    2,
  )}\n`,
)
const bundle = join(out, 'beryl.mcpb')
// Windows ships tar with zip support (bsdtar).
execFileSync('tar', ['-a', '-c', '-f', bundle, '-C', stage, 'manifest.json', 'beryl.exe'])
rmSync(stage, { recursive: true, force: true })
const sha = createHash('sha256').update(readFileSync(bundle)).digest('hex')

const server = JSON.parse(readFileSync('server.json', 'utf8'))
server.version = version
for (const p of server.packages) {
  p.version = version
  p.identifier = p.identifier.replace(/\/v[^/]+\/beryl\.mcpb$/, `/v${version}/beryl.mcpb`)
  p.fileSha256 = sha
}
writeFileSync('server.json', `${JSON.stringify(server, null, 2)}\n`)
// The Claude Code plugin (skill and MCP server) carries the same version.
const plugin = JSON.parse(readFileSync('plugin/.claude-plugin/plugin.json', 'utf8'))
plugin.version = version
writeFileSync('plugin/.claude-plugin/plugin.json', `${JSON.stringify(plugin, null, 2)}\n`)
console.log(
  `${bundle}\nsha256 ${sha}\nserver.json and plugin/.claude-plugin/plugin.json updated for ${version}. Attach beryl.mcpb to the v${version} release, then publish.`,
)
