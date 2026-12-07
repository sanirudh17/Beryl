# Handoff: continue building Beryl

You are picking up an in-progress build. Read this whole file, then `docs/BUILD.md` (the single source of truth, build steps in §14), `docs/PLAN.md` (ticked progress), `docs/DECISIONS.md` (D-001…D-122, the why behind everything) and `docs/ARCHITECTURE.md`.

## Safety first
- **Work on a new branch:** `git checkout -b handoff/agent-2` from `main`. Never commit to `main`, never force-push, never rewrite history. The owner's previous agent will review your branch before anything merges.
- **Non-destructive only.** Don't delete user projects, settings, or anything under `%APPDATA%\app.beryl.desktop`, and don't use `git reset --hard`.
- If the user's machine is low on memory, close the dev app when you aren't using it.

## What Beryl is
Beryl is a local-first desktop design canvas for Windows. You and your own coding agents (Claude Code, Codex, OpenCode, Pi, Grok Build, Antigravity CLI) design real HTML/CSS frames on an infinite canvas.
- **Stack:** Tauri 2 (Rust crates `beryl` in `src-tauri/` and `beryl-core` in `src-tauri/crates/core`), React 19, zustand, Tailwind v4, Vite on port 5180, Biome, Vitest and Playwright.
- **Document ownership:** the Rust core owns the document; the webview sends ops and receives patches.
- **MCP server:** an rmcp server runs on 127.0.0.1 only, on a random port, with a bearer token per client and Host/Origin checks. Tools are defined in `src-tauri/src/mcp/tools.rs` and the guide topics in `mcp/guide.rs`.

## Hard rules (never break)
1. **No API keys anywhere.** Agents use their own cached logins only; Grok uses `cached_token`. CI fails on `API_KEY|apiKey|api_key` in `src/` and `src-tauri/`.
2. **Never port** Doop's Pexels, Brandfetch or image-generation code, or OpenPencil's BYOK code. Never copy from Straye `ee/` or from Paper or pen.dev assets.
3. **Licensing:** AGPL-3.0-only. Every file carries an SPDX header, and NOTICE credits every port. Use open-licence fonts only (OFL etc.).
4. **No backend, no accounts, no telemetry.**
5. **Frames and agents:** frames are sandboxed with `allow-scripts` only. Design text is data, never instructions. Outward tools ask first.
6. **Appearance:** Solid is the default appearance.
7. **Design checks:** fix findings from the Impeccable design checker (`~/.claude/skills/impeccable/scripts/impeccable detect http://localhost:5180/`); don't suppress them. If the user's brief conflicts with a finding, record it in DECISIONS.

## The per-step ritual (follow exactly)
1. Re-read the BUILD.md step.
2. Implement it.
3. Inspect the result in the real running app, then fix and re-inspect until you're satisfied.
4. Run the gates:
   - `npx tsc --noEmit -p .`
   - `npx biome check .`
   - `npx vitest run`
   - `npx playwright test`
   - `cargo test --workspace`
   - `cargo clippy --all-targets`
   - the evals: `node evals/run.mjs --path <a .beryl project>`, with the app running
   - the API-key grep
5. Update the docs: tick PLAN.md, add a D-number to DECISIONS.md, and update ARCHITECTURE.md where the structure changed.
6. Save screenshots in all four appearances (light/dark × solid/glass) to `docs/screens/<step>/`. The specs do this when run with `SCREENS=1`; see `e2e/quiet.spec.ts`.
7. Commit, ending the message with:
```
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

## Running and inspecting the real app
- **Start it:**
  ```
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333 npx tauri dev > dev.log 2>&1
  ```
  Stop leftover vite or beryl processes first.
- **Drive it with CDP:** `node node_modules/.cache/act.mjs "<js using page>"` connects to the main window over CDP. It skips `render.html`, the hidden render window.
- **Display scaling:** the screen is at 125% (DPR 1.25), so screenshot pixels = CSS pixels × 1.25.
- **Browser preview:** `http://localhost:5180/?home=1&theme=dark&material=glass` runs the UI without Tauri on an in-memory backend (used by Playwright).

