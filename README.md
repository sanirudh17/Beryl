<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="112" height="112" alt="Beryl icon" />
</p>

<h1 align="center">Beryl</h1>

<p align="center">
  <strong>A local-first design canvas where you and your coding agents design together.</strong><br/>
  Real HTML and CSS on the canvas, your own agents at the keyboard, and nothing in the cloud.
</p>

<p align="center">
  <a href="https://github.com/sanirudh17/Beryl/releases/latest"><img src="https://img.shields.io/github/v/release/sanirudh17/Beryl?label=download&color=2563eb" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-2563eb.svg" alt="License: AGPL-3.0" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078d6.svg" alt="Platform: Windows 10/11" />
  <a href="https://v2.tauri.app/"><img src="https://img.shields.io/badge/built%20with-Tauri%20v2-24c8db.svg" alt="Built with Tauri" /></a>
</p>

---

<p align="center">
  <img src="docs/screens/10-design-system/component-instance-light-solid.png" alt="Beryl editing a component instance on a desktop and a mobile frame" />
</p>

## Overview

Beryl is a design tool for Windows built around coding agents. Pages hold frames, and frames hold
real HTML and CSS, so what you draw is what ships. Claude Code, Codex, OpenCode, Pi, Grok Build
and Antigravity work on the canvas beside you from the agent dock, using your own sign-in. Agents
you run yourself, such as Claude Code in a terminal or Cursor, can connect to the open canvas too.

There is no Beryl account, no API key and no telemetry. Projects are folders on your disk.

## Contents

