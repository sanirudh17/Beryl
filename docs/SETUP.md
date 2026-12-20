# Setting up Beryl

Everything you need to install Beryl, sign in your agents, and connect the AI apps you already
use. The [README](../README.md) is the overview; this page is the step-by-step.

## Contents

- [1. Install](#1-install)
- [2. First run](#2-first-run)
- [3. Sign in your agents](#3-sign-in-your-agents)
- [4. Design with agents in Beryl](#4-design-with-agents-in-beryl)
- [5. Connect your own AI apps (MCP)](#5-connect-your-own-ai-apps-mcp)
- [6. Manual MCP setup](#6-manual-mcp-setup)
- [7. The command line](#7-the-command-line)
- [8. Updating](#8-updating)
- [9. Where Beryl keeps things](#9-where-beryl-keeps-things)
- [10. Troubleshooting](#10-troubleshooting)

## 1. Install

**Requirements**

- Windows 10 or 11, 64-bit. WebView2 is built into Windows 11; on Windows 10 the installer adds
  it if it is missing.
- At least one coding agent for the agent dock (see step 3).

**Steps**

1. Open the [latest release](https://github.com/sanirudh17/Beryl/releases/latest).
2. Under **Assets**, download one installer:

   | Installer | Use it when |
   | --- | --- |
   | `Beryl_<version>_x64-setup.exe` | Recommended. Installs for your user, no administrator rights needed. |
   | `Beryl_<version>_x64_en-US.msi` | Managed or enterprise computers. |

3. Run it. The installer is not code-signed yet, so Windows SmartScreen may say *Windows
   protected your PC*. Choose **More info**, then **Run anyway**.
4. Open **Beryl** from the Start menu.

To check a download, compare it with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\Beryl_<version>_x64-setup.exe -Algorithm SHA256
```

## 2. First run

The welcome takes three steps:

1. **Look.** Choose Solid or Glass, light or dark, and an accent colour. You can change all of
   these later in **Settings › Appearance**.
2. **Agents.** Beryl lists the coding agents it found on your PC, whether each one is signed in,
   and lets you pick the default one for the dock.
3. **Connect apps.** Optionally connect AI apps you run yourself (step 5). You can skip this.

Projects are saved in `Documents\Beryl` by default. Change the folder under **Settings › Projects › Default folder**.

## 3. Sign in your agents

Beryl does not have its own AI or account. The agent dock runs the coding agents installed on
your PC, under your own sign-in. Install any of these and sign in once in a terminal:

| Agent | Install | Sign in |
| --- | --- | --- |
| Claude Code | [docs.anthropic.com/claude-code](https://docs.anthropic.com/en/docs/claude-code/setup) | `claude`, then `/login` |
| Codex | [developers.openai.com/codex/cli](https://developers.openai.com/codex/cli) | `codex login` |
| OpenCode | [opencode.ai/docs](https://opencode.ai/docs) | `opencode auth login` (its own provider logins) |
| Antigravity CLI | [antigravity.google/docs/cli/install](https://antigravity.google/docs/cli/install) | `agy acp --login` (your Google account) |
| Pi | [npm: @mariozechner/pi-coding-agent](https://www.npmjs.com/package/@mariozechner/pi-coding-agent) | `pi`, then sign in to its provider |
| Grok Build | [x.ai/cli](https://x.ai/cli) | `grok`, with a SuperGrok or X Premium+ account |

If an agent is installed but not signed in, the dock shows **Sign in**, which opens a terminal
for it. Beryl never sees your credentials.

## 4. Design with agents in Beryl

1. Open or create a project.
2. Press `Ctrl+J` to open the agent dock, choose an agent, and type what you want.
3. Type `@` to point at a layer, and `/` for commands such as `/critique` or `/variants 3`.
4. Each turn ends with a card: **Undo turn** reverses everything the agent did in it, and
   **Restore to here** goes back to that point.

**The dock does not need any MCP setup.** When a chat starts, Beryl gives that agent its own
private connection to the canvas, which ends with the chat. Step 5 is only for apps you run
outside Beryl.

The access menu in the dock decides how much an agent may do without asking:

| Mode | What the agent may do without asking |
| --- | --- |
| Supervised | Canvas edits only; anything else asks first |
| Auto-accept edits | Canvas edits, plus what you allowed earlier in the chat (the default) |
| Auto | Also reads and searches; edits outside the canvas and commands ask |
| Full access | Anything: Beryl itself never asks either, not even to delete, replace, change code or run the dev server |

Agents you run yourself (Claude Code in a terminal, Cursor, any MCP app) follow **Settings ›
Agents › Permissions**. **Ask first** (the default) asks before every step outside the canvas:
importing files, fonts and pages, installing to the library, exporting to a path, deleting a
page, restoring a version, writing to a linked repo and starting its dev server. **Full access**
asks nothing. A question never brings Beryl in front of you: an open window shows it and its
taskbar button flashes; when Beryl runs in the background for an agent, the agent is told to ask
you in its own chat. **Always allow** on a question switches to Full access.

## 5. Connect your own AI apps (MCP)

Beryl includes an MCP server, so an agent you run yourself, such as Claude Code in a terminal,
can read and edit the open canvas. The server listens on `127.0.0.1` only, and each app gets its
own key.

1. Open **Settings › Connect AI** (or press `Ctrl+K` and type *Connect AI*).
2. Press **Connect** next to the app. Beryl adds itself to that app's MCP settings and keeps a
   backup of the file it changed.
3. Restart the app, or start a new session in it. The dot next to its name turns green while it
   works on the canvas.

**Disconnect** removes the entry and revokes the app's key.

| App | What Connect does |
| --- | --- |
| Claude Code | Runs `claude mcp add --scope user beryl …` |
| Codex | Adds `[mcp_servers.beryl]` to `%USERPROFILE%\.codex\config.toml` (or `$CODEX_HOME`) |
| OpenCode | Adds `beryl` under `mcp` in `%USERPROFILE%\.config\opencode\opencode.json` |
| Antigravity | Adds `beryl` to `%USERPROFILE%\.gemini\antigravity\mcp_config.json` |
| Cursor | Adds `beryl` to `%USERPROFILE%\.cursor\mcp.json`; restart Cursor afterwards |
| Pi, Grok Build | Press **Allow**, then add the command shown to the app (they have no settings file Beryl writes) |

A connected app does not need Beryl to be open first: when an agent calls Beryl and it is
closed, Beryl opens and the call goes through once it is ready. If Beryl is closed or restarted
in the middle of a session, the agent reconnects on its next call.

Agents new to Beryl can read [`llms.txt`](../llms.txt) and the
[agent skill](../plugin/skills/beryl/SKILL.md). From a connected app, ask the agent to call
`canvas_guide` first.

## 6. Manual MCP setup

Use this when you want to edit the settings yourself. Any app can connect with no setup in
Beryl: the command is `beryl mcp` (the installer puts `beryl` on your PATH), and Beryl names the
app from its MCP handshake. `--client <id>` is optional: it names the app yourself, and uses the
app's own key when you connected it in **Settings › Connect AI** (which then shows the exact
command and settings entry with a copy button). The forms below assume the default install
folder.

**Claude Code** (PowerShell):

```powershell
claude mcp add --scope user beryl -- "$env:LOCALAPPDATA\Beryl\beryl.exe" mcp --client claude-code
```

**Antigravity** (`%USERPROFILE%\.gemini\antigravity\mcp_config.json`), and other apps with an
`mcpServers` file:

```json
{
  "mcpServers": {
    "beryl": {
      "command": "C:\\Users\\<you>\\AppData\\Local\\Beryl\\beryl.exe",
      "args": ["mcp", "--client", "antigravity"]
    }
  }
}
```

**Codex** (`%USERPROFILE%\.codex\config.toml`):

```toml
[mcp_servers.beryl]
command = 'C:\Users\<you>\AppData\Local\Beryl\beryl.exe'
args = ["mcp", "--client", "codex"]
```

**Any other MCP client** that runs stdio servers (Gemini CLI, Pi, Cursor, Zed…): the command is
`beryl` with the argument `mcp`. Nothing to set up in Beryl first.

```json
{ "mcpServers": { "beryl": { "command": "beryl", "args": ["mcp"] } } }
```

An app that was already open when you installed Beryl finds `beryl` after you restart it (PATH
changes reach programs started afterwards). The full path,
`%LOCALAPPDATA%\Beryl\beryl.exe`, always works. When Beryl is closed, an agent's first call
opens it in the background, with no window; open Beryl from the Start menu to watch.

On its first call each agent session also gets Beryl's design brief (direction, fonts, colour,
layout and your installed library), so it designs well without being told where things are.

## 7. The command line

The same `beryl.exe` reads projects without the app. Every command takes `--json`:

```
beryl tree   "Documents\Beryl\Home.beryl"
beryl find   "Documents\Beryl\Home.beryl" --text "Get started"
beryl query  "Documents\Beryl\Home.beryl" "section > h1"
beryl lint   "Documents\Beryl\Home.beryl"            # exit code 2 when it finds errors
beryl export "Documents\Beryl\Home.beryl" --frame Home --format jsx --out Home.jsx
```

beryl tokens "Documents\Beryl\Home.beryl" --prefix ds   # the design tokens as CSS custom properties
```

Add `--app` to run a command in the open app instead, with full CSS selectors, rendered lint and
every export format. `beryl --help` lists all options.

For agents without MCP, the command line reaches every tool of the open app:

```
beryl tools                      # every tool, one line each; beryl tools <name> shows its arguments
beryl tools screenshot           # tools whose name or description matches
beryl call get_tree_summary '{"depth": 1}'
beryl call apply_ops --ops '[{"op": "set_styles", "id": "abc", "styles": {"color": "#111"}}]'
beryl call create_frame --name Home --w 1440 --h 900 --html @home.html   # @file reads an argument from a file
beryl render --frame Home --out Home.png --max-size 1200
beryl man polish                 # the design guides agents read (beryl man lists them)
```

`call` takes the arguments as one JSON object, as `--name value` pairs, or both. Pictures a tool
returns are saved to `--out` (or the temp folder) and their paths printed. A tool that fails exits
with code 1 and prints why.

## 8. Updating

A few seconds after Beryl opens, it asks GitHub Releases once whether a newer version is out.
If there is one, a small card appears in the corner:

- **Update now** downloads the signed installer, closes Beryl, installs it and opens it again.
- **Later** or the close button hides the card for that version. It comes back only when a newer
  release is published.

You can also check any time under **Settings › About › Check for updates**. If the check fails
(offline, for example), Beryl says nothing. Projects, settings and connected apps are kept.

## 9. Where Beryl keeps things

| What | Where |
| --- | --- |
| The app | `%LOCALAPPDATA%\Beryl\` |
| Projects | `Documents\Beryl\<name>.beryl` (a folder with `project.json` and a SQLite database) |
| Project backups | `Documents\Beryl\Backups\*.berylbackup` (**Settings › Projects › Automatic backups**: Never, Daily or Weekly) |
| Settings | `%APPDATA%\app.beryl.desktop\app.db` |
| Connected apps' keys | `%APPDATA%\app.beryl.desktop\mcp-clients.json` |
| MCP server address | `%APPDATA%\app.beryl.desktop\mcp.json` |

Uninstalling from **Windows Settings › Apps** removes the app and keeps your projects.

## 10. Troubleshooting

**An agent is missing from the dock.** Make sure its command (`claude`, `codex`, `opencode`,
`agy`, `pi`, `grok`) runs in a new terminal, then restart Beryl.

**The dock says an agent is not signed in.** Press **Sign in**, finish in the terminal that
opens, then send your message again.

**A connected app cannot see the canvas.** In **Settings › Connect AI**, press **Disconnect**
and then **Connect** again, and restart the app.

**An agent's call waits and then says nobody answered.** Some requests (writing an export to a
path, importing a file from your computer) ask you first in Beryl's window, which comes to the
front. With no answer in 50 seconds the agent is told and can try again.

**Clicking Beryl brings nothing up.** Only one Beryl runs at a time: opening it again brings the
open window to the front. If an agent started Beryl, that is the window you get.

**Glass looks solid.** Glass uses Windows transparency effects: turn on **Windows Settings ›
Personalization › Colors › Transparency effects**. Battery saver can turn them off.

**A project is gone.** Open **Settings › Projects › Saved backups**: deleting a project always
backs it up first.
