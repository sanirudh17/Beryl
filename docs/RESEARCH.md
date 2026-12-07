# Research: what Beryl takes from each reference

Clones live in `_refs/` (git-ignored), shallow, studied on 2026-12-06. Commits:

| Repo | Commit | Licence | Port policy |
|---|---|---|---|
| doop-design/doop | `3af0795` | AGPL-3.0 | Patterns + selected files (with headers kept) |
| zeronsh/zeron | `7447166` | MIT | Vendor + trim `crates/harness`, parts of `crates/proto` |
| Emanuele-web04/synara | `bd36bdd` | MIT | Patterns; tool contract wording |
| brijr/gui | `04c0514` | Apache-2.0 | Patterns (ACP client UX, MCP server security, checkpoints) |
| ibelick/skills | `aa3806d` | MIT | Port `extract-taste/measure.mjs` method to Rust + render window |
| Pallo-Studio/straye | `0fb5368` | AGPL-3.0 (never `ee/`) | Exporters, tool design, Yjs document model |
| open-pencil/open-pencil | `6fc1b61` | MIT (not `packages/cloud/`, Apache-2.0) | Vendor `open-pencil-fig` crate; port the TS encoder, lint rules, collab model |
| DeepanshuMishraa/sheet | `HEAD` (2026-12-08) | MIT | Patterns: multi-agent tool-result awareness notes, expanded OFL font set, frame presets & safe areas, Paper shaders (`Apache-2.0`), agent config setup |

Every file copied or ported is listed in `NOTICE` at the moment it lands, with its origin path and commit.

## Doop (the UI benchmark)

