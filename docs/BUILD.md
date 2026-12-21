# Beryl: build prompt

> Paste this whole document into your coding agent (Claude Code, Codex, OpenCode…). It is the complete specification and one ordered build sequence. There are no versions or "later" phases: build every step in order, finish and polish each one before starting the next.

---

## 0. Who you are and how you work

You are building **Beryl**: a local-first Windows desktop design canvas. Coding agents design pages, screens and frames layer by layer while the user watches. The user then takes over and edits anything by hand, exports to PNG, PDF or code, and can link the project to a real code repo. Beryl sits in the same family as the author's other apps (Onyx, Glint, Carbon, Ember): Tauri 2 + Rust, Windows 10/11 first, local-first, with no account, no telemetry and no cloud.

**Quality bar:** Beryl must look and feel as professional, calm and precise as Paper, Doop and Zeron. Every screen is judged in both light and dark themes, and in both Solid and Glass appearance.

**Before writing any code:**

1. **Install or update the design skills, then use them on every UI task:**
   - Impeccable: `npx skills add pbakaus/impeccable` (re-running it updates). Run its init step, then its audit, critique and polish commands on every screen you build.
   - Taste Skill: `npx skills add https://github.com/Leonxlnx/taste-skill --skill "design-taste-frontend"` (re-running it upgrades to the current version). Use its pre-flight checklist before calling any screen done.
   - UI UX Pro Max: `npm install -g ui-ux-pro-max-cli@latest && uipro update` (for a fresh install: `npx ui-ux-pro-max-cli init --ai claude`). Use its search to check palette, type and UX decisions against this document.

   - ibelick's UI skills: `npx skills add ibelick/skills` (re-running it updates). Use:
     - **`extract-taste`**: turns a site, image or video into a canvas of its taste: palette, fonts, type scale, signature moment and key elements, rebuilt in real code.
     - `baseline-ui` for spacing, hierarchy and layout clean-up;
     - `fixing-accessibility`;
     - `fixing-motion-performance`;
     - `create-design-md`.

   When a skill conflicts with this document, this document wins on product decisions and the skills win on craft details.
2. **Study the references' taste before designing Beryl's UI.** Run `extract-taste` on https://paper.design, on screenshots of Doop's editor and Zeron's desktop app (from their READMEs), and on any reference images the user provides. Save the results under `_refs/taste/` (git-ignored). They are for study only: the skill never copies source font files or assets, and neither do you. Write a one-page `docs/TASTE.md` naming what Beryl adopts from each reference (rhythm, density, hairlines, type behaviour, motion) and what it deliberately does differently.
3. **Clone the reference repos** (section 2) into `./_refs/` (git-ignored) and read the files named there. Write `docs/RESEARCH.md` listing, with file paths, what you take from each one.
4. **Write `docs/ARCHITECTURE.md`, `docs/DECISIONS.md` and `docs/PLAN.md`** (the steps in section 14, copied as a checklist). Keep all three current as you go.
5. **Work through section 14 in order.** At the end of every step, meet the definition of done in section 15.

Ask the user only about decisions that cannot be undone or are truly ambiguous. Otherwise decide, record the decision in `docs/DECISIONS.md`, and continue.

## 1. Hard rules

