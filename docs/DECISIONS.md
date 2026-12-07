# Decisions

Each entry gives the decision, its reason, and what it rules out. Conflicts and ambiguities in `docs/BUILD.md` are recorded here, with the reading taken.

## Foundations

**D-001 — The spec arrives as `docs/BUILD.md`.** The user's prompt referenced `docs/BUILD.md` "attached"; the file was `Downloads/Beryl-build-prompt.md`. It was copied verbatim into `docs/BUILD.md` and is the single source of truth.

**D-002 — Tauri 2 stable, not Tauri 3 alpha.** crates.io's newest Tauri is `3.0.0-alpha.6`; BUILD names Tauri 2, and an alpha runtime is the wrong base for a release-quality app. Re-evaluate at step 15 only.

**D-003 — CRDT model: flat node map per page (Straye's shape) in yrs, not `XmlFragment`.** Details in ARCHITECTURE §2.
- One yrs Doc per page and one project Doc for tokens, components, comments, annotations, tasks, claims, tastes and guidelines.
- A node is a YMap keyed by its `data-b-id`, holding `parent` + fractional `order`. Styles are a YMap of declarations, attributes a YMap, and inline rich text a YText with formatting attributes. Inline SVG is an atomic string.

Why: yrs has no move for XML or array items, so a delete+insert "move" would lose concurrent edits. Map keys give O(1) addressing by id, and field-level diffs make turn review and per-comment revert cheap. Cost: cycles and orphans from concurrent reparenting need a deterministic repair pass (later clock loses), which is specified and tested in step 2.

**D-004 — HTML is a projection; serialization is deterministic.** Doop stamps ids into stored source by byte offset so unchanged markup never churns. With a canonical node tree, Beryl reaches the same goal by deterministic serialization (fixed attribute order, preserved declaration order, normalized numbers). html5ever and lightningcss sit on the *input* path (write_html/insert_html/stream_html) and in exporters.

**D-005 — Revisions are local per-frame counters, not CRDT state.** Agents use them for optimistic concurrency. Commutative writes to untouched nodes land on the latest revision (Synara); real conflicts return the fresh subtree.

**D-006 — Undo is per author via yrs UndoManagers scoped by origin.** Origins are `user:*`, `agent:<s>/turn:<t>[/comment:<c>]`, `system:*`, `remote:*`. "Undo turn" and per-comment "Revert" are scoped UndoManagers (selective undo). "Restore to here" applies an inverse diff as a *new* transaction; history is never rewritten.

**D-007 — Checkpoints via update replay, GC on.** yrs `Snapshot`s require GC off and grow without bound. Checkpoints store the state vector + `upto_seq`; reconstructing state replays from the nearest compacted snapshot.

**D-008 — Webview receives node patches, never whole HTML.** Needed for 60 fps with 5,000 layers while agents stream; the frame runtime keys DOM nodes by `data-b-id`.

## Sanitizer and frames

**D-010 — Static frames; no agent scripts.** BUILD §4 says strip scripts, iframes and handlers. Doop allows `<script>` in frames; Beryl does not (Synara's rule). "Working controls" (§11) get their behaviour from Beryl's component runtime inside the frame runtime, never from agent-written script, and exports emit that behaviour as code.

## Agents

**D-011 — ACP via the `agent-client-protocol` crate; agent quirks from Zeron.** Zeron's `acp/` is hand-rolled JSON-RPC. Beryl's ACP client uses the official crate (v5) for the protocol, and keeps Zeron's per-agent knowledge: Grok `cached_token` auth, Antigravity paths and eligibility, the registry resolver, normalization and permission mapping. Direct mode uses Zeron's native drivers as vendored.

**D-012 — Zeron trim.** Keep `claude/`, `codex/` (no `realtime*`), `opencode/` (no credential reading), `pi/` (+ `mcp.rs`/`mcp.mjs`), `acp/` (no devin/hermes), `acp_registry.rs`, `adapter_install.rs`, `executable.rs`, `shell_env.rs`, `windows_process.rs`, `approval.rs`, `jsonrpc.rs`, `process/`. Drop cursor, muse, devin, hermes, voice and every API-key path. The no-API-key CI grep must pass on the vendored code.

**D-013 — Pi's MCP bridge needs Node.** `mcp.mjs` runs under Node. Pi itself is a Node CLI, so Node is present wherever Pi is installed; Beryl uses the Node next to Pi's executable (Zeron's `preferred_node_dir`). It is not a new dependency for other agents.

## Figma

**D-020 — Decoder: vendor `open-pencil-fig` (MIT, already Rust) instead of re-porting TS.** BUILD says "port OpenPencil's decoder to Rust": OpenPencil has already done that, as a published crate (0.3.0) with fixtures. Beryl vendors it into `src-tauri/crates/fig` (pinned, MIT notice kept), so fixes can be made locally. The **encoder exists only in TypeScript** and is ported to Rust as `crates/fig-write`.

**D-021 — Figma corpus sourcing (needs the user later, not now).** `evals/figma/` needs ≥ 20 varied `.fig` files *plus Figma's own PNG exports*. Sources: (a) OpenPencil's 7 fixtures, licence-checked per file; (b) Figma Community files under permissive licences, saved locally; (c) files the user provides. Reference renders need Figma itself: exported by the user, or fetched at dev time through the user's Figma MCP connector. That is a developer tool outside the shipped app, so it does not breach the no-key rule. Flagged for step 13; it does not block earlier steps.

## Rendering and materials

**D-030 — Shaders: Beryl's own WebGL2, not `@paper-design/shaders`.** The licence is Apache-2.0, which is compatible, so this is a choice, not a constraint. One renderer is needed that also produces the static fallbacks for PDF and code export, and a 0.0.x dependency would churn.

**D-031 — Glass runs inside the frame document.** SVG filters referenced by `backdrop-filter: url(#…)` must live in the same document as the element, so the filter defs are injected by the frame runtime and exported with the frame.

**D-041 — De-risk glass and PrintToPdf early.** A spike in step 3 (frames + frame runtime exist then) proves `backdrop-filter: url()` in WebView2 and measures PrintToPdf's handling of it. The result is recorded here before step 11 is designed in detail.

## Platform and UI

**D-050 — Icons: Hugeicons free set** (MIT, `@hugeicons/core-free-icons` + `@hugeicons/react`), stroke-rounded, 16 px, 1.5 stroke, all through `src/ui/icons.tsx`. *Changed from Lucide at the user's request (step 1 review: "the icons are particularly not good").* Tool glyphs were chosen from a rendered contact sheet, not by name; Move uses `Cursor02Icon`, the arrow the user picked. The active tool is a soft selection-tinted square, not a solid fill. Phosphor and Tabler remain *asset libraries* for designs only.

**D-051 — Fonts from the `geist` npm package** (OFL 1.1), bundled locally; licence text in `NOTICE` and `LICENSES/OFL-1.1.txt`.

**D-052 — Glass fallback probes.** Solid is forced on Windows 10 (build < 22000), when `EnableTransparency` = 0 (HKCU Personalize), in battery saver (`GetSystemPowerStatus` SystemStatusFlag), and in high contrast (`SPI_GETHIGHCONTRAST`). Settings shows the reason in one line (Synara's "only on proof" rule).

**D-053 — Layout sizes are integers in Rust** (`u32` widths, `i32` positions, `u16` hue). specta emits `f64` as `number | null`; integers give exact TypeScript types.

**D-054 — Placeholder actions say so.** Import, Export, Share and Play exist in the action row from step 1 so the layout is final, but their items are disabled with "Not yet" until their steps (Figma import step 9, export step 6, rooms step 8). Nothing pretends to work.

**D-055 — AA fixes to §12 tokens.** Measured with the contrast test: light `--text-3` #676d74, `--success` #157c48, `--warning` #956200, `--danger` #c73636; dark `--text-3` #8a8f96. All reach 4.5:1 on their surfaces.

**D-056 — Chrome tone** tints only the greys of panels and title bar (OKLCH hue 250 cool / 70 warm, chroma ≤ 0.008); text keeps AA in every tone (tested).

**D-057 — Browser preview mode.** Without `__TAURI_INTERNALS__`, settings live in localStorage, `?theme=`, `?material=` and `?system=dark` set the start state, and `data-preview` paints a Mica stand-in so Glass screenshots are meaningful. Used by Playwright only.

**D-058 — Dev server on port 5180.** 1420 sits inside Windows' reserved TCP range (1363–1462 on this machine) and fails with EACCES.

**D-059 — Snap layouts on the custom maximize button: deferred.** WebView2's child window receives the hit test, so returning `HTMAXBUTTON` from the frame's `WM_NCHITTEST` never fires. It needs a transparent native overlay over the button (the `tauri-plugin-decorum` approach). Scheduled with the window polish in step 3; Win+Z and edge snapping work today.

**D-049 — Shell interaction model (step 1 redesign).** Real file tabs (Ctrl+T, Ctrl+W, Ctrl+1–9, Ctrl+Tab, middle-click close, drag reorder), each keeping its own zoom and pan; project switcher (Ctrl+P); cmdk command palette (Ctrl+K) carrying every shell command; an empty-canvas welcome that hands the request to the agent dock and gives way once a page has content.

**D-061 — Glass is Acrylic, not Mica** *(overrides BUILD §12 "Window base: Mica", at the user's request: "the Glint app glass effect").* Windows Acrylic blurs whatever is behind the window. The title bar and the docked panels (left island, tool rail, inspector, right-docked agent) sit straight on it with a faint tint; the canvas becomes a solid rounded sheet between them, so designs stay colour-accurate. Controls floating over the canvas stay frosted at 90%. Fixed a bug where the inline theme colours made the window base opaque, which hid Glass entirely.

**D-062 — Dark theme is neutral black** *(overrides the BUILD §12 dark greys, which lean blue, at the user's request: "perfect dark").* Zero-chroma greys: window #0a0a0a, canvas #0e0e0e, surface #151515, surface-2 #1b1b1b, surface-3 #232323, text #ededed / #a3a3a3 / #8c8c8c. Contrast tests still pass in every tone.

**D-063 — Step 1 review, round two.** The empty-canvas welcome is gone: a blank canvas is the start. The agent dock shows only "Connect an agent" until one is connected, and its composer follows Zeron and Synara (one field; attach, agent picker and a send disc inside it; layout options in one menu). Settings is a wide, single-surface dialog with Glint-style rows (label left, control right) grouped into soft cards, and picture tiles for theme and material. Segmented thumbs glide over 280 ms with an ease-in-out curve (160 ms under reduced motion). Keycaps are soft filled caps with symbols (↵ ⇧ ↑ ↓); the palette has 40 px rows with icon tiles and a Run / Move / Close footer.

## Multiplayer

**D-060 — WebRTC in Rust with `str0m`** (sans-IO, MIT/Apache), data channels only. y-sync protocol from `yrs::sync`. LAN discovery via `mdns-sd`. End-to-end encryption: XChaCha20-Poly1305 over every message, keyed (HKDF) from a 256-bit room key that lives only in the invite link's fragment. The relay sees ciphertext and SDP only.

## Process

**D-070 — Skill conflicts.** Per BUILD §0, this document wins on product decisions and the skills win on craft details. Impeccable's `init` interview was replaced by deriving `PRODUCT.md` from BUILD.md, because the user asked to be consulted only when truly blocked.

## Document engine (step 2)

**D-071 — The engine is its own crate, `src-tauri/crates/core` (`beryl-core`).** It holds the document model, ops, sanitizer, history, store and projects with no Tauri dependency, so the MCP server (step 5) and the sync transport (step 9) reuse it, and its tests and benches run without a window. The app crate only adds typed commands (`src-tauri/src/documents.rs`). This matches ARCHITECTURE §11 rather than BUILD §4's `src-tauri/core/*` folders; same modules, separate crate.

**D-072 — Atomic batches by simulate-then-write.** yrs cannot roll back a transaction. `apply_ops` runs every op against a structural simulation of the page (existence, parent, order, kind, tag), parsing fragments and validating CSS and attributes on the way. Only when all ops pass does it write the planned actions in one transaction, and those can no longer fail. A refusal names `ops[i]` and writes nothing.

**D-073 — Turn undo and comment revert diff checkpoints, field by field.** ARCHITECTURE §2.7 had a scoped UndoManager per turn. UndoManagers live in memory and must exist before the turn starts. Instead, revert diffs the turn's before and after checkpoints, and puts back only the fields that still hold what the turn wrote. Later edits by anyone survive, and it works after a restart. Ctrl+Z stays a per-author UndoManager (500 ms typing groups for users; one step per op batch for agents).

**D-074 — Cycle repair cuts the node with the greatest id.** ARCHITECTURE §2.2 said "the later reparent loses". yrs does not expose the clock of a map field, so repair instead cuts the greatest id in the cycle and puts it back under its frame. Every node stores a `root` (its frame) for this. Repaired nodes keep their order key, so peers repairing independently write equal values. The property test (concurrent random ops on two replicas, then exchange and repair) converges with no cycles or orphans.

**D-075 — DocPatch carries whole nodes.** A patch lists the created or changed nodes in full (`NodeData`), plus removed ids and the new frame revisions. ARCHITECTURE §1 named per-field patches. Whole nodes are small, cannot drift from the document, and let the frame runtime replace a node's attributes, styles and runs in one step.

**D-076 — Inline text runs carry `span` styles directly.** A `span` mark's value is its style string, instead of a reference into a per-node `runs` map (ARCHITECTURE §2.4). This is simpler and still merges per character. Inline tags with other attributes lose those attributes, and `dropped` says so. An inline tag carrying a `data-b-id` is a layer, not a mark, so serialize → parse is a fixed point (found by the round-trip property test).

**D-077 — Kept values are as written; lightningcss only judges them.** Declarations are validated with lightningcss and stored as the author wrote them, with whitespace collapsed and decimal zeros trimmed, so values are not rewritten (`#FF0000` stays). Unknown properties, invalid values and `url()` pointing outside `data:image`, `beryl-asset:` or `#id` are refused into `dropped`. Rules inlined from `<style>` blocks are printed by lightningcss, so a `blue` written there is stored as `#00f`.

**D-078 — Tailwind compiles from v4's default theme, vendored.** Classes compile to concrete values (`p-4` becomes `padding: 1rem`), so frames never depend on a stylesheet. Variants (`hover:`, `md:`) and unknown classes are reported. Classes used only by a `<style>` rule are not reported as unknown.

**D-079 — yrs `sync` feature on.** Pages live behind a Mutex and move between IPC threads, so the engine must be `Send`. That requires yrs's `sync` feature (observers are `Send + Sync`). The engine's observers already use `Arc<Mutex<…>>`.

## Canvas and editing (step 3)

**D-080 — Frame bodies are inert outside text editing.** The frame document's body carries `inert` except while a text is being edited, so a frame never takes focus or keyboard input from the editor. All pointer work happens in the parent against the measurement cache. On `editEnd` the parent blurs the iframe and refocuses its window.

**D-081 — Frames receive whole nodes and skip what they already hold.** The canvas filters each DocPatch per frame (`known` ids) and posts whole nodes (D-075). Live gestures preview through the live store (frame boxes) or runtime preview styles, and commit once on release. A dragged frame keeps its live box until the patch puts it there (1 s fallback), so nothing snaps back.

**D-082 — The browser preview runs an in-memory engine.** `DocBackend` has a Tauri implementation (commands and a Channel) and a preview one used by `vite` and Playwright, seeded with a sample page (`?stress=N` builds a stress page). The preview engine is copy-on-write: an edit copies only the nodes it touches, and undo keeps earlier maps rather than JSON snapshots.

**D-083 — Stale views are dropped.** A Rust subscriber returns whether its send succeeded, and failed ones are removed. `doc_views_reset` clears a webview's old views when the editor reloads, so a dev reload never leaves dead Channels.

**D-084 — Bundled font library, sent to frames as bytes.** Fourteen OFL faces (Inter, Geist, Manrope, DM Sans, Plus Jakarta Sans, Instrument Sans, Onest, Space Grotesk, Bricolage Grotesque, Fraunces, Newsreader, Instrument Serif, Geist Mono, JetBrains Mono) ship with the app. Frames cannot load files (CSP, sandbox), so the canvas reads each face once and posts its bytes; the runtime adds it with `FontFace`. Inter is the frame default. The same path carries project fonts later (step 5, `upload_font` / `import_asset`).

**D-085 — Render requests use one hidden, capability-less window.** `render_html` loads a static, self-contained document (engine HTML, base styles, fonts as data: URLs; no scripts, CSP `default-src 'none'`) into a sandboxed iframe in the `render` window, waits for fonts and images, sets a fixed rasterization scale, and returns WebView2 `CapturePreview` PNG bytes. No capability names that window and it never gets the window material. Renders are serialised. Measured: a 300×250 frame at 2× in 0.54 s, first call included. The front end builds the document today (`canvas/render.ts`); MCP render requests in step 5 go through the same command.

**D-086 — Spike: SVG backdrop filters and PDF in WebView2 (D-041).** On WebView2 (Edge 158), `backdrop-filter: url(#svg) blur() saturate()` parses, computes and paints with a generated `feTurbulence`/`feDisplacementMap` filter. Eight such layers over a moving background ran at p50 7 ms, p95 13.8 ms per frame. Chromium's print path (`PrintToPdf`) produced a one-page PDF with the glass regions rasterized as images, which is the expected fallback (§6). Liquid glass can use real displacement in the editor; PDF export keeps the raster fallback.

**D-087 — Glass transparency is a setting.** `glassTransparency` (0–100, default 50) drives `--glass-t`; panel, island and popover tints and the blur radius derive from it so that 50 equals the designed values. Acrylic is redrawn only when the material or theme actually changes, and turning Glass on waits for Rust to apply Acrylic before the page goes clear, so it never flashes transparent.

**D-088 — Performance shape of the editor.** Pointer moves are batched per animation frame; frames move with `translate3d`; the tree index is updated only for parents whose children changed; layer rows are memoized per node; UI-store reads use shallow selectors. Measured on `?stress=5000` (5,000 layers): pan/zoom p50 16.7 ms, p95 16.7–33 ms; agent-stream simulation p50 16.7 ms, p95 16.8 ms.

## Projects and tabs (step 4)

**D-089 — A tab is a page of a project.** Tabs sit side by side across projects; with tabs from more than one project each tab names its project ("Harbor / Page 2"). Ctrl+T adds a page to the current project in a new tab (a new project from home). A project the engine has open is closed when its last tab closes. The home screen is what shows with no tab active; a Home button starts the tab strip.

**D-090 — The session remembers where tabs point, nothing else.** `localStorage` keeps each tab's project path, page id and camera, and which tab was active. Document content is never stored there (the engine owns it). A tab whose folder moved is skipped on launch and its project shows as "Moved or deleted" at home. A page fits to its frames only on a tab's first visit; afterwards the tab keeps its own camera.

**D-091 — Autosave is the engine's; versions are checkpoints.** Every op is already written to the project's SQLite as it happens, so "Saved" is the truth; the pill shows "Saving…" only for a write that takes over 400 ms, and "Not saved" when one fails. Versions are engine checkpoints: `auto` every 5 minutes of editing and when a page or tab is left (only if something changed), `manual` when named. Restoring first saves the current page as a version ("Before restoring …"), so every restore can be undone by restoring that one.

**D-092 — Thumbnails are rendered, stored in the project folder.** The first frame of the page being worked on is rendered off screen (D-085) at most 640 px wide, 6 s after edits settle (at most once a minute) and when a tab is left, and written to `<project>/thumbnail.png` (PNG signature and 2 MB cap checked in Rust). The recent list returns it as a data URL. The browser preview has no renderer and shows the folder mark.

**D-093 — Folder picking happens in Rust.** `tauri-plugin-dialog` is registered but no capability grants the webview its commands; `project_pick_folder` opens the system picker from Rust and refuses folders without `project.json`.

**D-094 — Running-agent counts and the tab activity dot wait for agents.** Both need agent sessions (steps 6–9). The switcher and tabs have the places for them; they stay empty until then rather than showing invented numbers.

**D-095 — The MCP server lives in the app crate, on rmcp 3.12.** `src-tauri/src/mcp/` holds the server, the registry, the guide and the render-backed reads; it needs the workspace and the render window, which live there. Streamable HTTP on `127.0.0.1:0` (random port) behind an axum layer that checks `Authorization: Bearer` against every known token in constant time (401 otherwise). rmcp's own checks refuse any Host but `127.0.0.1`/`localhost` (with or without the port) and, with `enforce_origin_validation`, any browser `Origin` (403): a web page cannot reach the server by DNS rebinding. Verified by raw requests: no token 401, wrong token 401, `Origin` 403, `Host: evil.example` 403.

**D-096 — One token per client; the token names the author.** In-app agents use a per-launch token (`beryl`); each external client the user connects gets a long-lived token kept in `<config>/mcp-clients.json`. Writes are authored `agent:<client>`, so history, undo per author and claims tell agents apart. Per-session tokens for the harness come with step 6.

**D-097 — Agents default to what the user is looking at.** The main window reports its focus (project, page, selection, visible area) to Rust, debounced. A call with no `project`/`page` uses the agent's own `open_canvas` target, else the frontmost tab, else the only open project. `project` accepts an id, a name or a folder path.

**D-098 — Rust builds frame documents to render; the webview supplies fonts and base CSS once.** At start the main window hands Rust the frame base styles and the library's font URLs (same origin as the render window). `frame::document` serialises the frame with its `data-b-id`s, adds only the faces the frame names, and a CSP that allows nothing but inline styles and same-origin or data: fonts and images. Reads only a browser can answer (computed styles, CSS selector queries, layout problems, layer boxes for crops) run as scripts in the render window against that document, never in the user's view.

**D-099 — Screenshots are PNG, not WebP.** BUILD §7 asks for WebP. The `image` crate encodes WebP only losslessly, which is larger than PNG for UI, and WebView2 captures PNG or JPEG. Screenshots are PNG, sized to 1280 px on the long edge by rendering at that scale (no resampling). A layer's screenshot renders its frame at the scale that makes the layer ~1280 px and crops it. Measured: a 1200×800 frame in 169 ms, a layer in 244 ms (budgets 400 ms and 150 ms; the layer case does two renders and is the one to optimise in the perf pass).

**D-100 — `stream_html` heals at element boundaries in Rust.** Each chunk is appended to a per-client buffer; every complete top-level element (quotes, comments, void and raw-text elements handled) is inserted at once, and the unfinished tail waits. `done` inserts the rest and the engine's parser closes what is open (Doop's approach).

**D-101 — `inspect_frame` reports what a person would see.** Overflow past the frame, clipped text, overlapping siblings in flow, text under 11 px and WCAG contrast below 4.5:1 (3:1 for large text, against the nearest opaque background), each with the layer id; plus the design in use (fonts, text styles, colours, fills, radii) by count.

**D-102 — Ctrl+Z undoes the latest change by you or your agents, in order (supersedes "user only").** User feedback: agent work could not be undone. Each page records the author of every undo step as it is made (user and `agent:*` authors keep their own yrs UndoManagers, D-006); Ctrl+Z undoes the most recent step among the local user and the agents, Ctrl+Shift+Z / Ctrl+Y redoes the most recently undone. Agents still undo only their own work through MCP. Remote people's steps (rooms, later) are never undone by someone else.

**D-103 — Copy, cut and paste ride the browser's clipboard events.** No clipboard permission prompt: `copy`/`cut`/`paste` events give the data. A copy writes the layers' HTML (as HTML and text) so it pastes into other apps; Beryl keeps a richer copy (frames with box, name and styles). Paste goes into a selected frame, after a selected layer, else beside the original, else into the frame nearest the view centre; frames paste one step further right each time. HTML copied elsewhere pastes as layers; plain text becomes a paragraph. A paste right after a copy waits for it, and an empty system clipboard falls back to Beryl's copy.

**D-104 — Clicks reach content however it is wrapped.** User feedback: in large frames the first click stopped on a full-size wrapper and nothing inside could be picked. A layer covering ≥ 92 % of its parent is passed through; and a click (not a drag) on an already selected container picks the layer under the pointer one level in. Double-click, Ctrl-click and Enter keep their meanings.

**D-105 — Tabs move (after Monocode's tab motion).** A new tab grows from zero width while its icon and label rise and unblur (300/380 ms, the shared ease-out); a closing tab folds away before it is removed (200 ms; Ctrl+W, middle-click and the close mark all go through it); the active highlight is one pill that slides and resizes between tabs. Long names fade at the end instead of a hard cut. A restored session's tabs appear without animation. Reduced motion collapses all of it.

**D-106 — A roomier inspector and a quieter canvas.** User feedback: the right panel was crowded. Sections get 16 px sides and 20 px bottoms, 12 px between rows, 30 px fields; Layout uses labelled rows (Type, Direction); padding is one T/R/B/L row (read out as "Padding top"…); the raw Styles list is folded by default with its count; Page settings show only when nothing is selected. The action row's Import/Export/Share are icon buttons with tooltips, and the minimap appears while the canvas moves or on hover, then steps back.

**D-107 — `beryl mcp` is a stdio bridge in the same executable.** `beryl mcp --client <name>` (or `--token`, `--url`) reads newline-delimited JSON-RPC on stdin, posts each message to the running app's server with that client's saved token, and prints each reply (JSON or SSE `data:` lines) on stdout. It finds the server through `<config>/mcp.json`, written at start, and refuses any non-loopback URL.

**D-108 — Agents decide the look before they write.** `canvas_guide` gains `direction` (mode, a real reference product to build in the manner of, measured values and 3–5 numbered rules written before the first write, one signature moment, an avoid list), `polish` (an eight-line checklist plus a list of generated-UI tells to never ship), `motion` and `app`. The server instructions point at `direction` first and `polish` last. Ideas credited in NOTICE (Taste Skill, Impeccable, Uizze, extract-taste, Emil Kowalski, shadcn/ui, UI UX Pro Max); all wording is Beryl's own.

**D-109 — A quieter home and title bar.** From an extract-taste study of Monocode (`_refs/taste/monocode/`, study only) merged with the Paper and Zeron studies: the home screen keeps one light 30 px title, a borderless search, one ink button, and cards without folder paths (the path is a tooltip), arriving with a 420 ms rise-and-unblur. The title bar loses the divider and the boxed search (now "Search · Ctrl K" in muted ink). The action row shows presence only while an agent is working.

**D-110 — Agents can drive the app.** New tools: `create_page`, `rename_page`, `delete_page` (asks first; the last page stays), `show_page` (opens the project's tab if needed), `select_nodes`, `zoom_to`, `undo`/`redo` (the agent's own changes only), `save_version`, `list_versions`, `restore_version` (asks first), `duplicate_frames`. View changes reach the webview as an `app-command` event; the webview waits for layers to arrive before selecting or zooming. Core gains `Project::delete_page`, which leaves the page's history in the store.

**D-111 — Clicks pass through layout-only wrappers.** User feedback: clicking "Hello" inside an agent's frame selected its padding wrapper first. A click now passes through any layer that paints nothing itself (no fill, border, shadow, outline, own text, or media) as well as layers that fill their parent, so text and content are one click away. Painted containers (cards, buttons) still take the first click, and the second goes inside (D-104).

**D-112 — Keycaps centre on a 20 px line box.** `text-box: trim-both cap alphabetic` centred capitals but pushed mixed words ("Esc") up and fallback-font symbols (↵) down in the command palette. Keycaps now use `line-height: 20px` inside their 20 px box.

**D-113 — `lint`, `fix_lint` and `analyze` run on the rendered frame.** OpenPencil's rule set, ids, thresholds and presets (recommended, strict, accessibility; MIT, credited in NOTICE) are rewritten for HTML: rules read computed styles and boxes in the render window. Spacing counts only what a layer declares (browser defaults are not choices); token rules apply only once a design defines custom properties; `no-groups` means a wrapper that does nothing; `no-detached-instances` waits for components. Findings carry a `fix` only when it is mechanical (text size, touch target, spacing and radius to the scale, whole pixels); `fix_lint` applies those in one batch and leaves contrast and naming to design judgement. `analyze` reports colours with near-duplicates, type styles, spacing (off-scale values) and repeated structures as component candidates.

**D-114 — Evals and budgets at the MCP boundary.** `evals/tasks.mjs` holds 32 scripted tasks (restyle, retext, pricing section, overflow, tokens, mobile screen, variants, ordering, streaming, conflicts, claims, queries, lint and fixes, screenshots, undo, pages, versions, memory, sanitising, Tailwind, a glass nav over a gradient at AA, export); `pnpm evals --path <project>` runs them against the running app and checks the §7 budgets. The eval client uses `node:http` on one keep-alive socket with Nagle off, because `fetch` on Windows adds a ~15 ms floor that measured the client, not Beryl (the server answers reads in under 1 ms). Layer screenshots now render once and re-rasterise at the target scale (`Loaded::rescale`) instead of loading twice, and the image codecs are optimised in dev builds: frame 68 ms, layer 149 ms. CI wiring waits for a headless launch path.

**D-115 — Checked end to end from Claude Code.** A headless `claude -p` session with a one-off `--mcp-config` (nothing added to the user's settings) connected through `beryl mcp --client claude-code`, read the guide, built a pricing card, screenshotted it with a verdict, and linted it clean in three passes. It surfaced three fixes, now made: the CSS validator refused real properties `lightningcss` does not model (`font-variant-numeric`, `text-wrap`, `object-fit`, `font-feature-settings`, `line-clamp` and others), so a curated list is accepted with plain-token values only; `lint`, `inspect_frame` and `analyze` now count text in inline runs (spans, links) as the layer's own, so a rich-text row is not "empty"; and the guide says how to name layers in written HTML (`data-b-name`). `find_nodes` inside a frame walks only that frame (16 → 1.2 ms on a 228-frame page).

**D-116 — Instrument Sans for the interface, Hedvig Letters Serif for display.** Geist read mechanical next to a serif title. Specimens of the real UI strings in Geist, Inter, Instrument Sans, Onest, DM Sans, Manrope and Plus Jakarta Sans (all OFL) were compared at their shipping sizes; Instrument Sans is crisp, slightly narrow and warm enough to sit beside Hedvig Letters Serif, which sets the home title. Both are bundled in `src/ui/fonts/` (`--font-sans`, `--font-display`); Geist stays as the fallback and Geist Mono for values. Hedvig Letters Sans/Serif, Halant and Cal Sans joined the design font library, and the guide's type topic lists pairings. Satoshi and General Sans were declined: their licence (ITF FFL) is not open.

**D-117 — Optical centring is measured, per control.** Both faces centre capitals in their line box by their metrics (Instrument Sans: ascent 970, descent 250, cap 720), so any offset is pixel rounding. Each control's label was measured in the running app at the user's 125 % scaling: the ink between the tallest glyph and the baseline against the box. Only buttons (`Button`) and the zoom field rounded a device pixel high; they get `pt-[0.5px]`. Leading-icon buttons trim their icon-side padding by 2 px so the content looks centred. Keycaps, tabs, segmented controls and the settings nav measured within half a device pixel and were left alone.

**D-118 — One sliding-thumb hook.** Segmented controls, panel tabs and the settings nav share `useThumb`: it measures on change, on resize and when fonts finish loading, retries for a few frames while a dialog's content mounts, and places the first position without a slide. It fixes the settings highlight that never appeared on first open (offset 0 was treated as "none") and then jumped. Settings sections fade in and start at the top; tab and page switches settle in with a 220 ms fade and rise; Glass gives the canvas sheet the same 8 px gap as the islands on every side. Focus rings now appear only after navigation keys, so a shortcut (or a screenshot hotkey) no longer lights a ring on the last thing clicked.

**D-119 — Project cards show the canvas.** A card is a small canvas (the page ground and its dot grid). The thumbnail composites every top-level frame (up to eight) in place on a transparent sheet, taken when a page opens, after edits settle and when a tab is left; an empty project shows one blank frame. Search fields on the home screen and title bar get a faint fill and a mild hairline; scrollbars are a 4 px low-contrast thumb with equal room at both ends.

**D-120 — Settings, rebuilt; thumbs sit evenly; serif project titles.** User feedback: Settings "could be vastly improved", the tab thumbs sat low, and project titles needed a better face. Settings is now 940 × 660 with a tinted 216 px section list headed "Settings" in Hedvig Letters Serif. Each section opens on a 30 px serif heading and a one-line lede. Group titles are sentence case at 12 px, not tracked capitals, and rows are tighter (16 px sides, 13 px labels). Theme and material tiles fill a three-column grid, show the selection with an accent ring and a check badge instead of radio dots, and split Match Windows down the middle rather than on a diagonal. Agents shows the live MCP server (status dot, address with copy, tool count) and says that sign-in stays with each agent; Projects shows where new projects go (copyable), that saving is automatic, and the recent and pinned counts; About credits the current type and icon sets. The segmented and panel-tab thumbs were geometrically centred, but a drop shadow under them and a light line on their top edge made them read low: they now have an even 1 px ring and 3 px of track on every side, checked in `quiet.spec`. Project cards title in Hedvig Letters Serif at 17/22, echoing the "Projects" heading.

**D-121 — Two detector findings reviewed, not changed.** `impeccable detect` against the dev server reports (1) *overused font* for Instrument Sans and (2) *nested cards* for the breadcrumb, action and zoom islands floating on the canvas. Both predate this change. (1) The user chose this pairing and said they like it, and the brief wins over the pattern list. (2) The islands are floating toolbars over a canvas, the same pattern as every design tool, and the user shaped them directly (D-118). Nothing is suppressed in the detector's config; both are listed here so a later pass can revisit them.

**D-122 — Three-voice chrome type: Schibsted Grotesk, Hedvig Letters Serif, IBM Plex Mono.** Instrument Sans and Geist Mono were replaced in Beryl's chrome by Schibsted Grotesk (UI), Hedvig Letters Serif (large headings only: home "Projects" title, Settings and section headings) and IBM Plex Mono (metadata, paths, numbers, keys and code), all OFL-1.1. Project cards title in Schibsted Grotesk 15/500 with mono metadata. Re-running `impeccable detect` against the dev server confirms zero font findings on both home and editor; only the three intentional floating canvas islands (`nested-cards`, D-121) remain on the editor, and zero findings on Home.

**D-123 — Optical centring re-measured for Schibsted Grotesk and IBM Plex Mono.** Measured cap-to-baseline ink bounds at DPR 1.25 (plus 1.0 and 1.5). Schibsted Grotesk centres capitals at 0.00 dp in both 32 px (`md`, 13 px) and 28 px (`sm`, 12 px) buttons with zero top padding; the old `pt-[0.5px]` from Instrument Sans (D-117) pushed labels low and is removed from `Button`. IBM Plex Mono at 12 px (`capOffset = -0.5 px`) keeps `pt-[0.5px]` on the zoom field, measuring 0.00 dp (`top=15, bot=15` in a 40 dp box). Settings nav (0.00 dp), panel tabs (−0.50 dp), segmented controls (−0.50 dp) and keycaps (±0.50 dp) stay within half a device pixel with no nudge.

**D-124 — Real agent SVGs from Glint and live ACP/CLI model picker.** Replaced two-letter monograms in `AgentMark` with the ten real SVG marks shared with Glint (`src/assets/agents/`, CC0 and Ember; ink marks invert in dark mode). Added `agents_models` in `src-tauri/src/agents.rs` to probe installed agents live over ACP (`agy acp`, `opencode acp`, `grok agent stdio` with cached-login auth only) and native protocols (`codex app-server` `model/list`, `claude` stream-json `initialize`, `pi --mode rpc`), cached for 2 minutes. The AgentDock picker trigger and dropdown display only the agent's real SVG icon and model label beside it, selecting `(agent, model)` directly without redirecting to Settings.

**D-125 — Settings tabs refined with Impeccable Operate & Taste craft.** Upgraded all five Settings tabs (`src/shell/SettingsDialog.tsx`) while keeping the three-voice type system and zero nested cards: nav sidebar adds live tabular counts (`installed/total` agents, recent projects) and a grounded `v0.1.0 · Local` footer; Appearance uses a balanced 2-column Material tile grid with live `%` transparency and active accent hex pills; Agents separates installed agents (showing each agent's real SVG mark, command chip, live model count and active model, plus a Refresh models trigger) from a compact 2-column Not installed grid and a unified Local MCP server card with copyable HTTP endpoint and stdio command; Projects adds `All / Pinned / Missing` filtering plus inline Pin, Open and Remove actions; Shortcuts adds live filtering, Editing shortcuts and a symmetric 3×3 Tools grid; About adds a 3-column Commitments strip and structured credits table.

**D-126 — Settings distilled to minimal, compact desktop proportions (Impeccable distill + quieter + typeset).** User feedback: Settings was too noisy and elements were oversized. Rebuilt `src/shell/SettingsDialog.tsx` on soft `.settings-card` rounded groups sized at 780 × 560 with a 180 px nav rail, 18 px Hedvig serif section headings, 12.5 px labels, 11.5 px hints, 96 px compact preview tiles, 20 px swatches, single-column Shortcuts with live search, and a centered Beryl-only About card (zero credits, per user request).

**D-127 — Glint-inspired Agents & Projects Settings simplification.** Per user feedback, removed the inline default-model dropdown and "Sign in to load models" status from Settings → Agents (model selection lives directly in the AgentDock composer picker, D-124), leaving clean icon + agent name + Default/Installed rows plus the `Other agents` menu and `Local MCP server` card with the `Online asset search` toggle. In Settings → Projects, removed the non-configurable "Automatic saving: On" row, refined the Default folder storage card, and capped Recent projects to the 3 most recent entries.

**D-128 — Step 5 asset pipeline, open-licence font gate, local `vtracer` vectorization, and keyless online search.** Added `src-tauri/src/mcp/assets.rs` and wired six new MCP tools (`import_asset`, `upload_font`, `list_backgrounds`, `search_images`, `vectorize_image`, `view_website`) plus online `search_icons` (Iconify, incl. `material-symbols`) and online `search_logos` (svgl). Outward URL downloads (`import_asset(url)`, `upload_font(url)`, `view_website`) always ask via `mcp.ask` first; `view_website` wraps extracted page text inside `<untrusted_web_content>` data boundaries. `upload_font` strictly enforces embeddable open licences (OFL, Apache-2.0, MIT, UFL, CC0, BSD, ISC) and refuses proprietary/unlicensed fonts with five bundled OFL swaps; installed project fonts live in `<project>/assets/fonts/`, render in live sandboxed frames via `FrameView`, appear at the top of `FontPicker` under `Project`, and embed as `@font-face` in screenshots/exports. `beryl-asset:<filename>` references resolve in both live canvas iframes (`project_asset_data`) and static exports/screenshots (`resolve_beryl_assets`). Online lookups respect the `onlineAssets` setting in Settings → Agents.
