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
and Antigravity work on the canvas beside you from the agent dock, using your own sign-in. Apps
you run yourself, like Claude Code in a terminal, Cursor or Zed, can connect too.

There is no Beryl account, no API key and no telemetry. Projects are folders on your disk.

## Contents

- [Features](#features)
- [Download and install](#download-and-install)
- [Working with agents](#working-with-agents)
- [Command line](#command-line)
- [Updating](#updating)
- [Building from source](#building-from-source)
- [Project structure](#project-structure)
- [Configuration and data](#configuration-and-data)
- [Privacy](#privacy)
- [License](#license)

## Features

- **A canvas of real web pages.** Frames are sandboxed HTML documents with flex and grid, rich text, pen paths, gradients, filters, breakpoints, prototyping and motion.
- **Agents as collaborators.** Several agents can work at once. Each one claims the layers it is editing, shows its cursor, and leaves turn cards you can undo or restore.
- **A design system that agents follow.** Tokens with light and dark values, components with variants, slots and states, a project brief, decisions and style rules, and taste boards measured from references.
- **Review built in.** Comments and annotations pinned to layers, `@agent` requests, before-and-after for every change, and lint for contrast, touch targets and scale.
- **Your code, linked.** Link a repo to read its tokens and components, preview the running app, pull a section from it, and push changes back with your consent.
- **Import and export.**
  - Import Figma (`.fig` and paste), `.pen` and `.sketch` files, with an honest per-layer report. Import web pages, HTML, images and SVG.
  - Export PNG, JPG, WebP, AVIF, SVG, PDF, `.fig`, PPTX, Storybook, HTML, JSX and Tailwind. Share a whole project as one HTML file that opens offline.
- **Glass or solid, light or dark.** Native Windows 11 materials, accent colours and a chrome tone.
- **Work together.** LAN or WebRTC rooms with presence, follow mode, a shared task board and comments.

## Download and install

**Requirements**
- Windows 10 or 11, 64-bit
- At least one coding agent for the dock: [Claude Code](https://docs.anthropic.com/claude-code), Codex, OpenCode, Pi, Grok Build or Antigravity CLI, signed in with your own account

1. Open the [latest release](https://github.com/sanirudh17/Beryl/releases/latest).
2. Under **Assets**, download `Beryl_<version>_x64-setup.exe` (the `.msi` is an alternative for managed computers).
3. Run it. Windows SmartScreen may warn that the installer is not code-signed; choose **More info**, then **Run anyway**.
4. Open **Beryl**. The welcome lets you pick a look, shows which agents it found and whether they are signed in, and connects your AI apps.

## Working with agents

**In Beryl.** Press `Ctrl+J` for the agent dock, choose an agent, and ask. Type `@` to point at a layer and `/` for commands like `/critique` or `/variants 3`. Each turn ends in a card with **Undo turn** and **Restore to here**.

**From your own apps.** Open **Settings › Connect AI** (or `Ctrl+K`, then *Connect AI apps*) and press **Connect** next to Claude Code, Codex, OpenCode, Antigravity, Cursor, VS Code or Zed. Beryl adds itself to that app's MCP settings. A dot turns green while the app is working on the canvas. Each app gets its own key, which Beryl keeps; **Disconnect** revokes it.

Agents new to Beryl can read [`llms.txt`](llms.txt) and the [agent skill](skills/beryl/SKILL.md).

## Command line

The same `beryl.exe` reads projects without the app. Every command takes `--json`:

```
beryl tree   "Documents\Beryl\Home.beryl"
beryl find   "Documents\Beryl\Home.beryl" --text "Get started"
beryl query  "Documents\Beryl\Home.beryl" "section > h1"
beryl lint   "Documents\Beryl\Home.beryl"            # exit code 2 when it finds errors
beryl export "Documents\Beryl\Home.beryl" --frame Home --format jsx --out Home.jsx
```

Add `--app` to run them in the open app instead, with full CSS selectors, rendered lint and every
export format. `beryl --help` lists the options.

## Updating

Open **Settings › About** and choose **Check for updates**. If a newer release exists, **Install**
downloads the signed installer, closes Beryl, installs it and opens it again. Beryl never checks
in the background. Projects and settings are kept.

## Building from source

**Prerequisites**
- [Node.js](https://nodejs.org) (current LTS) and [pnpm](https://pnpm.io)
- [Rust](https://rustup.rs) (stable, MSVC toolchain)
- Microsoft C++ Build Tools and WebView2 (included with Windows 11)

```
pnpm install
pnpm tauri dev           # run in development
pnpm tauri build         # build the NSIS and MSI installers
```

The checks CI runs:

```
pnpm check                                   # typecheck, Biome, unit tests, SPDX headers, no API keys
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                       # includes the Figma fidelity corpus
pnpm e2e                                     # Playwright, all four appearance combinations
```

## Project structure

```
src/                 React front end: shell, canvas, panels, agent dock, review
src-tauri/src/       the app: MCP server, agent harness, export, Figma, Connect AI, CLI
src-tauri/crates/    core (document engine, ops, components), fig (decoder), sync
e2e/                 Playwright tests
evals/               agent task evals and the Figma fidelity corpus
skills/beryl/        the agent skill
docs/                the build spec, plan, decisions and screenshots
```

## Configuration and data

- Projects: `Documents\Beryl\<name>.beryl` (a folder with `project.json` and a SQLite database)
- Settings: `%APPDATA%\app.beryl.desktop\app.db`
- Connected apps' keys: `%APPDATA%\app.beryl.desktop\mcp-clients.json`

## Privacy

Beryl runs on your computer. Agents run under your own accounts, and Beryl never sees their
credentials. The MCP server listens on `127.0.0.1` only, and every app needs its own key.
Online asset search (Iconify, svgl, Openverse) and website import are optional and keyless. There
is no telemetry.

## License

[AGPL-3.0](LICENSE), (c) 2026 Sanirudh (sanirudh17). Third-party code and assets are listed in [NOTICE](NOTICE).

Built on [Tauri](https://tauri.app), with ideas and code from [Doop](https://github.com/doop-design/doop) (AGPL-3.0) and [OpenPencil](https://github.com/open-pencil/open-pencil) (MIT), whose Figma decoder and schema Beryl's import and export build on.