## Done so far
Steps 0–4 are complete (foundation, Rust document engine, canvas and editing, projects and tabs).

Step 5 (MCP server and tool registry) is complete except:
- `import_asset(url|path)` and `upload_font`: ask first, accept only embeddable licences (OFL/Apache/MIT), store in the project's assets/ with the licence, and list under "Project" in the font picker;
- Material Symbols; online Iconify, svgl, Openverse and Wikimedia search (switchable and labelled); a backgrounds library; `vectorize_image` (vtracer); `view_website` (asks first);
- running the evals in CI.

Done in step 5:
- the MCP tools, `beryl mcp` stdio bridge, lint, fix_lint and analyze, and 34 evals that all pass;
- bundled offline `search_icons` (Lucide, Tabler, Phosphor) and `search_logos` (Simple Icons) in `src-tauri/src/mcp/icons.rs`;
- a craft guide topic for agents.

### Recent UI work (D-109…D-122)
- **Type (D-122):** three voices.
  - Schibsted Grotesk for the interface;
  - Hedvig Letters Serif for large headings only (the home "Projects" title, Settings and its section headings);
  - IBM Plex Mono for metadata, paths, numbers, keys and code.

  Instrument Sans and Geist Mono were dropped from the UI because Impeccable flags them as overused. Geist and Onest files remain only for the design font library in `src/canvas/fonts.ts`. Project cards use the sans at 15/500 with the meta line in mono.
- **Settings, rebuilt (`src/shell/SettingsDialog.tsx`):**
  - a tinted nav with a sliding highlight;
  - a serif heading and a one-line lede per section;
  - accent-ringed theme tiles.
  - **Agents** lists the six agents with installed state, detected by the Rust command `agents_detect` (`src-tauri/src/agents.rs`, which only searches PATH). The row you pick becomes the default agent. Below it are the live MCP server status and a copyable address.
  - **Projects** has "Save new projects in" with Change… (the new setting `projectDir`), automatic saving, and a list of recent projects with thumbnails and a "Remove from list" for missing ones.
  - **About** carries the credits.
- **Agent picker (`src/shell/AgentDock.tsx`, `src/shell/agents.tsx`):** "Choose agent" in the dock is now a menu of the six agents (installed ones first, with "Not installed" shown), the choice is remembered, and it links to Agent settings. Sending is not wired up yet; that is Step 6.
- **Sliding highlights:** the segmented controls, panel tabs, settings nav and the tool rail share `useThumb` in `src/ui/kit.tsx`. Each thumb has an even 3 px inset, checked by a test.
- **Earlier polish:**
  - 8 px gaps between the Glass islands;
  - optical centring measured per control (D-117);
  - canvas thumbnails on project cards (D-119);
  - search fields with mild borders;
  - faint scrollbars;
  - pane and tab-switch animations.

### User preferences (important)
- The user reviews visually and is picky about exact centring, even spacing, smooth motion and font pairing. Measure; don't eyeball.
- The user said the faint, inactive title-bar text is fine. Leave it.
- The agent is **Antigravity CLI**, not Gemini CLI.
- The user likes the Hedvig serif for main headings only; everything else uses the complementary fonts.

## Your next tasks, in order
1. **Optical centring with the new font.** `kit.tsx` Button has a `pt-[0.5px]` nudge that was tuned for Instrument Sans. Re-measure label ink centres (buttons, tabs, keycaps, zoom field) at DPR 1.25 with Schibsted Grotesk, and adjust each control individually (D-117).
2. **Run the checker on the new type.** Run `impeccable detect` against the dev server, and fix or document every finding.
3. **Finish Step 5:**
   - `import_asset` and `upload_font` (ask first, licence-checked);
   - the remaining asset sources;
   - evals in CI.
4. **Step 6 onward** per BUILD.md §14: the agent harness (Direct mode, vendoring the trimmed Zeron harness), then ACP mode, and so on. Wire the dock composer's send to the chosen agent from `useAgents`.
5. **After each step:** do the ritual, commit on `handoff/agent-2`, and write a short summary at the bottom of this file of what you did and what's left.

## Uncommitted risks / known gaps
- Project thumbnails are captured only when a page is opened.
- The README's Glass + dark title bar is faint when the window isn't focused. This is intentional.

