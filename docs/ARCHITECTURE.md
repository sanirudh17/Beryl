# Beryl architecture

Status: steps 1–9 built (shell, document engine in `src-tauri/crates/core`, canvas & editing, projects & tabs, MCP server + assets + design kits + live mirror, Direct agent harness & live AgentDock, ACP mode with registry adapters, permission cards and access modes, the agent dock with threads, queued follow-ups, plans, turn cards and design-mode picks; several agents on one canvas with cursors, claims, ghost frames, the activity feed, the task board, roles and variants; E2E-encrypted multiplayer in `src-tauri/crates/sync` and `src-tauri/crates/relay` with LAN mDNS + WebSocket, WebRTC via `str0m`, invite links (`#key=…&ep=…&grant=…`) whose View/Comment/Edit role comes from a host-minted grant, key-rotating revocation with a short grace window, Sharing UI, peer avatars + Follow mode, owner-labelled agents, and shared task-board filtering). Kept current at the end of every step. Decisions referenced as D-nnn live in `DECISIONS.md`.

## 1. Shape of the system

```
┌──────────────────────────── Tauri 2 process (Rust) ─────────────────────────────┐
│  core/doc      yrs Doc per page  ← the only document state anywhere             │
│  core/ops      apply_ops: html5ever parse → validate (lightningcss) → yrs txn    │
│  core/sanitize allow-list → `dropped[]`                                          │
│  core/history  update log + per-author UndoManagers + turn/comment checkpoints   │
│  core/store    SQLite (WAL) per project: updates, snapshots, meta, threads…     │
│  agents/       vendored Zeron harness (6 agents) + ACP client + manager          │
│  mcp/          rmcp Streamable HTTP 127.0.0.1:<rand> + stdio shim                │
│  render/       render requests → webview; CapturePreview; PrintToPdf             │
│  sync/         y-sync over mDNS LAN / WebRTC (str0m) + beryl-relay signalling    │
│  window/       title bar, Mica/Acrylic, appearance probes                        │
└───────────────┬─────────────────────────────────────────────────────────────────┘
                │ tauri-specta commands (typed)  +  Channel<DocPatch> per open view
┌───────────────▼──────────── WebView2 (React 19) ─────────────────────────────────┐
│  shell / panels / dock (React)        canvas: pan/zoom world, overlays           │
│  frames: sandboxed <iframe srcdoc> (allow-scripts only) + frame-runtime script   │
│  → applies DocPatch to the live DOM, measures, hit-tests, edits text inline      │
└──────────────────────────────────────────────────────────────────────────────────┘
  + one hidden render window (same code) for background tabs, taste measuring, export
```