1. **No API keys, ever.** Beryl never asks for, stores, reads or sends a model-provider API key. That means no `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `XAI_API_KEY`, Gemini or OpenRouter keys. Models are reached only through the user's own installed agents, signed in with their own subscriptions (ACP and Direct modes), or through external agents that connect to Beryl over MCP.
   - When an ACP agent offers several authentication methods, choose its cached-login method, never an API-key method. Grok Build, for example, offers both `xai.api_key` and `cached_token`.
   - Delete every API-key code path, setting, environment variable and doc line you inherit from reference code.
   - Add a CI check that fails the build on `API_KEY`, `apiKey` or `api_key` anywhere in `src/` or `src-tauri/`.
   - The same applies to every other service: asset search, image generation and vectorization use only keyless sources or local code (section 11). Doop's Pexels, Brandfetch and image-generation paths and OpenPencil's bring-your-own-key chat are **not** ported.
2. **Licence: AGPL-3.0-only for the whole repo.** Add `LICENSE` (the AGPL-3.0 text) and an SPDX header on every source file: `// SPDX-License-Identifier: AGPL-3.0-only`.
   - Inbound code is compatible as long as notices are kept:
     - Doop and Straye: AGPL-3.0;
     - Zeron, Synara, OpenPencil (everything except its Apache-2.0 `packages/cloud/` and cloud pages, which Beryl doesn't need) and ibelick/skills (whose `extract-taste` measuring logic Beryl ports): MIT;
     - Gui: Apache-2.0;
     - Geist fonts: SIL OFL 1.1.
   - Record every ported file and its origin in `NOTICE`, and keep the original copyright headers in copied files.
   - **Never copy anything from Straye's `ee/` folder**, which has a separate licence.
   - Paper and pen.dev are closed source: study them, never copy their assets or branding.
3. **Local-first.** No Beryl backend, no accounts, no telemetry, no cloud rendering. Everything works offline except the agents' own model calls.
   - A few features reach the internet by nature: online asset search, website import, and multiplayer across networks. Each is keyless, clearly labelled, can be turned off in Settings, and degrades gracefully offline (bundled icons and backgrounds still work, and LAN multiplayer needs no internet).
4. **The Rust core is the single source of truth** (section 4). The webview never owns document state.
5. **Agents must be fast and exact** (section 7). Latency budgets and edit accuracy are enforced by tests.
6. **Appearance.** Both light and dark themes, plus a **Solid / Glass** toggle. **First launch is Solid**, and the theme follows the system. Both choices persist.
7. **Windows first.** It must work and look right on Windows 10 and 11, at 100%, 125%, 150% and 200% display scaling. The code stays cross-platform so a macOS build can follow without rewrites.

## 2. References: study these first

### Open source (clone them)

| Repo | Licence | What to read and take |
|---|---|---|
| **Doop**: https://github.com/doop-design/doop | AGPL-3.0 | **The UI benchmark.** Take the React editor in `src/`: the floating-island layout, `styles.css` tokens (structure and radii scale, not its colours), `DesktopTabs.tsx`, `windowFrame.ts` (custom Windows title bar), the Connect AI dialog, `GhostFrames.tsx`, `FrameApproval.tsx`, the activity feed, comment pins, the command palette, canvas search, and the in-frame script with its bridge (`frameBridge.ts`, `frame-runtime/`). From `server/`, take the patterns: `elementIds.ts` (stable IDs stamped by source offset), the sanitizer rules, `append_frame_html` streaming, `frameRaster.ts`, the MCP tool names and descriptions (study all ~55 in `server/mcp.ts`, especially `search_icons`, `search_logos`, `search_images`, `list_backgrounds`, `inspect_frame`, `view_website`, `import_webpage`, `get_component_preview`, `set_status`, `save_decision`, `get_reference`, the style-guide tools and the prototype tools), its design memory (pinned exemplars, captured decisions, a distiller that proposes style rules), its multiplayer room (live cursors, presence, follow mode, per-frame "who's editing" indicators, threaded comments), and the task card model (`AgentTask`: agents claim cards). Port its Rust `desktop/src-tauri/src/acp.rs` and `claude.rs` as references. **Do not port** the Express/Postgres server, accounts, billing, PostHog or anything that uses an API key (`openaiAgent.ts`, `chatCompletionsAgent.ts`, `customProviders.ts`, `imageGen.ts`). Note that Doop's desktop app only loads its website; Beryl bundles its own UI. |
| **Zeron**: https://github.com/zeronsh/zeron | MIT | **Agent harnesses and the control-panel UX.** `crates/harness` is a native Rust driver for every agent Beryl supports: `claude/` (stream-json and `--mcp-config`), `codex/` (`codex app-server`), `opencode/` (`opencode serve` on a free localhost port), `pi/` (`pi --mode rpc` JSONL; read `pi/PROTOCOL.md`, plus `pi/mcp.rs` and `mcp.mjs`, the bridge that gives Pi MCP tools), and `acp/` (Grok and Antigravity over ACP). Also read `acp_registry.rs` (resolving agents through the ACP Registry), `adapter_install.rs`, `approval.rs`, `shell_env.rs`, `windows_process.rs`, and `crates/proto/src/agent.rs` (agent events, and the access modes Supervised / Auto-accept edits / Auto / Full access). Vendor and trim this crate rather than rewriting it (MIT: keep the notice). For UX, study the agent picker, harness install/update/compatibility states, sign-in flows, the composer, activity rows, agent marks and the command palette in `apps/zgx/ui/`. Its theme (`themes_fixture_data.luau`) shows the restraint to match: neutral greys and one accent. |
| **Synara**: https://github.com/Emanuele-web04/synara | MIT | **The agent editing discipline.** `apps/server/src/agentGateway/canvasLibraryTools.ts`: read the guide first; read a compact layer tree; edit **by layer ID**; one visual group per write (about 12 elements or 1,200 characters); ops `insert_html`, `replace_html`, `set_text`, `set_styles`, `set_attributes`, `move`, `duplicate` (with an `idMap`), `delete`; the sanitizer returns `dropped`; a screenshot followed by a one-line "Verdict"; frame revisions for optimistic concurrency. Also `canvasTurnContext.ts` (per-turn context injection), `canvasRenderRequests.ts` (the server asks the open window to rasterize), the `toolFallback` find/call tools, the projects-and-threads model with side chats, turn cards, and `apps/desktop/src/windowMaterial.ts` (how it decides when glass is safe). |
| **Gui**: https://github.com/brijr/gui | Apache-2.0 | **ACP client UX and design mode.** `src/main/agent.ts` and `agent-protocol.ts` (`mcpServersFor`: send HTTP MCP servers only to agents that advertise `mcpCapabilities.http`), permission cards, `mcp-server.ts` (local MCP on 127.0.0.1 with a random token, ask-first tools), `checkpoints.ts` (snapshot before and after each turn, so any turn can be undone), design mode (clicked elements become numbered markers carrying a screenshot, HTML and styles), device sizes and rulers the agent can read, frame-by-frame animation checks, and the chat that floats, docks or collapses to a bubble. Gui runs only on macOS and Linux; Beryl owns Windows. |
| **ibelick/skills**: https://github.com/ibelick/skills | MIT | **Taste extraction, built into Beryl as a product feature** (section 8). Read `skills/extract-taste/SKILL.md`, `measure.mjs` and `canvas/`. Port the method:<br>• Measure the source: for a URL, desktop and phone captures, hover states with their transitions, and a digest of the fonts, type styles, colours, borders, radii, shadows, spacing, transitions and keyframes actually used. For an image, a palette with each colour's share and a labelled pixel grid. For a video, frames at 10 fps.<br>• Write 4–12 role-named values (`ground`, `ink`, `ink-soft`, `line`, `accent`, `sans`, `radius`, `ease`).<br>• Write 3–6 one-line numeric rules under Feels / Rules / Swaps / Avoid.<br>• Build 6–14 pieces: Palette, Fonts, Type scale, one Signature, the source's own elements with their states, Motion loops, at most one Layout, and one Application that carries the taste somewhere new.<br>• Never copy a source's font files or images: swap fonts for the closest open-licence face and note the swap.<br>Also read `create-design-md` (`DESIGN.md` export), `baseline-ui` and `improve-ui`. |
| **Straye**: https://github.com/Pallo-Studio/straye | AGPL-3.0 (not `ee/`) | **Exporters and tool design.** `packages/doc` (`htmlToSpecs`, JSX/HTML/SVG/PDF exporters), `src/lib/server/mcp/tool-definitions.ts` (61 well-scoped tools, including `get_tree_summary`, `write_html`, `update_styles`, `batch`, `finish_working_on_nodes`), components and instances, breakpoints, prototyping, boolean shape operations, and light/dark token values. Read `PLAN.md` for its performance targets. |
| **OpenPencil**: https://github.com/open-pencil/open-pencil | MIT (except `packages/cloud/`, Apache-2.0) | **File formats, components, lint and programmability.** Tauri v2 like Beryl. Read `packages/kiwi/` and `packages/fig/` (a working `.fig` and Figma-clipboard decoder **and encoder**: schema, archive, instance overrides, node changes): port it to Rust as the base of Beryl's Figma import and export. Also `packages/pen/` and `packages/sketch/` (opening pen.dev and Sketch files), `packages/core/src/lint/rules/` (18 design-lint rules such as colour contrast, consistent spacing and radius, touch-target size, no detached instances, prefer auto layout) and the colour/type/spacing analyzers, the components-and-variants model and its "working controls" (a component gets real switch, slider, tabs or text-field behaviour, previewed live), `packages/collab/` (peer-to-peer rooms: Yjs over WebRTC, presence, follow mode), the CLI that inspects files and drives the running app, the MCP server's tool scopes and consent, and its published agent skill and `llms.txt`. **Do not port** its BYOK provider code, telemetry or cloud. |
| **Design Studio**: https://github.com/itspatmorgan/design-studio | MIT | **Prototyping around the design (user request, 2026-12-07).** A local prototype sandbox for designers who build with coding agents. Take the ideas, rebuilt for Beryl's canvas: **Dials** (DialKit: the agent exposes a frame's key values as live sliders, colours and toggles; the user tunes them and Save writes them back, Remove keeps the tuned values); **screens** a design system declares (Phone, Tablet, Desktop) with a frame shown live at each, side by side; **states** of one screen (default, empty, loading, error) behind a switcher; a project **brief** in Markdown (goals, assumptions, decisions, open questions) that agents read and update; **Mermaid → editable canvas diagrams**; sticky notes; **still frames** (an unselected frame holds its motion a second after it settles, so an idle canvas costs nothing); and **one-file HTML sharing** of a page or project with its navigation. Do not take its Excalidraw canvas, contributor/team model or site hosting. |

### Closed source (study the product; never copy assets or branding)

- **Paper**: https://paper.design and its build log at https://paper.design/build-log. The bar for calm, premium UI and the agent-on-canvas loop. Features to match: flex layout with gap and padding handles dragged on the canvas; an OKLCH colour picker; text gradients; variable fonts; filters and backdrop filters; a constraints panel; a pen tool with SVG path editing; rich text; Figma copy/paste; agent tools to reorder and reparent layers; tokens and file management over MCP; tokens created from CSS variables; copying themes between files; an in-app agent connection panel; desktop tabs where agents work in background tabs; combined PDF export; WebP/AVIF export; Tailwind export and copy-as-code; comments. Paper's direction to follow: pull a section of a live app onto the canvas, iterate on it, and push it back as code.
- **pen.dev**: https://pen.dev and https://docs.pen.dev. An open, agent-readable file format, and speed at thousands of layers.

### Protocols

- ACP: https://agentclientprotocol.com and the ACP Registry. Rust crate: `agent-client-protocol`.
- MCP: https://modelcontextprotocol.io. Rust SDK: `rmcp`, with the Streamable HTTP server.
- Codex app-server: https://developers.openai.com/codex/app-server.
- Grok Build: https://docs.x.ai/build (ACP via `grok agent stdio`, headless via `-p`).
- Antigravity CLI: https://antigravity.google/docs/cli/acp (`agy acp`).

## 3. Product summary

- **Projects.** A project is a folder holding its canvases, its own design system (tokens, fonts, components), its chat threads, and optionally a linked code repo.
- **Canvases** hold frames (artboards). Each frame is real HTML/CSS, so what the agent writes is exactly what the user sees and exports.
- **Agents** (section 6) run inside Beryl over ACP or Direct mode, or connect from outside over MCP. Several agents can work at once, across tabs and projects.
- **The user** can edit any layer by hand at any time; user edits always win. Any agent turn can be undone.
- **Output:** PNG, JPG, WebP, AVIF, vector PDF, SVG, JSX + Tailwind, HTML, and pushing changes back to the linked repo.
- **Components** are first-class (section 11): variants, properties, slots, states, real working controls, cross-project libraries, and code-backed components from the linked repo.
- **Multiplayer** (section 9): people on the same network or across the internet edit one canvas together, each bringing their own agents, with no Beryl server or account.
- **Where Beryl must clearly beat Paper and the rest** (section 11 has the detail). These are the gaps users complain about most, so each one is a headline feature, not a checkbox:
  1. **Figma import that actually works:** paste or drop a `.fig` file and get editable layers with auto layout, components, variables and effects intact, plus an honest import report.
  2. **Materials, including real liquid glass:** refraction, specular rim, frost, tint and dispersion as inspector properties, live on the canvas and exported faithfully.
  3. **A review layer better than Claude's and Cursor's comments:** comments and drawn annotations pinned to elements, sent to any agent, answered in the thread with a before/after, and accepted or reverted per comment.
  4. **Reviewing agent changes visually:** every agent turn can be inspected as a visual diff and accepted or rejected change by change.

## 4. Architecture

```
src-tauri/                      Rust: the single source of truth
  core/doc/                     canvases → frames → HTML with stable element ids (data-b-id), revisions, op log
  core/ops/                     apply_ops engine: parse (html5ever), validate CSS (lightningcss), mutate by id, serialize
  core/sanitize/                inline stylesheets, strip scripts/iframes/handlers, report `dropped`
  core/store/                   SQLite (rusqlite, WAL): projects, canvases, frames, history, tokens, tasks, threads, settings
  core/history/                 author-tagged op log (user | agent:<session>), per-turn checkpoints, undo/redo per author
  core/projects/                project folders, linked repo, file watching (notify), recent and pinned projects
  agents/harness/               vendored + trimmed Zeron harness: claude, codex, opencode, pi, acp (grok, antigravity)
  agents/manager.rs             process manager: spawn, queue, concurrency cap, cancel, restart, health, sign-in
  agents/context.rs             per-turn context block, design guide delivery, design-system injection
  mcp/server.rs                 rmcp Streamable HTTP on 127.0.0.1:<random port>, one token per session or client
  mcp/stdio_shim.rs             `beryl mcp` mode: stdio↔HTTP bridge for clients without HTTP MCP
  mcp/tools/                    the tool registry (section 7), shared by ACP, Direct and external MCP
  render/                       render requests to the webview; WebView2 CapturePreview → PNG; PrintToPdf → PDF
  window/                       custom title bar, Mica/Acrylic via window-vibrancy, appearance detection
src/                            React 19 + TypeScript + Vite: the view, input and renderer
  shell/                        title bar + tab strip, project switcher, islands, command palette
  canvas/                       infinite pan/zoom, frames in sandboxed iframes, overlays, selection, guides
  frame-runtime/                script injected in every frame: hit-testing, measuring, inline text editing, picks
  panels/                       layers, pages, assets, inspector (Design / Prototype / Code), tokens, comments
  agents/                       agent dock, threads, turn cards, permission cards, presence, task board, Connect AI
  ui/                           tokens.css, glass.css, primitives
```

- **One writer.** Every change, from the user or an agent, is an op sent to Rust. Rust applies it, bumps the frame's revision, appends it to the history log, and broadcasts the change to every open view over a Tauri Channel. The webview applies changes and never mutates the document on its own.
- **Why the webview still matters:** only a browser engine knows real layout. Rust asks the webview to measure boxes (results are cached per revision), capture screenshots and print PDFs; this is Synara's render-request pattern. A hidden render window serves agents working in background tabs.
- **Typed IPC.** Generate TypeScript bindings from the Rust commands with `tauri-specta`; there are no hand-written IPC types.
- **Rust crates:**
  - app shell and runtime: `tauri` 2, `tokio`, `serde`/`serde_json`, `tauri-specta`;
  - agents and protocols: `rmcp`, `agent-client-protocol`, the vendored Zeron harness;
  - document engine and storage: `html5ever`/`markup5ever`, `lightningcss`, `rusqlite` (bundled);
  - platform: `notify`, `window-vibrancy`, `webview2-com`, `windows`;
  - diagnostics: `tracing`.
- **Front end:** React 19, TypeScript (strict), Vite, Tailwind v4 driven by Beryl's tokens, Radix or Base UI primitives restyled to the tokens, `zustand`, `@tanstack/react-virtual` for long lists, bundled Geist fonts.
- **Tooling:** pnpm, Biome, Vitest, Playwright (E2E, visual checks and perf), `cargo clippy -D warnings`, `cargo test`, `cargo deny` (licence and advisory checks).
- **Security:**
  - MCP listens on 127.0.0.1 only, with a random port, a per-session or per-client bearer token, and Host/Origin checks to block DNS rebinding;
  - Tauri capabilities are scoped per window, with a strict content-security policy;
  - frames run in sandboxed iframes (`allow-scripts` only, unique origin);
  - text read from designs is data, never instructions;
  - tools that reach outside Beryl (fetching a URL, writing to the repo) ask first.

## 5. Document model

- A **frame** is a fragment of HTML plus inline CSS (Tailwind is accepted and compiled to inline styles on write), with a width, a height, a position on the canvas and a revision number.
- Every element carries a short stable ID in `data-b-id`, eight characters. IDs survive edits, duplication returns an `idMap`, and IDs are stamped by source offset so unchanged markup is never rewritten (Doop's approach).
- **Layers** are elements. Each has a semantic name (a component name or tag), a role label (`topbar`, `nav`, `list`, `card`…), and flags for visible, locked and component instance.
- **Tokens** are CSS custom properties per project with light and dark values: colour, typography, spacing, radius and shadow. Frames reference them through `var()`.
- **Components** are reusable fragments with slots and overrides (modelled on Straye), stored per project.
- **History:** every op is stored with its author, turn ID and timestamp. Snapshots are taken before and after each agent turn.
- **Project folder on disk:** `<Name>.beryl/` holding `project.json`, `beryl.db` (SQLite), `assets/` and `exports/`, so a project can live inside a git repo.

## 6. Agents

### Supported agents

Beryl supports exactly these six, each in **both ACP and Direct modes**:

| Agent | ACP (preferred; resolve via the ACP Registry) | Direct (native protocol, own subscription) | Notes |
|---|---|---|---|
| **Claude Code** | Registry id `claude-acp` (the Claude Agent ACP adapter) | `claude -p --input-format stream-json --output-format stream-json --verbose --mcp-config <json>` (Zeron `harness/claude`) | Sign in with the user's own `claude` login. |
| **Codex** | Registry id `codex-acp` (`@agentclientprotocol/codex-acp`) | `codex app-server` (JSON-RPC over stdio), with MCP via `-c mcp_servers.beryl.*` overrides (Zeron `harness/codex`) | Sign in with ChatGPT through `codex login`. |
| **OpenCode** | `opencode acp` | `opencode serve` on a free localhost port (HTTP + server-sent events) (Zeron `harness/opencode`) | Uses OpenCode's own provider logins. |
| **Pi** | Registry id `pi-acp` | `pi --mode rpc --no-themes` (JSONL, not JSON-RPC; Pi ≥ 0.85; read `pi/PROTOCOL.md`) | Pi has no native MCP. Port Zeron's Pi MCP bridge (`pi/mcp.rs`, `mcp.mjs`) so Pi gets Beryl's tools. |
| **Grok Build** | `grok --no-auto-update agent stdio` (registry id `grok-build`) | `grok --no-auto-update -p` headless with streaming JSON output | Requires SuperGrok or X Premium+. Authenticate with `cached_token`, never `xai.api_key`. |
| **Antigravity CLI** | `agy acp` (registry id `antigravity-acp`) | `agy --print` headless | Sign in with `agy` interactively or `agy acp --login`. |

- For Grok Build and Antigravity, Direct mode is a one-shot headless run per turn with no mid-run approvals. ACP is their default mode; Direct is offered as an alternative. Say so in the agent picker.
- CLIs change often. At startup and in tests, check each command with `--help` or `--version`, cross-check against Zeron's harness, and show a clear "update needed" state when something is incompatible (Zeron's compatibility states).
- **Detection:** look for each executable on PATH and in known install locations (Zeron's `executable.rs` and `shell_env.rs`), record the version, and show installed, not installed (with the official install command) or needs sign-in.
- **Sign-in:** a "Sign in" button runs the agent's own login in a visible terminal or browser flow. Beryl never handles credentials itself.

### ACP mode (the default)

1. Rust spawns the agent and sends `initialize` with client capabilities **fs: none, terminal: none** for canvas chats. In repo chats, fs and terminal access depend on the access mode below.
2. `session/new` sets `cwd` to the project folder (or the linked repo) and passes `mcpServers` with Beryl's server: `{type: "http", name: "beryl", url: "http://127.0.0.1:<port>/mcp", headers: [Authorization: Bearer <session token>]}`. Use HTTP only if the agent advertises `mcpCapabilities.http`; otherwise pass the stdio shim (`beryl mcp --token …`).
3. Each session token maps to {project, canvas, thread, agent, colour}, so every tool call is routed correctly, even with many agents in many tabs.
4. `session/prompt` sends the user's message plus the context block. Stream `session/update` into the dock: message chunks, thoughts, tool calls with status, and plans.
5. `session/request_permission` becomes a permission card: Allow once, Always for this thread, or Deny.
6. When a turn ends, take a checkpoint and render a turn card showing the changed layers, plus "Undo turn" and "Restore to here".

### Direct mode

Use the native protocol for each agent through the vendored Zeron harness, with Beryl's MCP server passed in by each agent's own config mechanism. Map native events into the same internal `AgentEvent` stream (Zeron's `crates/proto`), so the dock UI is identical in both modes. Direct mode exposes richer events where they exist: plans, approvals, reasoning effort and usage.

### External MCP clients

The **Connect AI** panel (Paper's and Doop's pattern) offers one-click setup for Claude Code, Codex, OpenCode, Pi, Grok Build and Antigravity running in the user's own terminal, plus Cursor, VS Code and Zed: copy the command or write the config. Each client gets its own long-lived token and a live status dot. External agents pick a canvas with a tool argument, or default to the frontmost tab.

### In-app agent chat (the dock)

The dock is the main way most people use Beryl, so it must feel as good as Claude's and Zeron's chat:
- Ctrl+J opens it; it docks right, floats, or pops out per thread.
- The composer takes `@layer` mentions (picked from the canvas or layers panel), pasted or dropped images, files, URLs and Taste boards; `/` commands (`/variants 3`, `/critique`, `/taste`, `/export`, `/fix-lint`); and queued follow-ups while the agent is working.
- An agent, mode and access picker, plus model and effort when the agent exposes them over ACP.
- Streamed messages, collapsible thoughts, tool-call rows (click one to select the layers it touched), plans as checklists, and turn cards.
- Agents' live status lines (`set_status`) appear beside their name on the canvas and in the dock.

### Access modes (Zeron's model)

Per thread, the user chooses one of:
- **Supervised:** ask before anything outside the canvas.
- **Auto-accept edits:** canvas and repo edits apply; anything else asks.
- **Auto:** the agent's own reviewer approves safe actions; risky ones ask.
- **Full access.**

Canvas-only threads default to Auto-accept edits. Repo threads default to Supervised.

### Context injected every turn

A short `<beryl_context>` block containing:
- the project, canvas and page;
- the current selection (IDs, names, sizes);
- the visible area;
- the project's design-system summary (token names and values, fonts, components);
- the active taste's values and rules, if one is set;
- the instruction: "Call `canvas_guide` once per thread before other canvas tools. Edit by layer ID. Build one visual group per write. Screenshot, write a verdict, fix."

### Design mode (Gui)

Press D, or use the dock button, then click layers or drag a box around them. Each pick becomes a numbered chip in the composer carrying its ID, name, a cropped screenshot and a compact HTML/style summary. The agent receives the picks as structured context.

## 7. Tools: fast and exact

### Speed budgets

Measure these at the MCP boundary on a mid-range Windows laptop and check them before every release (`pnpm ci:release`):

| Operation | Target |
|---|---|
| Reads (`get_tree_summary`, `get_node_info`, `find_nodes`, `get_selection`) | p50 < 15 ms, p95 < 50 ms |
| `apply_ops` (≤ 20 ops), or `write_html` (≤ 4 KB) including sanitize and commit | p50 < 30 ms, p95 < 100 ms |
| `get_screenshot` of a frame up to 1440×3000 | < 400 ms |
| `get_screenshot` of a single node | < 150 ms |
| Canvas while agents stream edits into a 5,000-layer page | 60 fps |
| Dragging or resizing a liquid-glass layer over a busy design (up to 8 glass layers visible) | 60 fps |
| Figma paste of a 1,000-node frame, from paste to editable layers | < 1.5 s |
| Opening a comment's agent thread with its before/after | < 100 ms |

### Rules

1. **Stable IDs everywhere.** Reads return IDs. Edits target IDs, never positions or names.
2. **Cheap orientation first.** `get_tree_summary(nodeId?, depth?)` returns one line per node: `tag name #id W×H "text…"`, capped, with `+N children` markers and measured sizes from the cache.
3. **Write in the agent's native language.** `write_html(parentId, html, position?)` accepts HTML plus Tailwind or inline CSS, and returns `{createdIds, idMap, dropped[], warnings[]}`. Nothing is dropped silently.
4. **One atomic batch tool.** `apply_ops(ops[])` supports `set_styles`, `set_text`, `set_attributes`, `insert_html`, `replace_html`, `move`, `reparent`, `duplicate`, `delete`, `rename` and `apply_token`. It returns only deltas (changed IDs, new IDs, conflicts) and never echoes the document.
5. **Small visible steps.** One visual group per write (about 12 elements or 1–1.5 KB), so the user watches the design form and a bad write stays small. `stream_html(frameId, chunk, start, done)` streams a whole new section, healing partial HTML at element boundaries (Doop).
6. **Concurrency.** Writes carry the revision they read. A stale write returns a conflict plus the fresh subtree. `claim_nodes` and `release_nodes` let an agent hold a subtree; a claimed subtree shows the agent's outline. User edits always win.
7. **See your own work.** `get_screenshot(target, scale?)` returns WebP no larger than 1280 px on the long edge by default. The guide requires a one-line "Verdict: …" after every screenshot.
8. **Precise reads on demand:** `get_node_info(ids[], fields[])`, `get_computed_styles(id, props[])`, `get_html(id)`, `find_nodes({text|name|role|style})`.
9. **Many tools, small surface.** Beryl will have 80+ tools (Doop has about 55, OpenPencil over 100). Group them, load the core ~25 by default, and expose the rest through `find_tools` and `call_tool`, so agents aren't flooded. **Short tool descriptions** (under about 400 characters each). Long rules live in `canvas_guide(topic?)`. Provide `find_tools` and `call_tool` for agents that load only a few tools (Synara).

### Tool set

| Group | Tools |
|---|---|
| Orientation | `canvas_guide`, `list_projects`, `open_canvas`, `list_pages`, `get_selection` |
| Reading | `get_tree_summary`, `find_nodes`, `get_node_info`, `get_computed_styles`, `get_html` |
| Writing | `create_frame`, `update_frame`, `delete_frames`, `write_html`, `stream_html`, `apply_ops`, `claim_nodes`, `release_nodes` |
| Seeing and output | `get_screenshot`, `export` |
| Design system | `get_tokens`, `set_tokens`, `list_components` (with props and variants), `get_component(id)`, `create_component(fromIds?)`, `add_variant`, `set_component_props`, `create_instance`, `set_instance_overrides`, `swap_instance`, `detach_instance`, `get_component_preview`, `list_libraries` |
| Assets | `search_icons(query)`, `search_logos(brand or domain)`, `search_images(query)`, `list_backgrounds(mood?)`, `import_asset(path or url)`, `upload_font`, `vectorize_image(id)` |
| Quality | `inspect_frame(id)` (design in use + `problems`: overflow, clipped text, overlaps), `lint(scope, preset?)`, `fix_lint(ids)`, `analyze(scope, colors \| type \| spacing \| clusters)` |
| Querying | `query_nodes(cssSelector)` (frames are HTML, so CSS selectors are the natural query language, like OpenPencil's XPath) |
| Memory | `list_guidelines`, `get_guidelines`, `set_guidelines`, `pin_reference(frameId)`, `get_reference`, `save_decision(what, why)` |
| Presence | `set_status(line)` |
| Web | `view_website(url)` (screenshot + text, read only), `import_webpage(url)` (editable frame); both ask first |
| Prototype and history | `get_prototype`, `set_prototype_links`, `list_frame_versions`, `restore_frame_version` |
| Taste | `extract_taste(source: url \| image \| video \| frame)`, `list_tastes`, `get_taste(id)` (values + rules only, compact), `apply_taste(id, scope)`, `export_design_md` |
| Linked repo | `read_repo_component`, `read_repo_tokens`, `preview_app`, `pull_section_from_app`, `push_to_code` |
| Tasks | `list_tasks`, `claim_task`, `complete_task` |
| Review | `list_comments(filter)`, `get_comment(id)` (anchor, crop, styles summary), `create_comment(anchor, body)`, `reply_comment`, `resolve_comment`, `ask_user(anchor, question, options?)`, `create_annotation(kind, anchor, …)`, `get_turn_diff(turnId)` |
| Materials | `set_material(ids[], material)`, `list_material_presets` (also reachable as an `apply_ops` op) |
| Import | `import_figma(clipboard \| file)`, `get_import_report(id)` |

### Evals

`evals/` holds at least 30 scripted design tasks: restyle a button, add a pricing section, retext a list, fix overflow, apply a token set, build a mobile screen, make three variants, and more. They run through the MCP boundary with a fake agent replaying recorded tool calls. They assert the resulting document (correctness) and the timings (budgets), and run in CI. Include review-layer tasks (resolve five comments, two of them drawn annotations, without touching anything else) and material tasks (add a liquid-glass nav bar over a photo and keep its text at AA contrast).

## 8. Making agents excellent designers

- **`canvas_guide`** is a tight design rulebook distilled from Impeccable, Taste and UI UX Pro Max, written in Beryl's own words. It covers:
  - the workflow;
  - the spacing scale and type ramp;
  - contrast;
  - aligning repeated rows;
  - icon rules;
  - fitting content to the frame;
  - mobile status bars;
  - anti-patterns: generic SaaS gradients, emoji icons, default shadcn look, centred-everything layouts.

  Topics: `workflow`, `layout`, `type`, `color`, `components`, `mobile`, `review`.
- **The project's design system is loaded automatically** (tokens, fonts, components, and the linked repo's components), so agents design on-brand by default.
- **Taste boards (built-in `extract-taste`).** The user drops a URL, image, video or existing frame onto the canvas, or asks an agent to "extract the taste of …". Beryl produces a **Taste board**: a group of editable frames on the canvas.
  - **Measuring runs inside Beryl.** WebView2 is Chromium, so Beryl ports the skill's measuring logic (`measure.mjs`) to its hidden render window and Rust. There's no separate Node or Chrome dependency.
  - **The board contains the skill's pieces:** Palette (bands sized by each colour's share), Fonts (open-licence swaps noted), Type scale, Signature, the source's elements with their states, Motion loops, at most one Layout, and one Application.
  - **Values and rules are stored on the project:** the 4–12 values become a token set, and the Feels/Rules/Swaps/Avoid lines become the taste rules.
  - **Agents design in the taste:** when a taste is active, `<beryl_context>` includes its values and rules (compact, about 15 lines), so every agent designs in that taste without re-reading the board.
  - **Several tastes per project:** one can be active, or tastes can be applied per frame for variants.
  - **Never copied:** Beryl never stores the source's font files or images. Pictures in the Signature are redrawn in CSS, SVG or canvas.
  - **Licence:** keep ibelick's MIT notice for the ported method.
- **`DESIGN.md` export** (from ibelick's `create-design-md`): write the project's tokens, taste rules and component conventions to `DESIGN.md` in the linked repo, so coding agents outside Beryl build in the same style.
- **Real assets, never placeholders** (Doop's rule): logos come from `search_logos`, icons from `search_icons`, photos from `search_images` or the user's files; never invented brands, emoji icons, grey boxes or base64 blobs. `canvas_guide` explains how to pick: concrete scene-level photo queries, one icon concept per call, exact domains for logos.
- **Design memory** (Doop): users pin exemplar frames ("more like this"), agents record decisions and the reasons for them (`save_decision`), and named style guides hold brand rules. A distiller proposes durable rules from repeated feedback; the user approves them, and they join `<beryl_context>`.
- **Self-checks before finishing:** `inspect_frame` and `lint` must report no problems above "minor" before an agent says a frame is done.
- **Look → verdict → fix:** screenshot, write a one-line verdict, then make targeted fixes. Never regenerate a whole frame to fix one thing.
- **Variants:** "N directions" runs N agent sessions in parallel, each with a deliberately different brief, laid out side by side with labels.
- **Roles:** prompt presets for Designer, Critic, Systems, Copy and Layout. Critic reviews another agent's frame and leaves pinned comments.

## 9. Projects and parallel work

- **Project switcher** (top-left of the title bar, and Ctrl+P): recent and pinned projects, search, a running-agents count per project, and new/open project.
- **Tabs** in the title bar: Figma-style, across projects, Ctrl+1–9, middle-click to close, drag to reorder. Agents keep working in background tabs; a tab shows a quiet activity dot.
- **Several agents on one canvas.** Each gets its own colour, a named cursor and an outline around the nodes it has claimed. Ghost frames mark where an agent is about to work (Doop), and an activity feed lists who did what.
- **Task board** (Doop): the user queues cards ("pricing page, dark", "3 hero variants"), idle agents claim them, ghost frames show where each result will land, and failed cards wait for a retry.
- **Threads per project** (Synara): multiple chat threads, side chats, thread search, and pinned threads.
- **Process manager:** a configurable concurrency cap (default 4), a queue, cancel and restart, a crash monitor, and a running-agents indicator in the switcher and tabs.

### Multiplayer (no Beryl server, no accounts)

Doop and OpenPencil both have it, so Beryl must too, without giving up local-first.
- **Sync engine:** represent the live document as a CRDT with `yrs` (the Rust port of Yjs, MIT) inside the Rust core: node tree, attributes, styles and text. SQLite keeps persisting snapshots plus updates, and the op log, per-author undo and turn checkpoints work on top of it. Decide the exact mapping in `DECISIONS.md` early (step 2), because retrofitting a CRDT later is expensive.
- **Rooms:**
  - **Same network:** discover peers with mDNS and connect directly. No internet needed.
  - **Across the internet:** WebRTC peer-to-peer (study OpenPencil's `packages/collab/`), with signalling through a tiny self-hostable `beryl-relay` binary (Rust, AGPL) or any compatible signalling server the user enters. Beryl ships no hosted server; the room key lives only in the invite link and all traffic is end-to-end encrypted.
- **Sharing:** Share → invite link with view, comment or edit access, revocable per peer. The host's project stays the copy on disk; guests can save a copy if allowed.
- **Presence:** live cursors with name tags, avatars, follow mode (click an avatar to follow their viewport), per-frame "who's editing" indicators, and selections in each person's colour.
- **Everyone brings their own agents.** Agents run on their owner's machine with their owner's subscription and access level, appear to everyone with an owner label ("Claude · Anirudh"), and respect claims made by anyone's agents. The task board, comments and review layer are shared, so one person can queue work that another person's agent picks up.
- **Conflicts:** CRDT merging for concurrent edits; node claims still prevent two agents from rewriting the same subtree; user edits still win over agent edits.

## 10. Linked repo

- Link a project to a local git repo. Agents read real components and design tokens (CSS variables, Tailwind config) through the repo tools.
- **Live app preview:** run the repo's dev server (with the user's consent and an editable command) and show it next to the canvas at exact device sizes, with rulers the agent can read (Gui).
- **Pull a section** of the running app onto the canvas as an editable frame, redesign it, then **push it back as code** through an agent turn. Every repo change is undoable per turn, and Beryl never commits or touches `.git` without an explicit request.
- Copy as JSX + Tailwind, or HTML, from any layer.

## 11. Canvas and editing features

- **Canvas:**
  - infinite pan and zoom (2%–6400%), with frames and device presets;
  - flex and grid, including flex wrap;
  - gap and padding handles dragged directly on the canvas;
  - a constraints panel;
  - snapping, smart guides, rulers and measurement (hold Alt);
  - multi-select, marquee and nested selection (Enter/Shift+Enter);
  - a minimap.
- **Content:**
  - rich text, variable fonts, text gradients;
  - an OKLCH colour picker with a token shortcut ("add as token" on every colour field);
  - fills, strokes, shadows, filters and backdrop filters, blend modes;
  - a pen tool with SVG path editing, and boolean operations;
  - image fill and crop;
  - **materials**, including liquid glass (detail below);
  - shader layers (mesh gradients, grain, noise, dithering, flowing gradients) written in Beryl's own WebGL2 code; use Paper's `@paper-design/shaders` only if its licence permits, and check that first. Every shader layer has a static fallback for PDF and code export.
- **System:**
  - tokens with light and dark values, including typography tokens;
  - copy and paste themes between projects;
  - **components** (detail below);
  - breakpoints, prototyping links and simple animation.
- **Collaboration on one machine:** the review layer (detail below), frame approval badges, frame history, version history with restore.
- **Navigation:** command palette (Ctrl+K), canvas search (Ctrl+F), go to layer, Ctrl+. to hide all UI, and a full keyboard map with a shortcut sheet.
- **Import:** Figma (detail below), paste HTML, import a website by URL (with an ask-first fetch), drop images and SVG.
- **Export:**
  - PNG, JPG, WebP and AVIF at 1×, 2× and 3×, or a custom size;
  - vector PDF (WebView2 PrintToPdf), including several frames combined into one PDF;
  - SVG;
  - JSX + Tailwind, and HTML with semantic markup for SEO;
  - `.fig` (and Copy for Figma), PPTX (frames as slides), and Storybook stories per component.
- **Lint and analyze** (OpenPencil): a Lint panel with presets (recommended, strict, accessibility) running rules like colour contrast, minimum text size, touch-target size, consistent spacing and radius, hard-coded colours that should be tokens, detached instances and default layer names, each with a one-click fix; and an Analyze view of the real palette, type scale, spacing and repeated clusters, with "turn into tokens/components".
- **`beryl` CLI** (OpenPencil): `beryl tree|find|query|lint|export <project>` on files without the app, and the same commands against the running app; every command supports `--json`. Publish an agent skill and `llms.txt` so outside agents learn Beryl quickly, and list the MCP server in the MCP Registry.

### Components

- **Main components and instances:** create from a selection (Ctrl+Alt+K), with instances that update when the main changes, per-instance overrides, reset, detach, "go to main component", and swap.
- **Variants and properties:** component sets with variant properties, plus boolean, text and instance-swap properties, all editable in the inspector, like Figma.
- **Slots:** named areas where instances accept any content.
- **States:** default, hover, focus, pressed, disabled, loading, empty and error as variants that prototypes and previews use automatically.
- **Working controls** (OpenPencil): give a component a real behaviour (button, switch, checkbox, slider, tabs, text field, select, dialog) and preview it live on the canvas with real focus, keyboard and input. Exports carry the behaviour into code.
- **Assets panel:** search, thumbnails, drag to insert, grouped by library.
- **Libraries across projects:** publish a project's components and tokens as a library; other projects subscribe and get "Updates available" with a diff before accepting.
- **Code-backed components** (linked repo, Doop's `get_component_preview`): the repo's real React components are rendered live and placed as instances with their real props, so a design uses the actual product's components and exports straight back to them.
- **Agents use components first:** `canvas_guide` tells agents to reuse existing components and tokens before writing new markup, and lint flags detached instances and near-duplicates that should become components.

### Assets (keyless)

- **Icons:** bundle popular open icon sets offline (Lucide, Tabler, Phosphor, Material Symbols, with their licences in `NOTICE`), with optional online search across all Iconify sets through its public keyless API. One concept per search; insert as editable SVG.
- **Logos:** Simple Icons and svgl vector marks (bundle Simple Icons offline; svgl online), then a site favicon as a last resort, with a size warning. Logos are for referring to real companies (customer walls, integrations), never for imitating them.
- **Photos:** keyless, openly licensed sources such as Openverse and Wikimedia Commons, with the licence and attribution stored on the asset and offered in exports. The user's own folders and drag-and-drop always work. No Unsplash or Pexels, since they need API keys.
- **Backgrounds:** a curated, bundled library made by Beryl (soft glows, grain meshes, aurora ribbons, noise gradients) with palette hexes and a CSS line that includes a legibility scrim (Doop's `list_backgrounds` idea, Beryl's own artwork).
- **Image generation:** Beryl never calls a paid image API. If the user's connected agent can generate images itself, it saves them through `import_asset`.
- **Vectorize an image** locally with the `vtracer` crate (MIT), instead of OpenPencil's paid API.

### Figma import (must be the best available)

Users judge a new design tool by whether their existing work comes across. Paper's Figma import is a common complaint, so Beryl treats this as a flagship feature.

- **No Figma token or API key is needed.** Three routes:
  1. **Paste:** copy layers in Figma and press Ctrl+V in Beryl. Figma's clipboard HTML carries a base64 binary payload (the `fig-kiwi` format, with its schema embedded). Decode it in Rust (`import/figma/`), never by screenshot.
  2. **Drop a `.fig` file** (Figma → Save local copy). Same decoder, plus the images inside the archive.
  3. **Optional:** if the user's own agent already has Figma's MCP server connected, agents may use it for extra context. Beryl never requires it.
- **The format is undocumented and can change.** Detect the version, keep the decoder in one module with fixture tests from many files, and when a node can't be decoded, fall back gracefully node by node (never fail the whole paste). Start from OpenPencil's MIT decoder and encoder (`packages/kiwi/`, `packages/fig/`), port it to Rust, and credit it in `NOTICE`.
- **Also open pen.dev (`.pen`) and Sketch (`.sketch`) files** with the same mapping, using OpenPencil's readers as the reference.
- **Map to real, editable HTML/CSS, never to absolute-positioned soup:**

  | Figma | Beryl |
  |---|---|
  | Auto layout (direction, gap, padding, alignment, wrap, hug / fill / fixed, min/max, absolute children) | Flexbox with the same values |
  | Grid auto layout | CSS grid |
  | Constraints in plain frames | Absolute positioning with insets or percentages that resize the same way |
  | Text (font, weight, OpenType features, letter spacing %, line height, paragraph spacing, lists, mixed-style runs, truncation, auto-resize) | Rich text with matching CSS |
  | Fills (solid, linear, radial, angular, diamond, image with fill/fit/crop/tile, stacked fills) | Layered backgrounds; angular → `conic-gradient`; diamond → generated SVG |
  | Strokes (inside/centre/outside, per side, dashes) | Borders, outlines or inset shadows chosen to match exactly; SVG for dashes |
  | Effects (drop and inner shadow with spread, layer blur, background blur, glass) | `box-shadow`, `filter`, `backdrop-filter`; Figma's glass effect → Beryl liquid glass |
  | Corner radius per corner, corner smoothing | `border-radius`; smoothing → a superellipse clip path |
  | Masks, booleans, vectors | SVG |
  | Components, variants, instances with overrides | Beryl components, variants and instances |
  | Variables with modes; colour, text and effect styles | Tokens with light/dark (and other mode) values |
  | Fonts | Local or open-licence fonts; a missing-font dialog with suggested swaps |

- **An honest import report** after every import: how many layers mapped exactly, how many were approximated, how many had to be rasterized and why, and which fonts are missing. Clicking a line selects the layer. Rasterizing is a last resort and is always reported.
- **Fidelity is measured, not guessed.** Keep a corpus in `evals/figma/` (at least 20 varied files: marketing pages, dense app UIs, design systems with variables, icon sets). Compare Beryl's render with Figma's own exports by pixel diff. Target: at least 95% of nodes mapped exactly, and a visual diff below 1% of pixels on the corpus. Run it in CI.
- **Back to Figma, for real:** "Copy for Figma" writes Figma's own clipboard format (via the ported encoder), so layers paste into Figma with auto layout and text intact; SVG is the fallback. **Export `.fig`** too.

### Materials and liquid glass

Paper ships many shaders but no liquid glass. Beryl makes materials a first-class inspector section: **Material: None, Frosted, Liquid glass, Tinted, Grain.**

- **Liquid glass, built for real.** Generate an SVG filter per glass layer and apply it with `backdrop-filter: url(#…) blur(…) saturate(…)` (Chromium, which WebView2 is, supports SVG filters in `backdrop-filter`).
  - The displacement map is generated from the layer's shape (rounded rect, superellipse, pill, circle, any path) using a refraction profile, so the edge bends what is behind it the way thick glass does, and the centre stays clear.
  - Controls: thickness, bezel width, refraction strength, frost (blur), specular rim (angle and intensity), tint colour and amount, chromatic dispersion, inner glow, shadow.
  - Presets: Clear, Regular, Frosted, Tinted, Dark. Presets are tokens, so a project's glass stays consistent.
  - **Legibility:** text on glass gets an optional automatic contrast layer, based on the measured brightness behind it, so it stays readable over any background.
  - **Performance:** regenerate the filter only when the size or settings change; cache displacement maps by size; while the canvas pans, keep it at 60 fps (lower the filter resolution if needed and restore it when idle).
- **Export faithfully:**
  - PNG, JPG, WebP, AVIF: captured exactly as shown.
  - PDF: check whether PrintToPdf renders the filter; if it doesn't, rasterize just the glass regions at 2× and keep everything else vector.
  - Code: emit the SVG filter and CSS, with an `@supports` fallback to frosted blur for browsers that can't use SVG backdrop filters, and say so in the export dialog.
- **Agents can use it well:** a `materials` topic in `canvas_guide` explains when glass helps (over imagery and colour, for floating controls) and when it hurts (over flat white, for body text).

### The review layer: comments, annotations and change review

Comments in Paper feel basic next to what people now use in Claude and Cursor. Beryl's review layer is where the user directs agents, so it must be the best part of the app.

- **Anchors that survive edits.** A comment pins to an element (by `data-b-id`, so it follows the element through moves and edits), a point on a frame, a dragged region, or a drawn annotation. If its element is deleted, the comment stays, marked "element removed", with the crop saved when it was written.
- **Drawn annotations.** On a separate annotation layer above the frames: pen strokes, arrows, boxes, numbered markers and text callouts. Draw a circle and an arrow, type "make this tighter", and that sketch is the instruction. Agents receive the drawing as a screenshot crop plus the elements it covers.
- **Context is captured automatically.** Each comment stores the element path, a cropped screenshot, a short computed-style summary, the text, and the frame revision. The user never has to explain where they mean.
- **Comments direct agents.**
  - Type `@claude`, `@codex` (any connected agent) in a comment, or press Ctrl+Enter to send it to the default agent. The turn is scoped to that anchor, and the agent replies in the thread.
  - The agent's edits are linked to the comment. The thread shows a before/after with a slider, and **Accept** or **Revert** applies to that comment's changes only (a per-comment checkpoint, not the whole turn).
  - Follow-up replies in the thread continue the same agent session.
- **Batch review.** Leave many comments, then press **Send N comments**: give them to one agent in order, or fan them out to parallel agents, each claiming its anchor's subtree so they don't collide.
- **Clear status.** Open → Queued → Working (in the agent's colour, with its cursor on the element) → Needs review → Resolved, or Reopened. A **Review panel** lists them with filters (open, mine, by agent, by page); J/K move between comments and Enter jumps to one.
- **Agents comment too.** The Critic role leaves pinned comments; any agent can explain a choice in a note; `ask_user` pins a question with optional quick-reply buttons to an element, and the agent's task waits until the user answers.
- **Annotations as a spec.** Redline measurements, spacing callouts and dev notes can be marked as hand-off notes. They go into the `push_to_code` PR description and `DESIGN.md`, and can be exported as a review PDF with numbered markers and a list page.
- **Change review for every agent turn.** "Review changes" shows any turn as a visual diff: side by side, slider or onion skin, with changed elements outlined and grouped (text, layout, colour, added, removed). Accept or reject each change; rejecting one doesn't disturb the others.
- **Visibility and keys:** C to comment (with a selection, it comments on those elements); Shift+C toggles the annotation layer. Annotations never appear in exports unless "Export with annotations" is chosen.
- **Rich and local:** markdown, pasted images, links to other layers, search across all comments, and export to Markdown. Everything is stored in the project's SQLite file.

## 12. Visual design

The target: as calm, precise and premium as Paper, Doop and Zeron. Beryl's look is neutral greys with a single restrained accent (default **Cobalt**, chosen by the user). The design is the hero, and the chrome recedes.

### Layout (Doop's floating islands)

- **Custom title bar** (Windows), with the project switcher on the left, the tab strip, and the Windows caption buttons on the right.
- **Top action row inside the canvas area:**
  - the file name with an auto-save state;
  - a presence pill showing agents online;
  - Import, Export, Share and Play;
  - the primary **Connect AI** button, inverted (ink-filled);
  - the theme menu.
- **Left island:** Pages, Layers (semantic names, a dim role label on the right, component rows, search at the bottom), Assets and Code tabs.
- **Tool rail:** a slim vertical rail beside the left island: Move (V), Hand (H), Frame (F), Rectangle (R), Ellipse (O), Pen (P), Text (T), Comment (C), Design mode (D).
- **Right island:** an inspector with Design, Prototype and Code tabs; compact sections; scrubbable number fields; token chips.
- **Agent dock:** docked right or bottom, floating, or collapsed to a draggable bubble. It contains threads, the composer with design-mode chips, an agent and mode picker, one-line tool-call rows that expand on click, turn cards, and permission cards.
- **Floating extras:** zoom control (bottom-right), minimap, task board, activity feed.
- **Islands** float over the canvas with 8 px gaps, a 14 px radius and hairline rings. Panels resize with drag handles, remember their width, and collapse with Ctrl+\.

### Typography

- **Geist** (variable) for the whole interface and **Geist Mono** for numbers, values, code and keyboard hints. Bundle both (SIL OFL 1.1; include the licence text). Geist is the typeface Zeron and Straye use: precise and modern, and less generic than Inter, which the design skills flag as the default AI look.
- **UI sizes:**

  | Use | Size / line height | Weight |
  |---|---|---|
  | Body | 13/18 | 400 |
  | Secondary | 12/16 | 400 |
  | Labels and section headers | 11/14 | 500, tracking +0.2px, sentence case (not all caps) |
  | Panel titles | 13/18 | 600 |
  | Dialog titles | 15/20 | 600, tracking −0.1px |
  | Display (onboarding only) | 22–28 | 600, tracking −0.4px |
- **Numeric fields** use Geist Mono with tabular figures. Never go below 11 px.
- Render text with grayscale antialiasing on canvas chrome. Verify crisp rendering on Windows at 100%, 125% and 150% scaling.

### Colour tokens (Solid)

Define these in `src/ui/tokens.css` as CSS variables. Validate every pair against WCAG AA with UI UX Pro Max and fix any that fail.

| Token | Light | Dark |
|---|---|---|
| `--bg-window` (title bar, behind islands) | `#F5F6F7` | `#0B0C0D` |
| `--canvas` | `#F0F1F3` | `#111213` |
| `--surface` (islands, dialogs) | `#FFFFFF` | `#18191B` |
| `--surface-2` (inputs, hover) | `#F6F7F8` | `#1F2123` |
| `--surface-3` (pressed, selected row) | `#EDEFF1` | `#26282B` |
| `--border` | `#E1E4E8` | `rgba(255,255,255,0.10)` |
| `--hairline` | `#ECEEF1` | `rgba(255,255,255,0.06)` |
| `--text` | `#111315` | `#ECEDEF` |
| `--text-2` | `#5B6168` | `#A4A8AE` |
| `--text-3` (meta only) | `#8A9097` | `#767B82` |
| `--accent` (selection, focus ring, active tool, links; Cobalt default) | `#2068CB` | `#58A2F2` |
| `--accent-hover` | 6% darker in OKLCH | 6% lighter in OKLCH |
| `--accent-subtle` | accent at 10% alpha | accent at 16% alpha |
| `--on-accent` | `#FFFFFF` | `#0B0C0D` |
| `--primary` (main buttons, inverted ink) | `#111315` | `#ECEDEF` |
| `--on-primary` | `#FFFFFF` | `#0B0C0D` |
| `--success` / `--warning` / `--danger` | `#1A7F4B` / `#9A6700` / `#C93838` | `#3FB27F` / `#E0B341` / `#F07171` |

- The accent is used sparingly: selection, focus, the active tool, links and progress. Primary buttons are inverted ink, as in Doop's and Zeron's restraint.
- **Accent presets** (Settings → Appearance → Accent). Each preset is defined in OKLCH and checked for contrast in both themes:

  | Preset | Light | Dark | Notes |
  |---|---|---|---|
  | **Cobalt** (default) | `#2068CB` | `#58A2F2` | The design-tool selection convention. Reads clearly against almost any design. |
  | **Beryl** | `#007B8F` | `#48BECA` | Aquamarine, the brand gem. |
  | **Iris** | `#6356BF` | `#9D98F2` | |
  | **Jade** | `#007C59` | `#54C398` | |
  | **Graphite** | `--text` | `--text` | Monochrome chrome. Canvas selection and focus rings stay Cobalt so they're always visible. |

  - **Custom accent:** an OKLCH hue picker. Beryl generates the light and dark pair and the hover/subtle variants, and adjusts lightness until the accent reaches 4.5:1 against `--surface` and 3:1 against `--canvas`. If a hue can't reach that, Beryl says so.
  - **Fallback:** if an accent's hue sits within about 20° of a selected frame's dominant colour, selection outlines switch to a 2 px double ring (accent plus white, or plus black in dark mode) so they never disappear.
- **Canvas background:**
  - a per-page setting (from the page's context menu or the inspector with nothing selected), with presets: Default, Light grey, White, Dark, Black, and Custom (any colour or token);
  - a default for new pages in Settings → Appearance;
  - the dot grid adapts its contrast to the chosen background.
- **Chrome tone:** Settings → Appearance → Tone: **Neutral** (default), **Cool** (greys shifted 2–3 OKLCH chroma toward blue) or **Warm** (toward sand). Applies to all surfaces, in Solid and Glass, light and dark.
- Accent, canvas background and tone are separate from the design's own tokens. They change Beryl's chrome only, never the user's frames.
- **Agent colours:** eight distinct, muted hues, rotated so none sits within 30° of the current accent's hue (drawn from violet, amber, rose, lime, teal, orange, magenta, slate). Each meets 3:1 contrast against the canvas.
- **Radii:** tag 4, row 7, control 8, card 12, island and panel 14, dialog 16.
- **Elevation:** a 1 px ring (`--hairline`) plus a soft drop shadow (`0 1px 2px rgba(0,0,0,.04), 0 8px 24px rgba(0,0,0,.06)` in light). On dark, borders replace shadows. Never use heavy blur shadows.
- **Spacing:** a 4 px base grid. Rows are 28 px (dense) or 32 px (default). Inspector fields are 28 px tall.
- **Motion:** 120–200 ms, `cubic-bezier(0.22,1,0.36,1)`. Layers fade and scale in subtly (98%→100%) as agents create them. Reduced motion is respected.
- **Canvas:** a subtle dot grid that fades in with zoom. Selection uses the accent with 1 px outlines and white-filled handles (accent-filled in dark).
- **Icons:** one consistent 16 px stroke icon set (Lucide or Phosphor, both permissive licences) at a 1.5 px stroke. No emoji in the UI.

### Glass (Settings → Appearance → Solid | Glass; **Solid on first launch**)

- **Glass on chrome only, never on the design.** Canvas and frames stay solid and colour-accurate in every mode.
- **Window base:** Mica on Windows 11 (`window-vibrancy`), behind the title bar, tab strip and window-edge rails. Acrylic for menus, popovers, the command palette and the floating agent dock.
- **Glass tokens** (the author's Carbon-style recipe):

  | Token | Light | Dark |
  |---|---|---|
  | `--glass-base` | `rgba(255,255,255,0.62)` | `rgba(16,17,18,0.68)` |
  | `--glass-hairline` | `rgba(0,0,0,0.08)` | `rgba(255,255,255,0.07)` |
  | `--glass-blur` | `blur(20px) saturate(110%)` | `blur(20px) saturate(110%)` |

  Add a subtle 1 px inner highlight on the top edge.
- **Islands over the canvas** use a 90% opaque frosted surface and switch the blur off while the user pans or zooms, so scrolling stays at 60 fps.
- **Automatic fallback to Solid:** on Windows 10, when Windows transparency effects are off, in battery saver, and in high-contrast mode. Show a one-line note in Settings explaining why.
- Every screen is checked in all four combinations: light and dark, each in Solid and Glass.

### Screens to design and polish

The main editor; Taste boards and the taste picker; the project switcher; the home screen of recent projects (cards with thumbnails); onboarding (detect installed agents, show sign-in states, one-click connect, choose appearance); the Connect AI dialog; the agent picker and access-mode menu; Settings (Appearance, Agents, Projects, Shortcuts, About and licences); the shortcut sheet; the export dialog; the task board; the review panel, comment threads with before/after and the change-review diff; the Figma import report; the components and assets panels; the asset search sheets (icons, logos, photos, backgrounds); the lint panel; the Share dialog with presence avatars; the material inspector with the liquid-glass controls; version history; empty, loading and error states for every panel.

## 13. Quality gates (every step)

- **Design:**
  - run Impeccable's audit and critique and Taste's pre-flight checklist on each new or changed screen, in all four appearance combinations;
  - fix every finding above "minor";
  - save screenshots to `docs/screens/<step>/`.
- **Accessibility:**
  - full keyboard navigation and visible focus rings;
  - WCAG AA contrast;
  - screen-reader labels on controls;
  - reduced motion.
- **Engineering:**
  - `pnpm check` (types, Biome, Vitest), `cargo clippy -D warnings`, `cargo test`, `cargo deny`, and Playwright E2E, visual checks and perf all pass;
  - section 7's budgets are met;
  - the no-API-key check is green;
  - `NOTICE` and the SPDX headers are complete.

## 14. Build sequence

Do these in order. Each step ends in a working, polished app.

1. **Foundation**
   - Tauri 2 + React + Vite + Tailwind v4 + `tauri-specta`.
   - The AGPL `LICENSE`, `NOTICE`, SPDX headers, the no-API-key CI check and `cargo deny`.
   - Bundled Geist fonts; `tokens.css` and `glass.css`.
   - Custom Windows title bar; Solid/Glass and light/dark switching with Solid as the default; accent presets, custom accent and chrome tone; persisted settings.
   - The empty shell layout with all islands.
2. **Core document engine in Rust**
   - SQLite schema; projects on disk; frames with stable IDs and revisions; the `apply_ops` engine; the sanitizer with `dropped`; the author-tagged history; undo/redo per author.
   - The change broadcast to the webview.
   - The `yrs` CRDT document model, designed now so multiplayer in step 9 needs no rewrite.
   - Unit and property tests for ops.
3. **Canvas and editing**
   - Frames in sandboxed iframes with the in-frame script; pan and zoom; per-page canvas background with the adaptive dot grid.
   - Select, move, resize, nested selection, inline text editing, snapping, guides, rulers.
   - The layers panel, the inspector (Design tab), the pages panel.
   - Render requests and the measurement cache.
4. **Projects and tabs**
   - The home screen, the project switcher, tabs across projects, recent and pinned projects, autosave, version history.
5. **MCP server and tool registry**
   - rmcp over Streamable HTTP with per-session and per-client tokens; the stdio shim.
   - Every tool in section 7, plus `canvas_guide`; core tools loaded by default, the rest behind `find_tools`.
   - Keyless asset search (bundled icon sets, logos, photos, backgrounds), `inspect_frame`, lint and analyze.
   - The perf suite and evals.
   - Verify end to end from Claude Code running in a terminal.
6. **Agent harness (Direct mode)**
   - Vendor and trim Zeron's harness to the six agents.
   - Detection, version checks, sign-in, and the process manager.
   - Direct mode for Claude Code, Codex, OpenCode and Pi (with the Pi MCP bridge), plus headless Grok Build and Antigravity.
7. **ACP mode**
   - The `agent-client-protocol` client; ACP Registry resolution; MCP injection in `session/new`; cached-login authentication only; permission cards; access modes.
   - ACP for all six agents.
8. **Agent dock and context**
   - Threads, the composer (`@layer`, images, `/` commands, queued messages), the agent and mode picker, status lines, streamed messages, tool-call rows, turn cards with Undo turn and Restore, per-turn context injection, design-mode picks.
9. **Parallel work**
   - Several agents per canvas; `claim_nodes`; presence cursors and outlines; ghost frames; the activity feed; the task board; background-tab agents; variants and roles.
   - Multiplayer: LAN rooms, WebRTC rooms with `beryl-relay`, sharing and permissions, presence and follow mode, owner-labelled agents, shared task board and comments.
10. **Design system and taste**
    - Tokens with light and dark values; the OKLCH picker with add-as-token; typography tokens; copying themes between projects.
    - Components: variants, properties, slots, states, working controls, the assets panel, cross-project libraries, code-backed components.
    - Design memory: pinned references, decisions, style guides, the rule distiller, and the project brief (Design Studio).
    - Screens: the design system declares its widths (Phone, Tablet, Desktop); frames record the screen they are made for.
    - Taste boards: in-app measuring of URLs, images, videos and frames; the board pieces; values and rules stored on the project; injection into agent context; `apply_taste`; `DESIGN.md` export.
    - Evals: extract the taste of three references, then have an agent build a new screen in each taste and check that it follows the rules.
11. **Advanced editing**
    - Flex and grid controls with on-canvas gap and padding handles; constraints; the pen tool and SVG paths; booleans; rich text; gradients, filters and blend modes; breakpoints; prototyping and animation; frame approval.
    - Materials: Frosted, Liquid glass, Tinted, Grain, with presets as tokens; shader layers with static fallbacks; the glass performance budget.
    - From Design Studio: Dials (live tuning with Save and Remove, `add_dials`); states of a screen with a switcher (`add_state`); "Show at every screen" as live side-by-side mirrors; Mermaid to editable diagrams (`create_diagram`); sticky notes in the review layer; still frames for an idle canvas.
    - The review layer: anchored comments and drawn annotations, @agent comments with scoped turns, per-comment before/after and Accept/Revert, batch sending, the review panel, `ask_user`, hand-off notes, and the change-review diff for every turn.
12. **Linked repo**
    - Link a repo; read components and tokens; the live app preview with device sizes and rulers; pull a section from the app; push to code; copy as code.
13. **Import and export**
    - The Figma decoder and encoder (ported from OpenPencil) for paste, `.fig` import/export and Copy for Figma; `.pen` and `.sketch` import; the mapping table, the import report, the `evals/figma/` fidelity corpus in CI, and Copy for Figma.
    - Share as one HTML file: a page or the whole project, with its frames, states and prototype links, that opens in any browser offline (Design Studio's Download).
    - HTML paste; website import; PPTX and Storybook export; PNG, JPG, WebP and AVIF; vector and combined PDF (with glass regions rasterized if needed); SVG; JSX + Tailwind and HTML export (with the glass fallback).
14. **Connect AI and onboarding**
    - The external-client setup panel with status dots, and the full onboarding flow.
    - The `beryl` CLI, the published agent skill, `llms.txt`, and the MCP Registry listing.
15. **Final polish and release**
    - A full design pass with all three skills in all four appearance combinations.
    - Performance tuning to the budgets; checks at Windows display scaling of 100%, 125%, 150% and 200%.
    - The installer (NSIS/MSI), the Tauri updater, a README in the same style as the author's other apps, and `NOTICE`.

## 15. Definition of done (every step)

- Everything in section 13 passes.
- `docs/PLAN.md` has the step ticked, with notes; `docs/DECISIONS.md` and `docs/ARCHITECTURE.md` are updated.
- Screenshots in all four appearance combinations are saved and reviewed with the design skills.
- No TODOs left in code from that step, and no feature from that step deferred.