- [Features](#features)
- [Download and install](#download-and-install)
- [Use Beryl with coding agents](#use-beryl-with-coding-agents)
- [Updating](#updating)
- [Building from source](#building-from-source)
- [Tech stack](#tech-stack)
- [Project structure](#project-structure)
- [Privacy](#privacy)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Features

### A canvas of real web pages

Frames are sandboxed HTML documents with flex and grid, rich text, pen paths and booleans,
gradients, filters and blend modes, breakpoints, prototyping and motion. Pan and zoom from 2% to
6400% stay smooth with thousands of layers, and a landscape minimap shows where you are. Pick a
layer in Layers and the canvas takes you to it, even in a frame an agent just built off screen.

Hold `Z` to zoom in, out or to an area, press `A` for a frame at the size of a phone, desktop,
watch, slide or post, and right-click any layer to copy it as HTML, React or Tailwind. Every shortcut
can be changed in **Settings › Shortcuts**.

Find and replace words across every page (`Ctrl+F`), scale a layer with everything in it (`K`), keep
several versions of one element and flip between them in place, and set motion on a timeline with
keyframes (`Shift+T`). Fill a card or a table with real content from CSV, Excel, JSON, Google Sheets
or an API, and fill it again when the data changes.

Show a frame inside a phone or tablet with a status bar you can edit, snap to equal gaps or a grid,
and move frames to another page from the right-click menu.

### Agents as collaborators

Several agents can work at once, in the open. A frame an agent is building carries a light in
its colour, its changes crossfade in, and a pill under the frame shows who it is, what it is
doing and a stop button; its pointer follows each layer it touches. Ask for a change right under
the selection with `Ctrl+L`, Alt-click layers to point at them, and press Esc twice to stop every agent. The agent panel opens on
the work and says each step in plain words as it happens. Each
agent claims the layers it edits and leaves a turn card you can undo or restore; run `/critique`
or `/variants 3` and attach images. **Settings › Agents › Permissions** sets how much agents may
do: Ask first, or Full access, which never asks. A question from an agent never pulls Beryl's
window in front of you; it waits in the window, and the taskbar button flashes.

Tell an agent something while it works, and it hears you with its next step. Talk instead of typing
and click the layers you mean; speech is recognized on your computer. Drop in a screen recording and
the agent watches it. Agents check their own work too: every frame at once, under stress (narrow,
dark, long text), clicking through a prototype, and moment by moment for motion.

An agent can work in a **draft**, a copy of the page. Compare it with the original, then apply or
discard it; what you changed meanwhile is kept, and you decide where the two disagree.

### A design system agents follow

Tokens with light, dark and your own modes, renamed everywhere in one step, text styles, components with variants,
sliders, colours, slots and states, a project brief, decisions and style rules. Taste boards measure palettes, type
and rhythm from pictures, websites and video stills, and agents check their work against them.
Agents can also search museums, NASA, Wikimedia Commons and app screens for references and lay
them out on a board, each linked to its source. Make the same style change a few times and Beryl
offers it as a rule, which you approve first.

### Review built in

Comments pinned to layers, with boxes, loops, arrows, text and pen drawn on their area; agents
read the marks and see them painted in. Send a comment to Beryl's own agents, or leave it for Claude
Code, Cursor or any connected agent to pick up. `@agent` requests start a scoped turn, every change has a
before and after, and lint checks contrast, touch targets, type scale and generic "AI-made"
patterns, such as cards nested in cards. Kits give agents better starting points: the Borderless
editorial kit sets sections apart with space, hairlines and type instead of boxes.

### Your code, linked

Link a repo to read its tokens and components, preview the running app at device widths, pull a
section of it onto the canvas as editable layers, and push changes back with your consent and a
safe undo. Components sync to real code, with their props, slots and variants, and never
overwrite a file you wrote by hand.

Save the design itself into the repo as readable files, and compare the canvas with any branch
or earlier commit, frame by frame, before you merge. Turn on live files and edit designs in any code
editor: saving changes the canvas. Agents can check the running app against the design and list the
values that differ.

### Import and export

- Import Figma (`.fig` and paste), `.pen` and `.sketch` files with an honest per-layer report, and
  web pages, HTML, images and SVG.
- Copy a whole page, the part you see or one section from Chrome with the bundled extension, even
  behind a sign-in, and paste it as editable layers.
- Agents add components from shadcn/ui and hundreds of compatible registries as real layers.
- Export PNG, JPG, WebP, AVIF, SVG, PDF, `.fig`, PPTX, Storybook, HTML, JSX and Tailwind. Share a
  whole project as one HTML file that opens offline.

### Materials and shaders

Frosted and liquid glass, tints and grain as layer materials, and nine shader presets or your own
GLSL, with still fallbacks for export.

### Work together

LAN or WebRTC rooms with end-to-end encryption, presence, follow mode, a shared task board and
comments.

### Projects at a glance

Home lists your projects and folders as cards or rows, sorted your way, with Recent, Pinned and an Archive that puts a project
away without deleting it. Drag a project onto another to make a folder; the sidebar folds to a
rail of icons with `Ctrl+B`, and `Ctrl+N` starts a project.

### Glass or solid, light or dark

Native Windows 11 materials, a near-black dark mode, accent colours, a chrome tone, and a
full-screen canvas mode.

---

## Download and install

Download the latest installer from the [Releases](https://github.com/sanirudh17/Beryl/releases/latest)
page ([changelog](CHANGELOG.md)):

| Installer | Notes |
| --- | --- |
| `Beryl_x.y.z_x64-setup.exe` | Recommended. Installs for your user. |
| `Beryl_x.y.z_x64_en-US.msi` | For managed or enterprise computers. |

**Requirements:** Windows 10 or 11, 64-bit, and at least one coding agent signed in with your own
account.

**[Setup guide](docs/SETUP.md)** covers installing, the first run, signing in agents, the command
line, where Beryl keeps your files, and troubleshooting.

---

## Use Beryl with coding agents

**In Beryl:** press `Ctrl+J` for the agent dock. The dock connects each agent to the canvas by
itself; nothing needs setting up.

**From your own apps:** Beryl includes an MCP server for Claude Code, Codex, OpenCode,
Antigravity, Gemini CLI, Cursor and any other MCP client; its tool schemas stay within what strict
clients such as Gemini accept. Add `beryl mcp` as a stdio server, or let
**Settings › Connect AI** set it up in one click. An agent's chat keeps its project and skills
when Beryl restarts.

**Claude Code plugin:** the skill and the MCP server in one step.

```
/plugin install beryl --marketplace sanirudh17/Beryl
```

**No MCP?** The `beryl` command line runs every tool too: `beryl tools` lists them,
`beryl call <tool> '{…}'` runs one, `beryl render --frame <name> --out shot.png` draws a frame,
and `beryl man <topic>` prints the design guides.

Before an agent designs, it reads your core skills and gets a kit for its task: the skills, font
pairings, palette and type, backgrounds and materials that fit. Choose the core skills in
**Settings › Library**.

**[MCP setup for every app](docs/SETUP.md#5-connect-your-own-ai-apps-mcp)** covers the one-click
setup, [manual settings](docs/SETUP.md#6-manual-mcp-setup), and the
[command line](docs/SETUP.md#7-the-command-line). Agents new to Beryl can read
[`llms.txt`](llms.txt) and the [agent skill](plugin/skills/beryl/SKILL.md).

## Updating

When a new release is out, Beryl says so once in a small card: **Update now** installs it, and
dismissing it waits for the next release. **Settings › About › Check for updates** works any time.
Projects and settings are kept.

---

## Building from source

**Prerequisites:** [Node.js](https://nodejs.org) (current LTS) and [pnpm](https://pnpm.io),
[Rust](https://rustup.rs) (stable, MSVC toolchain), Microsoft C++ Build Tools and WebView2.

```
pnpm install
pnpm tauri dev           # run in development
pnpm tauri build         # build the NSIS and MSI installers
```

Dev builds optimise their dependencies, so they run close to the installed app; the first one
takes a few minutes longer while those build, and later ones reuse them.

The checks to run before pushing (there is no CI on GitHub; these run here, D-239):

```
pnpm check                                   # typecheck, Biome, unit tests, SPDX headers, no API keys
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                       # includes the Figma fidelity corpus
pnpm e2e                                     # Playwright, all four appearance combinations
```

`pnpm ci:local` runs the first four in one go, and `pnpm ci:release` adds the release checks
(engine speed budgets, `cargo deny`, e2e and the eval harness).

Publishing a release is written up in [docs/RELEASE.md](docs/RELEASE.md).

---

## Tech stack

| Layer | Technology |
| --- | --- |
| Application shell | [Tauri v2](https://v2.tauri.app/): Rust core and the system WebView (WebView2) |
| Front end | React 19, TypeScript, Vite, Tailwind CSS v4, [Zustand](https://github.com/pmndrs/zustand), Radix UI |
| Document engine | [yrs](https://github.com/y-crdt/y-crdt) (CRDT), html5ever, Lightning CSS |
| Storage | SQLite (`rusqlite`), one database per project |
| Agents | ACP and direct CLI adapters; MCP server with [rmcp](https://github.com/modelcontextprotocol/rust-sdk) |
| Collaboration | mDNS LAN rooms, WebRTC (`str0m`), XChaCha20-Poly1305 |
| Figma interop | The [OpenPencil](https://github.com/open-pencil/open-pencil) `.fig` decoder, a Rust Kiwi encoder |

## Project structure

```
src/                 React front end: shell, canvas, panels, agent dock, review
src-tauri/src/       the app: MCP server, agent harness, export, Figma, Connect AI, CLI
src-tauri/crates/    core (document engine, ops, components), fig (decoder), sync
e2e/                 Playwright tests
evals/               agent task evals and the Figma fidelity corpus
extension/           the Chrome extension that copies a page or a section into Beryl
plugin/              the Claude Code plugin: the agent skill (skills/beryl) and the MCP server
docs/                setup guide, build spec, plan, decisions and screenshots
```

## Privacy

Beryl runs on your computer. Agents run under your own accounts, and Beryl never sees their
credentials. The MCP server listens on `127.0.0.1` only, and every app needs its own key. Online
asset search (Iconify, svgl, Openverse) and website import are optional and keyless. Speech is
recognized on your computer, by a model downloaded once when you ask for it. There is no telemetry.

## License

[AGPL-3.0](LICENSE), (c) 2026 Sanirudh ([sanirudh17](https://github.com/sanirudh17)). Third-party
code and assets are listed in [NOTICE](NOTICE).

## Acknowledgements

Built on [Tauri](https://tauri.app), with ideas and code from
[Doop](https://github.com/doop-design/doop) (AGPL-3.0) and
[OpenPencil](https://github.com/open-pencil/open-pencil) (MIT), whose Figma decoder and schema
Beryl's import and export build on, and whose minimap Beryl's follows. Icons from
[Hugeicons](https://hugeicons.com), Lucide, Tabler, Phosphor and Simple Icons. Product names and
logos are trademarks of their owners; their use does not imply endorsement.