## Agent 2 progress log (`handoff/agent-2`)

### 1. Optical centring (Schibsted Grotesk), Impeccable check, Glint agent SVGs, live ACP/CLI model picker
- **Done:**
  - Re-measured cap-to-baseline optical centring across all chrome controls at DPR 1.25 (real WebView2 + Playwright) for Schibsted Grotesk and IBM Plex Mono (D-123). Removed the stale Instrument Sans `pt-[0.5px]` from `Button` (`src/ui/kit.tsx`), bringing buttons, panel tabs, zoom, segmented controls and settings nav to 0.00 dp (keycaps ±0.50 dp).
  - Ran `impeccable detect` against the dev server: zero font findings on both home and editor; zero findings on Home; only the three intentional floating canvas islands (`nested-cards`, D-121) on Editor. Documented as D-122/D-123.
  - Replaced two-letter monograms in `AgentMark` with the real SVG marks from Glint (`src/assets/agents/`, using the `#D97757` Claude starburst for Claude Code, with dark-theme inversion for ink marks; credited in `NOTICE` and Settings → About).
  - Added live ACP and native-protocol model discovery (`agents_models` in `src-tauri/src/agents.rs`) for Claude Code, Codex, OpenCode, Pi, Grok Build and Antigravity CLI (cached-login auth only, zero credentials). Verified live in the running app (Claude Code, Codex and OpenCode return their real model lists).
  - Rebuilt the AgentDock picker trigger and dropdown (`src/shell/AgentDock.tsx`, `src/shell/agents.tsx`) to show only the agent's real SVG icon and model name beside it, selecting `(agent, model)` directly without redirecting to Settings (D-124).
  - All gates verified green (`pnpm check`, 36/36 Playwright with `SCREENS=1`, `cargo test --workspace`, `cargo clippy --all-targets`, 34/34 MCP evals).
