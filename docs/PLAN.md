# Beryl build plan

Source: `docs/BUILD.md` §14, copied as a checklist, with Beryl-specific notes. Design detail: `ARCHITECTURE.md`; reasons: `DECISIONS.md` (D-nnn).

**Every step ends with the §15 definition of done:** the §13 gates pass, this file is ticked with notes, DECISIONS and ARCHITECTURE are updated, screenshots exist in `docs/screens/<step>/` for light-solid, light-glass, dark-solid and dark-glass (reviewed with Impeccable critique/audit and Taste pre-flight), no TODOs remain, and a commit is made. BUILD.md is re-read at the start of each step.

## Step 0 — Before code ✅ (awaiting go-ahead)

- [x] Design skills installed and updated: Impeccable 4.13.1 (4.13.2 now out, update offered), Taste 2.5.1, UI UX Pro Max (latest via `uipro update`), ibelick/skills (extract-taste, baseline-ui, fixing-accessibility, fixing-motion-performance, create-design-md …)
- [x] Taste extracted: paper.design (live measure), Doop editor and Zeron desktop (README screenshots + Doop's own tokens) → `_refs/taste/`; `docs/TASTE.md`
- [x] Seven reference repos cloned into `_refs/` and studied → `docs/RESEARCH.md`
- [x] `PRODUCT.md` (Impeccable context, derived from BUILD.md), `docs/ARCHITECTURE.md`, `docs/DECISIONS.md`, this plan

## Step 1 — Foundation

- [x] Tauri 2 + React 19 + Vite + Tailwind v4 + `tauri-specta` (generated `src/bindings.ts`); pnpm, Biome, Vitest, Playwright; `cargo clippy -D warnings`, `cargo deny`
- [x] `LICENSE` (AGPL-3.0 text), `NOTICE`, `LICENSES/`, SPDX header on every file + a check script; no-API-key CI check (`API_KEY|apiKey|api_key` in `src/`, `src-tauri/`); GitHub Actions CI on windows-latest
- [x] Bundled Geist + Geist Mono; `src/ui/tokens.css` (every BUILD §12 token, light and dark, AA-validated via UI UX Pro Max and a contrast test), `glass.css`
- [x] Custom Windows title bar (Doop `windowFrame.ts` pattern; ~~snap layouts on maximize button~~ → deferred to step 3, D-059); Solid/Glass + light/dark/system switching; **Solid on first launch**; Mica/Acrylic via `window-vibrancy`; fallback probes (D-052)
- [x] Accent presets (Cobalt, Beryl, Iris, Jade, Graphite), custom OKLCH accent with auto-lightness to 4.5:1/3:1 and the "can't reach" message; chrome tone Neutral/Cool/Warm; settings persisted (SQLite app db)
- [x] Empty shell with all islands: title bar + tabs, top action row, left island (Pages/Layers/Assets/Code), tool rail, right inspector (Design/Prototype/Code), agent dock (docked/floating/bubble), zoom, minimap, Ctrl+\ collapse, resizable panels that remember width
- [x] Redesign after review (D-050, D-049): Hugeicons, real tabs, command palette, project switcher, welcome, responsive action row
- Notes: screenshots at 100/125/150% scaling start here, to catch blurry text early. Gates: tsc, Biome, Vitest 23, cargo test 9, clippy -D warnings, cargo deny, SPDX, no-keys, Playwright 17 (axe in all four combos). Screens in `docs/screens/01-foundation/`.

## Step 2 — Core document engine in Rust

- [x] SQLite schema (app db + per-project `beryl.db`), `<Name>.beryl/` folders
- [x] **yrs document model per D-003** (ARCHITECTURE §2): page docs + project doc, flat node map, fractional order, YText inline runs, cycle/orphan repair, origins
- [x] Stable 8-char ids, `idMap` on duplicate; deterministic serializer (D-004)
- [x] `apply_ops` engine (all ops in BUILD §7.4, all-or-nothing, `mutationId` idempotency, deltas only); html5ever fragment parse; lightningcss validation; Tailwind-class → inline compile; `<style>` inlining
- [x] Sanitizer with `dropped[]` (Synara's allow-list, D-010)
- [x] History: update log, compacted snapshots, `ops_log`, per-author UndoManagers, turn and comment checkpoints, restore-as-forward-transaction (D-006, D-007)
- [x] Change broadcast: DocPatch over a Tauri Channel per open view
- [x] Tests: unit + `proptest` property tests (random op sequences → serialize/parse round trip stable; undo∘do = id; **two replicas applying concurrent random ops converge, with no cycles and no orphans**); criterion benches for the §7 budgets
- Why now: retrofitting a CRDT later means rewriting history, undo and sync. Multiplayer in step 9 adds only transport and awareness.
- Notes: engine in `src-tauri/crates/core` (D-071). Atomic batches by simulate-then-write (D-072); turn and comment revert by checkpoint diff (D-073); cycle repair cuts the greatest id (D-074); whole-node DocPatch (D-075). 49 unit and integration tests plus 3 property tests (256 cases each in CI; 2,000 run locally). Budgets on a 5,000-layer page in release, enforced in CI: `apply_ops` ×20 p50 0.2 ms / p95 0.6 ms; `insert_html` 4 KB p50 1.9 ms / p95 3.4 ms; tree summary p50 1.1 ms; `get_html` of a section p50 1.1 ms. No UI change in this step, so no new screenshots; the step-1 screens still stand.

## Step 3 — Canvas and editing

- [x] Frames as sandboxed iframes + frame runtime (patch apply, hit-test, measure, inline text edit, picks); pan/zoom 2%–6400%; per-page canvas background with adaptive dot grid
- [x] Select, move, resize, marquee, nested selection (Enter / Shift+Enter), inline text editing, snapping, smart guides, rulers, Alt measurement
- [x] Layers panel (virtualized), inspector Design tab (scrubbable fields, token chips), pages panel
- [x] Render requests, hidden render window, measurement cache per (frame, rev); CapturePreview screenshots
- [x] **Spike (D-041):** `backdrop-filter: url(#svg)` in WebView2 with a generated displacement map; frame time for 8 layers; PrintToPdf of the same → record in DECISIONS
- [x] Perf: 60 fps pan/zoom with 5,000 layers; agent-stream simulation at 60 fps (D-088: pan p50 16.7 ms; stream p95 16.8 ms)

## Step 4 — Projects and tabs

- [x] Home screen (recent cards with thumbnails), project switcher (Ctrl+P, pinned, search), tabs across projects (Ctrl+1–9, middle-click, drag reorder), autosave state, version history with restore (D-089–D-093)
- [x] Running-agents count in the switcher and the tab activity dot (D-094; built with agent sessions in steps 6–9)

## Step 5 — MCP server and tool registry

- [x] rmcp Streamable HTTP, per-client tokens, Host/Origin checks (D-095–D-096)
- [x] stdio shim `beryl mcp --client <name>` (D-107)
- [x] per-session tokens: one in-memory token per turn, revoked when it ends (D-141)
- [x] Core tools: orientation, reading, writing (incl. `stream_html`), screenshots, `inspect_frame`, `query_nodes`, memory, presence, `find_tools`/`call_tool`, `canvas_guide` topics, the Verdict rule (D-097–D-101)
- [x] Every §7 tool (80+), `canvas_guide` topics (workflow, layout, type, color, components, mobile, review, materials), core-25 default + `find_tools`/`call_tool`, descriptions < 400 chars, the Verdict rule (D-184)
- [x] Bundled icons and logos: Lucide, Tabler, Phosphor (9,500+ icons) and Simple Icons (3,400+ logos), offline, as `search_icons` / `search_logos` (zlib indexes built by `scripts/build-icons.mjs`, warmed off the request path)
- [x] Keyless assets, remaining: Material Symbols (via Iconify); online Iconify, svgl, Openverse, Wikimedia (switchable via Settings -> Online asset search); Beryl's own curated backgrounds library (`list_backgrounds`); `vectorize_image` via `vtracer`; read-only `view_website` (ask first, `<untrusted_web_content>` boundary)
- [x] Bring-your-own assets through the agent (user request, 2026-12-07): `upload_font` / `import_asset(url)` let an agent that found a new open-source font or an image on the web add it to the project. The fetch asks first; fonts are accepted only with an embeddable licence (OFL, Apache, MIT…), stored in `assets/` with their licence, listed in the font picker under "Project", and sent to frames as bytes (D-084). Unlicensed or unknown fonts get the closest open swap instead. Images keep source and licence for attribution in exports. Agents design on the canvas with these assets like any other.
- [x] `inspect_frame`, `lint` (OpenPencil's 18 rules + presets), `fix_lint`, `analyze`, `query_nodes` (D-113)
- [x] Perf suite at the MCP boundary + 37 evals (`pnpm evals`), incl. material, backgrounds, asset import/vectorize, and font licence gate tasks; all budgets met in a dev build (D-114, D-128)
- [x] Eval harness syntax & task-registry check wired in CI (`.github/workflows/ci.yml`); full live-app eval run remains local (`pnpm evals`, needs WebView2) and review-layer tasks arrive in step 9
- [x] End-to-end check from Claude Code in a terminal (D-115)

### Feedback fixes (2026-12-07)

- [x] Ctrl+Z / redo cover agent work, newest first (D-102)
- [x] Copy, cut, paste of layers and frames; paste HTML from other apps (D-103)
- [x] Clicks pass through full-size wrappers; second click goes one level in (D-104)
- [x] Tab open/close motion and sliding highlight (D-105)
- [x] Roomier inspector; quieter action row and minimap (D-106)
- [x] A design-quality pass on what agents make: `direction`, `polish`, `motion`, `app` guide topics (D-108)
- [x] Quieter home screen and title bar, from the Monocode, Paper and Zeron taste studies (D-109)
- [x] App-control tools: pages, show page, selection, zoom, undo/redo, versions, duplicate frames (D-110)
- [x] One click reaches text inside layout-only wrappers (D-111); palette keycaps centred (D-112)
- [x] Settings rebuilt: serif section headings, live Agents (MCP server) and Projects (storage) sections; even tab thumbs; serif project titles (D-120, D-121)

## Step 6 — Agent harness (Direct mode)

- [x] Adapted Zeron harness patterns (D-012, MIT notice in `NOTICE`): detection, sign-in terminal launcher (`agent_sign_in`), process manager (`src-tauri/src/harness/manager.rs`: concurrency cap 4, FIFO wait queue, cancel, crash/exit monitor, Windows Job Objects in `job.rs`, per-session MCP bearer tokens)
- [x] Direct + ACP turn execution (`src-tauri/src/harness/adapters.rs`): Claude Code (`stream-json` + `--mcp-config`), Codex (`codex exec --json` + `-c mcp_servers.beryl.*`), OpenCode (`opencode run --format json` + `OPENCODE_CONFIG_CONTENT`), Pi (`--mode json` + Beryl MCP env), Grok Build, and Antigravity CLI (`agy acp` with `mcpServers` injection)
- [x] Wired live `AgentDock` composer (`src/agents/session.ts`, `src/shell/AgentDock.tsx`): sends `<beryl_context>` + grabbed `<beryl_element>` chips, streams assistant text, collapsible thoughts, clickable tool-call rows, Stop/Cancel, New chat, and one-click Sign-in terminal launcher (D-130)

## Step 7 — ACP mode

- [x] ACP client (hand-written JSON-RPC, D-134 supersedes D-011's crate), ACP Registry resolution for the Claude Code, Codex and Pi adapters (`src-tauri/src/harness/acp.rs`, installed on request into Beryl's data folder, pinned fallback), `mcpServers` injection (HTTP only if `mcpCapabilities.http`, else the stdio shim), `session/load` resume, cached-login auth only (D-135), fs and terminal: none
- [x] Permission cards (Allow once, Always for this chat, Deny; Beryl's own "always" for agents without one), access modes in ACP (`decide`, session modes) and in Direct mode (CLI flags, D-136); images in the composer (attach, paste, drop)
- [x] ACP is the default for all six: OpenCode, Antigravity and Grok natively; Claude Code, Codex and Pi once their adapter is installed. Live-verified: OpenCode (canvas edit through Beryl's tools), Antigravity (permission card, Always, image), Claude Code via `claude-agent-acp` 0.115.0
- [x] Fixes found live: turn events reached the dock in snake_case and were dropped (D-137); early events are held and replayed; no interactive sign-in from a turn; real tool names and plain-words tool summaries
- [x] Feedback (2026-12-07): access menu rows no longer overlap, each mode has its own icon (Synara's pattern); Glass text strengthens as transparency rises (D-138); the title bar highlight and the view motion also run between home and a tab (D-139). Screens: `docs/screens/07-acp/`

## Step 8 — Agent dock and context

- [x] Threads, composer (`@layer`, images, files, URLs, `/` commands, queued follow-ups), agent/mode/access/model/effort pickers, `set_status` lines, streamed messages, collapsible thoughts, tool-call rows that select touched layers, plans, turn cards (Undo turn, Restore to here), `<beryl_context>` injection, design mode (D, numbered picks with crops), dock slide and Connect AI toggle (D-140–D-147; e2e/dock.spec.ts; screens in docs/screens/08-dock/)

## Step 9 — Parallel work

- [x] Several agents per canvas with colours, cursors, claim outlines; ghost frames; activity feed; task board; background-tab agents; variants (N directions); roles (Designer, Critic, Systems, Copy, Layout). Also: agents-at-once setting (1–8, default 4), running counts in tabs and the switcher, chat search, pins and side chats (D-149). Live-verified in hidden background CDP mode with OpenCode (`Google / Gemini 3.5 Flash Lite`) and a second MCP client: cursors + `set_status`, Activity feed, ×2 parallel task-board variants + ghost frames + `claim_task`/`complete_task`, `claim_nodes` outline + cross-agent refusal, and `agentLimit = 1` queueing; plus `set_limit` unit test, task-board & verdict-gate evals, and Synara Design craft upgrades (D-151).
- [x] Multiplayer on the step-2 model: y-sync transport (`beryl-sync`), mDNS LAN rooms (`mdns-sd` + WebSocket), WebRTC (`str0m`) + self-hostable `beryl-relay` signalling, E2E XChaCha20-Poly1305 encryption with fragment-only `#key=` invite links & key-rotating revocation (D-060, D-152, D-153), Share popover (Host/Join, View/Comment/Edit roles, Save a copy toggle, LAN discovery), TitleBar peer avatars + Follow mode, canvas peer cursors/selections/per-frame editors, owner-labelled agents (`"Claude Code · Alice"`), and shared task-board peer filtering (D-154; `e2e/multiplayer.spec.ts`; live 2-instance LAN verified; screens in `docs/screens/09-multiplayer/`)

## Step 10 — Design system and taste

- [x] Tokens with modes, OKLCH picker with add-as-token, typography tokens, theme copy between projects (D-156)
- [x] Components: variants, properties, slots, states, working controls ("Try it live"), assets panel with drag to canvas, cross-project libraries with update diffs, code-backed metadata (live render in step 12) (D-158; e2e/components.spec.ts)
- [x] Design memory: pinned references, decisions, style guides, rule distiller (D-157; e2e/design-memory.spec.ts)
- [x] Project brief (Design Studio, D-145, D-157): `brief.md` in the project (goals, audience, assumptions, decisions, open questions), a Brief panel, `get_brief`/`update_brief`, a line of it in `<beryl_context>`
- [x] Screens (Design Studio, D-145, D-156): the design system declares widths (Phone 390, Tablet 834, Desktop 1440 by default); new frames pick one; frames record theirs
- [x] Taste boards: in-app measuring (pictures, video stills, websites in a hidden window, frames in the render window; Rust k-means palette), board pieces as real frames, values → token set, rules → context, `apply_taste`, `check_taste`, `DESIGN.md` export (D-159; live-verified on linear.app, example.com, pictures and frames)
- [x] Evals: extract three tastes, build a screen in each, check rule adherence (`evals/tasks.mjs`, passed live over MCP, D-159)

## Step 11 — Advanced editing

- [x] Flex/grid controls with on-canvas gap/padding handles, constraints, pen tool + SVG path editing, booleans, rich text, gradients/filters/blend modes, breakpoints, prototyping + simple animation, frame approval
- [x] **Materials** (ARCHITECTURE §6): Frosted, Liquid glass (SDF displacement maps in a Worker, SVG filter chain, dispersion, rim, frost, tint), Tinted, Grain; presets as tokens; auto-contrast layer; shader layers in Beryl's WebGL2 (D-030) with static fallbacks; **glass perf test: 8 visible glass layers, p95 ≤ 16.7 ms while dragging**
- [x] **From Design Studio (D-145):** Dials: `add_dials` binds a frame's values (CSS variables, styles) to a floating panel of sliders, colours, toggles and selects; Save writes them as one undoable step, Reset returns to the saved values, Remove keeps the tuned values; Ctrl+Shift+; hides the panel · States of a screen (default, empty, loading, error…) grouped under one frame with a switcher in its label, `add_state` · "Show at every screen": live mirrors of a frame at each declared width, side by side, not copies · `create_diagram` from Mermaid (flowchart, sequence, state, journey) to editable frames, text and connectors · Still frames: unselected frames hold animations, timers and media 1 s after they settle; selecting one plays it (idle CPU ≈ 0 on a canvas of animated frames)
- [x] **Review layer** (ARCHITECTURE §7): node/point/region/annotation anchors that survive edits; drawn annotations (pen, arrow, box, marker, callout); captured context; @agent and Ctrl+Enter scoped turns; per-comment checkpoints, before/after slider (< 100 ms open), Accept / Revert via scoped undo; batch send (sequential or fan-out with claims); status flow; review panel (J/K, Enter); `ask_user`; hand-off notes; per-turn change-review diff (side by side, slider, onion skin; grouped; per-change reject)

## Step 12 — Linked repo

- [x] Link a repo (per machine; agents may link, since reading is free); read components (React, Vue, Svelte; props, cva variants) and tokens (CSS, `@theme`, token JSON, Tailwind config) and bring tokens in (D-167)
- [x] Copy as code: HTML, JSX, JSX + Tailwind v4 (`get_code`, Code tab), longhands merged into shorthands (D-168, D-170)
- [x] Dev server with the user's consent (start, output, stop with its tree, ended with Beryl even when it is killed) and `preview_app` at device widths with console errors and sideways overflow (D-169, D-170). *Changed:* no rulers or human preview pane, because agents are the main users (user, 2026-12-08); the overflow report names what sticks out instead
- [x] Pull a section of the running app into an editable frame (computed styles, images as data, colours to tokens) (D-170)
- [x] Push to code with the user's consent (`push_to_code`, `write_repo_file`), with per-write undo that keeps files changed since. *Changed:* an exact journal instead of shadow-git checkpoints, since only Beryl's tools write; `.git` is never read or written (D-171)
- [x] Agent pass: `get_comment`, `resolve_comment`, `create_annotation`, `get_turn_diff`, `canvas_guide("repo")`, apply_ops errors that name the op (D-172). Live-verified over MCP against a fixture repo with a real dev server

## Step 13 — Import and export

- [x] **Figma**: vendored `open-pencil-fig` decoder (`src-tauri/crates/fig`, MIT; D-020, D-176); clipboard `(figmeta)`/`(figma)` parsing; mapper (`src-tauri/src/figma/map.rs`) with per-node `exact/approximated/rasterized/failed`; honest import report UI (`ImportReportDialog.tsx`, click → select) and missing-font swap dialog (`apply_font_swaps`); MCP `import_figma` (ask-first on paths) and `get_import_report`; `.pen` and `.sketch` readers (D-178); Rust Kiwi encoder (`encode.rs`) for Copy for Figma and `.fig` export (D-177; `e2e/figma.spec.ts`, `e2e/export.spec.ts`; live-verified in app and over MCP)
- [x] **Fidelity corpus** `evals/figma/`: 22 `.fig` cases (6 real OpenPencil MIT `.fig` files + 16 feature/stress cases) + 6 `.pen`/`.sketch` peer fixtures (`src-tauri/tests/figma_corpus.rs` + `evals/figma/run.mjs`, wired in CI, D-179): 95.70% exact nodes (2,580/2,696, 0 failed), 1,000-node frame imports in 312 ms (< 1.5 s), live MCP `.fig` round-trip pixel diff 0.158% (< 1%)
- [x] Share as one HTML file (Design Studio, D-145): a page or the whole project with frames, states and prototype links, openable offline in any browser (D-173)
- [x] Export: PPTX, Storybook stories, `.fig`, PNG/JPG/WebP/AVIF 1–3× and custom, vector + combined PDF (glass regions rasterized), SVG, JSX + Tailwind, semantic HTML (with glass `@supports` fallback); Export dialog, Copy for Figma, and `export` tool (D-173, D-177; e2e/export.spec.ts)
- [x] Import: HTML paste, website import (ask first), images and SVG, `.fig`/`.pen`/`.sketch` picker & drop, Figma clipboard paste (D-174, D-176–D-178; `e2e/import.spec.ts`, `e2e/figma.spec.ts`; live-verified in app and over MCP; light-glass contrast & narrow `Segmented` polish D-180)

## Step 14 — Connect AI and onboarding ✅

- [x] **Connect AI** (D-182): Settings › Connect AI, the command palette and the welcome set up Claude Code, Codex, OpenCode, Pi, Grok Build, Antigravity, Cursor, VS Code and Zed.
  - Each client gets its own token through the stdio bridge, and a live status dot.
  - Disconnect revokes the token and removes the entry.
  - Commented settings files are never rewritten, and every write keeps a backup.
  - Covered by `e2e/onboarding.spec.ts` and unit tests; verified live against a scratch home: Cursor turned green and Codex got its TOML.
- [x] **Onboarding** (D-182): a three-step welcome. It shows the look, then the detected agents with sign-in state, Sign in and the default choice, then connecting apps.
- [x] **`beryl` CLI** (D-183): `tree|find|query|lint|export`, offline on project folders and with `--app` against the running app, all with `--json`. Verified on a real project both ways.
- [x] **For outside agents** (D-183):
  - The agent skill: `plugin/skills/beryl/SKILL.md`.
  - `llms.txt`, also served by the app.
  - The MCP Registry manifest, `server.json`. Its package hash and the registry publish are done with the release in step 15, because they need the built bundle and the owner's GitHub login.

## Step 15 — Final polish and release

- [x] Full design pass with all skills in all four appearance combinations; performance tuning; checks at 100/125/150/200% scaling (D-184, D-185)
- [x] Tauri updater (signed, user-triggered, GitHub Releases feed), NSIS/MSI configuration, README in the family style, final `NOTICE`, the `beryl.mcpb` script that fills `server.json`'s hash, and `docs/RELEASE.md` (D-186)
- [x] Release 0.1.0 (2026-12-13): signed installers, `beryl.mcpb`, `latest.json` and `SHA256SUMS.txt` on the GitHub release; the repo is private for now. `README.md` in the family style, `docs/SETUP.md` for install and MCP setup, `CHANGELOG.md`.
- [ ] Publish to the MCP Registry (owner's GitHub login), when the repo goes public and the user asks.

## After step 15 — The Cape study (D-193 to D-199) ✅

- [x] Tabs move by dragging; a monochrome mark shows an agent at work (D-193); tabs open and close by their slot (D-199)
- [x] Tools at the bottom, with a setting; the minimap shows while the canvas moves; the floating dock minimizes (D-194)
- [x] Project folders on the home screen (D-195)
- [x] Design skills agents choose for themselves, the Bklit charts kit, anti-slop lint (D-196)
- [x] Shaders: nine presets, custom GLSL checked before it is written, stills in agent screenshots, exported pages that play them (D-197)
- [x] Full-screen canvas: a setting and a command; the panels float over a canvas that runs edge to edge (D-198)

## After step 15 — The design library (D-200) ✅

- [x] App-wide library store, GitHub zips and links pulled out of posts; `inspect_source` (skills, fonts, icons, tokens, components with demos, licences)
- [x] Installers behind their gates: skills without scripts, open-licence fonts, cleaned icon sets, zero-drop kits, tokens to a style, references; one question per install (Settings switch to skip it)
- [x] Every reader sees the library: `canvas_guide("lib/…")`, `pick_skills`, `search_icons`, design kits, tastes; library fonts copied into a project when used and listed in the font picker
- [x] `capture_component`: a live demo as canvas HTML in both themes, scored against the original on its drawn pixels
- [x] Settings › Library (paste to the agent, view, update, remove)
- [x] Built-in Bklit charts kit (eight charts, light and dark), captured from bklit.com
- [x] Verified live over MCP in the dev app (skills, Feather, League Spartan, all eight charts on the canvas)

## Risks watched

| Risk | Where handled |
|---|---|
| CRDT retrofit cost | D-003, step 2 convergence property tests |
| `backdrop-filter: url()` or PrintToPdf behaving differently in WebView2 | D-041 spike in step 3 |
| Figma format drift | Per-node fallback, schema-version detection, fixture CI |
| Agent CLIs changing flags | Startup `--version`/`--help` checks, Zeron compatibility states |
| 5,000-layer / streaming perf | Node patches (D-008), virtualized panels, perf suite from step 3 |
| Figma corpus availability | D-021: user input at step 13 |