**Engine.** `beryl-core` (D-071): `model` (node fields in yrs), `page` (Doc, index, revisions, undo), `sanitize` + `tailwind` + `css` (input path), `html` (projection), `ops` (simulate-then-write batches, D-072), `history` (diff, restore, revert, repair), `store` (`beryl.db`), `project` (folders, project doc, claims, checkpoints, DocPatch), `appdb` (recent projects and the home screen's folders, D-195). The app crate exposes them as typed commands in `src-tauri/src/documents.rs`.

**One writer.** The webview never mutates the document. A user gesture becomes an op (`set_styles`, `move`…), is sent to Rust, applied as a yrs transaction with an origin, logged, and the resulting **DocPatch** (node-level: insert/remove/move/set-attr/set-style/set-text) is broadcast to every view over a Tauri Channel. While a drag is in progress the view shows a *local preview* (transient inline style in the iframe) and commits once on release; previews never enter the document.

## 2. Document model (yrs) — designed now so multiplayer needs no rewrite

### 2.1 Granularity

- **One `yrs::Doc` per page** (Straye's model). A page holds its frames, and frames are top-level nodes. Doc-per-page keeps sync and load units small, and lets agents in different pages never contend.
- **One `project` Doc** for project-wide shared state: tokens (with modes), components, tastes, guidelines and decisions, comments and annotations, tasks, page list, prototype links. These must sync in multiplayer too.
- Agent threads, settings, recent projects, the history index and caches are **not** CRDT. They are local SQLite only, because they are per-machine.

### 2.2 Page doc layout

```
root "nodes": YMap<NodeId, YMap>          flat, keyed by the 8-char data-b-id
  node YMap {
    kind:   "frame" | "el" | "text" | "svg" | "instance"
    tag:    "div" | "section" | … (frames: "frame")
    parent: NodeId | null                 (null only for frames)
    order:  String                        fractional index (base-62, jittered by client id)
    name:   String?                       semantic layer name
    role:   String?                       topbar | nav | list | card …
    attrs:  YMap<String, String>          sanitized attributes (no style, no data-b-id)
    style:  YMap<String, String>          one entry per CSS longhand-or-shorthand as written, kebab-case
    text:   YText                         only kind=text: inline rich text (see 2.4)
    svg:    String                        only kind=svg: sanitized SVG subtree, atomic
    flags:  YMap { hidden, locked }
    frame:  YMap { x, y, w, h, bg, clip } only kind=frame
    inst:   YMap { component, variant, overrides: YMap } only kind=instance
    mat:    YMap                          material (glass etc.), see §6
  }
root "meta": YMap { pageName, background, guides… }
```

Why a flat map with `parent` + `order` rather than `XmlFragment`:
- **Moves keep identity.** yrs has no move for XML or array elements; move = delete + insert loses concurrent edits to the moved subtree. Here a move or reparent is two LWW field writes, and concurrent style edits survive.
- **Ids are the keys.** `data-b-id` = map key, so every tool addresses nodes in O(1) and the id survives everything.
- **Cheap diffs.** Turn review, per-comment revert and the change-review grouping compare node maps field by field.

**Cycle repair.** Concurrent reparents can create a cycle (A under B, B under A). After every remote transaction, `history::repair` walks the page. In a cycle, the node with the greatest id is cut out and put back under its frame: yrs does not expose a field's clock, so this is the deterministic rule (D-074). Each node stores its frame as `root` for this, and keeps its order key. The repair is a `system:repair` transaction. Orphans (parent deleted concurrently) are re-parented to their frame root and surfaced in the activity feed.

**Order.** Fractional indices (`a0`, `a0V`, …) with a client-id jitter suffix, so concurrent inserts at the same spot never tie. Siblings are sorted by `(order, id)`.

### 2.3 HTML is a projection

- `write_html` / `insert_html` / `stream_html`: html5ever parses the fragment, the sanitizer cleans it (`dropped[]`), Tailwind classes compile to inline styles, `<style>` rules inline into elements, and lightningcss validates each declaration. Nodes are created with fresh ids and an incoming `data-b-id` is kept if it is unknown. The result is one yrs transaction.
- **Serialization is deterministic** (attribute order fixed, style order = insertion order within the YMap's stable iteration we maintain via an `order` list in the style map, numbers normalized). Unchanged nodes therefore serialize to identical bytes, which meets Doop's "never rewrite unchanged markup" by construction (D-004).
- The webview receives patches, not HTML. `get_html` and exports serialize on demand.

### 2.4 Text

- Inline content of a text-bearing element is one `YText` with formatting attributes: `b`, `i`, `u`, `s`, `code`, `href`, `span` (its value is the run's style string, D-076), and embeds for `<br>` and inline icons. This gives character-level merging for concurrent typing.
- Block structure (`p`, `h1`, `li`) stays as nodes. Only the inline runs live in YText.

### 2.5 Revisions and concurrency for agents

- Each frame has a **revision**: a local u64, bumped by any transaction touching its subtree (tracked by the observer). It is not stored in the CRDT; peers compute their own. Agents get `{rev}` with every read and send it with writes. A stale write returns `conflict` plus the fresh subtree summary, except where the op is commutative (style set on a node nobody else touched since `rev`), which applies (Synara's "lands on latest, keeps what it doesn't touch").
- `claim_nodes(ids, ttl)` writes claims into an awareness-like **claims** map in the project doc (`{nodeId: {owner, agent, until}}`). Writes into a subtree claimed by someone else are refused. User edits ignore claims and win, and the agent is told on its next call.

### 2.6 Persistence (`beryl.db`)

```
doc_updates(page_id, seq, update BLOB, origin TEXT, author TEXT, turn_id, comment_id, ts)
doc_snapshots(page_id, upto_seq, state BLOB, ts)         compacted every N=500 updates / on close
ops_log(seq, page_id, author, turn_id, kind, summary JSON, ts)   human-readable index for the activity feed
checkpoints(id, kind: turn|comment|manual|version, page_id, state_vector BLOB, upto_seq, ts, label)
threads(id, title, updated, data JSON)                   the dock's chats in this project (D-140)
```

Load = latest snapshot + replay of the updates after it. Write path = append the update in the same SQLite transaction as `ops_log`; WAL, `synchronous=NORMAL`, batched commits every 16 ms while streaming.

### 2.7 History, undo, checkpoints

- **Origins.** Every transaction carries an origin string: `user:<peer>`, `agent:<session>`, `agent:<session>/turn:<t>`, `agent:<session>/turn:<t>/comment:<c>`, `system:<reason>`, or `remote:<peer>`.
- **Undo per author.** One `yrs::undo::UndoManager` per local author, tracking only that author's origins (prefix match). Ctrl+Z undoes *your* last change, not an agent's. Capture timeout is 0 for agents (each op batch is a step) and 500 ms for typing.
- **Undo turn / revert comment.** Diff the turn's before and after checkpoints field by field, and put back only the fields that still hold what the turn wrote. Later edits by anyone are kept, and this works across restarts (D-073).
- **Restore to here / version restore.** Load the snapshot at the checkpoint, diff node maps against now, and apply the inverse as a **new forward transaction** (`system:restore`). History is never rewritten, so collaborators converge and the restore itself is undoable.
- Snapshots before and after each agent turn are stored as `checkpoints` rows (state vector + `upto_seq`). GC stays on: snapshots are reconstructed from update replay rather than yrs's `Snapshot` (which needs GC off and grows forever).

### 2.8 Multiplayer readiness (built in step 9, needs nothing new in the doc)

- The sync transport sends yrs v1 updates using the y-sync protocol (`yrs::sync`: SyncStep1/2, Update, Awareness), the same wire format as OpenPencil's `y-protocols`.
- Awareness carries cursors, selections, viewport (for follow mode) and agent status. Claims live in the doc (they must persist and be respected by everyone's agents).
- Each peer's agents write with origins tagged with the owner peer id, so owner labels ("Claude · Anirudh") fall out of the origin.
- Permissions: view / comment / edit are enforced by the **host** dropping updates from comment-only peers that touch `nodes` (comments live in the project doc's `comments` map). Guests' clients refuse locally as well.

### 2.9 Design system, memory, components and tastes (step 10, D-156–D-159)

- **Project-doc maps** hold JSON entries: `tokens`, `screens`, `components`, `libraries`, `tastes`, and design memory (`brief`, `pins`, `decisions`, `guidelines`, `rules`). `design-changed` tells the editor which map moved. `brief.md` beside the project mirrors the brief.
- **Tokens** become CSS custom properties with light and dark values (`design_css`), sent to every frame and the render window, together with component state CSS.
- **Components** (`core/components.rs`): a main is a layer linked `component=<id>`; instances are materialized copies (`instance=`, `src=` links) that `follow_components` re-syncs after every local write (origin `system:components`), keeping per-field overrides (`ov=`). Variants and properties are deltas on the main's layers; states are CSS. Libraries publish `library.json` beside the project; subscribers keep fingerprints to offer updates.
- **Tastes** (`core/taste.rs`, `src/taste.rs`): measuring happens in the app: pictures and video stills are decoded in the editor and sent as small RGBA buffers (k-means palette in Rust); sites open in a hidden `measure` window that no capability names (digest script + capture); frames load into the render window. A draft turns into 4–12 role values (a `taste-<slug>` token group) and 3–6 numeric rules; the board is real frames on a "Taste · Name" page. The active taste (or a frame's `taste` link) reaches agents as ~15 context lines; `check_taste` measures a frame against it; `export_design_md` writes DESIGN.md.

## 3. Ops engine (`core/ops`)

`apply_ops(frameId, rev?, ops[], mutationId)` runs as one transaction, all or nothing, and the error names `ops[i]`. Ops: `set_styles`, `set_text`, `set_attributes`, `insert_html`, `replace_html`, `move`, `reparent`, `duplicate` (returns `idMap` incl. text layers), `delete`, `rename`, `apply_token`, `set_material`. It returns deltas only: `{rev, changed[], created[], idMap, dropped[], warnings[], conflicts[]}`. `mutationId` is remembered for 10 minutes so a retried request is idempotent.

Budgets (§7 of BUILD): ≤20 ops or a 4 KB write in p50 < 30 ms / p95 < 100 ms including sanitize and commit. Achieved by: no full-frame reserialization, html5ever only on the inserted fragment, lightningcss per declaration with a parse cache, SQLite append in WAL batched to the next 16 ms tick (the call returns after the in-memory commit; durability barrier on turn end).

## 4. Rendering, measurement, screenshots

- Frames are `<iframe sandbox="allow-scripts" srcdoc>`, with a unique origin. The **frame runtime** (injected script) receives DocPatches over `postMessage` and applies them to its DOM (keyed by `data-b-id`). It also reports measurements, hit tests, text-edit results and picks back.
- **Measurement cache**: Rust asks a view (or the hidden render window) for boxes of ids at a revision and caches `(frameId, rev) → boxes`. `get_tree_summary` reads sizes from it and never blocks on layout if a fresh entry exists.
- **Screenshots**: WebView2 `CapturePreview` of the render window positioned at the frame or node (WebP via the `image` crate, ≤1280 px long edge). A node shot crops the frame shot with the cached box.
- **Render requests (built, D-085)**: `render_html(html, w, h, scale)` → PNG via the hidden `render` window (`public/render.html`, sandboxed iframe, no scripts, no capability). `canvas/render.ts::frameDocument` builds the static document (engine HTML + base CSS + library fonts as data: URLs).
- **Fonts (D-084)**: `canvas/fonts.ts` lists the bundled OFL library; FrameView posts face bytes to each frame (`{t:'fonts'}`) and the runtime adds them with `FontFace`.
- **Preview backend (D-082)**: `doc/preview.ts` is a copy-on-write in-memory engine for the browser preview and Playwright.
- **PDF**: `PrintToPdf` per frame at the frame's page size, joined into one combined PDF (`lopdf`). Glass fallback is in §6.

## 5. Agents and MCP

- **MCP server**: `rmcp` Streamable HTTP on `127.0.0.1:<random>`; bearer tokens per ACP/Direct session and per external client. Constant-time compare, Host/Origin allow-list (Gui's pattern). Each token maps to `{project, canvas, thread, agent, colour, owner}`. The stdio shim (`beryl mcp --token`) bridges for clients without HTTP.
- **Built so far (step 5)**: `src-tauri/src/mcp/` — `mod.rs` (server, tokens, focus, ask-first questions), `tools.rs` (registry and handlers), `guide.rs`, `frame.rs` (frame documents and render-window reads), `stream.rs`, `lint.rs` (lint, fix_lint and analyze scripts run in the render window), `icons.rs` (bundled icon and logo indexes from `src-tauri/assets/icons/`, built by `scripts/build-icons.mjs`). App-control tools (pages, view, history, versions) reach the webview as `app-command` events handled by `runAppCommand` in the bridge. `evals/run.mjs` runs `evals/tasks.mjs` against a running app and checks the speed budgets. Chrome type: Instrument Sans (`--font-sans`) and Hedvig Letters Serif (`--font-display`), bundled in `src/ui/fonts/`. Sliding highlights share `useThumb` in `src/ui/kit.tsx`. The webview side is `src/agents/bridge.tsx` (focus reports, render assets, the ask dialog, status lines). `evals/mcp-client.mjs` is a minimal client for checks and evals.
- **Tool registry**: one Rust registry shared by ACP, Direct and external MCP. About 25 core tools are listed by default, and the rest are reached through `find_tools` / `call_tool`. Descriptions stay under 400 chars; rules live in `canvas_guide(topic)`.
- **Comments for outside agents** (D-245): `src-tauri/src/review.rs` wakes `wait_for_comments`; `core/review.rs` decides who may claim. `src/review/target.tsx` is the picker.
- **Drafts** (D-247): `core/drafts.rs` holds the copy, the comparison and the merge; `src-tauri/src/drafts.rs` the user's commands; `src/drafts/` the bar and the compare dialog.
- **References** (D-248): `src-tauri/src/mcp/references.rs` (sources, the labelled sheet, the board).
- **Harness**: vendored Zeron `crates/harness` trimmed to claude, codex, opencode, pi (+ MCP bridge), acp (grok, antigravity, plus the registry adapters for claude-acp, codex-acp, pi-acp). The ACP client is a hand-written JSON-RPC loop in `harness/manager.rs` (D-134); `harness/acp.rs` resolves which command speaks ACP (native, or a registry adapter installed into Beryl's data folder) and settles permission requests per access mode (D-136). All events are normalized to one `AgentTurnEvent` stream, camelCase on the wire (D-137).
- **Agent dock** (`src/agents/session.ts`, `src/shell/AgentDock.tsx`, `src/shell/DockParts.tsx`): chats are threads per project, held in a zustand store keyed by thread id. Each thread keeps its own messages, running turn, queue, access mode, "always" list and per-agent resume ids, so a chat in the background keeps streaming; harness events are routed to whichever thread owns the turn. Idle threads leave memory (at most six), and every thread is saved, debounced, to the project's `threads` table and reloaded on demand. A turn is bracketed by two `kind = turn` checkpoints (`checkpoint_turn`); their diff becomes the turn card, whose Undo turn and Restore to here call `checkpoint_revert` / `checkpoint_restore` (D-140). Each message carries `<beryl_context>` (project, page, frames, selection with sizes, mentions, visible area, the design-system hint and the Beryl rules line), design-mode picks (`Pick N` blocks with HTML; crops go as images), attached text files and links. `/` commands expand in `src/agents/commands.ts` (D-143). Each turn gets an in-memory MCP session token, revoked when the turn ends (D-141).
- **Parallel work** (D-149): every MCP tool call emits `agent-activity` (client, project, page, tool, touched ids; `src-tauri/src/mcp/tools.rs`), which `src/agents/presence.ts` turns into per-agent identities and colours, cursor positions and activity-feed lines; `src/canvas/PresenceLayer.tsx` draws cursors, claim outlines and ghost frames in screen space. Tasks live in the project doc's `tasks` map (one JSON value per card, `crates/core/src/tasks.rs`), so rooms share them; `src-tauri/src/board.rs` exposes them as commands and sends `board-changed`. Agents use `list_tasks`, `claim_task` and `complete_task`. `src/agents/taskRunner.ts` hands queued cards to agents as background chats while slots are free under the agent limit (`settings.agentLimit`, applied to the harness semaphore by `AgentManager::set_limit`), places each card's ghost (`task_place`), assigns it to the turn's client (`task_assign`) and settles it when the turn ends (`task_settle`). Roles are a per-chat brief added to the prompt.
- **Process manager**: concurrency cap (default 4), queue, cancel and restart, crash monitor, Windows Job Objects so agents die with Beryl.

## 6. Materials and liquid glass

**Pipeline (per glass layer, inside the frame document):**

1. **Displacement map.** Generated from the layer's shape: a signed distance field for a rounded rect, superellipse, pill or circle, or an arbitrary path rasterized to SDF. It applies a refraction profile: the surface height `h(d)` across the bezel is a convex squircle `h = (1-(1-d/b)^4)^(1/4)·t`. Its derivative gives the normal, and Snell's law (n≈1.5) gives the lateral displacement magnitude. Direction is along the SDF gradient, so the centre stays clear (d > bezel ⇒ 0). The result is encoded into R (x) and G (y) around 128 as a PNG data URL, generated in a Worker with `OffscreenCanvas`.
2. **SVG filter** `#bg-<id>` in the frame's own `<svg><defs>`: `feImage(map)` → `feDisplacementMap(in=SourceGraphic, scale=strength)`. For dispersion, three displacement passes at scale·(1±δ) are separated by `feColorMatrix` and recombined with `feBlend screen`. Then `feGaussianBlur` (frost), `feImage(rimMap)` + `feComposite` for the specular rim (a lighting map from the angle and intensity controls), and `feFlood` + `feComposite` for the tint. Inner glow and shadow are ordinary `box-shadow` on the element.
3. **Applied** as `backdrop-filter: url(#bg-<id>) blur(f) saturate(s)` (Chromium/WebView2 supports SVG filter references in `backdrop-filter`; verified in the step-3 spike, D-041).

**Caching and the 60 fps budget (≤ 8 visible glass layers):**
- Maps are cached by `(shape, w, h, radius, bezel, thickness, profile)` quantized to 2 device px, in an LRU (64 entries) per frame runtime and shared across identical layers.
- Filters are regenerated only when size or settings change. A pan or zoom of the canvas does not change the frame document, so nothing regenerates.
- **Interaction mode** while the user drags or resizes a glass layer (or a layer under one): (a) reuse the last map stretched via `feImage preserveAspectRatio="none"`; (b) drop dispersion from 3 passes to 1; (c) cap blur at 8 px. Full quality comes back after 150 ms idle.
- Glass layers outside the viewport get `backdrop-filter: none` (IntersectionObserver), so only visible layers cost GPU.
- **Budget test** (Playwright + WebView2 tracing): drag a glass layer over a busy design with 8 visible glass layers; p95 frame time ≤ 16.7 ms on the reference laptop profile. A CI fail blocks step 11.

**Presets as tokens.** `glass.clear|regular|frosted|tinted|dark` are project tokens (a material token type), so projects stay consistent.

**Legibility.** Optional auto-contrast layer: the frame runtime samples the backdrop luminance behind the text box (from the latest capture, cached per rev), then adds a scrim of computed alpha or flips ink so the text keeps ≥ 4.5:1.

**Export.** PNG/JPG/WebP/AVIF are captured as shown. PDF: if the PrintToPdf probe (step 3 spike) shows the filter is not printed, glass regions are rasterized at 2× via CapturePreview and placed as images over the vector page; everything else stays vector. Code: emit the SVG filter + CSS, with `@supports not (backdrop-filter: url(#x))` falling back to `backdrop-filter: blur() saturate()`, and the export dialog says so.

## 7. Review layer

**Data (project doc, so it syncs):**

```
comments: YMap<CommentId, YMap {
  anchor: { kind: node|point|region|annotation, pageId, frameId, nodeId?, x?, y?, w?, h?, annotationId? },
  context: { path, cropAsset, styleSummary, text, frameRev },   captured at creation
  status: open|queued|working|needs_review|resolved|reopened,
  author, assignee? (agent session), thread: YArray<Reply>, handoff: bool,
  change: { turnId, origin, before: checkpointId, after: checkpointId } }
}
annotations: YMap<AnnotationId, YMap { kind: pen|arrow|box|marker|callout, pageId, points/geometry (page coords), anchorNodes[], text? }>
```

- **Anchors survive edits** because they hold `data-b-id`s. A deleted node leaves the comment marked "element removed", with the crop saved at creation. Point anchors are frame-relative.
- **Annotation layer** is an overlay above frames, outside the frame documents, so it never exports unless asked. The elements an annotation covers are computed from the measurement cache when it is drawn.
- **Scoped turns.** `@agent` or Ctrl+Enter starts a turn whose context is the anchor, crop, styles, the covered nodes and the thread. The turn's transactions use origin `agent:<s>/turn:<t>/comment:<c>` and the agent claims the anchor subtree.
- **Per-comment before/after.** A checkpoint is taken when the comment's turn starts and when it ends. The before/after images are rendered by the hidden window when the turn ends, so opening the thread is just two cached images plus a slider (budget < 100 ms).
- **Accept** marks the comment resolved and drops the claim. **Revert** runs a scoped UndoManager over `…/comment:<c>`, which reverts exactly that comment's changes even if other comments' turns ran later.
- **Batch send.** One agent sequentially, or N agents in parallel, each claiming its anchor's subtree.
- **Change review per turn.** Diff the before/after checkpoints into changes grouped as text / layout / colour / added / removed (by which style keys changed). Rejecting one change writes the inverse of that node-field delta as a new `system:reject` transaction.

**As built (D-166).** The shape above was simplified in step 11. One `comments` project map holds JSON entries (`review::Comment`), and a drawing is part of its comment (`drawing: { tool, points, text }`), not a separate `annotations` map. Anchors are in frame coordinates, and the crop is a JPEG data URL. Revert uses the turn's checkpoints (`checkpoint_revert`, D-148) instead of an origin-scoped UndoManager, and per-change reject uses `revert_some`, which puts back only the chosen layers from the before snapshot. The agent tools are `list_comments`, `reply_comment`, `add_comment` and `ask_user`.

## 7a. Linked repo (step 12, D-167–D-172)

- **Link:** per machine, in app.db (`repo_links`): path, dev command, dev URL, and two consents, `allowDev` (run the dev server) and `allowWrite` (let agents change code). Linking another folder clears both.
- **Scan** (`beryl_core::repo`, Rust, cached 20 s in the app): package facts, tokens (CSS custom properties with light and dark scopes, token JSON, Tailwind config) and components (React, Vue, Svelte, props from types, cva variants). Tokens import into the design system under the code's names, group `repo`.
- **Code** (`beryl_core::codegen`): a layer's serialized HTML, cleaned, as HTML, JSX or JSX + Tailwind (mapping ported from Straye). One generator for `get_code`, the Code tab and `push_to_code`.
- **Dev server** (`src-tauri/src/devserver.rs`): spawned through the shell in the repo, in a kill-on-close Job Object, with a 300-line output ring and the printed URL detected. Stopped with its tree on request and when Beryl quits.
- **Preview and pull:** one hidden window (`beryl-preview`) pinned to the app's origin, with an init script that collects console errors. `preview_app` captures it at each width. `pull_section_from_app` runs `pull.js`, which inlines computed styles that differ from defaults (taken from a clean iframe), copies images as PNG data, and maps exact token colours to `var(--…)`; the result goes through the normal sanitizer into a new frame.
- **Writes** (`src-tauri/src/repo.rs`): only Beryl's tools write. Each write is journaled in app.db (`repo_changes`: before content, hash after, who). Undo restores or deletes a file only if it still holds what Beryl wrote. Paths are checked through the nearest existing folder, and `.git`, dependencies, build output, lockfiles and `.env*` are refused.

## 7b. Export and import (step 13, D-173, D-174)

- `src-tauri/src/export/`: `mod.rs` (formats, the `export_frames`/`export_preview`/`export_reveal` commands, pictures, PDF through a hidden print window and `Page.printToPDF`, HTML and code files), `scene.js` (the walker, run in the render window), `share.rs` (the one-file player), `pptx_impl.rs` (OOXML with `zip`), `storybook.rs` (CSF3).
- `crates/core/src/scene.rs`: the scene types, the raster report and `to_svg`. The MCP `export` tool and the Export dialog (`src/shell/ExportDialog.tsx`) both build an `ExportRequest`.
- `src-tauri/src/import.rs` & `src/canvas/importing.ts`: picture/SVG import (`import_images`, `import_image_data` → `beryl-asset:` or sanitized inline SVG) and web page import (`read_webpage` / `import_webpage` via `devserver::pull`, `WebImportDialog.tsx`, and the ask-first MCP `import_webpage` tool).
- `src-tauri/src/backdrop.rs` (D-175): Windows subclass answering `WM_NCACTIVATE` as active while visible and not minimized so Mica/Acrylic glass stays frosted when unfocused.

## 8. Figma, `.pen`, and `.sketch` import / export (step 13, D-176–D-179)

- **Decoder:** vendored `open-pencil-fig` (Rust, MIT) in `src-tauri/crates/fig`, extended with `container::read_archive_images` and `Document::blobs`. Clipboard HTML (`(figmeta)` + `(figma)`) is parsed in `src-tauri/src/figma/map.rs` and fed into the same `Document::open` pipeline.
- **Mapper & peer readers:** `src-tauri/src/figma/map.rs` (`.fig` / Figma clipboard → frames, tokens, styles, auto-layout flex/grid, constraints, rich text, fills/gradients/images, strokes, shadows/blurs/Figma Glass → `SetMaterial`, vector `commandsBlob` → `<svg>`), `pen.rs` (`.pen` JSON), `sketch.rs` (`.sketch` zip), and `report.rs` (per-node `exact | approximated | rasterized | failed`, schema version, missing-font swap suggestions, in-memory report store). Exposed via Tauri commands (`import_design_file`, `import_design_bytes`, `import_figma_clipboard`, `get_import_report`, `apply_font_swaps`) and MCP tools (`import_figma`, `get_import_report`), with UI in `src/shell/ImportReportDialog.tsx` + `src/shell/importReportStore.ts`.
- **Encoder:** `src-tauri/src/figma/encode.rs` writes self-describing `fig-kiwi` archives (`canvas.fig`, `meta.json`, `images/*`) and `(figmeta)`/`(figma)` clipboard HTML from `beryl_core::scene::Scene`, powering `Format::Fig` in `export::run`, the Export dialog Share tab, MCP `export`, and `copy_for_figma` (with SVG fallback).
- **Fidelity CI:** `evals/figma/cases/` (22 `.fig` files) + `evals/figma/peers/` (6 `.pen`/`.sketch` files), verified by `src-tauri/tests/figma_corpus.rs` in `cargo test --workspace` (≥ 95% exact nodes, 0 failed, 1,000-node frame < 1.5 s) and `evals/figma/run.mjs` (CI structure check + live MCP `.fig` round-trip PNG pixel diff < 1%).

## 8a. Connect AI, onboarding and the command line (step 14, D-182, D-183)

- **Connect AI** (`src-tauri/src/connect.rs`, `src/shell/ConnectPanel.tsx`):
  - One table of clients (Claude Code, Codex, OpenCode, Pi, Grok Build, Antigravity, Cursor, VS Code, Zed), each set up by command, by settings file or by hand.
  - Every client runs the stdio bridge `beryl mcp --client <id>` (`mcp/shim.rs`), which reads the client's token from `mcp-clients.json` in Beryl's config folder. Settings files never hold tokens.
  - `Mcp` records each client's last request (`seen`) for the status dots. `revoke_client` forgets a token.
  - `BERYL_CLIENT_HOME` redirects every settings path for tests and isolated runs.
  - The UI lives in Settings › Connect AI and the welcome.
- **Onboarding** (`src/shell/Onboarding.tsx`):
  - Three steps: look, agents (detected by `agents::detect`, signed-in state from the presence of each agent's login file), then connect.
  - Shown while `settings.onboarded` is false.
- **CLI** (`src-tauri/src/cli.rs`):
  - `main.rs` sends `tree|find|query|lint|export` to it, and `mcp` to the shim.
  - Offline it opens the project folder with `Project::open`: a selector subset, a static lint (contrast between declared colours, text size including the `font` shorthand, image alt text, empty frames), and HTML/JSX/Tailwind export through `codegen`.
  - `--app` makes it an MCP client of the running app with its own saved token (`beryl-cli`, made at start): `get_tree_summary`, `find_nodes`, `query_nodes`, `lint`, `export`.
  - A release build attaches to the parent console so output shows in a terminal.
- **For outside agents:**
  - `plugin/skills/beryl/SKILL.md`, the published agent skill (inside the Claude Code plugin).
  - `llms.txt`, also served keyless at `http://127.0.0.1:<port>/llms.txt`.
  - `server.json`, the MCP Registry manifest (an `mcpb` package; its hash and the publish are done at release).

## 8b. Updates and release (step 15, D-186)

- **Updater:** `tauri-plugin-updater` behind two commands in `src-tauri/src/updates.rs`, `update_check` and `update_install`. It checks only when the user presses **Check for updates** in Settings › About; it never checks in the background. The feed is `latest.json` on the latest GitHub release. Updates are signed: the public key is in `tauri.conf.json`, the private key in `~/.tauri/beryl.key`. The installer runs in passive mode, then Beryl restarts.
- **Version:** `package.json` is the only source. `tauri.conf.json` reads it, Vite passes it to the About screen as `VITE_APP_VERSION`, and `scripts/release-mcpb.mjs` writes it into `server.json`.
- **Installers:** NSIS (`-setup.exe`) and MSI (fixed WiX `upgradeCode`, so a new MSI replaces the old one), with updater artifacts (`.sig`).
- **MCP bundle:** `scripts/release-mcpb.mjs` zips `manifest.json` and `beryl.exe` into `beryl.mcpb`, which runs `beryl mcp --client <id>`, then writes the bundle's SHA-256 into `server.json`. The steps are in `docs/RELEASE.md`.

## 8c. The design library (D-200)

- **Store:** `src-tauri/src/library/` (`mod.rs` manifest and commands, `source.rs` GitHub zips and post links, `inspect.rs` with `fontname.rs` (name, OS/2 and fvar tables), `install.rs` installers and gates, `fonts.rs`). One library per app in the app data directory, a folder per kind. `library::global()` serves readers without an `AppHandle`: `mcp/kits.rs` (library kits after the bundled ones), `mcp/icons.rs` (library icon sets), `mcp/skills.rs` (library skills in the index and `pick_skills`), `mcp/tools.rs` (tastes, `lib/` guide topics, font copy before writes).
- **MCP:** `mcp/library_tools.rs` (`inspect_source`, `install_to_library`, `capture_component`, `list_library`, `remove_from_library`, `update_library_item`, find_tools group `library`), procedure in `mcp/guides/library.md`.
- **Capture:** `src-tauri/src/capture.js` runs in the hidden preview window (`devserver.rs::capture`); the draft is rendered with bundled fonts through `render::render_html` and scored by `devserver::similarity`.
- **Built-in kit from a capture:** `mcp/kits/bklit.rs` with its HTML in `mcp/kits/bklit/`.
- **UI:** `src/shell/LibrarySettings.tsx` (Settings › Library); library fonts in `src/canvas/fonts.ts` and the font picker.
- **Seen on connecting (D-202):** `mcp::guide::instructions()` appends `skills::library_brief()` (every item and how to use it) to the fixed instructions at each `initialize`.

## 8d. Project backups (D-202)

- **Format:** one `.berylbackup` zip: `backup.json` (`BackupMeta`: project id, name, original path, kind `auto` | `manual` | `deleted`, time) and `project/…`, the folder with `beryl.db` copied by `VACUUM INTO`. Kept in `<projects folder>/Backups`.
- **Code:** `src-tauri/src/backup.rs` (create, list, daily `auto` with a cap of three, `restore` through a staging folder, `delete` that backs up and checks before removing; `Workspace::{backup_now, delete_project, restore_backup, auto_backup}`; commands `project_delete`, `backup_*`). `Workspace::open_path` starts the daily backup. MCP: `list_backups`, `backup_project`, `restore_backup` in `mcp/tools.rs`.
- **UI:** `src/shell/Backups.tsx` (Backups dialog, Delete project confirmation), the card menu and header button in `src/shell/Home.tsx`, store actions `deleteProject` and `restoreBackup` in `src/state/workspace.ts`. Notices from `useDoc().say()` render in `src/shell/Notice.tsx`.

## 9. Front end

- React 19 + TS strict + Vite; Tailwind v4 with `@theme` mapped to `src/ui/tokens.css`; Radix primitives restyled; zustand stores are *views* of Rust state (selection, camera and UI layout are local).
- Workspace (`state/workspace.ts`, D-089/D-090): tabs = (project, page, camera); session in localStorage; the home screen when no tab is active. `useDoc.show(project, page)` / `hide()` switch what the canvas mirrors; `leaving` hooks run before a tab is left (auto version, thumbnail).
- Versions (`shell/Versions.tsx`, D-091): the save pill reads `useDoc.pending/saveError`; history lists engine checkpoints and restores through `checkpoint_restore`.
- Canvas: one world layer with a CSS transform for pan and zoom. Frames are iframes positioned in world space, and overlays (selection, guides, cursors, comments, annotations) sit in a screen-space layer. Virtualized: frames outside the viewport + margin are unmounted to a cached bitmap thumbnail.
- `tauri-specta` generates `src/bindings.ts`. There are no hand-written IPC types.

## 10. Security

CSP: `default-src 'self'; frame-src 'self' about: blob:; img-src 'self' data: blob: asset: https:` (https images only for online asset search previews, behind the Settings switch). Capabilities are scoped per window (the render window has no fs). Frames are sandboxed `allow-scripts` with a unique origin. Text read from designs is wrapped as data in tool results. Outward tools (fetch URL, repo write) are ask-first. CI greps for `API_KEY|apiKey|api_key` in `src/` and `src-tauri/`.

## 11. Repository layout

```
src-tauri/            the app crate (Tauri 2)
  crates/core         doc, ops, sanitize, history, store, projects
  crates/harness      vendored + trimmed Zeron harness (MIT notice kept)
  crates/proto        trimmed Zeron proto (AgentEvent, AccessMode…)
  crates/mcp          rmcp server, tools registry, stdio shim
  crates/fig          vendored open-pencil-fig (MIT)
  crates/fig-write    Rust port of OpenPencil's encoder
  crates/sync         y-sync transport, mDNS, WebRTC (str0m)
  crates/relay        `beryl-relay` signalling binary
src/                  React app (shell, canvas, frame-runtime, panels, agents, ui)
evals/                design-task evals, perf suite, figma/ fidelity corpus
docs/                 BUILD, TASTE, RESEARCH, ARCHITECTURE, DECISIONS, PLAN, screens/
```