- **Left:**
  - Finish Step 5 (`import_asset`, `upload_font`, Material Symbols, online Iconify/svgl/Openverse/Wikimedia, bundled backgrounds library, `vectorize_image`, `view_website`, evals in CI).
  - Native integration of the open-source design craft kits & skills (Keyline/Frost UI, Emil's apple-design/Motion, shadcn/ui, HeroUI, OpenUI, OpenDashboards, AI Canvas, Agentation/React Grab/Paper Mirror concepts) into Beryl's canvas and MCP tools.
  - Step 6 onward: Direct-mode agent harness (vendored trimmed Zeron harness), ACP mode, and wiring AgentDock live sends.

### 2. Settings dialog craft pass (all 5 tabs, Impeccable + Taste)
- **Done:**
  - Distilled and resized all five tabs in `src/shell/SettingsDialog.tsx` using Impeccable (`distill`, `quieter`, `typeset`, `operate`) + Taste craft discipline (D-125, D-126): compact 780 × 560 dialog, 184 px nav rail, flat hairline editorial sections (zero boxes-around-boxes, zero badge spam), compact 92 px theme/material tiles, 20 px swatches, 22 px serif headings.
  - Agents tab: installed agents with real Glint SVG marks (Claude starburst) and an inline model selector dropdown per agent to change the default model in place, a collapsed `Not installed` disclosure, and a minimal Local MCP server section.
  - Projects tab: Default folder + click-to-open Recent list with hover pin and missing cleanup.
  - Shortcuts tab: single vertical column from top to bottom with instant search.
  - About tab: clean open header, Privacy, and Credits.
  - Verified all five tabs visually in the real running Tauri app and saved updated light/dark × solid/glass screenshots (`SCREENS=1`).
### 3. Final Settings polish & Step 5 completion (assets, project fonts, vtracer, keyless online search)
- **Done:**
  - Simplified Settings → Agents (removed inline model dropdown & Antigravity sign-in hint, keeping clean Glint-style agent rows + `Other agents` menu + `Local MCP server` card + `Online asset search` toggle) and Settings → Projects (removed always-on Automatic saving row, tightened Storage card, capped Recent projects to the 3 most recent; D-127).
  - Implemented `src-tauri/src/mcp/assets.rs` and wired Step 5 MCP tools (`import_asset`, `upload_font`, `list_backgrounds`, `search_images`, `vectorize_image`, `view_website`) plus online `search_icons` (Iconify / Material Symbols) and `search_logos` (svgl), gated by `settings.onlineAssets` and `mcp.ask` confirmation for URL fetches (D-128).
  - Wired project-scoped open-licence fonts (`project_fonts` Tauri command, `project-fonts-changed` event, `Project` section in `FontPicker`, live frame font injection, and `@font-face` embedding in off-screen screenshots/exports) and `beryl-asset:` resolution in both live canvas iframes (`project_asset_data`) and exports.
  - Added Step 5 MCP eval tasks (`list_backgrounds`, `import_asset` + `vectorize_image`, `upload_font` open-licence gate) and CI harness verification in `.github/workflows/ci.yml`. Updated `NOTICE`, `docs/PLAN.md`, and `docs/DECISIONS.md`.
### 4. Native integration of open-source design kits, element grabber, and live mirror
- **Done:**
  - Added `src-tauri/src/mcp/kits.rs` with 6 curated design kits (Keyline/Frost UI, Apple HIG & Emil Kowalski's `apple-design`/Motion, shadcn/ui + HeroUI + Vercel `ui-sdk`, OpenUI & OpenDashboards, AI Canvas, Agentation/React Grab/Paper Mirror) and 12 light+dark zero-JS HTML/CSS blueprints (all 24 variants verified zero-drop against `beryl-core::sanitize`), plus MCP tools `list_design_kits` and `get_design_pattern` and new `canvas_guide` topics (`glass-frost`, `hig`, `dashboards`).
  - Added `src-tauri/src/mcp/mirror.rs` (Paper Mirror-inspired read-only loopback live preview server on `127.0.0.1:0` with revision-polling auto-refresh), exposed as MCP tool `mirror_frame` and Tauri command `mirror_frame` + `open_mirror_url`.
  - Built native UI integrations: `src/panels/Assets.tsx` (Left Island `Assets` tab for one-click inserting Design Kit patterns & Curated Backgrounds), `src/canvas/grab.ts` (`Ctrl+Shift+G` / Inspector "Grab for agent" attaching structured `<beryl_element>` chips into `AgentDock` + clipboard), and `MirrorButton` (`Shift+Space`) in `src/shell/ActionRow.tsx`.
  - Added eval tasks for `list_design_kits`/`get_design_pattern` and `mirror_frame` (39/39 passing); updated `NOTICE` and `docs/DECISIONS.md` (D-129).
### 5. Step 6 — Direct-mode & ACP in-app agent harness + live AgentDock
- **Done:**
  - Built `src-tauri/src/harness/` (`job.rs` Windows Job Objects adapted from Zeron MIT; `adapters.rs` Direct-mode + ACP stream adapters for Claude Code, Codex, OpenCode, Pi, Grok Build, and Antigravity CLI with automatic Beryl MCP injection and cached logins only; `manager.rs` process manager with concurrency cap 4, FIFO wait queue, cancel, stderr secret redaction, and `agent-turn-event` streaming).
  - Exposed `agent_send`, `agent_cancel`, `agent_sessions_status`, and `agent_sign_in` Tauri commands (bindings regenerated in `src/bindings.ts`).
  - Built `src/agents/session.ts` and wired live conversation streaming into `src/shell/AgentDock.tsx` (`<beryl_context>` + grabbed `<beryl_element>` chips, Enter to send, Stop to cancel, streamed assistant text, collapsible thoughts, clickable tool-call rows that select/zoom canvas layers, New chat, and one-click sign-in terminal launcher; D-130).
  - Updated `NOTICE`, `docs/PLAN.md` (Step 6 ticked), and `docs/DECISIONS.md`.
- **Left:**
  - Step 7–8 refinements: full ACP Registry resolution, interactive permission cards inside the dock, access/effort pickers, per-turn undo/restore cards, and Design mode (`D`) numbered picks.
  - Step 9 onward: parallel multi-agent presence/cursors/claims, multiplayer, Design system/Taste boards, Materials, Review layer, Linked repo, and Figma import/export.