- **Element ids:** `server/elementIds.ts`, `shared/elementId.ts`. Ids stamped into source by offset so nothing else is re-serialized. Beryl keeps the *goal* (unchanged markup never churns) but reaches it differently: the yrs node tree is canonical and serialization is deterministic (DECISIONS D-004).
- **MCP surface:** `server/mcp.ts` (2,567 lines) registers 54 tools: `get_guide`, `list_canvases`, `get_canvas`, `create_frame`, `append_frame_html`, `edit_frame_html`, `set_frame_html`, `update_frame`, `get_frame_screenshot`, `inspect_frame`, `export_frame`, `export_layer`, `get_tokens`/`set_tokens`/`create_tokens`/`set_token_themes`, `list_guidelines`/`get_guidelines`/`set_guidelines`, `get_reference`, `save_decision`, `set_status`, `get_comments`/`reply_to_comment`/`resolve_comment`, `search_icons`/`search_logos`/`search_images`/`list_backgrounds`, `view_website`/`import_webpage`, `get_component_preview`, `get_prototype`/`set_prototype_start`, `list_frame_versions`/`restore_frame_version`, `set_frame_approval`, page tools. Taken: names and description style ("Everyone viewing sees it live", the compose check), the guide's one-line rules (`server/mcp.ts:118-124`: stream one section per call, screenshot after every significant edit, keep `data-*` ids, import before designing from a URL, real assets only). **Not ported:** `generate_image`, `search_inspiration` (One Page Love API key), Pexels photo proxy, all provider/billing code.
- **Streaming:** `append_frame_html` + heal-on-idle (`server/canvasWrites.ts` `settle-stream`, `close-stream`). Beryl's `stream_html` heals at element boundaries in Rust (html5ever on the accumulated tail).
- **Writes:** `server/canvasWrites.ts` single typed command entry `runCanvasWrite`, `ifUpdatedAt` conflict checks; `server/journal.ts` one transaction per operation with undo records. Mirrors Beryl's "one writer" and revision checks.
- **Desktop agents:** `desktop/src-tauri/src/acp.rs` (747 lines, blocking ACP client: `initialize` with no fs/terminal, `session/new` with run-scoped MCP + token sent on stdin, refusal of tools outside the canvas), `claude.rs` (1,868 lines: `--setting-sources ""`, private `--settings` file with `disableAllHooks`, outcome read from the closing `result` event's `is_error`). Read as references only; Zeron's harness is the base.
- **UI:** `src/styles.css` + `.context/DESIGN.md`: radii ladder tag 4 / row 7 / control 8 / pill 10 / card 12 / panel 14 (matches BUILD §12), no borders on controls (`--shadow-ring`), `--shadow-float` for islands, one ink primary per screen, Lucide at 1.15 stroke. `src/lib/windowFrame.ts`, `DesktopTabs.tsx`, `GhostFrames.tsx`, `FrameApproval.tsx`, `src/lib/frameBridge.ts`, `src/lib/frameRaster.ts` (live-document snapshot → inlined SVG → canvas raster; Beryl uses WebView2 CapturePreview instead, see ARCHITECTURE).
- **Multiplayer:** `shared/roomSchemas.ts`: zod-checked client messages, bounded ids (≤200 chars), presence keyed per client, follow by viewport. Doop uses a server WebSocket room, not a CRDT; Beryl takes the presence/follow/"who's editing" model only.
- **Design memory:** `server/distill.ts`, `server/memoryLog.ts`, `save_decision`, pinned references.

## Zeron (agent harnesses)

- `crates/harness/src/` per agent: `claude/` (`mod.rs` 2,838, `wire.rs`, `normalize.rs` 3,018, `mcp_config.rs`), `codex/` (`mod.rs` 3,515: `codex app-server` JSON-RPC, `elicitation.rs`), `opencode/` (`mod.rs` 5,584: `opencode serve` on a free port, SSE), `pi/` (`rpc.rs`, `mcp.rs` + `mcp.mjs` MCP bridge, `PROTOCOL.md`: Pi ≥ 0.85.1, JSONL not JSON-RPC, turns end at `agent_settled`), `acp/` (`mod.rs` 9,086, `normalize.rs`, `permission.rs`, `antigravity_paths.rs`, `antigravity_eligibility.rs`; Grok auth picks `cached_token`, tested at `acp/mod.rs:7814`).
- `acp_registry.rs` (registry resolution), `adapter_install.rs`, `executable.rs` (1,476: PATH + known install dirs), `shell_env.rs`, `windows_process.rs` (Job Objects so children die with Beryl), `approval.rs`, `jsonrpc.rs`.
- `crates/proto/src/agent.rs` (1,472): `HarnessId`, `AccessMode { Supervised, AutoAcceptEdits, Auto, FullAccess }`, `AgentEvent`, `ToolCall`, `TodoItem`, `HarnessCompatibilityStatus`, `McpServer`/`McpHttp`.
- **Trim list:** drop `cursor/`, `muse/`, `devin*`, `hermes_names.rs`, `ccpa_thoughts.rs` if Claude-ACP-specific beyond need (keep if `claude-acp` thoughts need it), `codex/realtime*`, voice deps (`zeron-voice-media`), `opencode/credentials.rs` paths that read API keys, every API-key code path (`grep -i api_key` hits in `lib.rs`, `install.rs`, `claude/normalize.rs`, `acp_registry.rs`, `process/owned.rs`).
- Zeron's ACP is hand-rolled JSON-RPC, not the `agent-client-protocol` crate (DECISIONS D-011).

## Synara (editing discipline)

- `apps/server/src/agentGateway/canvasLibraryTools.ts` (1,207): guide first; compact layer tree; edit by layer id; **one visual group per write: ~12 elements or 1,200 characters, firm** (line 166); ops `set_text`, `set_styles`, `set_frame_styles`, `set_attributes`, `insert_html`, `duplicate` (returns `idMap` + `textLayers`), `replace_html`, `move`, `delete`; batches all-or-nothing, refusal names `operations[i]`; `dropped` lists every removed tag/attr/CSS; `mutationId` for idempotent retries; `expectedRevision` optional; **"Verdict: <passes>; fixing <fails>"** required after a screenshot or the next write gets a notice (lines 131, 206, 300, 573-582).
- Static-only sanitizer rules (line 193-194): common tags kept, others mapped to neutral tags and reported; script/iframe/object/embed/template/meta/link removed with contents; handlers and foreign `src` removed.
- `canvasTurnContext.ts` (72): per-turn context injection. `canvasRenderRequests.ts` (164): server asks the open window to rasterize. `apps/desktop/src/windowMaterial.ts`: only enable translucency on proof the compositor blurs (Beryl: Win11 + transparency on + not battery saver + not high contrast).

## Gui (ACP client UX)

- `src/main/agent-protocol.ts:249` `mcpServersFor`: HTTP MCP only to agents advertising `mcpCapabilities.http`.
- `src/main/mcp-server.ts`: loopback `127.0.0.1:0`, per-session bearer tokens compared in constant time (`bearerMatches`, line 158), `allowedHosts` = `127.0.0.1:<port>` (DNS-rebinding guard), token revoked on session close.
- `src/main/checkpoints.ts`: shadow-repo snapshots before/after each turn (Beryl: yrs state checkpoints for canvas, shadow git for linked repos).
- Permission cards, design-mode numbered markers, device sizes and rulers readable by the agent, floating/docked/bubble chat.

## ibelick/skills

- `skills/extract-taste/SKILL.md` (216), `measure.mjs` (625: `site`, `image`, `grid`, `crop`, `pick`, `check`, `shot`), `canvas/`. Port: the `site` digest (fonts, type by use, ink, fills, lines, radii, shadows, gradients, spacing, transitions, used keyframes, root vars) runs as a script in Beryl's hidden render window; `image` palette with shares runs in Rust (`image` crate, k-means in OKLab); video via frame extraction at 10 fps (WebView2 `<video>` seeking, no ffmpeg dependency).
- `create-design-md`, `baseline-ui`, `improve-ui` for the DESIGN.md export and agent guide wording.

## Straye

- `PLAN.md`: perf targets (60 fps drag at 5,000 layers) and the **document model**: one Yjs doc per page; `nodes` = map id → `{type, parentId, index, name, styles, text?, svg?, locked, hidden}`; `styles` a camelCase CSS map; tokens map with light/dark; breakpoints as override maps. This is the shape Beryl's yrs model follows (D-003).
- `packages/doc/src/`: `export.ts`, `component-code.ts`, `css.ts`, `fills.ts`, `boolean.ts`, `breakpoints.ts`, `contrast.ts`, `audit.ts`, `animation-code.ts` (exporters and analyzers to port).
- `src/lib/server/mcp/tool-definitions.ts`: 46 tools here (61 per BUILD across files), incl. `get_tree_summary`, `write_html`, `update_styles`, `batch`, `finish_working_on_nodes`.

## OpenPencil

- **`packages/fig/crate/` is already Rust**: crate `open-pencil-fig` 0.3.0 (MIT, on crates.io): archive, Kiwi decoder (`kiwi.rs`, `kiwi/de.rs`), record index, instance expansion (`expand.rs`, `loops/`), properties (`properties/geometry.rs`, `styles.rs`, `references.rs`), generated `model.rs` (50k lines, from `packages/fig/model-gen`). Deps: `miniz_oxide`, `rawzip`, `zrip-*` (zstd, no unsafe). → Beryl's decoder is this crate, vendored (D-020).
- **Encoder is TypeScript only**: `packages/fig/src/node-change/export/` (`node.ts` 1,191, `context.ts`, `override-claims.ts`), `node-change/serialize.ts`, `record-patch/`, `packages/kiwi/src/schema-runtime/` (`bb.ts`, `parser.ts`, `interpreter.ts`), `packages/core/src/io/formats/fig/export/` (`compress.ts`, `write.ts`). → ported to Rust as `crates/fig-write`.
- **Clipboard:** `packages/core/src/clipboard/fig-import.ts`, tests `packages/core/tests/clipboard/figma/html.test.ts` (the `(figmeta)` / `(figma)` HTML comment payloads).
- **Fixtures:** `tests/fixtures/{circle-text,gold-preview,material3,nuxtui,slots,variable-override-precedence}.fig`, `public/demo.fig`.
- `packages/pen/`, `packages/sketch/` readers; `packages/core/src/lint/rules/` (18 rules: color-contrast, consistent-radius, consistent-spacing, effect-style-required, min-text-size, no-deeply-nested, no-default-names, no-detached-instances, no-empty-frames, no-groups, no-hardcoded-colors, no-hidden-layers, no-mixed-styles, pixel-perfect, prefer-auto-layout, text-style-required, touch-target-size).
- `packages/collab/` (Yjs + y-protocols): `room/{session,transport,protocol,connection}.ts`, `graph-sync.ts`, `shared-tree/sync.ts`, `tree/layer-tree.ts`. Beryl speaks the same y-sync protocol from Rust (`yrs::sync`).
- **Not ported:** `packages/cloud/`, BYOK provider code, telemetry.

## Taste studies (`_refs/taste/`)

`paper/`, `doop/`, `zeron/` canvases built with the extract-taste skill; `measure.mjs check` passes on all three. Summary in `docs/TASTE.md`.

## External facts checked

- `@paper-design/shaders` is **Apache-2.0** (npm, v0.0.84): compatible with AGPL-3.0 (D-030).
- crates.io latest: yrs 0.28, rmcp 3.12, agent-client-protocol 5.6, tauri-specta 2.0-rc, lightningcss 1.0-alpha.72, html5ever 0.40, rusqlite 0.43, window-vibrancy 0.8, webview2-com 0.39, vtracer 1.0, notify 9, mdns-sd 0.22, str0m 0.26. Tauri's newest is 3.0-alpha; Beryl stays on Tauri 2 stable (D-002).
