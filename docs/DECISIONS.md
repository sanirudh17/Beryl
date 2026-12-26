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

**D-129 — Native open-source design kits, element grabber, and Paper Mirror live loopback preview.** Added `src-tauri/src/mcp/kits.rs` (6 curated kits — Keyline & Frost UI, Apple HIG & Motion, shadcn/HeroUI/ui-sdk, OpenUI & OpenDashboards, AI Canvas, Agentation/Grab/Mirror — with 12 light+dark zero-JS HTML/CSS blueprints unit-tested to pass `beryl-core::sanitize` with zero dropped items), `src-tauri/src/mcp/mirror.rs` (read-only loopback live preview server on `127.0.0.1:0` with revision-polling auto-refresh), and 3 new MCP guide topics (`glass-frost`, `hig`, `dashboards`) plus MCP tools `list_design_kits`, `get_design_pattern`, and `mirror_frame`. Wired directly into the UI: the Left Island `Assets` tab (`src/panels/Assets.tsx`) browses and one-click inserts Design Kits & Curated Backgrounds; `Grab for agent` (`Ctrl+Shift+G`, `src/canvas/grab.ts`, `Inspector.tsx`, `AgentDock.tsx`) captures selected layers into structured `<beryl_element>` chips attached to the dock composer and clipboard; and the ActionRow Play button (`Shift+Space`) opens the live Paper Mirror preview popover with Copy URL and Open in Browser.

**D-130 — Step 6 Direct-mode & ACP in-app agent harness (`src-tauri/src/harness/` + live `AgentDock`).** Built a lean, zero-key agent process manager (`AgentManager`) with a concurrency cap of 4 (`MAX_CONCURRENT = 4`), FIFO waiting queue, Windows Job Object subprocess-tree isolation (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, adapted from Zeron MIT), per-session MCP bearer token minting, and stderr token redaction. Direct-mode adapters launch Claude Code, Codex, OpenCode, Pi, Grok Build, and Antigravity CLI (via ACP `initialize` → `session/new` with `mcpServers` → `session/prompt`) using cached logins only and automatically inject Beryl's local loopback MCP server. Wired `src/agents/session.ts` and `src/shell/AgentDock.tsx` so Enter sends live turns with `<beryl_context>` + grabbed `<beryl_element>` chips, streaming text, collapsible thinking blocks, clickable tool-call rows that select/zoom touched layers, Stop cancellation, session resume, and a one-click interactive sign-in terminal launcher.

**D-131 — Review of the handoff branch: agents run without a shell, with no file access, and imports ask first.** Before merging `handoff/agent-2`:
1. *No `cmd.exe` between a prompt and an agent.* npm installs each CLI as a `.cmd` shim, and launching through `cmd /C` let `"`, `&`, `|` and `%` in a prompt run as shell syntax (OpenCode takes the prompt as an argument). `configure_command` now resolves a shim to the `.exe` or `node script.js` it wraps. Only if that fails does it fall back to `cmd`, and then only with arguments `cmd` cannot misread.
2. *Canvas chats get no file system or shell.* Claude Code ran with `acceptEdits` in the project folder. It now runs in `default` mode with only `mcp__beryl` allowed and Bash, Edit, Write, MultiEdit and NotebookEdit refused. Codex runs `--sandbox read-only` and receives its MCP token through `BERYL_MCP_TOKEN` (`bearer_token_env_var`) rather than on a command line other processes can read. ACP `initialize` declares `fs` and `terminal` as off.
3. *ACP requests from the agent are answered.* A message with a `method` is the agent's request, even if its id matches ours. `session/request_permission` now gets the agent's reject option (there is no permission card yet), and anything else gets "method not offered", so a turn no longer hangs on a question.
4. *`import_asset` and `upload_font` ask first for local paths too*, not only for URLs. The evals answer the prompt by clicking Allow in the app over CDP (`t.allowed`).
5. NOTICE: the agent marks are named as their owners' trademarks, and Zeron's copyright line is added.

Known gaps carried forward: CI only checks that the eval harness parses (live evals need the app); a dock menu left open stays above Settings when Settings opens from the keyboard; there is no permission card yet, so an ACP agent's permission requests are declined.

**D-132 — The model picker chooses agent, model and effort; switching waits for the new view.**
1. *Picker.* Agents appear as icon tabs (the name is a tooltip), above a search field and the viewed agent's models; the footer is the chosen model's effort.
2. *Effort levels come from each agent.* Codex `model/list` (`supportedReasoningEfforts`, `defaultReasoningEffort`), Claude Code's `initialize` (`supportedEffortLevels`), and the ACP `thought_level` select (Antigravity, OpenCode). A model with none shows "This model has no effort setting"; one whose default is not reported gets an "Auto" first stop (the agent decides), so the slider never claims a default it does not know. An ACP agent's `model` select wins over `availableModels`, which repeats each model per effort.
3. *Effort reaches the turn.* `AgentTurnRequest.effort` becomes `--effort` (Claude), `-c model_reasoning_effort=` (Codex), a `#variant` (OpenCode), or `session/set_config_option` (ACP), and only short `[A-Za-z0-9_-]` names pass. An agent that rejects a setting keeps its default.
4. *No flash on switching.* A tab becomes active only after its page has loaded, so the canvas never paints an empty page. Each frame stays transparent until its runtime first reports layout, so a design never shows as a blank white box (a 600 ms guard covers a frame that never reports). The settle animation is softened to 0.88→1.
5. The canvas's bottom bar sits a gap inside the canvas sheet in Glass, matching the action row at the top.

`?agents` in the browser preview fakes three installed agents with model lists of the kind they report, for e2e/picker.spec.ts.

**D-133 — Effort levels are per model, and the effort slider is Beryl's own.** An ACP agent reports the effort select for the model in use only. So discovery picks each model in turn with `session/set_config_option` and reads that model's levels back, within a 9 s budget; past the budget a model keeps the session's list. This follows Zeron's per-model OpenCode `variants`. On this machine OpenCode's DeepSeek reports low/high/max, GPT-OSS low/medium/high, Gemini Flash Lite off/high/max, and some models report none. The picker's slider is a small component rather than Radix Slider. Its fill and knob are placed from the same fraction, with the knob 3 px inside the fill's rounded end, and move on one curve, so the fill never shows past the knob.

**D-134 — ACP stays hand-written JSON-RPC, not the `agent-client-protocol` crate (supersedes D-011's crate choice).** Beryl needs only the client side of a handful of methods (`initialize`, `authenticate`, `session/new`, `session/load`, `session/set_mode`, `session/set_config_option`, `session/prompt`, `session/cancel`, and the agent's `session/request_permission`), over newline-delimited JSON on stdio. The Direct-mode runner already had that loop, agents in the wild differ in small ways the crate's strict types reject (string versus number ids, extra fields, `thought_level` selects), and one loop keeps both modes on the same `AgentTurnEvent` stream. Registry adapters (`claude-agent-acp`, `codex-acp`, `pi-acp`) are installed with npm, scripts off, into Beryl's data folder at the registry's current version, falling back to a pinned one; the user asks for each install in Settings → Agents.

**D-135 — ACP sign-in reuses a stored login only.** `authenticate` is called only when `session/new` says sign-in is needed, and only with a method that reuses a stored token (Grok's `cached_token`). Methods that start an interactive login (OpenCode's `opencode-login` runs `opencode auth login` and waits forever) are never called from a turn; the dock shows "Sign in" instead, which opens the agent's own login in a terminal.

**D-136 — Access modes reach every agent, in its own terms.** ACP: the mode becomes the agent's session mode where it has one (Claude `default/acceptEdits/bypassPermissions`, Antigravity `default/accept-edits/auto`), and `decide()` settles permission requests: Beryl's own tools always run; Auto also lets reads, searches and fetches through; what the user allowed "always" runs except in Supervised; Full access runs everything; the rest becomes a card. "Always for this chat" uses the agent's `allow_always` option, or, when it has none, Beryl's own (`beryl:always`), which the runner remembers for the rest of the turn and the dock sends with later turns. Supervised offers no "always". Direct mode cannot stop to ask, so what a mode leaves out is refused: Claude Code `--allowedTools`/`--disallowedTools` or `bypassPermissions`; Codex `--sandbox read-only` or `danger-full-access`; OpenCode's `permission` config (edit/bash/webfetch deny or allow). Pi has no permission controls in Direct mode; the menu says so and points to its ACP adapter. A change made during a turn applies from the next message, and the menu says that too.

**D-137 — Turn events are camelCase on the wire, tested.** `AgentTurnEvent` is an internally tagged enum, and `rename_all` alone renames only the variant names, so the dock received `turn_id` while reading `turnId`. No live turn had ever shown, and a reply was appended to the user's own message. `rename_all_fields = "camelCase"` fixes it, and a test pins the shape. Events that arrive before the dock knows the turn's id are held and replayed, so a turn that fails at once no longer stays on "Working…".

**D-138 — Glass text strengthens as the glass clears (user request, 2026-12-07).** At transparency t, `glassInk()` in `theme.ts` mixes primary text toward pure black or white by t, and secondary and tertiary text toward primary by 0.8t and 0.7t, on top of whatever chrome tone is set (the tokens are inline styles, so the mix is computed there, not in CSS). Text on the see-through chrome (docked panels, title bar) gets a halo in the theme's background colour, with a 1 px core and a wider glow, both scaled by t. Frosted (t = 0) is unchanged.

**D-139 — Home is a stop on the tab track.** The title bar's sliding highlight now covers the home button too, so going home and back slides like a tab change. Between home and a tab the whole view mounts anew and holds the main thread, so the view's settle motion (0.6 → 1 opacity, 6 px rise, 260 ms) takes its start pose before the first paint and moves after it; tab to tab keeps the lighter 180 ms motion.

**D-140 — Chats are threads saved in the project, and every turn is bracketed by checkpoints.** A chat is a thread: its messages, running turn, queued follow-ups, access mode, "always" list and the session id each agent gave (for resuming). Threads live in the project's own `beryl.db` (`threads(id, title, updated, data)`, the dock's JSON, capped at 32 MB; images over 400 KB keep only their name), so chats travel with the project and survive restarts. A turn that was running when Beryl closed reopens as stopped. The store keeps every thread by id and routes each harness event to the thread that owns the turn, so a chat in the background keeps streaming while another is open; idle threads beyond six leave memory and reload from disk. Before a turn the dock takes a `kind = turn` checkpoint, and after it another; their diff is the turn card (layers changed, grouped; a click selects them), and Undo turn and Restore to here are `checkpoint_revert` and `checkpoint_restore`. Both stay offered after either runs, so an undone turn can be brought back. Turn checkpoints are not versions: version history hides them.

**D-141 — One MCP token per turn, in memory only; Antigravity has no Direct mode.** Each turn's MCP client (`<agent>-<6 hex>`) gets a session token that is never written to `mcp-clients.json` and is revoked when the turn ends (a guard drops it on every exit path); entries of that shape left in the file by earlier builds are dropped on load. Before this, every turn added a permanent client. The model picker's footer switches an agent between ACP and Direct where both work, remembered per agent. Antigravity is not offered Direct: `agy --settings` rejects `mcpServers`, so a headless turn could not reach Beryl's tools. Grok's Direct mode is one headless turn with no approvals mid-run, and the switch says so.

**D-142 — Plans and tool rows from every agent's own shape.** Plans arrive as ACP `plan` updates (the Claude adapter turns TodoWrite and the Task tools into them, since Beryl does not advertise plan operations), Claude/OpenCode `TodoWrite`/`todowrite` input, and Codex `todo_list` items; all become one `Plan` event and a checklist in the message, and the todo call itself is not shown as a tool row. ACP tool rows take the agent's `name` first (OpenCode sends `shell`, `glob`, `execute` with generic titles), and later `tool_call_update`s fill the summary (`command`, path, query, the first line of `code`) without renaming the row. Claude Code's Remote Control banner, which a user setting adds to replies, is hidden from the answer because it carries a session link. Live checks: Claude Haiku over ACP and OpenCode over ACP edited the canvas and their turn cards undid and restored the change. Neither model exposed a todo tool in this setup, so plan rendering is covered by `plans_from_every_agent_shape` and the dock e2e.

**D-143 — `/` commands, `@` mentions and design mode.** `/variants N` (2–8), `/critique` (no edits), `/taste`, `/export <format>` and `/fix-lint` expand in the dock into full instructions that name Beryl's tools and work on the selection or the frame in view; the chat shows the command as typed. `@` lists layers by name (frames first) and adds a mention that rides in `<beryl_context>` with its size; Ctrl+L mentions the selection. A message written while the agent works joins the chat's queue and goes when the turn ends; queued messages can be removed. Design mode (D, or the dock's button) no longer moves anything: a click picks the innermost layer under the pointer, a drag boxes layers in, and the picks become numbered chips with a crop (rendered once per frame in the render window) and an HTML excerpt, sent as `Pick N` blocks and images.

**D-144 — Labels and segmented thumbs are centred in device pixels (user report, 2026-12-07).** At 125 % scaling a 3 px inset is 3.75 device pixels, so the segmented thumb's top and bottom rounded differently and sat a pixel low. The inset is now a whole number of device pixels at 125/150/175 % (`--seg-inset` per `resolution`), which keeps the gaps equal at any position. Schibsted Grotesk centres capitals, but a mixed-case label then reads a device pixel high; text placement is settled in D-146. This refines D-123.

**D-145 — Features adopted from Design Studio (user request, 2026-12-07).** Design Studio (itspatmorgan/design-studio, MIT) is a local prototype sandbox for designers who build with coding agents. Beryl takes its best ideas, rebuilt for the canvas rather than its React-views-and-Excalidraw model: Dials (live tuning with Save, Reset and Remove; step 11), screens declared by the design system and "show at every screen" as live mirrors (steps 10–11), states of a screen behind a switcher (step 11), a project brief agents read and update (step 10), Mermaid to editable diagrams (step 11), sticky notes in the review layer (step 11), still frames so an idle canvas costs nothing (step 11), and one-file HTML sharing (step 13). Not taken: its Excalidraw canvas, the contributor/team model (Beryl has multiplayer) and hosted sites (no backend). Credited in NOTICE; ideas only so far, no code.

**D-146 — Text controls sit on the device-pixel grid (user report, 2026-12-07).** At 125 % a control laid out at a whole CSS pixel starts a quarter, half or three quarters of a device pixel in, and its box and glyphs round differently: the same ACP/Direct label measured centred in one popover position and 1.5 device pixels low in the user's. No fixed padding can be right everywhere. `snapToPixels` (`src/ui/pixelSnap.ts`) nudges each segmented control and text-only button by under a device pixel (`translate`) so its corner lands on a whole one. It reads all rects and then writes, once per frame, and runs again after resizes, scale changes and popover/dialog open animations. On the grid, 1 px of top padding (`--label-nudge`) centres Schibsted Grotesk labels exactly. Measured at 0, 1 and 2 px on Use ACP, the On/Off toggle and the ACP/Direct switch: −1, 0, +1 device pixels on all three.

**D-147 — The docked agent slides in and out, and Connect AI toggles it (user request, 2026-12-07).** Connect AI opens the dock, or closes it when it is already open (like Ctrl+J), and shows as pressed while open. Opening and closing animate over `--dur-slide`: the dock's slot grows or shrinks (width when docked right, height at the bottom) while the dock inside keeps its size, eases 24 px in from the inspector's edge and fades. It stays mounted until it has slid away. The canvas edge and the action row follow, with their transitions on only during the move, so dragging the dock's edge to resize it stays instant. Floating mode fades and scales in. Reduced motion turns all of it off.
**D-148 — Access mode is per chat only (housekeeping, 2026-12-07).** The unexplained switch to Full access during step 8 was a global default: `setAccess` also wrote `beryl.agent.access` to localStorage, and every new chat started from it, so one Full access choice became the next chats' mode without anyone choosing it. BUILD says canvas chats default to Auto-accept edits. New chats now always start there, saved chats keep their own mode, and the old key is removed on load. An e2e test sets Full access, starts a new chat and reloads, and expects Auto-accept edits both times.

**D-150 — Switching pages moves nothing but the canvas (user report, 2026-12-07).** Switching a page or tab played a settle animation on the whole workspace (a 3 px drop and rise), so every panel, toolbar and the inspector bobbed together; the user saw the app tremble. Now only the canvas fades in (opacity, 180 ms); the chrome stays still. Home ↔ tab keeps its rise, since the whole view changes there. Two smaller jitters went with it: the pixel snap (D-146) measured controls mid-animation and, for a control exactly half a device pixel off, flipped its nudge between +0.4 and −0.4 px on every flush. It now waits while an ancestor animates and leaves a control alone once it is on the grid. Tab labels use tabular digits, so "Page 1" → "Page 2" no longer nudges the new-tab button. An e2e test at 125 % and 150 % switches pages nine times and expects no chrome element to move by any amount.

**D-149 — Parallel work: presence from tool calls, tasks in the project doc, a runner in the window (step 9).**
- *Presence.* An agent's cursor follows its tool calls, not a pointer it does not have: every MCP call emits `agent-activity` with the layers it wrote (collected inside `apply`), created or read. Each turn's client gets a colour no other live agent holds, from six that stay apart from the selection blue. The cursor rests at the bottom-right of what it last touched and glides there; its `set_status` line rides under the name. Claims draw as outlines in the claimer's colour. Agents from outside this window (external MCP clients) fade a minute after their last call.
- *Tasks.* Cards live in the project doc's `tasks` map, one JSON value each, so step 9's rooms share the board and one person's card can go to another's agent. Claim, complete and retry are pure transitions (`crates/core/src/tasks.rs`), tested. A card's ghost slot is placed when it starts, right of every frame and every other live ghost (phone-sized when the card asks for mobile), and kept on the card.
- *The runner* lives in the window, not in Rust, because a card runs as an ordinary background chat (its own thread, turn card and checkpoints). It starts queued cards while running turns are under the agent limit, assigns each card to the turn's client (`agent:<agent>-<turn6>`, the same name the agent's own `claim_task` uses), and when the turn ends marks it done if the canvas changed (or the agent called `complete_task`), else failed with the reason, waiting for a retry. A board can be paused. Variants are N cards of one brief, each told to take its own direction.
- *Roles* are a short brief per chat or card (Designer, Critic, Systems, Copy, Layout), sent as a `<role>` block.
- *The limit* is a setting (Settings → Agents → Parallel work, 1–8, default 4). Raising it frees waiting turns at once; lowering it takes slots back as running turns finish, never cancelling one.
- *Also:* tabs show a quiet dot and the switcher a count while a project's agents work; chats can be searched, pinned (per project) and forked into a side chat that starts from the latest reply. The board's runner loads the agent list itself, because it can run before the dock was ever opened (found by the e2e test: every card failed with "No agent is installed").

**D-151 — Step 9a live verification, permit-draining fix, Synara Design craft upgrades and Sheet study (2026-12-08).**
- *Background verification hooks:* `ui_ready` skips `show()`/`set_focus()` when `BERYL_BACKGROUND` is set, and `run()` honours `BERYL_DATA_DIR`, enabling live CDP tests against the real Tauri app and real agents without stealing focus or touching user settings/projects (also used for multi-instance LAN testing in Step 9b).
- *Fixes:* `AgentManager::set_limit` now drains immediately free permits synchronously (`try_acquire_owned`) before spawning a parking task for in-flight turns (fixing a race when lowering the cap right before a turn starts, and enabling the unit test `set_limit_raises_lowers_and_parks_in_flight_permits`). `taskRunner.ts` derives the fallback owner `agent:<agent>-<turn6>` in `onTurnEnd` so a turn that fails or cancels before `Started` still settles its card.
- *Synara Design craft upgrades (user request, MIT credited in NOTICE):* `canvas_guide` gains scene-anchored palette selection, the ground × accent pair check and cliché ban list, fixed-width lanes for repeated rows, orphan last-line checks, and the paste-ready `mobile-status-bar` (`currentColor`) SVG topic. `mcp::tools` tracks per-client `verdict_owed` after `get_screenshot` and attaches a non-blocking `reviewNotice` on the next write if no `verdict` line is sent. `src/canvas/useAgentReveal.ts` smoothly pans/zooms to reveal an off-screen frame (< 25% visible) when an agent starts writing to it, preserving in-view context frames (unless zoom would drop below 50%) and never interrupting an active user.
- *Sheet study (user request, MIT):* recorded `DeepanshuMishraa/sheet` in `docs/RESEARCH.md` (multi-agent tool-result presence notes for Step 9b, expanded OFL font library & frame presets for Step 10, Paper shaders for Step 11, and agent config setup for Step 14).

**D-152 — Step 9b wire framing, XChaCha20-Poly1305 encryption, host permissions and sync engine (`beryl-sync`, 2026-12-08).**
- *Crate layout:* `src-tauri/crates/sync` (`beryl-sync`, AGPL-3.0-only) holds the transport-agnostic `SyncEngine`, wire framing (`protocol.rs`), and room AEAD cipher (`crypto.rs`), reusing `beryl-core` without altering the step-2 document model (D-003). `beryl-core::Project` adds only `SyncSink` update hooks, `apply_remote_project`, `is_comment_only_project_update`, `project_state_vector`, `page_state_vector`/`page_diff`, and `create_blank` (so joining guests start with zero pages and adopt the host's exact page list).
- *Wire framing:* Plaintext frames are `[version: u8 = 1][kind: u8][payload]` (`0x01 ProjectSync` with `yrs::sync::SyncMessage` v1 bytes, `0x02 PageSync` with u16-prefixed page id + `SyncMessage` v1 bytes, `0x03 Awareness` JSON carrying cursor/selection/viewport/name/colour/role/agents, `0x04 Control` JSON for Hello/Welcome/PeerRoster/KeyRotate/Revoked/Bye).
- *Encryption & replay window (D-060):* Every room has a 256-bit `RoomKey` carried exclusively in the invite link's `#key=<base64url>` fragment (never in path/query or sent to any relay). HKDF-SHA256 (`info = "beryl-room-v1/aead/epoch=<n>"`) derives per-epoch XChaCha20-Poly1305 subkeys. Packets carry `[magic "BR"][epoch u32][seq u64][24B random nonce][sender_len u8][sender utf8][ciphertext+tag]` with the header authenticated as AAD. A 128-packet sliding replay window per `(sender, epoch)` rejects duplicates and stale packets while tolerating out-of-order delivery; the window advances only after AEAD verification succeeds. Revocation rotates to `epoch + 1` with a fresh 256-bit key delivered only to remaining peers, immediately locking out the old epoch.
- *Permissions:* Enforced at the host `SyncEngine`: `View` peers' writes are dropped; `Comment` peers' `PageSync` writes are dropped, and `ProjectSync` writes are verified against a scratch `ProjectDoc` with deep observers on every map except `comments`/`annotations`. Guests enforce their role locally as well.
- *Dependencies:* `chacha20poly1305 0.10`, `hkdf 0.12`, `sha2 0.10` (all MIT/Apache-2.0, `cargo deny` clean).

**D-153 — Step 9b LAN rooms (`mdns-sd` + WebSocket) and Internet rooms (`str0m` WebRTC + `beryl-relay`, 2026-12-08).**
- *LAN rooms:* `RoomHost` binds a local TCP WebSocket listener (`tokio-tungstenite`) and advertises `_beryl-room._tcp.local.` via `mdns-sd` (`mdns.rs`), publishing only public metadata (`room`, `project`, `host`, port — never the room key). `discover_lan_rooms` browses nearby LAN rooms.
- *Internet rooms:* `src-tauri/crates/relay` (`beryl-relay`, AGPL-3.0-only) is a tiny optional self-hostable Axum WebSocket signalling server (`GET /health`, `GET /ws`) routing SDP offers/answers by `roomId` with zero accounts, zero storage, and zero visibility into keys or design content. `webrtc.rs` drives `str0m 0.26` sans-IO WebRTC data channels (`"beryl-sync"`) over UDP, signalling through `beryl-relay` or any compatible signalling URL the user enters.
- *Unified `RoomHost`/`RoomGuest` (`room.rs`):* Both LAN WebSockets and `str0m` WebRTC data channels plug into the same encrypted binary packet channel, `SyncEngine`, `RoomCipher`, and `ProjectStore` trait. On the host, awareness pins `peer_id` to the authenticated sender; on guests, host-relayed awareness keeps the host-verified `peer_id`.
- *Revocation:* `RoomHost::revoke_peer` sends `ControlMsg::Revoked` to the removed peer, closes its transport, sends `ControlMsg::KeyRotate` with a fresh 256-bit key and `epoch + 1` to all remaining peers under the current epoch key, and immediately switches the host cipher to `epoch + 1`.
- *Verification:* End-to-end transport tests (`tests/transports.rs`) verify 3-peer LAN WebSocket sync + awareness + revocation key rotation, real `str0m` WebRTC sync via `beryl-relay` with a relay wiretap proving zero key/content leakage, and `mdns-sd` advertisement. `cargo deny` passes with zero advisories/licence issues.

## D-154 — Multiplayer app integration, Sharing UI, Presence/Follow mode & shared task-board runner (2026-12-08)

- *Decision:* Complete Step 9b's app-layer integration and UI on top of `beryl-sync`:
  1. **Tauri command & event bridge (`src-tauri/src/collab.rs`):** `CollabManager` exposes 11 typed Specta commands (`room_state`, `room_host_start`, `room_invite_link`, `room_set_peer_role`, `room_set_allow_save_copy`, `room_revoke_peer`, `room_join`, `room_leave`, `room_save_copy`, `room_discover_lan`, `room_send_awareness`), pumps `RoomEvent`s to the webview via `collab-event` (`snapshot`, `awareness`, `peerLeft`, `revoked`, `disconnected`), leaves rooms cleanly on `project_close`, enforces `ensure_can_edit_nodes` across both desktop commands (`documents.rs`) and MCP write tools (`mcp/tools.rs`), and attaches Sheet-inspired `otherAgentClaims` hints to MCP tool responses when other agents hold active claims.
  2. **Sharing UI (`src/shell/ShareDialog.tsx`, `src/shell/ActionRow.tsx`):** Replaces the placeholder Share menu with an interactive popover supporting Host (name, View/Comment/Edit default access, `Allow guests to save a copy` toggle, optional relay URL, E2E epoch badge, live role switcher on invite links, peer role editing, key-rotating revocation) and Join (invite link + LAN discovery), plus a quiet `"View only"` / `"Comment only"` pill for restricted guests.
  3. **Presence & Follow Mode (`src/collab/store.ts`, `src/shell/TitleBar.tsx`, `src/canvas/PresenceLayer.tsx`):** TitleBar shows an overlapping peer avatar stack only when a room is live (zero visual change when solo); clicking any remote peer enters Follow mode (syncs camera/page live, exits on manual pan/zoom or click). `PresenceLayer` renders remote peer cursors, remote selection outlines, per-frame "who's editing" pills, and owner-labelled agents (`"<Label> · <Owner>"`).
  4. **Shared agents & task board (`src/agents/taskRunner.ts`, `src/shell/BoardPanels.tsx`):** Stamps queued cards with `owner` inside a room, displays `by <owner>`, gates View/Comment guests from queueing or running tasks, skips cards targeted at agents not installed locally (leaving them for peers who have them), and adds a `Run cards queued by peers` switch.
- *Verification:* Vitest unit tests (`src/collab/store.test.ts`), Playwright E2E (`e2e/multiplayer.spec.ts`), 4-appearance 125% DPI screenshot inspection (`docs/screens/09-multiplayer/`), and a live 2-instance LAN test between two isolated hidden `beryl.exe` binaries over CDP verifying hosting, invite join, live bidirectional frame convergence, remote cursor rendering, Follow mode, guest Save copy, and key-rotating revocation (`epoch 0 → 1`).

**D-155 — Step 9 review fixes: invite grants, admission rules, per-join ids, epoch-carrying invites, rotation grace, card reservation (2026-12-08).**
A review of `handoff/agent-3` (Step 9) found the permission model and joining broken in ways the tests did not cover. Fixed, each with a regression test (`crates/sync/tests/review_fixes.rs` unless noted):
- *Role escalation:* the role sat in the editable `?role=` query and the host granted whatever Hello asked for. Invites now carry `grant=<token>` in the fragment, minted by a host-only `GrantSecret` (HKDF-SHA256 PRF over `room_id/role`, 128-bit, compared in constant time). The host assigns the least-privileged of the granted and requested roles; no or a forged grant is refused. A secret separate from the room key is required because every guest holds the room key. `?role=` is now only a UI hint (and defaults to view in both parsers).
- *Admission:* one Hello per connection (later ones are ignored); the Hello's peer id must equal the packets' authenticated sender, and must not be the host's or a connected peer's id (refused with `Revoked`).
- *Rejoin:* replay windows remember `(sender, epoch)` for the room's lifetime, so a rejoin with the same id was dropped as a replay. `RoomGuest` now joins as `<configured id>.<8 hex>`, unique per join (`RoomGuest::peer_id()`); the app uses it for snapshots and awareness. Windows are deliberately not cleared on leave, so old Hellos cannot be replayed to admit a ghost peer.
- *Joining after a revocation:* guests always started at epoch 0. Invites now carry `ep=<n>` in the fragment and guests start there.
- *Rotation race:* `RoomCipher::rotate_with_grace` keeps opening the previous epoch for `ROTATION_GRACE` (10 s), flagged `previous_epoch`; the host accepts such packets only on connections admitted before the rotation, so updates in flight are not lost and the revoked peer (connection closed) cannot use the old key. Crypto unit test plus a transport test.
- *Shared task board:* cards ran on every Edit peer with the agent. Tasks gain `ownerPeer` (peer id; display names collide, e.g. the default "Designer") and `runner` (`peer:<id>`). In a room the runner reserves a card (`task_reserve`, `tasks::reserve`), waits `RESERVE_SETTLE_MS` (1.2 s) for the room to converge, and starts only cards still reserved to it; a reservation by a peer that left is stale and can be taken over. Tests: `tasks::tests::reserve_gives_a_queued_card_to_one_peer`, `store.test.ts`.
- *Default access:* the host's choice was stored but unused; the snapshot link and the Share dialog now start on it (e2e).
- *Save a copy:* joined rooms now live under `<app data>/rooms/` (purged at start-up), are deleted when the project closes, and keep the host's last answer after a disconnect or revocation (it used to unlock).
- *Local permission gaps:* `doc_undo`/`doc_redo`, `checkpoint_restore`/`checkpoint_revert`, every board write and the MCP `undo`, `redo`, `claim_nodes`, `release_nodes`, `claim_task`, `complete_task` now refuse View/Comment guests, so their copy cannot silently diverge.
- *Relay:* a `Join` with a peer id already connected in that room is refused (`refused` message), so a stranger cannot take over another peer's signalling (relay unit test). A stranger can still pose as a host and stall joins (denial of service only; content stays end-to-end encrypted).
- *Polish:* name pills and avatars pick white or near-black text by contrast (`inkOn`), and the peer palette's `#2b8a3e` became `#237a36` so every label reaches 4.5:1 (unit test + e2e); the frame pill names an owner once ("Alice Chen, Claude Code") and moves under narrow frames; the people list keeps one role column and equal rows; the badge reads "Encrypted" with the key number in its tooltip.
- *Known gap, carried forward:* WebRTC offers host candidates only (no STUN/TURN), so internet rooms work only when peers can reach each other's address directly. A user-configurable STUN/TURN server belongs with the relay settings; recorded for Step 15 hardening.

**D-156 — The design system lives in the project doc; frames carry their screen and theme (step 10, 2026-12-08).**
- *Storage:* tokens, screens, components, tastes, style guides, decisions, the brief, pinned references, rules and library subscriptions are JSON entries in project-doc maps (`PROJECT_MAPS`, new: `screens`, `brief`, `pins`, `rules`, `libraries`), the task board's pattern. They sync in rooms, guests below Edit cannot change them (the comment-only check already covers every project map), and every change sends `design-changed` (also for peers' updates).
- *Tokens* (`beryl_core::design`): a name (`--` stripped; lowercase, digits, dashes), a kind (colour, dimension, number, font, shadow, typography, material, other), a light value and an optional dark value, a group and a description. Values are checked as the CSS property the kind stands for (lightningcss); `var(--x)` aliases are allowed. A typography token keeps family/size/weight/line/tracking and writes the `font` shorthand, plus a `--name-tracking` companion, so a text style is `font: var(--t); letter-spacing: var(--t-tracking)`.
- *Light and dark:* one CSS block for every frame: light values on `:root`, dark values under `[data-b-theme="dark"]`. A frame's theme is a design property, not the app's theme: it is a node link, and the serializer always writes `data-b-theme`, so renders, thumbnails and exports switch with it. The live frames get the block by a `tokens` message, the render window and thumbnails inline it, and faces named by font and type tokens are sent with it.
- *Node links:* a new sorted string map on every node (`link`, next to `mat`), diffed, reverted and restored like `mat`. Frames: `screen`, `theme`, `taste`; components (step 10b): `component`, `instance`, `overrides`, `src`, `slot`. `set_link` (ops) sets only `screen`, `theme`, `taste` and `slot`; component links are written by the component engine. Agents read them as `data-b-screen` etc. with meta; incoming `data-b-*` is dropped, so they never round-trip into attributes.
- *Screens:* Phone 390×844, Tablet 834×1194, Desktop 1440×900 until the project sets its own. The frame inspector picks one (resizing the width and recording it); `create_frame(screen:)` does the same for agents.
- *OKLCH picker:* replaces the system colour dialog in every colour field: an L×C plane at the chosen hue with the part outside sRGB hatched, hue and alpha sliders (keyboard on all three), Hex or OKLCH output (remembered), the project's colour tokens, and "Add as token", which creates the token from the colour being picked and applies `var(--name)`.
- *Themes between projects:* "Copy theme" puts the tokens and screens on the clipboard as a `beryl-theme` JSON; "Paste theme" merges (adds and updates) or replaces (also removes tokens the theme lacks, and says how many). The clipboard is the transport, so it works across windows and machines.
- *Agents:* `get_design_system` (core), `set_tokens`, `create_frame(screen, theme)`, and `canvas_guide` tells them to use tokens over raw values and never to hard-code a second palette for dark frames.
- *Guest gate:* the MCP room-permission check now covers every write tool except the view-only ones (`open_canvas`, `set_status`, `show_page`, `select_nodes`, `zoom_to`), so new tools are gated by default.
- *Known flake, pre-existing:* `props::undo_after_do_is_identity` fails intermittently on HEAD too (2 of 4 runs on the saved cases): when an agent's consecutive text edits land in one millisecond, yrs merges them into one undo step and a later inverse restores the text one character short. Recorded for step 15 hardening.

## D-157 · Design memory: brief, rules, style guides, pins, decisions (step 10, milestone 2)

- *Storage:* the brief, pins, decisions, style guides (`guidelines`) and rules are JSON entries in the synced project doc, like tokens (D-156), so a room shares them. The legacy per-machine SQLite notes `note:guidelines` and `note:decisions` move in once on open (into a "Project guidelines" guide and dated decisions) and are then cleared.
- *Brief:* markdown with Goals / Audience / Assumptions / Decisions / Open questions. It is mirrored to `brief.md` in the project folder for tools outside Beryl; a project opened with no brief adopts an existing `brief.md`. Every turn carries one line of it (the first goal, else the first line).
- *Rules:* the user's own rules apply at once; agents (`propose_rule`) and the distiller only propose. Proposals show in the Brief tab with their evidence, can be reworded, and are approved or dismissed; dismissed rules are never proposed again. Only approved rules (at most eight) reach `<beryl_context>`.
- *Distiller:* a pure function over the user's own chat messages and decision reasons. It keeps sentences that read as preferences or corrections (cue words), clusters them by Dice similarity of keyword stems (≥ 0.5), and proposes a cluster heard from at least two threads that no existing rule already covers. It runs after agent turns (at most once a minute per project) and from the Rules section's button. No model call, so it is free and deterministic; wording comes from the newest sentence.
- *Pins:* "Pin as reference" in a frame's inspector; agents get the pinned frames as "more like these" and are told to screenshot them first.
- *Agents:* `get_guidelines` now returns active guides, approved rules, decisions, pins and the brief's line; new `get_brief`, `update_brief`, `propose_rule`. The left island's placeholder Code tab became the Brief tab (the inspector's Code tab stays).

## D-158 · Components: materialized instances, overrides, variants as deltas, states as CSS, behaviours, libraries (step 10, milestone 3)

- *Model:* a main component is any layer (not a frame) whose link says `component=<id>`; its definition (name, properties, variants, states, behaviour, code link, library) is a JSON entry in the project's `components` map. An instance is a *materialized copy*: its root says `instance=<id>` (plus `prop:<name>` values, `state`, `behaviour`) and every layer says `src=<main layer>`. The canvas, exports and agents see real layers; no runtime indirection.
- *Sync:* after any local write that touches a main's subtree (ops, undo, redo, a nested instance changing), every instance of it is reconciled: layers follow the main field by field, layers the main lost go, new ones arrive under the right parent. Writes use the origin `system:components`, so a user's undo of the main edit re-syncs rather than leaving instances behind. Remote edits are not followed (the peer that made them syncs its own instances, which then arrive as ordinary updates); this avoids two peers creating the same new layer twice.
- *Overrides:* an op that changes an instance layer (styles, text, attributes, hidden, name, role, material) records the field in that layer's `ov` link; synced values never overwrite an overridden field. The root's flow placement (position, flex, grid, margins…) is always the instance's own; a new instance starts with the main's flow placement but never its absolute offsets. Reset clears `ov`; detach strips all component links.
- *Variants and properties:* a variant property is a set of values; each combination's changes are *deltas* (styles, text, hidden) on the main's layers, not separate mains. Boolean properties hide their targets when false; text properties set their targets' text; swap properties replace a nested layer with another component (ids `target~layer`). Authoring is by example: restyle an instance with its variant values chosen, then "Save as <values>" turns its overrides into that variant's deltas (and "Save as state…" into a state).
- *States* (hover, focus, pressed, disabled, loading, empty, error, checked, selected, open) are style deltas emitted as CSS with the tokens: `[data-b-instance=id]:hover`, `…[data-b-state=x]` and `[data-b-src=layer]` descendants, `!important` to win over inline styles. Instances therefore emit `data-b-instance`, `data-b-src`, `data-b-state` and `data-b-behaviour` in every output (not only with meta).
- *Working controls:* a behaviour (button, switch, checkbox, slider, tabs, textfield, select, dialog) gives instances their ARIA role, `tabindex` and `aria-checked`; "Try it live" passes the pointer and keyboard to one frame (its body stops being inert) and the frame runtime toggles states. `components::BEHAVIOUR_JS` is the same logic for exports (wired in by the exporter, step 13).
- *Libraries:* "Publish" writes `library.json` beside the project (its own components with their main layers, its tokens, a version). "Subscribe" (a folder or file) puts the library's mains on a page of their own, keeping their ids, and merges tokens. "Updates available" compares fingerprints and lists changed, new and removed components and tokens before the user accepts; accepting overwrites the mains in place (instances keep their overrides) and detaches instances of removed components.
- *Code-backed components* are metadata (`code: {path, export, props}`) until step 12 links a repo and renders them live.
- *Agents:* `list_components`, `get_component`, `create_component`, `set_component_props`, `add_variant`, `create_instance`, `set_instance_overrides`, `swap_instance`, `detach_instance`, `reset_instance`, `list_libraries`; `canvas_guide("components")` tells them to reuse first. The preview build mirrors the engine in TS (`componentEngine.ts`) for tests and screenshots; Rust is the reference.

## D-159 · Taste boards: measured in the app, drafted in Rust, boards as real frames, adherence checks (step 10, milestones 4–5)

- *Method:* ibelick's `extract-taste` (MIT, NOTICE and LICENSES/MIT-ibelick-skills.txt), ported, not wrapped: measure first, then 4–12 values named by role (`ground`, `panel`, `ink`, `ink-soft`, `line`, `accent`, `accent-ink`, `sans`, `display`, `mono`, `radius`, `ease`), 3–6 one-line rules that each carry a number, Feels / Swaps / Avoid lines, and a board of element pieces (Palette, Fonts, Type scale, Signature, the source's elements with states, Corners and depth, Application; for pictures: Light and Pairs; for video: Rhythm).
- *Measuring without Node or Chrome:* pictures and video stills are decoded in the editor and sent as RGBA (≤220 px a side; video: 12 stills at 10 fps sampling, cuts where consecutive stills change > 22%), so the file never leaves the webview and Beryl keeps neither it nor its path. Websites load in a hidden `measure` window with no capability (it cannot call Beryl's commands), no new windows, http(s) navigation only; a consent banner is accepted once, the page is scrolled once, the digest script (ported from `measure.mjs`) reads what renders, and WebView2 captures the first screen for its palette. Frames go through the render window and the same digest.
- *Consent:* the user's click in the Tastes form allows one website; "Always allow" turns on Settings → Measure websites, which agents need. Off by default.
- *Drafting is deterministic Rust* (`core/taste.rs`): the ground is the page background or the largest colour; the ink is the colour that reads best on it (≥4.5:1); the accent is the most saturated colour that is not the ink; fonts that are not open swap to the closest open face (table, noted under Swaps; "Variable" builds are the family itself). Agents then sharpen the rules with `set_taste` (the tool reply tells them to look at the board first).
- *Stored on the project:* the `tastes` map; values also become the token group `taste-<slug>` (`var(--<slug>-<role>)`), removed with the taste. One taste can be the project's (`active`); a frame's `taste` link overrides it for variants. The active taste goes into `<beryl_context>` and `get_guidelines` as about fifteen lines.
- *Boards are ordinary frames* on a page "Taste · Name", linked to the taste, rebuilt in place by "Redraw board". Copy is original; pictures are CSS; no source images or font files are stored. Heights are estimated in Rust; `inspect_frame` found no clipping on 29 pieces across four live boards.
- *Adherence:* `check_taste(frame)` measures a frame and reports colours outside the taste (allowing tints between two taste colours), other families, other radii, the Avoid line's weight and shadow limits, and an accent above 15% of the fill. The step-10 eval (`evals/tasks.mjs`, "taste: three references…") extracts three tastes over MCP (a picture, a frame, and a website when `TASTE_SITE` is set), builds a screen in each from its values, checks that it follows and that an off-taste screen is caught, and exports DESIGN.md. It passed live; linear.app and example.com were measured live too.
- *DESIGN.md* (after ibelick's `create-design-md`) is written beside the project (or to a chosen path) until step 12 links a repo: the active taste's rules, approved rules, active style guides, tokens, text styles, screens and component conventions.
- *Not yet:* dropping a URL, picture or video onto the canvas to extract (the panel and agents do it today); motion loops on the board (frames carry no keyframes yet, step 11).

## D-160 · Motion: built-in and project motions, still frames, motion on taste boards, drop to extract (step 11, milestone 1)

- *Frames move now.* A layer's `animation` names a motion: eleven built-ins (fade-in, rise, scale-in, slide-in, pulse, float, spin, blink, shimmer, wiggle, bar) or the project's own (`motions` map, `add_motion`, `list_motions`). Their `@keyframes` go out with the design CSS to frames, the render window and exports. Keyframe declarations pass the same CSS checks as any style.
- *Agents' `@keyframes` are kept:* `<style>` blocks used to lose them ("frames are static"); `Project::apply_ops` now saves them as project motions before writing, and the editor reloads its CSS.
- *Inspector:* a Motion section (motion, duration, delay, easing including the taste's ease tokens, once / loop / back and forth), written as one `animation` declaration.
- *Still frames (D-145):* an unselected frame lets motion run for a second after each change, then pauses every animation and media element; selecting the frame, or trying it live, plays it. Static documents (screenshots, measuring) get `SETTLED_CSS`: every animation shown at its end, transitions skipped.
- *Taste boards* gain a Motion piece: entrance, press, progress and loading loops timed from the taste's ease.
- *Drop to extract:* a picture, a video or a link dropped on the canvas opens a card at the drop point saying what Beryl will do; its "Extract a taste" button is the consent (for a site, as in the Tastes form). The card then offers the board.
- *Undo fix (same session):* an agent's text edit now replaces the whole text. A partial diff split yrs items, and when the parent was deleted later, undo could not restore a split piece. A person's edits are still diffed, so concurrent typing merges by character.

## D-161 · Advanced editing: layout controls, on-canvas spacing, gradients, effects, rich text, pen, paths, booleans (step 11, milestone 2)

- *Layout:* Justify, Align, Wrap and grid Columns and Rows in the Layout section. Width and Height resizing inside a parent (Fixed, Hug, Fill; in a flex parent's main axis, Fill is `flex: 1 1 0`). Constraints for absolutely placed layers (Left, Right, Left and right, Center, Scale), converting the current position so nothing jumps.
- *On the canvas:* a selected flex or grid container shows hatched padding and gap bands with handles. Dragging previews in the frame and writes one `padding` shorthand (Shift: all sides) or `gap` on release. The colour is its own variable (`--spacing-mark`): Tailwind v4 owns `--spacing`, and overriding it broke every spacing utility, which the existing e2e caught.
- *Fills and effects:* the Fill field has Solid, Linear and Radial modes, with angle and stops (add and remove); a gradient is written to `background`. A collapsible Effects section covers shadow presets or custom, layer blur, backdrop blur, brightness, saturation, contrast, grayscale, and blend mode.
- *Rich text:* while a text is edited, a bar above it offers Bold, Italic, Underline, Strikethrough, Code, Link and the project's colour tokens. Bold, italic, underline, code and strikethrough also have shortcuts in the frame. Marks are tags, so they round-trip as runs. The bar keeps focus in the frame, and the link field asks the frame to hold the edit and its selection (`keep`).
- *Pen and paths:* click for corners, drag for curves, click the first point to close, Enter, Escape or a double click to finish; the result is an SVG layer in the frame under the first point. Double-clicking a vector (or "Edit points") shows anchors and control points; dragging writes the new path as one `replace_html`. The parser takes M L H V C S Q T Z (arcs become lines). The browser preview now applies `replace_html` to vectors.
- *Booleans (real geometry):* Union, Subtract, Intersect and Exclude for two or more shapes in one frame. Each layer (a vector, a rectangle with its radius, an ellipse) is drawn off-screen, its outlines sampled into rings (a jump starts a new ring; rings of one shape combine even-odd), combined with polygon-clipping (MIT, NOTICE) and written as one even-odd path with the first layer's fill. The sources are deleted in the same batch, so one undo restores them. Curves come back as short segments.

## D-162 · Prototyping, approval, breakpoints and "show at every screen" (step 11, milestone 2)

- *All are links on nodes,* so they are per layer, undoable, synced in multiplayer and readable by agents (`data-b-*` in meta HTML, never in exports): `go` (frame id or `back`), `go-anim` (instant, dissolve, slide-left/right/up/down, push-left/right), `go-ms` (0–5000) on a layer; `approval` (approved, changes, review) and `mirrors` (`on`) on a frame; `bp-<width>` (120–4000) on a layer, holding declarations checked like any style.
- *Player:* the Prototype tab sets a layer's click; "Play" (action row, tab, or a frame's "Play from here") shows frames full-window with their motion running. Frames are static documents with no script; the player reads clicks from outside (same-origin srcdoc) and animates the change with the transition and duration. Escape closes, from the frame too.
- *Approval:* a frame's Review section sets In review, Changes or Approved, shown on its label. When an agent changes an approved frame, the op result carries a warning telling it to say what changed or ask first; the guide says the same and asks agents to mark finished frames `review`.
- *Breakpoints:* frame roots are size containers. A layer's `bp-<width>` link becomes `@container (max-width: Wpx) { [data-b-id] { …!important } }`, in the frame runtime, the render window and screenshots. The inspector's Breakpoint bar (Base, plus each screen narrower than the frame) routes every write to the override while it is chosen.
- *Show at every screen:* a frame with `mirrors` on draws live mirrors at each other screen width to its right, labelled. They are extra views of the same nodes, not copies (no layers, no measurements, no editing), so they always match and the narrow ones show their breakpoint overrides.

## D-163 · States of a screen and dials (step 11, milestone 3, part 1)

- *States of a screen:* a frame's states (default, empty, loading, error…) are child containers with `display: contents` (layout is unchanged), each linked `screen-state=<name>`; one is shown and the others are hidden. `add_state` (agent tool, and the frame's Review section in the app) wraps the frame's content as `default` the first time, copies the shown state under the new name, and shows it. `show_state`, or a chip on the frame label, switches between them. States are ordinary layers, so undo, sync, export and agents' meta HTML (`data-b-screen-state`) need nothing new. The chips are pointer controls in the aria-hidden overlay, like the label itself; the Layers panel reaches the states by keyboard.
- *Dials:* `add_dials` gives a frame a panel of up to 24 live controls (slider, color, toggle, select), each bound to one layer's CSS property or a custom property, and checked like any style. Agents use it instead of asking the user to pick a number. Ctrl+Shift+; opens the panel for the selected frame. Each change is an ordinary style write (undoable); Reset restores the values the panel opened with, Keep closes it, Remove deletes the panel. Panels are stored in the project map `dials`, keyed by frame, and come with the design system.

## D-164 · Mermaid to editable diagrams (step 11, milestone 3)

- `create_diagram` (agent tool; "Diagram from Mermaid…" in the command palette) parses flowcharts (`graph`/`flowchart`, TD/LR, rect, round, stadium, decision, circle; solid, dotted, thick, plain and labelled links, `A & B`), sequence diagrams (participants, actors, arrow kinds, notes, self-messages), state diagrams (`[*]` start and end, labelled transitions, named states) and journeys (title, sections, scored tasks with actors). Rust parses and lays them out, so no Mermaid runtime ships.
- Layout: flowcharts and states use a light Sugiyama (longest-path ranks with cycles set aside, four barycentre sweeps, elbow connectors through rank gaps). Sequences use columns and rows; journeys use section bands, a score line and task cards.
- Output is ordinary layers in a new frame, placed right of the page's frames: each box is a text layer named by its label, each connector an SVG layer named `From → To`, each edge label its own layer. Everything moves, restyles and undoes like the rest of the canvas. Unsupported diagram kinds (pie, gantt…) are refused by name.
- Clippy found that `->` and `-->` sequence messages always drew arrowheads; in Mermaid they are plain lines, and now draw as such.

## D-165 · Materials and shader layers (step 11, milestone 4)

- *Settings, checked in Rust:* `set_material` takes `kind` (frosted, glass, tinted, grain, shader), `preset`, and blur, saturate, tint, tint-amount, thickness, bezel, refraction, rim, rim-angle, dispersion, glow, shadow, grain, contrast, shader, colors and speed. Each is range-checked and normalized, colours by the CSS validator; unknown settings are refused.
- *Presets are tokens:* five built-ins (Clear, Regular, Frosted, Tinted, Dark), plus Material tokens (`kind:glass;blur:6;…`, checked setting by setting). A layer names a preset and overrides what it wants. "Save as preset" in the inspector makes a token from the layer's resolved settings.
- *Liquid glass is real refraction:* a Worker builds each layer's displacement map from its rounded-rect signed distance field (a lens profile inside the bezel, nothing in the centre), at most 320 px and cached by size and shape. An SVG filter per layer (frost, displacement, optional three-channel dispersion, saturation) is injected into the frame document (D-031) and used as `backdrop-filter: url(#…)`; rim, inner glow and shadow are inset and outer shadows. The browser preview and the player show the same thing. Rust's fallback CSS (frost plus rim) is what agents' screenshots show, and the `materials` guide tells them so.
- *Legibility layer:* with `contrast: on`, the frame measures what is behind the layer (samples images through a canvas, reads background colours and gradient stops) and sets `--b-scrim`, the least black or white veil that gives its text 4.5:1. It is drawn as an inset shadow under the content. Static documents keep the last values the canvas computed only on the canvas; exports (step 13) will compute their own.
- *Grain* is an SVG noise tile layered over the layer's own background (a gradient is kept under it), with overlay blending.
- *Shader layers (D-030):* Beryl's own WebGL2 renderer (mesh gradient, aurora, noise field; up to four colours; speed) draws the layer into an image used as its background, at most 360 px on the long side. The canvas, screenshots and exports therefore show the same pixels, and the still is the static fallback. While a frame plays (selected or live), moving shaders re-render about 12 times a second; without WebGL2 they draw as a gradient of their colours.
- *Budget:* eight liquid-glass layers over a gradient, one moved every frame for two seconds: p50 16.7 ms, p95 16.8 ms in Chromium (every frame at 60 Hz; the extra 0.1 ms is vsync timestamp jitter, so the PERF assertion allows 0.5 ms). It is asserted with PERF=1 like the other budgets.

## D-166 · The review layer: comments that direct agents (step 11, milestone 5)

- *Comments are project data:* a `comments` project map, numbered per project in Rust (an update keeps its number and creation time). Each has an anchor (a layer, a point or a region in a frame, in frame coordinates), a kind (comment, note, question, annotation, sticky), a status (open, queued, working, needs review, resolved, reopened), replies, and the agent, chat and before/after checkpoints of the turn that worked on it. Checked in `review::check`.
- *Pinning:* press C (or the comment tool), then click a layer to pin to it, or drag to pin to a region. The pin follows the layer as it moves or reflows. A comment on a deleted layer stays, marked "Layer removed", and keeps its last place.
- *Context is captured when written:* the layer's path, a short style summary, its text, and a crop of the area. Nobody has to explain what "this" is.
- *Comments direct agents:* "Send to agent", or `@agent` in the comment, starts a background turn scoped to the anchor. The agent claims it first, changes only that, and calls `reply_comment`. "Send N comments" gives the open ones to one agent in order, or to one agent each in parallel. The turn's checkpoints become the comment's: Accept resolves it, and Revert undoes that turn's changes only (D-148), keeping later edits, and reopens it. A follow-up in the thread continues the same chat.
- *Agents use the layer too:* `list_comments`, `reply_comment`, `add_comment` (a note on the canvas) and `ask_user` (a question with optional choices). The agent waits up to `wait` seconds for the user's answer, which is a quick reply in the thread.
- *Annotations:* pen, arrow, box, marker and callout drawings, plus sticky notes, live on their own layer, and Shift+C shows or hides them. A drawing goes to the agent as part of the instruction.
- *Review panel:* filters (open, all, mine, agents, hand-off), J and K to move, Enter to jump; Copy as Markdown (hand-off notes first). Hand-off notes are also added to DESIGN.md.
- *Change review for any turn:* "Review changes" on a turn card shows the frames it touched, before and after, side by side, as a slider or as an onion skin, with the changed layers outlined. The changes are grouped (added, removed, text, layout, colour, other), and each can be rejected on its own. `revert_some` puts back only the chosen layers from the before snapshot, so the others stay.
- *Budget:* the annotation SVG is only mounted when there are drawings. An empty full-canvas layer cost every frame during drags (p50 went from 16.7 to 33.3 ms in the glass budget test); without it the test holds at 16.7 / 16.8 ms.

## D-167 · The linked repo: read freely, run and write with consent (step 12, milestone 1)

- *The link is per machine:* a project links to a folder on this computer, kept in app.db (`repo_links`), not in the `.beryl` file. The same project on another machine links its own checkout.
- *Linking is read-only, so agents may do it:* `link_repo(path)` needs no confirmation. Running the dev server (`allowDev`) and changing files (`allowWrite`) are consents the user gives in the Code tab. They belong to the folder: linking another folder clears them. Beryl never touches the repo's `.git`.
- *The scan* (Rust, `beryl_core::repo`) walks up to 6000 source files (skipping dot, underscore and build folders; 512 KB per file) and reads frameworks, styling, the package manager (lockfile, else Corepack's `packageManager`) and dev scripts from package.json. Tokens come from CSS custom properties (`:root`, `html` and `@theme` as light; `.dark` and `[data-theme=dark]` as dark), resolved through `var()` chains, from W3C token JSON (with `{a.b}` aliases), and from literal values in `tailwind.config.*`. Each token carries its `file:line`. Components are React (function, const, forwardRef, memo, default exports), Vue and Svelte, with props read from their types, and cva variants with their defaults. A scan of a large real repo takes 0.2–1 s and is cached for 20 s, because agents ask several questions in a row.
- *Agent tools:* `link_repo`, `get_repo`, `read_repo_tokens` (with `import: true`, the tokens join the design system in the `repo` group under the names the code uses, so `var(--name)` in a frame matches the app), `list_repo_components`, and `read_repo_component` (source capped at 300 lines, where it is used, and the Beryl components linked to it).

## D-168 · Copy as code (step 12, milestone 2)

- *One generator, in Rust:* `beryl_core::codegen` turns a layer's serialized HTML into clean HTML, JSX (style objects), or JSX with Tailwind v4 classes. Agents use `get_code(id, format)`, and the Code tab shows the same output with a Copy button.
- *Clean:* Beryl's `data-b-*` markers and editing attributes are dropped. The top layer loses its canvas position, and a frame gets its canvas size (frames keep it outside their style).
- *Tailwind:* the mapping is ported from Straye's `stylesToTailwind` (credited in NOTICE). Even pixel values go on the spacing scale, tokens become their short names in their namespace (`bg-brand`, `rounded-card`), other tokens use `(--name)`, and the rest use arbitrary values. Anything without a clean class (layered backgrounds, custom properties, borders as shorthand) stays inline, so the code renders the same as the canvas. When `background` and `background-color` both set the colour, the later one wins, as in CSS.

## D-169 · The dev server and app preview (step 12, milestone 3)

- *Consent first:* Beryl runs the linked repo's dev command only after the user ticks "Run the dev server" (D-167). Without it, `start_dev_server` and `preview_app` refuse and say what to ask the user. If the user already runs the app and its URL answers, that URL is used and nothing is started.
- *The process:* the command runs through the shell in the repo folder, with no window, the app's `GIT_*` variables removed, and `BROWSER=none` so nothing opens a browser. Beryl keeps the last 300 output lines (ANSI stripped) and takes the first local address printed (`0.0.0.0` and `[::]` become `localhost`). It waits until something answers there on IPv4 or IPv6; the address is saved on the link. If the server exits first, the call returns at once with its last lines. Stop kills the whole process tree (`taskkill /T`), and Beryl stops every server it started when it quits.
- *`preview_app(path, widths, height, full)`:* a hidden window (as in D-159's site measuring) loads the app, stays on its origin, refuses new windows, and is captured at up to four widths, each as its own image. The first screen is the default; `full` captures up to 8000 px. With the images come console errors (caught from the first script on), how far the page scrolls sideways at each width and the outermost elements that stick out, and the page title. That is what an agent needs to check its own code change.
- *Tools:* `start_dev_server`, `dev_server_status` (the output lines, where build errors show), `stop_dev_server` and `preview_app`, in the `repo` group. The Code tab shows the server's state, Start/Stop and its output.

## D-170 · Pulling a section of the app onto the canvas (step 12, milestone 4)

- *`pull_section_from_app(selector, path, width)`:* the app is opened in the hidden preview window (D-169) at the width asked for. A script reads the element with its computed styles and writes only what differs from the browser's defaults (taken from a clean iframe). Inherited properties are written only where they change, except on form controls, which do not inherit font. Sizes are written for images and other replaced elements, empty boxes, absolutely placed elements, and boxes narrower than their parent, so the layout stays in flow (flex, grid, blocks) instead of being frozen into positions.
- *Self-contained:* classes, scripts and event handlers are left behind. Images and single background images are redrawn through a canvas into PNG data (at most 1600 px a side), so the frame keeps them when the dev server stops. Inline SVG is copied with `currentColor` resolved. What cannot be copied is reported: `::before`/`::after` content, images from other origins without CORS, layered background images.
- *Tied to the design system:* a colour that is exactly a colour token's value becomes `var(--token)`. With the repo's tokens imported (D-167), a pulled section uses the same tokens as the code.
- *Into the canvas:* a new frame of the section's size, placed right of the page's frames, filled through the ordinary sanitizer (whatever it drops is reported), so the result is ordinary editable layers.
- *Code from pulled layers:* computed styles spell every side out, so `get_code` merges four equal longhands into the shorthand (border width, style and colour, radius, padding, margin, inset, and gap and overflow pairs) before mapping classes.
- *Servers do not outlive Beryl:* the dev server runs in a kill-on-close Job Object on Windows. Even when Beryl is killed rather than quit, Windows ends the server's whole tree (checked: the port is free after a forced restart).

## D-171 · Writing to the repo, with undo (step 12, milestone 5)

- *Consent:* `push_to_code` and `write_repo_file` refuse until the user ticks "Let agents change code" (D-167), and say what to ask for. The tick shows at once in the panel and is undone if saving fails.
- *A journal, not shadow git:* BUILD planned shadow-git checkpoints, which suit agents that edit any file by their own means. Here only Beryl's tools write, so Beryl knows each write exactly. Each one is recorded in app.db (`repo_changes`): who wrote it, the path, what was there before (or that the file was new), and a hash of what Beryl wrote. That makes undo exact without another git store beside the repo, and the repo's `.git` is never read or written (checked: every file time under `.git` is unchanged after a write and its undo).
- *Undo is safe:* a file goes back (restored, or deleted if Beryl created it) only if it still holds exactly what Beryl wrote. A file changed since is kept as it is, reported, and marked so later "undo latest" runs pass it by (it can still be undone by id). Without ids, `undo_repo_changes` takes back the caller's latest run of writes (none undone, at most 30 minutes apart).
- *Where writes may go:* paths relative to the repo, checked through the nearest existing folder so links cannot lead out. Never `.git`, `node_modules`, build output (`dist`, `build`, `.next`, `.svelte-kit`, `.turbo`, `target`), lockfiles or `.env*` files. Text only, at most 1 MB.
- *`push_to_code(id, path, format, name)`:* writes `get_code`'s output (D-168) as a component file, refusing to replace an existing file without `overwrite: true`, and notes `beryl-asset:` images the repo needs copies of. Agents then edit it with `write_repo_file` to use the repo's own components. The Code tab lists recent changes with Undo and Undo latest.

## D-172 · Agent pass: the rest of the review tools and the repo guide (step 12, milestone 6)

- *Review tools BUILD listed:* `get_comment` (one comment in full: context, drawing, replies with times, the layer it is on, and its turn's checkpoints; by id or by its pin number), `resolve_comment` (resolved or reopened, with an optional closing reply), and `create_annotation` (an arrow, box, pen line, marker or callout drawn on a frame in frame coordinates, as the user's annotations are, so an agent can point at what it means). `get_turn_diff` gives a turn's changes layer by layer with their groups and fields. The turn is chosen by comment, turn id or before/after checkpoints, else the page's latest finished turn. It only reads the turn's own checkpoints and never makes new ones.
- *Guide:* `canvas_guide("repo")` gives the order that works: read (tokens, components), see (preview), start from what ships (pull), write back with consent, undo per write.
- *Errors agents can act on:* `apply_ops` now parses op by op, so a bad op is named (`ops[1] (delete): missing field ids`) with the rule (delete and set_material take `ids`, insert_html `parent`, every other op one `id`). Before, the message gave the whole batch one error and an example that contradicted it.

## D-173 · Export: one scene for every vector format, the print engine for PDF (step 13, milestone 1)

- *The scene:* `export/scene.js` walks the frame as the browser drew it, in the hidden render window: boxes (fills, gradients, per-corner radius, borders, outlines, shadows, clips, layout), text lines (one per line box, with the measured baseline, so wrapping is the browser's), images (as data), inline SVG, and regions no vector format holds exactly (backdrop blur, filters, blend modes, masks, clip paths, rotations, conic gradients, video) marked `raster` with the reason. Rust (`crates/core/src/scene.rs`) turns it into SVG and PPTX, and the Figma encoder will read the same tree. Raster regions are cropped from a 2× PNG. Every vector export returns a report: how many layers stayed vector and which became pictures, and why.
- *PDF is Chromium's printer:* a hidden window on `about:blank` (an app page's CSP header would outlive the swapped document) gets the frames as one document, each frame its own named `@page` of its own size, then `Page.printToPDF` through the DevTools protocol. Text stays text and selectable. Print drops backdrop blur, so glass layers are first captured and painted in as their own pictures.
- *Code and HTML:* the HTML export uses the canvas's own base CSS, keeps only the ids its rules need (`data-id`), maps hidden layers to `hidden`, inlines fonts as data and wraps glass in `@supports (backdrop-filter)` with a solid fallback (`material::export_css`). Measured: the exported page differs from Beryl's PNG of the frame in 0.008 % of pixels.
- *Share:* one offline HTML file with a small player (overview, viewer, states, prototype links, keyboard), frames in script-free sandboxed iframes.
- *Pictures:* PNG, JPG (flattened on white), lossless WebP, AVIF (rav1e at speed 8: 4 s for a 1440×1024 frame; rav1e and ravif build optimised in dev). `zip` 9 writes PPTX (2.x had extraction advisories); libfuzzer-sys, pulled in by rav1e, is NCSA (permissive), now allowed in `deny.toml`.
- *Files never clobber:* exports into a folder take a free name (`name-2.svg`); a path chosen in the save dialog is replaced as asked. Tailwind is `Name.tailwind.tsx`, beside the JSX `Name.tsx`.
- *Dialog:* Export (action row menu, command palette) picks a kind (Picture, Vector, Code, Share), a format, size and quality, and frames (the selection, or all); the preview follows the row under the pointer or focus. `.fig` stays out of the list until the encoder exists.
- *Also fixed:* the spacing handles covered a live frame ("Try it live", D-158), so clicks on a working control never reached it; they now step aside as the selection overlay does. The Linked repo panel's consents are switches with a sentence each, and the dev server is a status row (D-169).

## D-174 · Import: images, SVG, HTML paste and web pages (step 13, milestone 2)

- *Pictures and SVG* (`src-tauri/src/import.rs`, `src/canvas/importing.ts`): `import_images` (file picker or explicit paths) and `import_image_data` (base64 bytes for pastes and drops) store pictures as `beryl-asset:<file>` via `mcp::assets::import_asset_bytes` and return sanitized inline SVG markup so SVGs stay editable vector layers. Pasting images/SVG (`src/canvas/clipboard.ts`) places them into the selected frame; dropping a picture (`src/shell/TasteDrop.tsx`) offers "Place on canvas" alongside "Extract a taste" and creates a frame at the drop point when dropped on empty canvas.
- *Web pages:* `read_webpage` / `import_webpage` reuses `devserver::pull` (D-170) in the hidden preview window, checks `Arc<AppState>::online_assets()`, and tokenizes exact colour matches against the project's tokens. Exposed via the Import menu's `WebImportDialog` (Desktop/Tablet/Phone widths) and as the ask-first MCP tool `import_webpage` (`mcp/tools.rs`, using `place_pulled`).
- *Verified live:* `import_images` (PNG + SVG paths), `import_image_data`, `WebImportDialog`, and MCP `import_webpage` with the interactive Allow consent prompt in the desktop app (`data-agent4`), plus `e2e/import.spec.ts` (3 tests) and Rust unit tests (`import::tests`).

## D-175 · UI review fixes: cap-centred labels, active Windows backdrop, glass contrast and panel polish (2026-12-09)

- *Cap-centred labels:* replaced the old `--label-nudge` padding with `<span class="cap">` (`text-box: trim-both cap alphabetic` in `base.css`) across `Button`, `Segmented`, and `IslandTabs` (`LeftIsland.tsx`, snapped with `snapToPixels`), never putting `overflow: hidden` / `truncate` on `.cap` so descenders never clip. Measured at 125% DPI in the live app.
- *Windows glass backdrop stays frosted when unfocused:* `src-tauri/src/backdrop.rs` subclasses the main window (`Win32_UI_Shell`) and answers `WM_NCACTIVATE` as active while visible and not minimized (Glint's pattern).
- *Glass & menu contrast:* tinted `.field-search` borders from `--text`, raised inactive title-bar tabs on glass to 84% `--text`, strengthened `--accent-subtle` on light glass (`glass.css`), removed the unconditional right fade mask on `.tab-label` so short tab titles like "Page 1" stay crisp, and switched the Review panel's disabled send button to `variant="secondary"` so it stays legible on dark glass (plus `Escape` closes the Review panel).
- *Panel & control consistency:* rebuilt Assets → Kits as quiet grouped rows with an "Insert in" sun/moon toggle; flattened Linked repo (`Repo.tsx`) with proper singular/plural counts and a non-truncating Dev server status line; switched `FrameReview`'s 4-option Approval radiogroup (`DesignExtras.tsx`) to a 2×2 grid so labels never collide at 248 px width; added `border-radius: var(--r-control)` to `.field` so Share and Task board inputs match every other rounded control; redesigned Export dialog, Review popover, Brief, System Theme/Screens, and Share → Host; prevented `scrollIntoView` from sliding the shell via `overflow: clip`; collapsed dash runs in export filenames; fixed `codegen.rs` SVG Tailwind width/height classes and mojibake in `mcp/kits.rs`. Also made Vite/Playwright dev port configurable via `BERYL_DEV_PORT` (default 5180).

## D-176 — Figma import, honest report, and missing-font swaps (2026-12-09)
- **Context:** Step 13 needs real Figma `.fig` and clipboard `(figmeta)`/`(figma)` import with per-node fidelity reporting, missing-font recovery, and agent access over MCP.
- **Decision:** Vendor `open-pencil-fig` (MIT, credited in `NOTICE` and `LICENSES/MIT-open-pencil.txt`) under `src-tauri/crates/fig`, extended with `container::read_archive_images` and `Document::blobs`. Implement the mapper in `src-tauri/src/figma/map.rs` (variables/styles → tokens, auto-layout flex/grid, constraints, rich text + mixed runs, fills/gradients/archive images, strokes, drop/inner shadows + blurs + Figma Glass → Beryl `SetMaterial`, vector `commandsBlob` → inline `<svg>`, per-node `exact | approximated | rasterized | failed` status) and `report.rs` (in-memory report store + missing-font swap suggestions against Beryl's bundled OFL faces). Expose Tauri commands (`import_design_file`, `import_design_bytes`, `import_figma_clipboard`, `get_import_report`, `apply_font_swaps`) and MCP tools (`import_figma` with ask-first consent on local file paths, and `get_import_report`). Add `src/shell/ImportReportDialog.tsx` + `src/shell/importReportStore.ts` (summary metrics, All/Attention/Exact filter, click-to-select-and-zoom, missing-font swap dialog), clipboard Figma detection in `src/canvas/clipboard.ts`, canvas `.fig`/`.pen`/`.sketch` drops in `src/shell/Canvas.tsx`, and menu/palette actions.

## D-177 — Rust Kiwi encoder for `.fig` export and Copy for Figma (2026-12-09)
- **Context:** Step 13 requires `.fig` export and Copy for Figma without shipping a Node runtime or shelling out.
- **Decision:** Implement a self-describing Rust Kiwi binary schema + message encoder (`src-tauri/src/figma/encode.rs`, following OpenPencil's MIT Kiwi reference) writing zipped `.fig` archives (`canvas.fig`, `meta.json`, `images/*`) and `(figmeta)`/`(figma)` clipboard HTML from `beryl_core::scene::Scene`. Wire `export_fig` into `export::run` (`Format::Fig`), re-enable `Figma file (.fig)` in `ExportDialog` Share list, Export menu hint, and MCP `export` tool, and expose `copy_for_figma` (clipboard HTML + SVG fallback) in the Export menu and Command Palette.

## D-178 — `.pen` and `.sketch` readers (2026-12-09)
- **Context:** Step 13 calls for peer-format readers alongside `.fig` using the same honest import report and missing-font pipeline.
- **Decision:** Add `src-tauri/src/figma/pen.rs` (pen.dev `.pen` JSON: variables with light/dark themes, reusable `ref` expansion, flex/padding/gap, text, vector paths) and `src-tauri/src/figma/sketch.rs` (`.sketch` zip archives: shared swatches → tokens, artboards, text, bitmaps, shapes, fills, borders, shadows, blurs). Both share `import_design_file`, `import_design_bytes`, canvas drop, MCP `import_figma`, and `ImportReportDialog`.

## D-179 — `evals/figma/` fidelity corpus and CI gate (2026-12-09)
- **Context:** Prevent regressions across Figma, `.pen`, and `.sketch` import/export.
- **Decision:** Populate `evals/figma/` with 22 `.fig` cases (6 real Figma-authored `.fig` fixtures from OpenPencil MIT plus 16 Beryl-encoded feature/stress cases including a 1,000-node stress frame) and 6 real `.pen`/`.sketch` peer fixtures. Enforce in `src-tauri/tests/figma_corpus.rs` (run in `cargo test --workspace` in CI) and `evals/figma/run.mjs`: `>= 20` `.fig` cases, `0` failed nodes, `>= 95%` exact nodes (2,580/2,696 = 95.70% exact), and `< 1.5 s` for the 1,000-node stress frame (312 ms in debug). Live MCP `.fig` export → re-import visual round-trip verified at 0.158% pixel diff (`< 1%` target).

## D-180 — Light-glass contrast overhaul, narrow-interface controls, and OpenPencil-inspired workflows (2026-12-09)
- **Context:** User review highlighted poor legibility on light glass, cramped 4-option `Segmented` controls in narrow 260 px inspectors, visual crowding in `ImportReportDialog` and the `Code`/`Repo` inspector tab, and requested integrating well-suited aspects from OpenPencil.
- **Decision:** Add luminous frosted light-glass surface veils (`--titlebar-glass`, stronger `--panel-glass` and `--glass-base`, darker alpha `--border`/`--hairline`/`--switch-off`, stronger dark-charcoal `glassInk` in `src/ui/theme.ts`, light Acrylic alpha `198` in `src-tauri/src/lib.rs`, and balanced dark-glass panel tint). Upgrade `Segmented` (`src/ui/kit.tsx`) with `ResizeObserver`-driven 2-column grid fallback + optional `columns={2}` and unclipped descenders. Simplify `ImportReportDialog.tsx` into one calm fidelity summary line + inset missing-font callout + understated underline tabs, and redesign `Code.tsx` + `Repo.tsx` into properly separated, generously spaced hairline-divided sections (Copy as code, Linked repo with structured Stack/Tokens/Components bar, Dev server, Code changes). Integrate three high-fit OpenPencil workflows: interactive 3×3 auto-layout alignment matrix (`AlignMatrix` in `DesignExtras.tsx`), W3C DTCG `tokens.json` export (`Format::Tokens` in `export/mod.rs`, `ExportDialog.tsx`, MCP `export`), and `convert_design` MCP tool (`.pen`/`.sketch`/`.fig` → `.fig`).

## D-181 — Figma interop that holds in real Figma: thumbnail, paste schema, paragraphs, components and variants (2026-12-09)
- **Context:** Review of step 13 against real Figma. `.fig` exports gave "Internal error during import", Copy for Figma pasted nothing, and wrapped text arrived one layer per line. On import, Figma components came in as plain frames, bound colours as raw values, and the report still called them exact.
- **Decision:** Every finding below was confirmed by importing and pasting into real Figma (a separate signed-in browser profile, driven over CDP).
  - **Export:** `.fig` always carries `thumbnail.png`, which Figma requires. Images are named by SHA-1.
  - **Paste:** Copy for Figma re-encodes its message by name into Figma's own schema (`figma/kiwi_write.rs`, OpenPencil's compiled `fig.kiwi`, MIT) at version 106. Figma's paste reads only its own field ids; a `.fig` file works with Beryl's schema.
  - **Paragraphs:** the export scene records each text node's lines as one paragraph (`para`), with its CSS alignment, line pitch and content box. Figma gets one text layer per paragraph, wrapping where the page wrapped.
  - **Components on import:** Figma main components become Beryl components. A top-level component becomes a frame holding the main layer.
  - **Instances on import:** each Figma instance is adopted as a real instance (`Project::adopt_instance`): layers pair by tree position, and whatever differs becomes an override. Where a copy swapped a nested instance or filled a Figma slot, that main layer becomes a slot.
  - **Variants on import:** a component set of `Prop=Value` variants becomes one component with variant properties, with each variant's differences stored as deltas (`add_variant_from`). Variants whose layers differ come in as components of their own, and the report says so.
  - **Bound colours:** colours bound to Figma colour variables import as `var(--token)`.
  - **Core fix:** making a layer a slot now keeps what existing instances hold there; before, reconcile deleted it.
- **Proof:**
  - `figma_corpus` imports each file with and without linking and requires identical HTML (declaration order aside).
  - Every corpus instance links; the corpus stays at 95.70% exact.
  - Core tests cover adoption, overrides, slots and variants.

## D-182 — Connect AI for external clients, and the first-run welcome (2026-12-09)
- **Context:** BUILD §6 (External MCP clients) and §14 step 14. The goal is one-click setup for Claude Code, Codex, OpenCode, Pi, Grok Build, Antigravity, Cursor, VS Code and Zed, each with its own token and a live status dot, plus onboarding: detect agents, show sign-in states, one-click connect, choose appearance.
- **Decision:**
  - **One way in:** every client reaches Beryl through the stdio bridge `beryl mcp --client <id>`, which reads that client's own token from Beryl's config folder. So no client's settings ever hold a token, and Disconnect (forget the token) cuts a client off even if its settings stay.
  - **Setup per client:**
    - Claude Code is set up with its own `claude mcp add --scope user`.
    - Codex gets a `[mcp_servers.beryl]` TOML table.
    - OpenCode, Antigravity, Cursor, VS Code and Zed get a JSON entry in their own settings file.
    - Pi and Grok Build have no MCP settings Beryl can write: Beryl allows them and shows the command to paste.
  - **Settings files are handled with care:**
    - A file with comments is never rewritten; the entry is shown to paste instead.
    - Every write keeps `<file>.beryl-bak` and replaces the file whole.
    - Other servers and keys are kept.
  - **Status dots** come from each client's last request: green while it works (seen within two minutes), half-green once set up, grey when off.
  - **Placement:** the Connect AI button keeps toggling the agent dock (an established behaviour, with tests). Client setup lives in Settings › Connect AI, the command palette ("Connect AI apps") and the welcome.
  - **Sign-in state:** an agent counts as signed in when its own login file exists. The file is never read; where Beryl cannot tell, the agent shows as just "Installed".
  - **The welcome** (look → agents with sign-in and default choice → connect apps) shows once; Skip or finishing sets `onboarded`.
  - **Testing safely:** `BERYL_CLIENT_HOME` points every settings path at a scratch folder for tests and isolated runs, and the bridge takes `--config-dir` for a Beryl with its own data folder.
- **Proof:**
  - Unit tests cover JSON merge and removal, the commented-file refusal, and Codex TOML replace and removal.
  - `e2e/onboarding.spec.ts` covers all four appearance combinations with axe.
  - The real app, against a scratch home:
    - Connect Cursor wrote the entry and the backup.
    - A tools call through the bridge turned the dot to "working now".
    - Disconnect removed the entry, and the bridge then refused with "connect it in Beryl first".
    - Codex got its TOML table.

## D-183 — The `beryl` command line, the agent skill, `llms.txt` and the MCP Registry manifest (2026-12-09)
- **Context:** BUILD §7 and §14 step 14 (from OpenPencil): a CLI that inspects files and drives the running app, a published agent skill, `llms.txt`, and an MCP Registry listing.
- **Decision:**
  - **Commands:** `beryl tree|find|query|lint|export` live in the same executable as the app and the bridge. Every command takes `--json`; lint exits with code 2 when it finds errors.
  - **Offline**, a command reads a `.beryl` folder directly.
    - `query` takes a selector subset (tags, `#id`, `.class`, `[attr]` with `= *= ^= $= ~=`, child and descendant combinators, lists) and refuses anything more with a pointer to `--app`.
    - `lint` checks what the document says without rendering: contrast between declared colours (WCAG, large-text aware), text under 12px including the `font` shorthand, images without alt, empty frames.
    - `export` makes HTML, JSX and Tailwind through `codegen`. Other formats say they need `--app`.
  - **With `--app`** the CLI is an MCP client of the running app. It uses a token of its own (`beryl-cli`), which the app makes at start and saves with the connected clients. So it needs no setup and holds nothing a connected client doesn't.
  - **Release builds** attach to the parent console, because the app is a windowed binary.
  - **Agent docs:** the agent skill is `skills/beryl/SKILL.md`. `llms.txt` sits at the repo root and is served without a key at `/llms.txt`, since it holds nothing private; `/mcp` still requires a key.
  - **MCP Registry:** `server.json` describes Beryl as an `mcpb` stdio package (`beryl mcp --client {client}`) under `io.github.sanirudh17/beryl`.
    - The repo has no remote configured, so this name and the URLs assume the GitHub account named in NOTICE; confirm them before publishing.
    - The bundle's hash is a placeholder until the release build makes `beryl.mcpb` (step 15).
    - Publishing needs the owner's `mcp-publisher login github`, so it is a release task, not something an agent does.
- **Proof:**
  - Unit tests cover selectors, the offline lint and argument parsing.
  - Every command ran on a real project, offline and with `--app` (strict lint over MCP, an SVG export).
  - `curl /llms.txt` gives 200, and `/mcp` without a key gives 401.

## D-184 — Core-25 tools by default, descriptions under 400 characters, display scaling checked (2026-12-09)
- **Context:** BUILD §7 rule 9 asks for about 25 core tools by default and the rest behind `find_tools`/`call_tool`. Beryl listed 54 of its 111 tools, and three descriptions ran past 400 characters. BUILD §14 step 15 asks for checks at 100/125/150/200% scaling.
- **Decision:**
  - 25 core tools plus `find_tools` and `call_tool` (27 listed). They cover orientation, reading (`get_tree_summary`, `find_nodes`, `get_html`, `get_node_info`, `query_nodes`), seeing (`get_screenshot`), writing (`apply_ops`, `create_frame`, `write_html`, `stream_html`, `update_frame`, `delete_frames`, `claim_nodes`/`release_nodes`), quality (`lint`, `inspect_frame`), `get_design_system`, `get_brief`, `ask_user`, `set_status` and `undo`. Every other tool is still callable by name; the server instructions tell agents to use `find_tools`, then `call_tool`, for a tool a guide names that is not in their list.
  - `set_component_props`, `extract_taste` and `export` were shortened; long rules stay in `canvas_guide`.
  - Display scaling: a 1080p screen at 100, 125, 150 and 200% gives 1920×1040, 1536×832, 1280×693 and the 960×600 window minimum. At each, the page does not scroll, and every button is in the window or inside a panel that scrolls to it.
- **Proof:** `registry_tests` checks 80+ tools, 20–30 listed, `find_tools`/`call_tool` listed and no description of 400+ characters. `e2e/scaling.spec.ts` covers the four scales (screens in `docs/screens/15-release/`). The full e2e suite passes (98).

## D-185 — Release-pass performance: a layer screenshot paints only the layer; evals brought up to date (2026-12-10)
- **Context:** BUILD §7 budgets a single-layer `get_screenshot` at 150 ms. It took 145–218 ms: the frame was rendered, the layer measured, the whole frame re-rasterised at the layer's scale, captured whole, then cropped. Four evals had fallen behind the code: `export` writes files since D-173, a material's `tint` is a colour with `tint-amount` beside it, the task-board hook exists only in the browser preview, and the debugging port was fixed at 9333.
- **Decision:**
  - A layer is captured with `Page.captureScreenshot` and a `clip` at the layer's scale, so Chromium paints only that box and the surface never resizes. If that call fails, Beryl re-rasterises the frame and crops, as before.
  - Evals read the exported file, use `tint` + `tint-amount`, skip seeding when the preview hook is absent, and take the debugging port from `BERYL_CDP_PORT`.
- **Proof:**
  - A layer screenshot now takes 84–114 ms over four runs, and a frame screenshot 102–161 ms (budget 400). Reads are p50 2.2 ms, and writes p50 3.5 ms.
  - All 42 evals pass against the desktop app.
  - Pan, zoom and a 60 Hz agent stream hold p95 16.8 ms per frame on 5,000 layers.

## D-186 — Updates on request, one version, and a written release procedure (2026-12-10)
- **Context:** BUILD §14 step 15 asks for an NSIS/MSI installer, the Tauri updater, a README in the family style, a final NOTICE, and the MCP Registry bundle. The user asked to test the app hands-on before anything is built or released.
- **Decision:**
  - **Updater:** signed with a new key (`~/.tauri/beryl.key`, no password, like the family's other apps), fed by the latest GitHub release's `latest.json`, and installed in passive mode, then Beryl restarts. It checks only when the user presses **Check for updates** in Settings › About, never in the background: Beryl promises no telemetry, and a silent request on every start would contradict that. If the check fails, the user sees one plain sentence; the details go to the log.
  - **Version:** one source, `package.json`. `tauri.conf.json` reads it, the About screen shows it, and the release script stamps it.
  - **MSI:** a fixed WiX `upgradeCode` lets a new MSI replace an old one.
  - **README** follows Seek, Typr and Carbon: centred icon, tagline, badges, Overview, Contents, Download and install, Updating, Building from source, Privacy, License. Biome leaves it alone.
  - **NOTICE** now credits Gui (Apache-2.0), whose patterns Beryl follows without copying code.
  - **Release procedure:** written step by step in `docs/RELEASE.md`. The build, the GitHub release and the registry publish wait for the user.
- **Proof:** in the desktop app, Check for updates reaches the feed and, with no release published yet, shows the plain message within a second. The About screen shows 0.1.0, read from `package.json`.

## D-187 — Kept ACP agents: started ahead, reused between messages (2026-12-10)

Every dock message used to start its agent from scratch: spawn, `initialize`, `session/new`. That took about 6.5 s with OpenCode before the prompt was even sent. Now the agent process and its session are kept (`WarmAcp` in `harness/manager.rs`), as Synara does with its long-lived agent sessions:

- **Ahead of the first message.** Focusing the dock's message box calls `agent_prewarm`, which starts the agent and opens an unused session in the background, at most once a minute per agent and folder.
- **Between messages.** A turn that ends normally hands its process and session back instead of killing them. The chat's next message goes straight to `session/prompt`; model, effort and mode are still applied each turn.
- **Taking one.** The chat's own session comes first, then an unused one for a new chat, then any kept agent for the same agent, program and folder (that one opens a session but skips the start-up).
- **Limits.** At most 2 are kept, each for 10 minutes; dropping one ends its process (kill-on-close job, `kill_on_drop`). Cancelled or failed turns are never kept.
- **The MCP token** stays with the kept agent and is revoked when it goes; a turn's review-verdict state is cleared at turn end (`Mcp::end_turn`).

Measured in the app with OpenCode: the prompt left 36 ms after Enter (was about 6.5 s), and a reply took about 2 s in all. A later turn on the kept session used Beryl's MCP tools correctly.

## D-188 — The Logo Design skill always on; agents find and insert every asset (2026-12-10)

- **Logo skill.** The Logo Design skill (kaankiziltug/logo-design-skill, MIT) is bundled unchanged as `canvas_guide("logo")` and `canvas_guide("logo/<reference>")`, with its licence in the topic and in NOTICE.
  - A short Beryl section on top maps the skill's Python scripts to Beryl's tools: screenshots, a Tests frame, a Concepts frame with `ask_user`, `export` and `search_logos`.
  - Its scripts and its 1,400-logo library (other companies' trademarks) are not shipped.
  - **Always on:** the MCP instructions tell every client to read it before any logo, mark, monogram, app icon or favicon work. The dock adds the same line to any message about logos or branding, so ACP and Direct agents get it even when they ignore server instructions.
- **Assets for agents.** Two new default tools (core tools 27, was 25):
  - `search_assets` searches everything the Assets panel holds: design-kit patterns (Keyline & Frost and the rest), the project's components, icons, brand logos, backgrounds and materials.
  - `insert_asset` places any result. A pattern goes into a frame, or into a new padded frame as the panel does. A component goes in as an instance, an icon or logo as SVG, a background onto a frame and a material onto layers. A photo URL is imported first, and the user is asked.
  - Each kind goes through the tool the agent would otherwise call, so permissions, undo and review are unchanged.
- **Importer fix found on the way.** A flex or grid container whose children were all inline tags (a nav's `<span>` links) was stored as one run of text: the spans merged, and the gap between them was lost. This affected the panel's own inserts too. Such children now stay separate layers; prose inside a flex box stays rich text.

## D-189 — Shapes export as shapes; platform and website guides; trackpad zoom; background work (2026-12-10)

- **Transparent export.** The render window's WebView2 ground is now transparent, so whatever a frame leaves empty stays empty in PNG, WebP and AVIF: a rounded icon on a transparent frame exports as its own shape, with no white corners. JPG has no alpha and still fills with white.
  - A new **Trim transparent edges** option (Export dialog; `export(trim: true)` for agents) crops a picture to its drawn pixels, so nothing needs trimming by hand.
  - The prototype player no longer puts a white card under frames. Its iframe uses the light colour scheme, as canvas frames do, because Chromium paints an iframe white when its scheme differs from the dark app around it. Its shadow follows the frame's shape.
  - The Export dialog had two older faults, which square and tall frames exposed:
    - Its preview overflowed the stage, because `max-height` has nothing to resolve against in an auto grid row. The stage and the thumbnails now use flex boxes of definite size.
    - Its thumbnails showed only a frame's top-left corner, because a render surface smaller than the window minimum is cropped. Pictures below 1× are now laid out at 1× and painted smaller, as `render_html` already did.
- **Design guides agents load by task.** These are bundled, with their MIT licences appended:
  - `web-interface`: Vercel's Web Interface Guidelines, without the install section.
  - `web`, `android`, `ios` and `macos`: from the Platform Design Skills pack (Material Design 3, Apple HIG and WCAG 2.2 rules). A Beryl preface gives the frame sizes for each platform and says to take the numbers, not to paste Kotlin or Swift.
  - `website` (personal, portfolio and product sites) and `windows` (Fluent 2) are written for Beryl.
  - The workflow's routing step sends website work to `website`, `web-interface` and `web`, and platform apps to their topic.
  - taste-skill (MIT) was read but not bundled: it runs on its own Node scripts and assets, which the canvas does not have. Its structural ideas inform `website`.
- **`new_project`.** Agents can make a fresh canvas (a new project in a new tab), as the user's New project does. Project creation is one workspace method shared by the command and the tool.
- **Two-finger scroll zooms.** Precision touchpads send whole-number vertical deltas that looked like mouse-wheel notches, so one swipe mixed zooming and panning. A vertical swipe now zooms around the pointer, a sideways swipe pans, and a pinch zooms. Settings › Canvas › Two-finger scroll switches swipes back to panning.
- **Work continues in the background.** All of Beryl's webviews start with the same arguments, which turn off timer throttling, renderer backgrounding and occlusion. A held Web Lock keeps the page from being frozen. Agents' writes render while Beryl is minimised; measured, a frame rendered 0.3 s after a write.
  - "Keep Beryl on top of other windows" is a command.
  - The taskbar flashes when an agent finishes while Beryl is not focused.
- **Kit buttons reset the browser's default button styles** (border and font). The frost navbar's "Sign in" showed a bevel and the system font. 16 buttons are fixed, and a test keeps them so. Inserted patterns keep their designed width.

## D-190 — Design skills bundled (Impeccable, taste-skill, UI UX Pro Max, frontend-design); Solid Glass kit; Export dialog laid out by section (2026-12-10)

- **Design skills as guide topics.** Each is bundled unchanged, with its licence after every page and a Beryl preface that maps its tooling onto Beryl's:
  - `impeccable` and its 41 playbooks as `impeccable/<name>` (Apache-2.0, with its NOTICE). PRODUCT.md and DESIGN.md become `get_brief`, `get_guidelines` and `get_design_system`; `impeccable shot` becomes `get_screenshot`; the detector becomes `inspect_frame` and the audit playbooks. The launcher, live mode, hooks and the font index are not included.
  - `taste` and its 22 references as `taste/<name>` (MIT). This reverses D-189's call: its scripts are still left out, but each one now has a Beryl equivalent in the preface (deal → `search_design_data`, photos → `search_images` and `import_asset`, gate → screenshots and `inspect_frame` at four widths). The Stop hook in its front matter, a shell command for Claude Code, is removed.
  - `frontend-design`: Anthropic's skill (Apache-2.0).
  - `ui-ux-pro-max` with `quick-reference` and `pro-rules` (MIT). Its `search.py` becomes a new tool, `search_design_data(domain, query, limit)`, over the bundled CSV database (11 tables: products, styles, colours, typography, landing, charts, UX, icons, motion, app interface, UI reasoning).
    - Searching is keyword scoring, with name and keyword columns weighted 3 to 1.
    - `design-system` follows the matched product row's own links (its named styles, its palette, its landing pattern, its reasoning rule's typography mood) instead of matching each table separately, so a portfolio no longer gets a finance dashboard style.
  - The workflow's routing step, the topic list, `canvas_guide`'s description and the Beryl skill name them all.
- **Solid Glass** (deeplethe/solid-glass, MIT): smoked glass whose material is all at the edge.
  - Its oklch colours are converted to sRGB and redrawn as a design kit of six patterns in light and dark: Card, Menu, Composer, Ask card, Tool steps and a whole Agent workspace. They pass the sanitizer with nothing dropped.
  - Two material presets, `solid` and `solid-dark`, give any layer the frosted pane.
  - The `solid-glass` guide holds its material document, plus the exact edge recipe and colours for both themes.
  - No code of it is bundled.
- **Export dialog, laid out by section.** The right column is now Kind, Format, "In the file" (two or three lines on what each format keeps and what it turns into pictures), Options, and a "Save to" block at the foot. It was a tight stack with empty space below.
  - The frame strip has no scrollbar: arrows on either side and the mouse wheel move it, and fades mark the hidden frames. A native scrollbar there ignored the app's thin, auto-hiding style.

## D-191 — Lens open is the app icon; switches size by content; sliding palette highlight; the Activity dot means unseen; the render window closes when idle (2026-12-10)

- **App icon.** Lens open, chosen by the user, replaces the flat squares in `src-tauri/icons` (Windows `.ico`, macOS `.icns`, Store and PNG sizes; mobile sets are not kept). A running Beryl shows the new icon once it is rebuilt from this commit; a taskbar pin may keep the old picture until Windows refreshes its icon cache.
- **Stretched switches size by content.** Each option gets its own width plus an even share of the spare room, instead of equal slots with 4 px of padding. "Tablet 834" and "Phone 390" no longer touch, and they stay on one line. A switch option can carry a dimmed `hint`: the breakpoint switch shows each screen's width that way.
- **The Review filters (Open, All, Mine, Agents, Hand-off)** are the sliding switch, like In order / In parallel, instead of five buttons.
- **Export, Picture tab.** The picture formats now say what the file holds, like the other tabs. Options sit in one card with evenly spaced rows and a hairline between them. "Save to" has more room.
- **Command palette.** One highlight slides to the selected row, for both arrow keys and the pointer, and the list scrolls smoothly. Reduced motion turns both off.
- **Open a folder** uses a folder with a lens, the pair of New project's folder with a plus. The open-folder glyph is gone everywhere.
- **The Activity dot** now means "agent activity since you last looked", and opening the panel clears it. It used to count agents present on the project, and an outside agent (Claude Code, Codex) never ends a turn there. That kept the dot lit with an empty feed, and looking at the feed could not clear it.
  - Agents with no call for 60 s now drop out of presence, which also frees their colours.
  - The presence layer re-renders only while an agent is there.
- **Memory.**
  - The hidden render window used to stay open for good after its first use, holding its last page (up to 8192 px a side). It now closes after 90 s without a render, which frees about 260 MB (measured: 715 MB down to 453 MB for the whole app). It reopens on the next render.
  - Measured on the dev build with 10 canvas frames open, idle: about 455 MB private in 8 processes (GPU process 205 MB), and no CPU use over 30 s.
  - Fifteen rounds of opening and closing the palette, the Export dialog and Activity left the JS heap and the DOM flat, so nothing leaks.
  - A hot reload of `main.tsx` used to mount a second React tree over the first in development. It now renders into the one root.

## D-192 — Steady switches; "Save to" moves into the Export button (2026-12-10)

- **Switch widths no longer move.** D-191's content-based widths depended on when the font arrived: the highlight was measured before it did, so "Picture" started too slim. Its overflow check could also fold the Export tabs into a 2×2 grid when the window was a little narrower, and switching tabs undid the fold.
  - Stretched options are now equal, with a minimum of their own label and padding. "Tablet 834" and "Phone 390" still keep their room on one line.
  - The highlight re-measures when the chosen option changes size.
  - A switch can now be marked `oneRow`. The Export dialog's Picture / Vector / Code / Share is, so it never becomes a grid.
- **"Save to" is a second thought, not a section.**
  - Export is a split button. Its main part saves as last chosen: it asks each time by default, or "Export to folder" once you have chosen that.
  - The arrow opens a small menu: Choose each time… or Project folder, with its path.
  - This removes the Save to block, so the Picture tab no longer overflows the column at 125% scaling.

## D-193 — Tabs move by dragging; a monochrome mark shows an agent at work (2026-12-10)

From the Cape study (`docs/superpowers/specs/2026-12-10-cape-and-skills-design.md`).

- **Tab dragging works on Windows.**
  - The tabs used HTML5 drag-and-drop, which never reached the page: Tauri's file-drop handler takes OS drags first. Reordering silently did nothing.
  - Tabs now move with pointer events (`useTabDrag`). After 4 px the tab follows the pointer within the strip, and the tabs it passes slide aside by its width (160 ms, none with reduced motion).
  - Release keeps the new order. Escape puts the tab back. A drag never counts as a click.
  - Ctrl+Shift+PageUp/PageDown moves the focused tab, as in browsers.
- **The agent mark.** The user asked for something just visible, in colours that suit the monochrome theme.
  - It replaces the accent dot that pulsed on background tabs only.
  - A short arc travels round a faint ring in the theme's own ink: 18% for the track, full ink for the arc, 0.9 s a turn.
  - It takes the page icon's place while a turn runs, like a browser's loading mark over a favicon, so it shows on the active tab too and never changes a tab's width.
  - Rejected, after an Impeccable critique and checks at 125% scaling:
    - Three dots after the name read as a "more" menu beside the close mark.
    - A 2×2 dot square read as a drag grip, now that tabs drag.
    - A CSS-masked ring stepped at 125%; the SVG arc anti-aliases cleanly.
  - Reduced motion shows the ring still.
- **Follow-up (reported in use):** after a reorder, the sliding highlight stayed on the active tab's old place, so it marked the wrong tab. It only re-measured when the active tab or the count changed. Released tabs also replayed their drag offset from their new slots and slid across each other's labels.
  - Now the highlight re-measures on any order change.
  - On a reorder every tab snaps into its new slot in the same frame, with transitions off for that one change (`useTabSettle`). A glide from the release point was tried first; in use it read as the tab wandering off after being placed, so it went. The highlight appears on the new place rather than sliding there.
  - A dragged tab is always a raised chip, so it covers the labels it passes.
  - `e2e/tabs.spec.ts` checks the highlight after a drop and after Ctrl+Shift+PageUp.
- **Second follow-up:**
  - A neighbour now gives way once the dragged tab's leading edge reaches its middle, as in browsers, rather than once the two centres met. A tab dropped half over its neighbour no longer slides back to its old place; it lands where it was let go.
  - With the pen (or any drawing tool) on, its capture layer (z-20) covered the bottom tool pill, the zoom cluster and the solid panels, so nothing could be clicked. The panels' layer now sits above the canvas's tool layers. D-194 put the tools over the canvas, which is how this became reachable.
  - Escape during a drag, then releasing, still selected the dragged tab: the guard against the release's click had expired by then. It now waits for the release.

## D-194 — Tools at the bottom, with a setting; the floating dock minimizes (2026-12-10)

- **Tools at the bottom by default.**
  - The tools are a pill centred under the canvas, as in Cape, Figma, Paper and FigJam. It is the same height (40 px) and island finish as the zoom cluster.
  - The canvas gains the rail's 56 px of width.
  - New setting under Settings › Canvas, and in the command palette: **Tools: Bottom / Left** (`panels.tools`). Left is the old vertical rail, unchanged.
- **The bottom-right cluster comes first** (the user's condition).
  - The pill and the cluster (tasks, activity, minimap toggle, zoom, and the minimap preview above them) share one row.
  - The pill moves left only as far as keeps it 12 px clear of the cluster; the cluster's width counts the minimap.
  - When even that leaves no room, the tools stand as the vertical rail on the canvas's left edge instead of covering anything.
  - With the agent docked at the bottom, the row stays above the dock.
  - Fitting already keeps 64 px clear at the bottom, so frames never sit under the pill.
  - Covered by `e2e/tools.spec.ts` at 1440, 1180, 1000 and 860 px, with the minimap shown.
- **Floating dock, minimized.**
  - The floating dock's header gains Minimize. The dock shrinks to a 240 × 40 pill where it stood, naming the chat and showing the working mark while a turn runs.
  - A click (not a drag), Restore or Ctrl+J brings it back at the same place and size. Ctrl+J restores rather than closes while minimized.
  - The state persists as `dock.minimized`.
  - "Collapse to a bubble" stays in the layout menu.
- **Floating things stay above the bottom row.** The floating dock, its pill and the bubble are shown inside the canvas area and above the tools row; the stored place is kept, so a larger window gives the old place back. Dragging starts from where it is shown.
- Settings gained `panels.tools`, `panels.canvas` (used by the full-screen option, D-198) and `dock.minimized`. Older documents get Bottom, Framed and not minimized.
- **Design passes:**
  - Impeccable (Operate mode): one row, one island language, the pill never reaching the cluster.
  - taste-skill is written for websites and adds little to app chrome. Its rule of quiet micro-interactions held: no motion added beyond the existing tool thumb.

## D-195 — Project folders on the home screen (2026-12-10)

- **Folders are Beryl's own grouping, never the disk's.**
  - app.db gains `project_folders(id, name, created_at, position)` and a nullable `recent_projects.folder_id`. Older databases gain the column once, on open.
  - A project's folder on disk never moves or changes name.
  - Deleting a folder puts its projects back at the top level; none is deleted.
  - The recent list now holds up to 400 projects, since filed projects live in folders rather than in the latest few.
- **The folder card** (Cape's idea, drawn in Beryl's monochrome):
  - A back panel with a tab, then up to three of the newest projects as sheets, then a frosted front the sheets sit behind.
  - The panels are the theme's ink mixed into the surface, so they read in all four appearances.
  - On hover the card lifts 2 px and the sheets rise and fan (220 ms, ease-out, a few degrees, no pointer-tracking tilt).
  - A project held over the folder tips its front open, and the label under the dragged card says what a drop will do ("Move to Archive").
  - A folder that takes a project gives a small bounce.
  - Under reduced motion all of this holds still.
- **Filing:**
  - Drag a card onto a folder to file it, or onto another top-level project to make a folder of the two, named in place.
  - Inside a folder, drag a card onto the "Projects" crumb to take it out.
  - Dragging uses pointer events (D-193). Each thumbnail opts out of the browser's own image drag, which would otherwise cancel the drag.
  - The same moves are in each card's "…" menu (also opened with a right-click), so the keyboard can file projects: Move to (a folder), New folder, Out of this folder.
- **Controls:**
  - New folder sits beside New project; inside a folder, New project files the new project there.
  - Rename from the menu, with F2 on a focused folder, or by double-clicking the folder's name in the breadcrumb. The spec's double-click on the card's name was dropped, because a click on the card already opens the folder.
  - Delete folder notes "Its projects are kept". Notes like this sit on a second line under the menu label, not beside it: beside it, "The folder stays on disk" ran past the popup's edge and so did the row's highlight (reported in use).
  - Escape inside a folder goes back up.
  - Search covers projects inside folders and names the folder under each ("Client · Opened …"); matching folders show too.
  - Pinned projects show at the top level wherever they are filed.
- **Agents:**
  - `list_projects` returns the folders and each recent project's folder name.
  - `new_project` takes `folder`.
  - The new `file_project(project, folder)` files a project by id or path in a folder by name (made if missing), or takes it out with `null`.
  - Errors name the project or folder that wasn't found. The home screen refreshes when an agent files a project (app command `projects`).
- **No Grid/List switch.** It shipped briefly. In use it crowded the header for little gain, so the cards are the only layout (the user's call).
- Checked by `appdb` unit tests, `e2e/home-folders.spec.ts` (including a check that menu rows fit their popup), and over MCP against the running app. Screens: `docs/screens/16-cape/folders-*`.

## D-196 — Design skills agents choose for themselves; Bklit charts; anti-slop lint (2026-12-11)

From the Cape study (`docs/superpowers/specs/2026-12-10-cape-and-skills-design.md`), the user's tweet lists, and their later asks: the ten UI libraries and Bklit UI (bklit.com).

- **Bundled skills, unchanged, each with a Beryl preface** (`BERYL.md`) that maps the skill's shell, browser and CLI steps onto Beryl tools and says what doesn't apply on a canvas. Licences are served with every topic and credited in NOTICE:
  - extract-taste (ibelick, MIT) as `extract-taste`; six more ibelick skills as `ibelick/<skill>`;
  - Emil Kowalski's eight skills plus their recipes, catalogues and cheatsheets as `emil/<skill>`;
  - Jakub Krehel's make-interfaces-feel-better as `feel-better`;
  - Bklit UI's four chart skills as `bklit/ui`, `bklit/design`, `bklit/vocabulary`, `bklit/migrate`, each rule and reference as `bklit/<skill>-<file>`. The preface: on the canvas a chart is SVG in a frame with `var(--chart-1..5)`, its reveal is CSS `@keyframes`, tooltips are states; registry installs happen only in a linked repo. Bklit Studio is proprietary and is not used.
- **Agents pick their own skills.**
  - `pick_skills(task)` (listed by default) matches the agent's own sentence against an index of every skill: trigger phrases score 3, name words 2, "when" words 1. Logo tasks always get `logo` first, "in the style of" tasks `extract-taste`, and any design task gets at least two picks.
  - The first `canvas_guide()` of a thread ends with that index. Server instructions, `skills/beryl/SKILL.md` and `llms.txt` say to call it before designing.
  - To keep the default list within 30 tools, `query_nodes` is no longer listed by default (it overlaps `find_nodes`); it is still callable through `call_tool`, and the workflow guide says so.
- **UI libraries.** `canvas_guide("ui-libraries")`: eleven libraries (shadcn/ui, Magic UI, Motion Primitives, Cult UI, libraries.dev, affectUI, React Bits, Animate UI, Aceternity, 21st.dev, Bklit UI), each with what it is good for, its licence, how it gets into a repo, and how it reaches the canvas. Commons Clause and custom licences (React Bits, Animate UI, Aceternity) are not bundled. `references` lists what Beryl points to but cannot bundle.
- **Effects kit.** Twelve zero-JS patterns written for Beryl after MIT library effects (border beam, text shimmer, marquee, spotlight card, dot field, retro grid, word reveal, texture card, dynamic island, shimmer button, thinking orb, metal badge), in light and dark, each naming its source. Every keyframe survives the sanitiser as a motion (tested).
- **Anti-slop lint.** Six rules in `lint`, also alone as `preset: "slop"`:
  - `slop-purple-gradient`: every stop is a saturated blue-to-violet (OKLCH hue 255°–335°, chroma > 0.08) with at least one at 270° or above, so a plain blue gradient passes;
  - `slop-emoji` in headings, buttons and links;
  - `slop-glow-text`: a text-shadow with no offset and blur of 8 px or more (fix: none);
  - `slop-stock-name`: Sarah Chen, John Doe, Acme Inc, lorem ipsum and the like, on word boundaries;
  - `slop-feature-trio`: 3–6 same-size siblings, each an icon, a title and a line (info);
  - `slop-eyebrow`: a short, tracked, uppercase label right above a heading (info).
  They run in the render window like the other rules; `e2e/lint-slop.spec.ts` runs the same script on positive and negative fixtures in a real browser.
- **Polish loop.** The `polish` guide carries the ban list and a five-step loop mapped to tools (break it, layout shift, phone feel, motion review, lint).
- **extract_taste audit against the skill.** It already met most of the skill: Feels and Swaps lines, `≈` on values read by eye, 10 fps video sampling, one Application piece, a Motion piece, button states. Two gaps closed: the button piece now shows Disabled too, and every board's notes open with the skill's check-and-compare order. The Motion piece stays a single looping piece that plays only while its frame is selected: on the canvas, that already serves as the skill's pause.
- **Bklit charts as a kit** come in the library milestone (D-200). They will be captured from Bklit's live demos with `capture_component`, so the patterns are its real SVG rather than redrawn approximations.

## D-197 — Shaders: nine presets, custom GLSL, and pages that play them (2026-12-11)

**Context.** Shader materials (D-165) had three presets, drew only on the canvas, and showed
their CSS fallback in every agent screenshot and export. ShaderPad-style custom shaders were
asked for, and an exported page should play what the canvas plays.

**Decision.**
- Nine presets: mesh, aurora, noise, warp, waves, metal, grain, halftone and dither. `c0` is
  the ground in every one, so "darkest first" holds for all of them.
- `shader: "custom"` with `glsl` (up to 16 KB). Three forms work: Beryl's `main()` writing `o`
  with `uv`, `res`, `t` and `c0` to `c3`; Shadertoy's `mainImage` with `iTime` and
  `iResolution`; and ShaderPad's `#version 300 es` with `u_time`, `u_resolution` and its own
  `out vec4`. There is no mouse and there are no textures.
- One small runtime, `src/design/shaderRuntime.js`, is shared by the editor, the render window
  and exported pages. Beryl writes its own (about 250 lines) rather than vendoring ShaderPad:
  the uniforms and presets are Beryl's, and one file keeps all three places in step.
- Custom GLSL compiles before it is written:
  - Over MCP, `apply_ops` compiles any `glsl` in the render window and refuses with
    `glsl line N: message`, counted in the user's own text.
  - In the Material panel's "Custom GLSL" box, Ctrl Enter or blur compiles first. The error
    names the line and nothing is written; Esc restores the code.
- Screenshots and pictures draw each shader's still into the frame, after load. The drawn
  still becomes an image, so any capture shows it and the GL context is freed.
- Exported HTML pages get one `<script>`: the runtime plus `boot()`. It puts a
  `<canvas data-shader>` behind each shader layer, and the CSS still stays as the poster.
  Content stays above the canvas (`isolation: isolate`). Off-screen layers pause, and reduced
  motion gets one frame.
- The one-file share stays a still: its frames render in a script-free sandbox.
- Also fixed: below 1× a frame screenshot is laid out at 1× and painted smaller, as export
  already did.

**Checked.**
- Over MCP, `set_material` with each preset; a broken custom shader is refused with its line,
  and a Shadertoy one is accepted.
- `get_screenshot` shows the shaders (docs/screens/16-cape/shader-presets-agent-screenshot.png).
- The exported page in Edge has 9 canvases animating and no errors
  (shader-export-edge.png).
- The GLSL box in the real app names line 4 (app-glsl-error-real-dark.png).
- Tests: e2e/shaders.spec.ts (every preset compiles and draws, error lines, the player) and
  the GLSL editor case in e2e/materials.spec.ts.

## D-198 — A full-screen canvas (2026-12-11)

**Context.** Framed glass keeps the canvas as its own sheet between the panels, which suits
reading the layout but gives a design less room. Cape and Figma let the canvas run edge to
edge, with the panels floating over it.

**Decision.**
- Settings › Appearance has "Canvas: Framed / Full screen", stored as `panels.canvas`. The
  command palette has "Full-screen canvas" and "Framed canvas".
- In full screen the workspace loses its margin, its corner and its hairline. The canvas fills
  it, and the action row, the tool pill and the zoom cluster sit where solid places them.
- In glass, the docked panels turn into frosted islands, like the other floating islands, with
  their ring kept so their edge reads over a busy design. In solid they already float.
- Zoom to fit still keeps the design between the panels (`free` is unchanged), so nothing lands
  under them.
- The minimap already shows while the canvas moves and fades after (D-194). Full screen keeps
  that behaviour rather than adding a second timer.
- The home screen keeps its frame.

**Checked.** e2e/canvas-mode.spec.ts:
- in full screen the canvas box equals the workspace's and spans the window;
- the panels are frosted in glass;
- zoom to fit keeps every frame between the panels;
- the command switches both ways.

Screens: docs/screens/16-cape/canvas-{framed,full}-{theme}-{material}.png.

## D-199 — Tabs open and close by their slot, after monocode (2026-12-11)

The user found opening and closing a tab rough and pointed at hardbeat920/monocode (MIT) as the model.

- **A tab never animates itself; its slot does.** A new tab's slot grows from nothing to the tab's own width. A closed tab stays where it was as an inert ghost while its slot shrinks to nothing, so the neighbours close the gap. The tab inside keeps its size throughout and is clipped, never squeezed, so its label never reflows.
- **Timing and curve are monocode's:** 200 ms, `cubic-bezier(0.3333, 0.6667, 0.6667, 1)` (`--tab-motion`, `--tab-ease`). Reduced motion: no motion.
- **Closing is immediate in the store.** The old `closing` list, which kept a tab alive until its CSS animation ended, is gone: the tab closes at once and its neighbour is active at once; only the ghost lingers. Ghosts carry `data-ghost`, sit in an `aria-hidden`, inert slot, and are skipped by tab dragging (D-193) and the settle snap.
- Checked by a `withGhosts` unit test (a ghost returns after the tab it followed), `e2e/tabs.spec.ts` (per-frame slot widths while opening and closing; the tab's own width never changes), the other tab suites, and frame captures of the real app over CDP. Credited in NOTICE.

## D-200 — The design library: agents install what the user pastes (2026-12-11)

The user pastes skills, GitHub repos (fonts, icons, component libraries) or a post full of links to an agent, and the agent installs them into Beryl for good. Their choices: one library for the whole app; one question per install, with a Settings switch "Let agents install to the library without asking" (off by default); every kind of design material; a Settings › Library page to view, remove and paste. Approach C: React component libraries reach the canvas as patterns captured from their live demos, not redrawn.

- **Store.** `src-tauri/src/library/` keeps a manifest and one folder per kind in the app's data directory: skills, fonts, icons, kits, styles, references. Each item records its source, commit, licence, files and the request that made it, so it can be updated from the same place. `library::global()` lets kits, icons and the skill index read it without an `AppHandle`.
- **Sources.** A GitHub repo comes as one zip into memory at a fixed commit; a post's links are pulled out of its text (at most 12 sources, fetched in parallel). `inspect_source` reports, per source, the skills (`SKILL.md`), font families (name/OS2/fvar tables), SVG folders, tokens, components with live demos, the licence, and the exact `install_to_library` or `capture_component` calls to make.
- **Installers and their gates.**
  - Skills: the Markdown files and their references, never scripts or evals; the nearest licence beside them; trigger phrases from the description.
  - Fonts: only open licences (OFL, Apache, MIT, Ubuntu); a refusal names free look-alikes.
  - Icons: each SVG cleaned, a single colour turned into `currentColor`, stored in the bundled icon format.
  - Kits: every pattern must pass the canvas sanitiser with nothing dropped, at most 1 MB each.
  - Styles: W3C token JSON, CSS `:root` or `@theme` become a taste, validated like any other.
  - References: the agent's own summary with the README excerpt.
- **Consent.** `install_to_library` installs into a scratch folder first, so errors come before the question, and the one question names exactly what will be installed (kind · name · licence · files · source). Removing and updating ask too. With the switch on, installs skip the question; removal still asks.
- **Reaching the agent.** Library skills are `canvas_guide("lib/<slug>")` topics (third-party guidance header and licence included) and come first in `pick_skills` when they clearly fit; a library copy of a skill Beryl already bundles is named on the bundled pick instead of listed twice. Icon sets join `search_icons`, kits join `list_design_kits`/`get_design_pattern`, styles join `list_tastes`/`apply_taste` (copied into the project on first use). A library font named in any write is copied into the project before the write; the font picker has a Library group.
- **capture_component.** Opens a live demo (https, or localhost) in a hidden window, waits until the drawing stops changing (entrance springs, CSS animations, up to 4 s), and serialises the demo's card as canvas-ready HTML in both themes: computed styles, `@keyframes`, `::before`/`::after` as spans, hover and focus rules (nesting resolved, only on interactive elements, deltas only) as component states, SVG with computed presentation attributes and `var(--token, value)`, a drawn `<canvas>` as a still, short HTML labels inside SVG as SVG text, shadow-DOM numbers as their shown text. It picks the box with a real drawing (an SVG or canvas at least 120×60) over tab bars and copy buttons, steps inside a "Preview / Open in …" frame to the card, and leaves code samples out. Sizes are border boxes; renamed web fonts (`calSans`, `GeistMono`) map back to their names, with a generic family after them. The draft is rendered with Beryl's bundled fonts and scored against a screenshot of the original: the score is the lower of a whole-picture difference and the share of drawn (non-ground) pixels that match, so a chart missing half its drawing scores about half however much white surrounds it. Under 80 the agent must fix the draft before installing.
- **Bklit charts kit.** Eight charts from Bklit UI (bklit.com, MIT) captured this way from the live site in light and dark: area, bar, line, pie, ring, radar, candlestick, composed. Scores 77–100 (the radar differs only in its type). They ship as the built-in kit `bklit-charts` (`src-tauri/src/mcp/kits/bklit/`, about 200 KB of HTML), set in Geist, with the demo's own controls removed. They are static drawings: tooltips and entrance motion are not kept. Bklit Studio (proprietary) was not used.
- **Settings › Library.** A paste box that hands the paste to the dock's agent ("Install with agent", Ctrl Enter) or copies a ready prompt for any agent; the ask-first switch; items by kind with counts, licence, source and date, Update (from the recorded source, needs Online asset search) and an inline Remove.
- **Verified live** in the dev app over MCP: a post naming four sources was inspected; two ibelick skills, Feather (287 icons) and League Spartan were installed through the consent dialog; `pick_skills`, `canvas_guide("lib/…")` and `search_icons(set: "feather")` returned them; a frame written with `font-family: 'League Spartan'` copied the font into the test project and rendered in it; all eight Bklit charts were placed on the canvas in both themes and screenshotted. Tests: installer, trigger, licence, kit, global-library and similarity unit tests; `e2e/capture.spec.ts` and `e2e/library.spec.ts`.

## D-201 — A lighter installed app, and the release build's frames fixed (2026-12-11)

**Context.** The user asked for the installed app to stay light: bundled skills, kits and icons must not take much space. Measured on a `tauri build --no-bundle` release exe (65.7 MB): everything ships inside the one exe, with no resource folder. Embedded data is small: icon sets about 2.7 MB (already compressed), guides, skills and kits about 2.8 MB of text, the web UI 6.5 MB, of which 4 MB was source maps. The rest is code: the Windows crates, the .fig reader, lightningcss, Tauri, rmcp and the image codecs.

**Decision.**
- **No source maps in the build** (`vite.config.ts`): the web UI inside the exe goes from 6.5 MB to 2.3 MB.
- **The release profile optimises for size** (`opt-level = "s"`, thin LTO, one codegen unit, stripped), while the codecs behind screenshots and exports (`image`, `png`, `fdeflate`, `zune-jpeg`, `image-webp`, `rav1e`, `ravif`, `miniz_oxide`) stay at `opt-level = 3`. The exe goes from **65.7 MB to 50.5 MB (−23%)**. A 2× AVIF export of the nine-shader board took about 10 s, as before.
- **Guides stay plain text.** Compressing them would save about 2 MB on disk and nothing on the download (installers compress already), at the cost of turning every `concat!(include_str!)` guide into a runtime decode.
- **The release build's CSP** (`tauri.conf.json`). Running the release exe showed every frame blank and screenshots unstyled: Tauri adds hashes and nonces to the app's CSP at build time, which disables `'unsafe-inline'`, and a `srcdoc` frame inherits its parent's policy, so the frame runtime's inline script and the render window's inline styles were refused. Dev builds serve from Vite with no CSP, so this never showed there. Now `dangerousDisableAssetCspModification` is on and the policy allows inline script and style, `data:`/`blob:` fonts, media, workers and frames. Frames stay `sandbox="allow-scripts"` without same-origin and keep their own `default-src 'none'` policy, so a frame still reaches nothing outside.
- **Project size, for reference:** a Beryl project folder measured 65 KB to 6.5 MB; it grows with the images and fonts copied into it, not with frames.

**Verified** on the release exe: open a project, canvas frames render, liquid glass renders, Settings › Library opens, MCP `get_screenshot` of the shader board matches the dev app, `export` AVIF works, the GLSL check rejects bad code; no console errors, no failed fonts.

## D-202 — Project backups; agents see the whole library on connecting; notices shown (2026-12-11)

**Context.** Before closing the Cape and library work, the user asked two things: that every skill, font and icon set (including ones installed from GitHub) is visible to an agent the moment it connects, so it uses them; and a way to get projects back after deleting them, from a backup that can simply be loaded again.

**What an agent sees on connecting (checked live as a fresh MCP session).**
- The instructions every agent gets on `initialize` now end with the user's library, one line per item with how to use it (`canvas_guide("lib/…")`, `search_icons(set: …)`, `font-family: …`), built at connect time so a new install shows in the next session. The first `canvas_guide()` index lists the library's fonts, icon sets, kits and styles too, not only its skills.
- Bundled skills (Impeccable, taste, ibelick, platform and chart skills…) were already indexed and picked; `pick_skills` gave sensible picks for a settings clean-up, a SaaS dashboard, a coffee landing page and an iOS onboarding.
- `pick_skills` no longer lists a library copy of a bundled skill twice: a library `baseline-ui` is now recognised as the bundled `ibelick/baseline-ui` (matched by the topic's last part), and the bundled pick names "your library copy".
- Icon sets installed by an older build kept a stray `:xmlns` attribute on every SVG (Feather did); `search_icons` now drops any namespace attribute but the one it writes.
- `find_tools` ranks by fit (name 3, group 2, description 1, filler words ignored, "back up" = "backup"); before, it returned every tool matching any word in registry order, so "restore a deleted project" led with `canvas_guide`.

**Backups.**
- A backup is one `.berylbackup` file (a zip: `backup.json` plus the project folder, the database copied whole with `VACUUM INTO`, so a backup of an open project is consistent). They live in `Documents\Beryl\Backups`, beside the projects, so they sync and copy with them. Exports are left out except in a deleted project's last copy.
- **Daily:** opening a project backs it up in the background when its newest automatic backup is over 20 hours old; the newest three per project are kept.
- **Back up now** in a project card's menu; `backup_project` for agents (before a risky change).
- **Delete project…** (new, in the card menu, after a confirmation) closes the project, writes a backup, checks it reads back with `project.json` inside, and only then removes the folder. Nothing in Beryl deleted project folders before; "Remove from this list" is unchanged. The deleted copy replaces the project's daily copies; saved ones stay.
- **Backups** on the Projects screen lists deleted projects first, then each project's backups (kind, local time, size), with Restore, Delete forever for deleted and saved ones (two clicks), Open folder and Restore from file… for a backup kept anywhere else.
- **Restore** puts a deleted project back where it was with its id (so repo links and history still match) and opens it; a backup of a project that still exists opens as a copy, "Name (restored)", with a fresh id, so nothing is overwritten. Unpacking goes to a staging folder first and takes only paths inside the archive's project folder.
- Agents: `list_backups`, `backup_project`, `restore_backup` (no delete tool: deleting stays with the person).

**Notices.** `useDoc().say()` (used for "Could not open the project", "Imported …", and the backup messages) set a toast that nothing drew, so those messages, errors included, never reached the screen. A notice now shows at the bottom centre, above the canvas toolbar, on the home screen and in projects; errors are announced at once (`role="alert"`), others politely; a click dismisses it, and it leaves after four seconds.

**Verified** in the dev app: a fresh MCP session's instructions list baseline-ui, Feather and League Spartan; a small settings card written with Feather icons and League Spartan rendered; `backup_project` then `restore_backup` opened a working copy (three pages, screenshots fine); a non-backup file is refused; in the UI, Delete project on a copy an agent still had open, Restore from Backups (back at its path, opened in a tab), delete again, and Delete forever all worked with no console errors. Tests: `backup::tests` (round trip with assets, exports and database, copy-beside-original, daily cap, only own backups removable, non-projects never deleted), `find_tools` ranking, the icon namespace test, `e2e/backups.spec.ts`; screens in `docs/screens/18-backups/`.

## D-203 — Polish pass: smoother shell motion, playing shaders off the main thread, a fixed bubble, board and palette checks (2026-12-13)

**Context.** Before closing, the user listed what still felt wrong: tab labels sitting low, the old About icon, palette keycaps unlike the Shortcuts page, a stuttering transparency slider, a black screen before a prototype plays, Connect AI and the floating agent opening and closing with dropped frames, Minimize and Close in bubble mode both minimising, the Task board's tooltip showing on open, theme and material switches that paused and made the canvas jump, shader layers lagging, Page fill and Grid not working with nothing selected, and asked for the layers lock, the task board, multiplayer with agents, the command palette and the drawing tools to be checked.

**Motion and frames (measured over CDP in the dev build).**
- **Connect AI and the dock.** The shell re-rendered every panel on each animation step. Panels are now made once (module-level elements), selectors are narrow, the tool pill moves by writing its style instead of re-rendering, and the canvas waits for the dock to stop moving before it re-measures. Opening went from about 16 frames in 0.9 s (431 ms stalls) to about 105, with two or three 40–97 ms hitches.
- **The floating agent stays mounted** and leaves with a 110 ms fade-and-shrink toward where it came from (150 ms in), instead of being torn down and rebuilt; the minimised pill and the bubble arrive with a 160 ms ease. Reduced motion turns these off.
- **Bubble mode.** A window opened from the bubble remembers it (`dock.fromBubble`): Minimize puts it back in the bubble; Close (×) closes it completely, and Ctrl J brings it back. Float from the layout menu or palette starts a plain window.
- **Theme and material.** `update_settings` was a sync command, so changing the window material (DWM acrylic) blocked the UI thread for 50–100 ms on every theme switch. It is async now; only what changed is redone (no acrylic calls when Glass was neither on nor being turned on; the theme only when dark changed); turning Glass on still waits for the material so the window never shows clear, everything else applies 40 ms after the page has repainted. Switching Glass and Solid moves the canvas's corner by 264 px; the camera now moves the other way, so the design stays put on screen. Measured: worst frame 28–49 ms per switch (was 125–842 ms), no transform jump.
- **Transparency slider.** Each step saved the settings file and re-rendered the app. Dragging now previews on the page once a frame and saves once on release (keyboard steps still save). About 85 fps while dragging.
- **Playing shaders.** The shader runtime parsed colours with `getImageData` on every draw (1.7 s of every 2 s). Colours are cached now; moving shader layers render in the app's own WebGL context, 30 times a second, and are handed to the frame as bitmaps. Nine playing presets: about 7 ms a frame (was about 94 ms).
- **Prototype player.** It stays invisible over the canvas until its first frame has painted, then fades in over 160 ms (at most 1.2 s for a slow frame), so there is no black screen while the frame is built.

**Fixes and smaller changes.**
- **Optical centring** for the Pages tabs, the Design/Prototype/Code tabs and Dots/None: the label is lifted 0.06 em, the measured fix for the font's tall ascender.
- **About and onboarding** use the Lens-open app icon.
- **Palette keycaps** use the same keys as Settings › Shortcuts.
- **Page fill** is an editable colour field (any CSS colour; clearing returns to the theme's), and works in Glass. **Dots** stay visible below 30% zoom (fading to 55%).
- **Task board:** more room between the title and details fields, and focus goes to the first field on open, so the Pause/Resume tooltip no longer shows unasked. `claim_task` from an outside agent now reserves a slot (phone-sized for phone cards) like the board's own runner.
- **Command palette:** "Open Claude Code", "Open Codex"… for each installed agent choose it and bring the dock into view; "Open the agent" now works in bubble mode. The palette builds its list only while open.

**Checked, no change needed.** Layer hide and lock (hidden layers vanish from the frame; locked ones can't be clicked on the canvas; `e2e/canvas.spec.ts` now checks both). Rectangle, ellipse, text, pen and frame each draw and select their layer. The task board's runner, run for real: a queued card went to Claude Code as a background chat, it built the frame in the reserved slot and the card reached Done; an outside agent over MCP can list, claim and complete cards too. Multiplayer on localhost: a new test (`crates/sync/tests/many_peers.rs`) has a host and two guests (one of them an agent) writing at once while a card goes from the host's board to the guest's agent; every copy ends identical with nothing lost or doubled, and the done card shows on every board (stable over six runs).

## D-204 — Second polish pass: centring by measurement, backups only when asked, tab switches without waits or flashes (2026-12-13)

**Context.** Using the build from D-203, the user found: the model picker's search text, the ACP/Direct toggle, the title bar's project name and the Delete project button sat off centre; the transparency slider still dropped frames; the model picker sometimes dropped in late; switching tabs, or between a tab and the projects screen, was slow and stuttered, and from the projects screen the window flashed white; the minimap stopped following when its rectangle was dragged past the frames; the project card's menu felt cluttered; and daily automatic backups cluttered the Backups list, with a Backups button the user did not want on the home screen.

- **Centring, measured.** The 0.06 em lift made the search field and the Connection toggle worse, so it is gone from both. Each was measured from the glyph pixels at 100, 125 and 150% scale. The search field moves down 1 px (`pt-px`): its placeholder is exactly centred at 125%. The agent's Connection switch alone (`even`) is 28.8 px tall (22.4 px options), which leaves an even number of device pixels around its label: ACP centres exactly at 100 and 125%; other small segmented controls keep 28 px. Dots/None loses the lift (it sat 1.5 px high). The panel tabs (Pages/Layers/Assets/Brief, Design/Prototype/Code) were measured in the app: the 0.06 em lift left them a pixel high, none a pixel low; 0.4–0.8 px up centres them exactly, so they use 0.6 px. Buttons with a leading icon are now snapped to the device-pixel grid like text-only ones (D-146); in a dialog centred at a fractional position, "Delete project" sat a pixel high and now centres exactly. The title bar's project name keeps its lift.
- **Transparency slider.** D-203 still re-rendered the Appearance section and reset every theme variable at each step. The slider is uncontrolled while dragging: the percentage is written directly and only `--glass-t` changes, once a frame; letting go applies the full appearance and saves once. Slowest drag frame 16.8 ms (was 33).
- **Model picker.** The agent and model refresh starts once the picker is open (260 ms), not again within 30 s; `acp_support` runs off the UI thread.
- **Tab switches.** Nothing waits on leaving a tab any more: the thumbnail is taken while editing settles (at most every 20 s), never on leave, and the automatic version is saved without holding the switch. The next page is fetched first and swapped in at once. Shader pictures are kept in a small cache (32), so a page that opens again does not draw and encode them again (124 ms of a switch). The editor stays mounted, hidden and inert, under the projects screen, so returning updates it instead of building every panel, toolbar and the dock again; its window-wide shortcuts and clipboard handlers stand aside on the projects screen (`onHome`), and the canvas keeps its last size while hidden. In the dev app, returning from the projects screen went from about 180 ms to 105 ms of work; the rest is React's development checks, absent from a release build.
- **No white flash.** Between the projects screen and a tab the workspace rose from 60% opacity. On Glass nothing is under the workspace, so the window's backdrop showed through the whole view while the page built: over a light desktop, a white flash. On Glass the rise now only moves; Solid keeps the fade over its solid ground.
- **Minimap.** It fits the frames (with a little room), not the frames and the screen: zoomed out, the screen's rectangle is drawn at the map's edge and the frames stay large; the screen is taken in only once it has left the frames entirely. While its rectangle is dragged the map holds still and grows when the rectangle passes its edge, so the rectangle never leaves it. A map that held still while panning was tried and dropped: it rescaled in jumps. It draws again when the canvas is resized, and shows dots only when the page's Grid is Dots.
- **Backups only when asked.** Automatic backups are a setting, `autoBackup`: Never (the default), Daily or Weekly, in Settings › Projects › Backups. Back up now and the copy made before Delete project are unchanged. The Backups button left the home screen; the list opens from Settings › Projects (Open backups…) and the palette (Backups…). Automatic copies made by earlier builds stay until the person deletes them there (Delete…, a second click to confirm), which leaves saved copies and deleted projects' copies alone (`backup_clear_auto`).
- **Palette matching.** cmdk's match took any letters in order wherever they fell ("se" found Copy frame as PNG and Close tab). The palette now matches words (`paletteMatch.ts`): the label starting with the text, then a word starting with it, then the text inside the label (4+ letters), then keywords, the group and initials; every typed word must match. While searching the results are one list, best first, without group headings.
- **Settings in the palette.** A Settings group: Settings, each section (Appearance, Agents, Connect AI, Library, Projects and backups, Shortcuts, About), Automatic backups: Never / Daily / Weekly, and Backups….
- **Project card menu** (Impeccable polish, in Beryl's existing menu language): 300 px minimum width, 34 px rows, two-line rows with 8 px padding and a 2 px gap between label and note, 8 px around separators, and Delete project in the danger colour with a danger-tinted highlight. The folder menu shares it.

Screens: `docs/screens/20-polish-2` (palette Settings, home, card menu, Delete project, Settings › Projects) and `docs/screens/18-backups`, in the four appearances.

## D-205 — The minimap stays put, a calmer Projects header, project folders safe on every Windows (2026-12-13)

- **Minimap.** It faded in only while the canvas moved and stepped back 0.7 s later, so at rest it was never there and people could not find it. Switched on, it now stays on screen; it rises in once when shown (no animation with reduced motion). Its toggle in the bottom bar is unchanged.
- **Projects header** (Impeccable layout, within Beryl's world). The title, search, Open…, New folder and New project shared one row, so the main action competed with four others. Now two rows: the title faces New project (the one ink button) on the grid's right edge; below, a wider search field ("Search projects", up to 340 px) starts on the grid's left edge and the quieter ghost actions (Open… with its folder icon, New folder) sit on its right edge. 28 px between the rows, 48 px down to Recent projects. In a folder, the breadcrumb takes the title's place.
- **Windows-safe project folders.** A project named after a Windows device (CON, PRN, AUX, NUL, COM1–9, LPT1–9, whatever follows a dot) made a folder Windows cannot open; it now gets a trailing dash (`CON-.beryl`), the name itself unchanged. Backups already sit under the projects folder, use only the sanitised name, unpack only paths inside the archive, and open with `explorer`, so they work wherever Documents is (OneDrive or not).
- **Test race fixed.** `kits_reference_valid_patterns_and_query_works` walked every kit, including one another test installs into a temporary global library that could be deleted mid-read; it now checks Beryl's own kits, which is what it is for.

Screens: `docs/screens/20-polish-2` regenerated (home shows the new header), four appearances.

## D-206 — Navigation as the references do it: the fits lead the zoom menu (2026-12-13)

- **What the references do.** Checked Doop, Straye and Synara (`_refs/`, RESEARCH.md): none has a canvas minimap (Synara's only "minimap" is its code editor's, switched off). Doop and Straye navigate with the fits instead: Doop's zoom level opens a menu whose first items are Zoom to fit (Shift 1) and Zoom to selection (Shift 2); Straye has the same two commands.
- **What Beryl takes.** Beryl had both shortcuts but its zoom menu listed only percentages. The menu now leads with Zoom to fit and Zoom to selection (greyed out with nothing selected), each with its shortcut, then the percentages; 224 px wide. The minimap stays as D-205 left it, since the references offer no better design for one.
- **Licence headers.** 23 files lacked an SPDX line and failed `check:spdx` (and CI): the Bklit chart patterns now carry `MIT` (as in NOTICE), our own files `AGPL-3.0-only`.

## D-207 — A minimap after OpenPencil's, landscape and eased; F fits (2026-12-13)

Of the references (gui, Subframe, OpenPencil, sheet, plus Doop, Straye, Synara), only OpenPencil has a canvas minimap (MIT; credited in NOTICE). Ported, in `src/canvas/minimap.ts`, `src/shell/minimapThumbs.ts` and the Minimap in `CanvasExtras.tsx`:

1. **Pictures of the frames**, not grey boxes: each top-level frame is rendered off screen at a power-of-two size (so zooming and panning reuse it), again only when its revision changes, a moment after edits settle, one at a time, at most 40 frames. In a browser the boxes stay.
2. **Gradual, not sudden.** OpenPencil grows the map while the view moves and refits in one jump once it is still; people found the jump and the rectangle suddenly filling the map jarring. Beryl's map aims for the frames and the view together, taken in progressively as the view leaves the frames or zooms out, but only within a reach of 0.6 × the frames' longest side around them (past that the rectangle meets the edge instead of the frames shrinking to dots), and it eases there (90 ms time constant) instead of jumping. While the rectangle is dragged the map holds still under the pointer, growing only when the rectangle passes its edge (D-204).
3. **Always landscape**: 160 wide, 56–100 tall from the frames' shape; a tall page sits centred (OpenPencil's turns tall; people wanted it wide).
4. **Wheel** on the map zooms at that point; **double-click** fits.
5. **Right-click**: Zoom to fit, Hide minimap (the bottom bar brings it back).
6. **On the page's colour**, with an edge that follows it: a soft light ring and dark shadow on a dark page, a faint dark ring and light shadow on a light page.

**Shortcuts.** Zoom to fit is now **F** and Zoom to selection **Shift F** (free letters, layout-independent by `KeyboardEvent.code`); Shift 1 / Shift 2 still work, now by physical key, so keyboards whose Shift 1 is not "!" reach them. The zoom menu, minimap menu and Settings › Shortcuts show the new keys.

Screens: `docs/screens/21-minimap` (map and its menu), four appearances.

## D-208 — The minimap's view as a window; many tokens, calmly (2026-12-13)

- **Minimap view.** Zoomed out past the frames, the view's rectangle was clamped to the map's edge and read as a selection frame around the whole map. Now the view is drawn as a window: its true rectangle (clipped by the map, never under 6 px, corners in proportion so a small one stays a rectangle), a soft selection-coloured edge, the page outside it dimmed (stronger on a dark page, with a faint lift inside the window). When the view covers the whole map there is nothing to dim and no edge: the map is clean.
- **Tokens** (Impeccable polish within Beryl's world; the taste skill's equal-edges rule). A project with many tokens rendered one flat list of swatch, name and value rows. Now each group is a foldable section with a readable name (`taste-eval-taste-1` reads "Eval taste 1"), a count, and, when folded, its colours as a strip with a hairline edge; with several groups only the first starts open. A group's colours are a palette of swatches (hover lifts 1 px, an open editor rings it); the swatch under the pointer or focus is read out under the palette by name and value, and every swatch keeps a full accessible name. Other kinds stay rows: names drop the prefix the group shares (`eval-taste-1-radius` reads "radius"), a font stack shows its first family. Clicking any token still opens its editor.
- **Cleanup.** The 25 tokens the agent evals left in the test project were removed (`set_tokens` remove).

Screens: `docs/screens/22-tokens` and `docs/screens/21-minimap`, four appearances.
- **Canvas dots on dark grounds** (follow-up, user request): the dot colour on a dark canvas rises from 0.14 to 0.3 alpha (the default dark token from 0.12 to 0.28), so the grid reads on dark canvases without competing with frames. Light canvases are unchanged.

## D-209 — A launch that arrives whole, after Ember; the update card, after Glint; "Beryl" as publisher (2026-12-13)

- **The white flash.** A recording of a cold start showed a near-white window growing open, then an empty grey shell, an empty project, and frames filling in over about 0.8 s. The window was shown before WebView2 had a frame to present (Beryl's window had no ground colour, so the first frame was the WebView's white), and before the open tabs and frames had loaded. As Ember does it: the window and its WebView now start in the theme's ground (Solid: `#0a0a0a` dark, `#f5f6f7` light; Glass stays clear for the backdrop), set in `apply_material` before the window is shown.
- **The launch gate** (`src/shell/launch.ts`). The window shows once, when settings are applied, the tabs restored (`workspace.restored`) and every frame on screen has painted; a 1.5 s cap covers a frame that never paints, and a 4 s cap a launch that never completes. Until it has shown and settled, entrance motion completes at once and nothing transitions (`html[data-launching]`), so the app does not assemble itself on screen. Re-recorded: the window fades in at full size, dark, with the canvas, panels and frames; one frame filled in 60 ms later. (A dev-only bug was found on the way: React StrictMode's test unmount released the gate early.)
- **Update card** (after Glint, `UpdatePopup.tsx`). Three seconds after launch Beryl asks GitHub Releases once (the existing signed updater; this supersedes D-186's "never in the background"). A card in the bottom-right corner, in the window's material, offers Update now and Later; dismissing records the version (`beryl.dismissedUpdate`), so it stays away until a newer release. A failed check says nothing. Settings › About still checks on request. Version rule unit-tested (`updateNotify.test.ts`).
- **Publisher.** Windows' Installed apps showed the publisher as "beryl" (derived from the identifier). `bundle.publisher` and `copyright` are now "Beryl", as in Ember; it shows from the next installer build.

Screens: `docs/screens/23-launch-update` (the update card in four appearances).

## D-210 — Agents find Beryl, stay connected and work where the user can see; one Beryl at a time (2026-12-13)

A field report from an agent (Gemini in Antigravity) making a release poster through MCP, and the user's own launch trouble, named the gaps. Fixes:

- **One Beryl at a time.** There was no single-instance guard: every launch started a full copy, two copies opened the same projects and each wrote its own MCP port to `mcp.json`. A release build now hands a second launch to the open window (restored, shown, brought forward). Not in debug builds (so `tauri dev` runs beside the installed app) nor with `BERYL_DATA_DIR` (test copies).
- **The window always shows.** D-209 shows the window only when the UI reports it has painted; a page that never reported would leave Beryl running with no window. Rust now shows it anyway after 8 s.
- **The MCP bridge opens Beryl and survives restarts.** `beryl mcp` used to exit at once when Beryl was closed ("os error 10061") and for good on the first failed call. It now opens Beryl itself (detached from the agent's console and job, so it stays open when the agent's command ends), waits for its server, reconnects after a restart (a new port: it re-reads `mcp.json`) and replays the client's handshake. A request it cannot deliver gets a JSON-RPC error instead of a dead pipe.
- **A `beryl` command on PATH.** The installer writes `beryl.cmd` to `%LOCALAPPDATA%\Microsoft\WindowsApps` (on every user's PATH) and removes it on uninstall.
- **Work lands in its own project, on a page the user sees, with drafts side by side.** The agent wrote its 11 drafts into the project in front (a test project), on three new pages the user never saw. `new_project` is now a core tool and the connect-time instructions say new, separate work starts there; `create_page` shows the page by default; `create_frame` places frames 80 px apart, four to a row, then a new row (was: 120 px to the right of everything, one line); the guide keeps every draft of one piece on one page.
- **Fonts are a tool.** `list_fonts` (core) returns the 18 bundled families with categories and weights, the library's and the project's fonts, and pairings; it says never to `@import` web fonts. A test keeps it in step with `src/canvas/fonts.ts`.
- **Materials in HTML.** `data-b-material="shader: warp; colors: …; speed: 12"` (or `preset: frosted`) on any element sets its material in the same write, checked like `set_material`; refused settings are listed in `dropped`. Layer HTML writes the material back the same way, so frames copied through HTML keep their shaders.
- **SVG pictures load.** `data:image/svg+xml` was refused as an `<img>` source, leaving an empty box; it is allowed (an SVG in `<img>` runs no scripts and loads nothing).
- **`inspect_frame` sees more**: broken images, a heading's last word alone on its line, empty bands in `space-between` columns, and the slop rules (purple gradients, emoji, glow text…) on the same layout.
- **`lint` is readable**: errors and warnings in full, info findings summed per rule with three ids each (`verbose: true` for all). A fresh frame with no tokens had 329 info findings that buried the one warning.
- **Questions to the user never look like a hang.** Beryl brings its window forward when it asks, waits 50 s (inside most agents' tool timeout; was 120 s), removes the unanswered question from the screen, and the agent's error says nobody answered and how to avoid asking (export without `path`, pictures as data URLs).
- **Projects can be renamed** (`rename_project`; tabs follow).
- **Pages can be deleted in the app.** The Pages panel shows a bin on each row's hover; it asks in the row ("Delete “Page 2”? Delete / Cancel"), and the last page has none. Before this only an agent could delete a page, through a prompt.

## D-211 — One call writes and looks; frames never stray; deleting a project makes no backup (2026-12-14)

- **One call per iteration.** `create_frame` with `html` returns the frame's screenshot and `inspect_frame`'s problems in its reply (`look: false` skips it); `write_html` and `apply_ops` do with `look: true`. An agent's loop was write → `get_screenshot` → `inspect_frame`: three model turns, now one (about 0.2 s in Beryl). The guide asks for 2–3 clearly different directions as separate frames when options are wanted, then refining the chosen one.
- **Frames stay together.** Every new frame (`create_frame`, `duplicate_frames`, pulled pages) goes through one placement: a spot asked for is kept only when it is free and within 400 px of the other frames, else the frame goes on the grid (rows of four, 80 px apart) with a `placed` note; a copy sits right of its original when there is room; nothing lands on another frame.
- **Deleting a project moves its folder to the Recycle Bin** and writes no backup (a copy nobody asked for only filled the disk); its automatic daily copies go too, ones saved with Back up now stay. To keep a copy, Back up now first.
- **The window's safety net is 3 s** (was 8 s). A normal launch shows the window in about 0.5 s cold, under 0.1 s warm; the net only matters when the UI never reports ready.

## D-212 — Closing Beryl quits it; any agent connects with no setup and gets the design brief; less memory while away (2026-12-14)

- **The launch bug, found.** Closing the main window left Beryl running whenever a hidden helper window was open: the render window that agent screenshots and thumbnails use stays 90 s after its last use (page pulls and PDF export have their own). The single-instance guard then handed every Start-menu launch to that windowless copy, so nothing appeared until the task was ended. Closing the main window now quits Beryl, whatever is open.
- **Any agent connects with no setup**, the way `glint --mcp` does. Beryl writes a bridge key beside its URL in the discovery file at every start; `beryl mcp` with no `--client` uses it, and the agent is named from its MCP handshake (`clientInfo.name`) or `--client`. A client set up in Connect AI keeps its own key. A name that is Beryl's own (which skips some prompts) becomes "agent". Anything that can read the discovery file could already read the saved keys beside it, so this gives nothing away. Agents that could not connect used to write their own scripts to reach Beryl.
- **The design brief arrives by itself.** Agents rarely call `canvas_guide` or `pick_skills` before designing, so the skills, fonts and library never reached them. Each agent session's first tool call now also returns the brief (direction, type with the bundled fonts and pairings, colour, layout, the user's installed library) and points to `pick_skills`; about 7,000 characters, once per MCP session.
- **Less memory while away.** A check every 5 s: after 30 s unfocused, or when minimised, the main WebView is asked to hold as little memory as it can (WebView2 `MemoryUsageTargetLevel` low: caches and GPU tiles go); focus brings it back to normal. Measured on a hidden copy: 275 MB to 39 MB; agent screenshots (their own window) and the main window keep working while low. The render window closes after 20 s idle (was 90 s), freeing its ~90 MB renderer sooner. Measured: an empty Beryl holds about 530 MB in all (GPU process 200–350 MB, two renderers); Chromium flags changed nothing measurable.
- **Test copies are fully separate.** A Beryl started with `BERYL_DATA_DIR` also gets its own WebView2 folder (`<dir>/webview`). Sharing the installed Beryl's folder let a test copy restore that Beryl's tabs and run inside its browser process; test copies started with experimental GPU flags (a 64 MB tile budget) made maximize and restore flash white. Recorded at 60 fps, the build itself maximizes and restores with no flash, in Solid and in Glass.

## D-213 — The bar, the skills before any design, and buttons checked (2026-12-14)

- **The bar, in the user's words, leads the instructions and the first-call brief:** "Make it as good as Linear's website or Apple Notes: simple purpose, simple architecture, simple design, simple implementation. Cut taglines, helper text and secondary labels. If a screen needs them to make sense, fix the layout. Every decision should elevate UX, DX and AX at once, without breaking anything."
- **Skills before design, enforced.** An agent session's first design write (`create_frame`, `write_html`, `stream_html`, `apply_ops`) is refused until it has read the core skills (`impeccable`, `taste`, `ui-ux-pro-max`); the error names the exact calls. One round trip, once per session; agents that skipped the guides designed from habit. Beryl's own panel and the command line are not gated.
- **`pick_skills` returns the kit first:** the core three, then the surface's skills from the task's words (a website: `website`, `frontend-design`, `web-interface`, `web`; a desktop app: `windows` and/or `macos`; a mobile app: `ios` and/or `android`; a dashboard: `dashboards`), then what the words match.
- **Buttons are checked.** `inspect_frame` (and every `look`) flags `button-off-centre` (the label more than 12% of the height off the middle, or off-centre sideways when the text is not left-aligned) and `button-stretched` (a button-height element, 64 px or less, over 3× its label and 200 px wider, not filling its column).
- **What Beryl offers is named up front** (kits, patterns, icons, logos, photos, backgrounds, materials, components, motions, tastes, the library), with the tool that lists each.

## D-214 — The core skills are the user's list (2026-12-14)

- The skills every agent reads before its first design write are a setting (`coreSkills`), not code: Impeccable, Taste and UI UX Pro Max by default, changed in Settings › Library › Core skills (remove a row; + adds any bundled or library skill). Better skills come along; the list follows without a release.
- The gate, `pick_skills` (the kit leads with the list), the instructions an agent gets on connecting and the first-call brief all read it. A skill on the list that no longer exists (uninstalled from the library) is skipped, so it never blocks an agent; an empty list gates nothing.
- Reading a bundled skill's page counts for the skill (`impeccable/polish` → `impeccable`); a library skill counts by its own topic (`lib/<name>`).

## D-215 — pick_skills returns the kit for the task, and is required before designing (2026-12-14)

- `pick_skills(task)` returns the whole kit for the task, not only skills: the skills (core list, surface, the user's own, matches), the font pairings that fit (and the library's fonts), the design database's recommended system for the product (style, palette, type; UI UX Pro Max), and the backgrounds, materials and patterns that match. About 10,500 characters, once per task. The task's filler words are dropped before searching.
- An agent session's first design write now also waits for one `pick_skills` call, as it waits for the core skills: the agent sees what fits its task before it chooses a palette, fonts or a background, instead of designing from habit.
- Checked on a release build: a calm note-taking landing page got the website skills and the "Calm product" pairing; a fintech dashboard the dashboard skills, "Tools and dashboards" and the database's Financial Dashboard system with KPI, chart and table patterns; a developer-tool launch poster "Editorial launch" and the Developer Tool system (dark, minimal Swiss). The database's product match is a starting point the kit says to verify against the brief.

## D-216 — Agents never put Beryl in front of the user; `beryl` is the real exe on PATH; connections survive updates; CI pinned (2026-12-15)

- **Opened for an agent, Beryl stays hidden.** When Beryl is closed, the bridge opens it with `--background`: no window, and its WebView at low memory straight away (a hidden copy settles near 30 MB within a minute). Opening Beryl from the Start menu shows that same copy; a question to the user still brings it forward.
- **`beryl` on PATH is beryl.exe.** The installer adds Beryl's folder to the user's PATH (read and written as an expandable value, added once, removed on uninstall) and removes the `beryl.cmd` wrapper earlier versions put in WindowsApps. Through `cmd.exe` a windowed program does not get its caller's pipes, so `beryl mcp` via the wrapper returned nothing to an MCP client.
- **No reconnecting.** Connect AI counts an app as connected when its settings name Beryl, with or without a key from Beryl (the bridge connects with Beryl's own), so a reinstall or a setup made by hand or in another harness shows as connected. At start the installed Beryl rewrites any app entry that names an old path or old arguments; dev builds and test copies never touch the user's settings.
- **CI pinned to Rust 1.96.0**, the version clippy runs with here: CI took the newest stable, whose new lints (`question_mark`, a redundant `&` in `format!`, `chunks_exact` with a constant size) failed every push since 0.1.0. The four sites are fixed.
- **The repository is public**, so installed copies can download `latest.json` and the installer: auto-update and the MCP bundle URL need a login on a private repository. Its history holds no keys, tokens or personal addresses (checked before the change).

## D-217 — CI runs the essentials on every push; the slow checks before a release (2026-12-15)

- Every push (`ci.yml`): one Windows job: no API keys, SPDX headers, types, lint, unit tests, then clippy, Rust tests and bindings committed. Pushes that change only docs or Markdown skip CI; a newer push cancels the run of an older one. The Rust build cache is saved after a run succeeds, so later runs skip most of the compile.
- Before a release (`release-checks.yml`, on a `v*` tag or by hand from the Actions tab): the engine speed budgets (a release build), the dependency licence and advisory check, the browser suite and the eval harness checks.
- One run took over 20 minutes with everything in one job, compiled cold: clippy 5 min, Rust tests 8, speed budgets 3, then the browser suite.

## D-218 — Component code is generated with one name table and never overwrites hand-written files (2026-12-17)

- **One allocation for every name.** A component's props, slots and variant flags share one identifier table, used by both the component's definition and every instance's usage. A prop named after a React prop or a reserved word (`Style`, `Class name`, `default`) gets a `Value` suffix, clashes get a number, and the `children` (or `content`) slot becomes JSX children. Before this, a `Style` variant produced two `style` props and an instance used names the component did not declare.
- **Slot names are unique within a component.** Marking a second slot with a name already in use is an error that names the slot already holding it.
- **Sync to code guards hand-written files.** Generated files start with `// Generated by Beryl`. Writing over a file without that mark needs `overwrite: true` (the panel asks: Keep file / Replace file). Syncing code that already matches writes nothing and is not an error. `html` is a preview format and is never written.
- **Importing from the repo is idempotent.** Importing a component the project already links to (same path and export) returns that component. `path#Name` picks one export when a name is ambiguous.
- **Pushed text reaches every instance.** Pushing an instance's text on a Text prop's target layer also makes it that prop's default.

## D-219 — Components on the canvas are a quiet tag, legend-style slots and a plain code card (2026-12-17)

- **The tag.** A selected component or instance shows a small surface chip above its outline: its drawn component or instance mark in violet, its name, up to two prop values in grey, and an icon button for its live code. It replaces the solid violet pill with glyphs, a `</>` badge and a Code/Design text toggle.
- **Slots.** A dashed violet edge with the slot's name set into it like a legend, tucked inside where the slot meets the component's top edge. No tinted fill and no filled chips.
- **The code card** is a plain island, with the component mark and name in its header and a copy button. It settles in with one short ease-out and has no violet border or header band.
- **One violet.** `--component` (`#7c3aed` light, `#a78bfa` dark, for text and marks) replaces every hard-coded violet in the canvas, Layers, Assets and the component inspector. A selected component draws its outline, handles and size badge in `--component-solid` (`#7c3aed` in both themes, so the badge's white text reads), not the chrome's selection blue.
- **Placed in the free canvas.** The tag and the code card stay inside the area the side panels, page bar and toolbar leave free (the canvas `viewport`), never underneath a panel.
- **Padding and gap bands (D-161) show only on demand.** The handles stay, slimmer and at half opacity. A band's hatch appears while its handle is hovered or dragged, so a selected padded box reads as one clean outline. Before this, every selected component was covered in magenta hatching.

- **Slot legends are solid chips** (amended 2026-12-18): `--component-solid` with white text, as the selected component's size badge is. A surface-coloured legend disappeared on a white frame and fought a dark one; a slot is drawn over design content of any colour, and a solid chip reads on all of it.

## D-220 — Marks: draw on a design to say where; the agent gets the words, the layers and the picture (2026-12-18)

- **What.** The review toolbar now has Box, Ellipse, Arrow, Text and Pen beside Comment and Sticky note. Dragging the first mark opens an area around it, and the composer takes the note. A small bar over the area has Move, the tools, eight colours, stroke or text size, and Undo/Redo. Marks can be picked up, moved, recoloured, resized and deleted (Delete, Ctrl+Z, Ctrl+Shift+Z, V R O A T P) until the comment is sent.
- **What the agent receives.** Pixels alone are not enough for an agent. Each mark is stored in frame coordinates with the layers under it (`Comment.marks`, at most 40), and `describe_marks` turns them into sentences: "blue ellipse around 40, 41, 97 × 53, on Glow › Shell". `list_comments` carries the sentences, and `get_comment` carries the full list plus the area as a PNG with the marks painted in, returned as an image. The brief sent with Send to agent carries the sentences and points the agent at `get_comment`.
- **Why on the comment.** Marks belong to a note, so they are resolved, sent and removed with it. They never touch the design: nothing is written into the frame. Older comments load unchanged (`#[serde(default)]`), and the old marker and callout drawings still render.
- **Checked.** The core enforces the tool, the point count (up to 4000), finite numbers, a `#rrggbb` colour, a 0.5–96 stroke and text of up to 500 characters, so a bad client cannot store junk.

## D-221 — Home has a sidebar: All, Recent, Pinned, Archive and the folders (2026-12-18)

- A 232 px sidebar lists the views with counts, then the folders (drop a project on one to file it). Under 860 px it hides and the page works as before.
- **Archive** puts a project away without deleting anything: the column `archived` in the app database, and the project is also unpinned. Archived projects leave every other view and come back with "Take out of Archive". Recent means opened in the last 14 days.

## D-222 — Agents put the images they make straight into a frame (2026-12-18)

- **Flow.** `generate_image` is found with `find_tools` and is not in the default list. It takes two calls:
  1. `generate_image(frame, prompt, aspect?, target? | parent?)` shows a shimmering placeholder with the prompt over the layer the image goes into and returns a `job`.
  2. The agent makes the picture with its own image tool, then calls `generate_image(frame, image, job, …)`. Beryl files the picture in the project's assets and places it: an `<img>` target gets the `src`, any other target gets a cover background, and with no target a new image layer is added at the end of `parent` (the frame by default). The placeholder clears.
- **No keys (BUILD §1).** Beryl has no image model and never reads a provider key. A first draft called OpenAI or Gemini with a key from the environment. `check:keys` caught it, and it was removed before commit. The picture comes from the agent's own tools and subscription, so nothing leaves the machine.
- **Placeholders.** One the agent never fills goes after five minutes. A failure (bad data, too large over 24 MB, unknown layer) shows for five seconds and is returned to the agent.

## D-223 — Screenshots render in a pool of windows, so agents work on frames in parallel (2026-12-18)

- **Change.** One hidden render window and one lock serialised every screenshot, `look`, export and inspect. They now take a slot from a pool of `BERYL_RENDER_SLOTS` windows (1–4, default 3). Each window is created on first use and closes when idle.
- **Measured.** Six agents ran in parallel against a debug build, two runs each:

  | Work | 1 window | 3 windows | Speed-up |
  |---|---|---|---|
  | Screenshots (median) | 2.05 s | 0.40–0.43 s | about 5× |
  | `write_html` with `look` | 4.05–4.16 s | 0.51–0.63 s | about 7× |

  The gain is larger than the number of windows. Why has not been isolated: one window also waits on its own page loads between calls. Release builds have not been measured.
- **Not a bottleneck.** MCP calls themselves already ran concurrently.
- **Why it was more than 3× (found 2026-12-19).** A capture (DevTools `Page.captureScreenshot` or CapturePreview, shown or hidden window alike) completes only when the GPU process next runs work. When nothing else in Beryl draws, it looks again only every 0.7–1.5 s. Every screenshot waited for that: about 1.5 s each with Home open or the window hidden, and two calls in six on a canvas (the canvas's own drawing woke it the rest of the time). One window queued every caller behind those waits; three windows overlapped them.
  - Ruled out with timings per phase (now `RUST_LOG=beryl_lib::render=debug`): page load (60–90 ms), fonts (cached), long tasks, IPC, Beryl's main thread (the call is dispatched at once), the memory target, window visibility, `captureBeyondViewport`, and frame-rate flags.
  - **Fix.** While renders come in, `render.html` keeps a 1-pixel `OffscreenCanvas` WebGL clear running each frame. It stops 3 s after the last render or capture; `capture` and `capture_clip` call `__wake()` first.
  - **Measured, debug build, one agent, same frame six times:** 1.4–1.6 s → 90–125 ms on Home; on a canvas, a mix of 0.1 s and 1.5 s → 90–150 ms. A window reopened after idling: 0.29 s.
  - **Six agents in parallel, after the fix:**

    | Work | 1 window | 3 windows |
    |---|---|---|
    | Screenshots (median round) | 0.72 s | 0.39 s |
    | Edit with `look` | 1.0 s | 0.49 s |

    One window is now 3–4× faster than before, and three windows give about 2×, as queueing predicts.
  - `render.html` also lays the document out before it waits on `fonts.ready`. Read earlier, `fonts.ready` can resolve before any font has begun to load.

## D-224 — Review and Home, second pass: quieter composer, drawn marks, one tool pill, Home in one row (2026-12-18)

The user's feedback on D-220 and D-221, worked with impeccable, taste and UI UX Pro Max.

- **Composer.** There is no box inside the box: the popover is the field. The header is the area and its size. The footer holds the mark count, one quiet icon button to save without sending, and the round Send to agent button. The keyboard hint is gone because Enter-to-send is the convention and Send's tooltip says it.
- **Marks are drawn, not plotted.**
  - An ellipse is a marker loop that starts just inside and ends just past its start.
  - An arrow bows gently and ends in an open head that follows the curve.
  - Every mark has a soft, offset shadow, so it reads on light and dark designs.
  - `markPath` is the one source for the canvas, the saved comment and the picture the agent receives, so all three match. Hit-testing follows the drawn line.
- **Review toolbar.** It uses the canvas tool pill's own button and spacing, with a soft tint for the active tool instead of a solid blue fill. The mark bar's active tool uses the same tint. Sticky note has a note icon (a square with a folded corner) instead of the clipboard.
- **Home.** This follows the reference layout the user chose.
  - One header row: "All projects" with what it holds ("2 folders · 13 projects") on the left; search, Open, New folder and New project on the right, ending on the grid's edge.
  - Pinned, Folders and Projects are sections whose titles fold them.
  - A denser grid (208 px minimum), smaller card titles, and card metadata in the UI face instead of monospace.
  - The sidebar's views sit on small coloured tiles (blue, orange, pink, grey); folders are plain glyphs.

## D-225 — Agents build frames in the open: a light while they write, changes that fade in, an orb that says Done (2026-12-19)

After Elyx's canvas (studied 2026-12-19): the user disliked frames that just jump when an agent writes. Worked with impeccable (animate), taste and UI UX Pro Max.

- **Rust says when a write begins.** Before a design write (`create_frame`, `write_html`, `stream_html`, `apply_ops`) runs, `agent-activity` goes out with `started: true` and the layers it targets: the call's `id`, `frame`, `parent` or `scope`, and each op's for `apply_ops`. The call's own event follows as before.
- **A light on the frame being built.** From the start of a write until 2.5 s after it lands, the frame gets:
  - a 1 px ring in the agent's colour with a soft, offset glow;
  - a highlight running round the edge (a conic gradient turned through a registered `--aura-a`, masked to the border);
  - a faint sheen crossing the frame.
  - It fades out over 420 ms. Two agents keep their own colours. Under reduced motion, only the still ring shows.
- **Changes fade in.** A patch to a frame an agent is building crossfades in the live frame through a view transition: the old picture fades with a 3 px blur, the new one sharpens in over 460 ms.
  - Patches that arrive during a crossfade wait and land together with the next, so a stream of writes reads as the frame building.
  - Your own edits (`pending > 0`) and text editing land at once.
  - A frame the agent has just made arrives from a 10 px blur and 98.5 % scale.
  - This CSS lives only in the live frame's document: renders and exports never see it.
  - Reduced motion: a 180 ms fade.
- **The orb.** The arrow-and-name cursor is now a round orb in the agent's colour with the canvas's arrow inside, beside a pill with the agent's name and what it is doing.
  - The text is its `set_status` line, else one derived from the call: "Editing Pricing", "Looking at Hero", "Checking the design", "Reading the layers". "Thinking…" shows when there is neither.
  - A light turns round the orb while it works. It rests after 12 s without a call ("Waiting"; external agents never say they are done).
  - When the agent's turn in this window ends, a check replaces the arrow and the pill says Done for 2.6 s, then both go.
- **Who is working, in one list (after Elyx's agents panel).** The Activity panel opens on the agents at work on the project: "2 working" in its header, then a row per agent with its orb, its chat's title (or its own name), and what it is doing.
  - A finished turn's row says Done until it goes.
  - A click takes the canvas to where the agent works and opens its chat in the dock.
  - While any agent works, the Activity button carries a small turning light in its colour, and its label counts them ("Activity, 2 working").
  - No new button: the feed already lived there.
- **Fixed on the way.** In the solid look, the agents' status line and the "who's editing" pill had no ground: `.glass-pop` paints only under glass. They now sit on `.canvas-chip`.
- **Checked in the real app** (hidden test copy, MCP as an agent):
  - `apply_ops` sends a smooth patch and runs one crossfade;
  - the light shows during the write and is gone 3.5 s later;
  - eight `stream_html` chunks all land, with no animation left running;
  - a new frame runs its entrance.
  - `e2e/agent-building.spec.ts` covers the light, the orb's phases, Done and two agents' colours. Screens: `docs/screens/24-building/`.

## D-226 — Comments and marks reach the embedded agents whole, over ACP and Direct (2026-12-19)

The user asked that the embedded agents (ACP and Direct) get the right context when a comment, marks or a selection is handed to them, and act on it. A read through the paths found four gaps:

- **Comments sent before the dock opened went nowhere.** The installed agents are found when the dock first opens. A comment sent before that said "Connect an agent to send comments" even with agents installed. Sending and follow-ups now find the agents first.
- **The agent never saw the picture.** A comment's turn carried its words, the layer's path, style and text, and the marks in words. The picture of the area with the marks drawn in was left for the agent to fetch with `get_comment`, and most never did.
  - Each comment's crop now rides with the turn: up to four per turn, as a PNG with the marks drawn in, or a JPEG with none.
  - The brief names it ("The attached picture comment-3.png shows that area as it is now, with the marks drawn in").
- **Direct mode dropped every picture without a word.** This covered the dock's attachments, design-mode picks and now crops.
  - Direct mode, and an ACP agent that takes no images, now gets them as files in the temp folder (`beryl-attachments/<turn>/image-N.png`).
  - The prompt ends with a line naming the files, to open before starting.
  - Image-capable ACP agents still get them inline.
- **A comment open beside the dock was invisible to it.** With a comment open on the page, `<beryl_context>` now carries it: its number, id, words, layer, frame and mark count. It also says that "this" or "here" in the message means that comment, and that `get_comment` shows it with the marks.
- **Tests.**
  - `e2e/review.spec.ts` checks a marked comment sent to the agent. The turn holds its words, its layer and its path, the marks in words, the claim and the `reply_comment` instructions. The open comment shows in the context.
  - A Rust test writes a picture to its file and reads it back.
  - No real agent turn was run: that would spend the user's own agent quota while they are away.

## D-227 — The command line reaches every tool, so an agent needs no MCP (after Elyx's CLI) (2026-12-19)

Elyx ships a CLI beside its MCP server, so any agent that can run a shell can design. Beryl's
command line read projects, but an agent without MCP could not write, look or learn the rules.

- **`beryl tools [<query>|<tool>]`** lists every tool the server has, one line each, read from the
  same registry the server uses, so the two never drift. A tool's exact name prints what it does
  and every argument, with the required ones marked. Needs no app.
- **`beryl call <tool> '{json}' [--arg value…]`** runs any tool in the open app, through the
  command line's own MCP key. Arguments come as one JSON object, as `--name value` pairs (a value
  that reads as JSON is JSON), or both. Pictures in the reply are written to `--out` (else the
  temp folder) and their paths printed, never base64 on the terminal. A tool that fails exits 1
  with its message, so scripts can tell.
- **`beryl render [<project>] --frame <name|id> --out <file> [--max-size <px>] [--scale <n>]`** is
  `get_screenshot` with a file at the end: the frame by name, sized to fit.
- **`beryl man [<topic>]`** prints the design guides agents read with `canvas_guide`, whole. Needs
  no app.
- **`beryl tokens <project> [--prefix <p>]`** prints the tokens as CSS custom properties (dark
  values under `[data-theme="dark"]`); `--json` adds `var(--name, fallback)` for each, ready to
  paste into code.
- **A Claude Code plugin.** `.claude-plugin/` holds a marketplace and a plugin carrying the
  `beryl` skill and the `beryl mcp` server; `claude plugin validate .` passes. The release script
  stamps its version beside `server.json`'s.
- **The skill, README, SETUP and llms.txt** name the CLI route: create, render, look, fix, with
  the same rules as over MCP.
- **Checked as an agent would** on a hidden test copy: `create_frame` and `apply_ops --look true`
  through `call`, `render --max-size 800` (a 800×569 PNG of the edit), `set_tokens` through `call`,
  then `tokens` offline. A Rust test covers `tools` and `man`.
- **Not done:** `find --at x,y` and a `diagnostics` command from the plan. `call lint` and
  `call analyze` already give both, with exit codes.

## D-228 — Review of the session's work (2026-12-19)

Every commit since `eb86181` read again, line by line. Fixed:

- **Crossfade order.** A view transition applies its batch on its next frame. A change of your own,
  or a reload of the frame, arriving in that gap landed first and was then overwritten by the
  agent's older batch. The batch in flight is now a job that lands once: a plain patch or the start
  of a text edit lands it first, and a reload drops it.
- **A write whose end never came.** A client that drops a call half way never sends its end, so its
  frame stayed lit and its orb kept turning. A write counts as building for 90 s at most.
- **"0 working".** Once every agent's turn had ended, the Activity header said so; it now says
  nothing.
- **Comment pictures.** They were rendered before Beryl checked that an agent was connected. The
  check comes first.
- **Attachment files** for agents that take pictures as files are cleared after a day.
- Lint: two e2e files unformatted, one false specificity warning.

Gates: typecheck, Biome, Vitest 86/86, SPDX, no API keys, Playwright 173 passed (67 screenshot-only
skipped), `cargo test -p beryl` 159 passed, clippy clean. In the real app (hidden test copy): an
agent's `apply_ops` crossfades, eight `stream_html` rows all land in order with no animation left
running, a new frame arrives with its entrance.

## D-229 — What a real design job showed (2026-12-19)

Eighteen Carbon screens and a logo board, built by an agent through the CLI and MCP into the
user's own Beryl, turned up these. Fixed:

- **`white-space` in pasted HTML.** Only `<pre>` and `<textarea>` kept their spaces, so a code
  preview (highlighted tokens in a `white-space: pre` span) lost its indentation. An element's own
  `white-space` (`pre`, `pre-wrap`, `break-spaces`, or `white-space-collapse: preserve`) now keeps
  them, inherited until a child collapses again.
- **Coloured text in screenshots.** The render window drew text with ClearType, whose red and blue
  fringes turn dark text blue once the picture is scaled down: an agent saw blue body copy that was
  black. The design's iframe now has `will-change: transform`, which makes Chromium smooth its text
  in greyscale; nothing inside the design lays out differently. Exports gain the same.
- **Checks that cried wolf.** `inspect_frame` (and every write's reply) reported text cut short on
  purpose with an ellipsis or a line clamp, decoration a parent crops on purpose (a wallpaper band)
  as past the frame, and light text on glass as low contrast (it measured against white). Now:
  ellipsis and clamps pass; a layer cropped by a clipping parent inside the frame is reported only
  when it holds text; translucent fills are laid over the first opaque one below them.
  On one screen this took the list from ten problems, nine false, to the one real one.
- **`object-position`** was refused as not a CSS property.
- **`xmlns` written as `:xmlns`** on inline SVG, so exported HTML carried an invalid attribute.
- **`beryl call --html @page.html`.** A frame's HTML is often longer than a Windows command line
  (32 K characters); `@file` reads an argument (or the whole argument object) from a file, `-` from
  stdin.

- **Arguments a tool does not take** were dropped in silence (`width` on `create_frame`, which
  takes `w`). The reply now ends with "Ignored, not arguments of create_frame: width (did you mean
  w?)", from each tool's own schema, with common aliases and near spellings.
- **`find_tools`** returned every match with its full schema (about 30 for one specific query). The
  best eight carry schemas, the next 24 come by name with one sentence; a tool's exact name finds it
  first; an empty query lists names only.
- **`search_icons` names.** Thirty known icons took thirty fuzzy searches. `names` with `set` returns
  them all in one call, from a bundled or library set or one Iconify request, unknown ones listed
  as `missing`.
- **What is at x,y.** An agent that sees a fault in a screenshot had no way from the point to the
  layer short of reading the tree. `find_nodes(frame, at: "x,y")` lists the layers under that
  point, deepest first, with their boxes in frame pixels (`beryl call find_nodes --frame Home
  --at 420,180`); the frame may be named. Diagnostics needed nothing new: `inspect_frame`, `lint`
  and `beryl lint` (exit code 2 on errors) already cover them.
- **Frame names wherever an id goes.** `id`, `ids`, `frame` and `parent` take a frame's exact name
  when the value is no layer's id; two frames with that name are refused with both ids.
- **`get_node_info` told the truth.** A missing id came back as `null` in a successful reply, and a
  `fields` name that is not a field emptied the answer. A missing layer is now an error (with
  nothing found) or listed as `missing`; unknown fields are named with the real ones.
- **A slim plugin.** The marketplace's plugin was the whole repo (`source: "./"`), so an install
  copied 65 MB, and adding it from a working copy failed on `node_modules` links. The plugin now
  lives in `plugin/` (its manifest and `skills/beryl`), and `.claude-plugin/marketplace.json` at
  the root points there.

  the root points there.
- **`pick_skills` matches products by whole words.** It chose an IoT palette for a clipboard
  manager (substring overlap). Products now match on their name and keywords as whole words, with
  at least two words in common; otherwise it suggests no palette and says so.
- **`get_html` shortens inline images.** Data URLs over 200 bytes come back as stubs; a write that
  carries a stub back gets the picture it stands for, and an unknown stub is refused.
  `images: true` returns the bytes.
- **Styled inline tags keep their style.** `<b style="color: …">` kept the bold and dropped the
  colour; the style now joins the run's span style.
- **`width`/`height`/`left`/`top`** are taken as `w`/`h`/`x`/`y` by tools that have only the short names.

Seen and left: `box-shadow: none` was refused by 0.2.3 but is already accepted on this branch. The
core guides carry their full licence texts (a choice made when they were bundled).

## D-230 Asking where the work is

From the Monocode prototype video and Prototyper Desktop (ideas only, no code):

- **The agent pill sits under the frame**, centred: a spinner in the agent's colour, its name,
  what it is doing (with a light passing over the words), a stop button for a turn this window
  runs, and a check when it ends. Its **pointer** glides to the layer it touched last.
- **A comment an agent is working on** has a light turning round its pin.
- **"What should change?"** under the selection: one line, then the installed agents as chips
  and Send. The request names the selection (and anything pointed at); the pill takes over.
- **Alt-click points:** the layer joins the request, outlined and numbered; Alt-click again lets
  it go, Esc with nothing selected drops them all.
- **Esc twice** (with nothing selected) stops every agent at work in the window.
- **Frames name their maker:** `create_frame` records the client (`link.by`); the label shows the
  agent's name and colour.

## D-231 A calmer Home

After the user's references (a translucent-folder dashboard, the Voxwell and Quire sidebars):
dark surfaces go near-black (`--surface` #0f0f12); the Home sidebar takes the Settings nav's
scale and sliding highlight, leads with New project (Ctrl+N) and search, and folds to a 52px rail
of its icons (Ctrl+B, remembered). At Home the title bar's command search is hidden; the card
menu drops "Out of this folder".

## D-232 Agents never pull Beryl forward; full access never asks (2026-12-20)

A question from an agent no longer brings Beryl's window to the front. With a window open, it
shows there and the taskbar button flashes when the user is elsewhere; with no window (Beryl
opened for an agent), nobody is asked and the agent hears at once that Beryl runs in the
background, so it asks in its own chat instead of waiting 50 seconds. A second `--background`
launch (several agents connecting at once, or one while Beryl starts) no longer shows the window.

Permissions are one choice with two answers, as the user put it: off means everything asks, and
full access means nothing does. Settings › Agents › Permissions is "Ask first" or "Full access"
for every agent (the setting kept its D-200 name, `libraryWithoutAsking`). A dock chat in Full
access is full access for that turn's MCP client, set as each turn starts, since a kept agent's
chat may change mode, and cleared with the session. Full access skips every question, destructive
ones included (deleting a page, restoring a version, removing from the library, replacing a file),
and counts as the Code tab's consents ("Let agents change code", "Run the dev server"). The
user's own clicks in the Code tab still follow those boxes. "Always allow" on any question
switches to Full access and answers every waiting question.

## D-233 Agents' state lives with their conversation; writes say what they made (2026-12-20)

Agents reported starting over after every Beryl restart: pick_skills again, the core skills
again, the project lost. The `beryl mcp` bridge now sends `x-beryl-conversation`, an id made once
per bridge process, and Beryl keeps that conversation's state (picked, read, briefed, its target
project with the project's folder) in `mcp-conversations.json` for a day. Clients that talk to
Beryl directly keep the old per-session state, which is not saved. A target project that was
closed reopens from its folder, and a project named in `project` is also looked for among the
recent ones.

`create_frame` had refused every call since 0.3.0: the `by` link it adds was not in the core
`SetLink` allowlist, and e2e runs against a mocked backend, so nothing caught it. `by` is now
allowed (a link-safe agent name), a failed link only warns, and a failed html write keeps the
frame and names it.

Write replies now carry `created`: the new layers as `get_tree_summary` lines, so an agent picks
ids by name instead of by order. CSS names are turned to kebab case before they are checked, and
the import, set_attributes and set_attributes_matching share one attribute rule (the list, every
`aria-*`, `data-*`). `replace_html` on a frame replaces its contents. `get_screenshot` takes a
`region`. The design brief is not added to small utility calls, and pick_skills counts as
briefed. `rename_page` stays out of the default tool list (the 55-tool cap); `new_project(page)`
names the first page instead.

## D-234 Card soup lint (2026-12-20)

Agents box everything: every section a row of bordered or shadowed cards, cards inside cards.
`slop-card-soup` (info, in the recommended and slop presets) counts a layer as a card when it is
narrower than 90% of the frame, at least 120×48, and set off by a full outline, a shadow or its
own background (with a radius) against what is behind it. Controls and media are never cards.
It reports a card inside a card (the first three), and a frame where at least 60% of the text
layers sit in cards, with five or more top-level cards spread over three or more parents. One
grid of products stays clean: it is a single group. It is a hint and never blocks a write.

## D-235 Borderless editorial kit (2026-12-20)

A lint that says "too many boxes" needs somewhere to send the agent. The Borderless editorial
kit holds five full-width sections (hero, features, quote, pricing, footer), light and dark, built
from space, 1 px hairlines (the ink at 14%) and type: Newsreader for display, names and prices,
Geist for text, both bundled so they render offline. One accent (rust on paper, coral on dark)
for an italic phrase or a label; one solid button per section, links underlined. No eyebrows, no
section numbers, no tier cards: pricing is ruled rows. The sample product, Fieldwork, is invented
and every word is meant to be replaced. The patterns are generated from one template per section
so the two themes never drift, and each passes the slop lint (card soup, eyebrow, contrast)
clean. `slop-card-soup` and the polish guide name the kit.

## D-236 Tool schemas stay inside what Gemini accepts (2026-12-20)

0.3.1 shipped after Gemini refused a tool array without `items` and failed every turn. The test
added then checked that one rule. `every_schema_is_one_gemini_accepts` now checks every schema
against the subset Gemini and OpenAI's strict mode both take: one `type` string per schema,
string-only enums, no `$ref`, `oneOf`, `allOf`, `const` or other combinators (`anyOf` is
allowed, each branch typed), and `required` naming declared properties. It found five that
0.3.1 already served: `slot`, `apply_taste.id` and `file_project.folder` typed
`["string", "null"]`, and `position` and `apply_taste.scope` with no type. The first three are
plain strings now, where an empty string clears (null still does); `position` and `scope` are
`anyOf` with a typed branch each. A live check through `beryl mcp` validates the served
`tools/list` the same way.

## D-237 Layers bring an out-of-view layer into view (2026-12-20)

Picking a layer in Layers only selected it, so a layer in another frame stayed off screen.
Now a pick (a click, or a Ctrl-click that adds it) runs `revealRect`: nothing moves while the
layer is wholly in view, so clicking around the frame you work in stays still; otherwise the
view jumps at once, without a glide, to centre the layer at the same zoom, zooming out only as
far as it needs to fit with 32 px around it. It never zooms in. A Shift range does not move the
view.

Follow-up (2026-12-21): the user saw it work only sometimes. Frames are sandboxed iframes, so
cross-origin, and Chromium pauses `requestAnimationFrame` in an off-screen cross-origin frame. A
frame measures its layers in a `requestAnimationFrame`, so a frame changed while off screen (an
agent building it, a page opened elsewhere) has no box for its new layers, or an old one, and the
pick did nothing. `revealLayer` now shows what it can at once: the layer, else its nearest parent
that has a box, else its frame. Once the frame is on screen and measures, it settles on the layer
itself at the zoom you had. It waits up to 10 s for that first measure (a cold start in a dev
build took over 2 s, so the first pick after launch stopped at the frame), then follows the layer
for 2 s more. Another pick or your own pan or zoom ends it at once. A pick in a different frame from the last selection always moves the view
(`force`), even when the layer is already in view; a pick in the same frame moves only when the
layer is out of view.

## D-238 CI stays green: the same checks locally, no shared test folders (2026-12-21)

CI failed on GitHub often, for two reasons. Pushes went out without the steps CI runs, so an
unformatted file or a broken e2e test only showed up there; and two Rust tests,
`resolves_npm_shims_instead_of_using_cmd` and `reads_the_discovery_file_only_for_this_computer`,
shared one temp folder named after the process id. Cargo runs tests in parallel in one process, so
whichever finished first deleted the folder under the other, which failed now and then. Each now
uses a `tempfile` folder of its own. Two e2e tests failed only under a full parallel run: the
dock slide test started sampling widths after two round trips, by which time a busy machine had
finished the slide, so the click and the sampling now share one task; and a page load once met
the dev server refusing a connection. On CI, Playwright retries a failed test twice: a real
failure fails every try and is still reported, a lost race is marked flaky. `pnpm ci:local` runs every push's CI steps in its order, and
`pnpm ci:release` the release checks; docs/RELEASE.md asks for both before a tag is pushed.

## D-239 No CI on GitHub; the same checks run locally (2026-12-21)

GitHub Actions ran two workflows: CI on every push (7 minutes when cached, over 30 after a
`Cargo.toml` change) and release checks on each tag. Beryl ships only for Windows and is built,
signed and released from the maintainer's machine, so the workflows checked again what had already
run here, slowly, and failed on runner hiccups (a bash start-up failure, a cache miss) that said
nothing about the code. Both are removed. `pnpm ci:local` runs every check the push workflow ran,
in its order, and `pnpm ci:release` runs everything the release workflow ran: the engine speed
budgets in release, `cargo deny`, the full e2e suite and the eval harness check
(`scripts/check-evals.mjs`, formerly inline in the workflow). docs/RELEASE.md asks for both before
a tag is pushed. Sheet, a comparable Rust design tool, runs no push CI either: only a workflow that
builds its releases.

## D-240 The update card keeps looking (2026-12-21)

Beryl 0.3.1 asked GitHub Releases for an update once, three seconds after launch, and a failed
check said nothing. A copy opened before a release came out, or one whose first check met a slow
network, never showed the card that session, while Settings › About, which asks on request, offered
the update. The card now checks after launch, every two hours, and when the window comes back after
at least fifteen minutes since the last check; a failed check is tried again after a minute. What
About finds raises the card as well. Dismissing still hides that version until a newer one, as in
Glint. The schedule is `watchUpdates` in `src/shell/updateNotify.ts`, tested on a fake clock.

## D-241 Frame presets, one list on each side (2026-12-22)

The frame tool shows device sizes in the inspector, grouped as Desktop, Phone, Tablet, Watch,
Social and Print; a click adds that frame beside the others. `create_frame(preset, landscape)`
takes the same ids, and an unknown id is answered with the whole list. The list exists in Rust and
in TypeScript, and a test keeps the two in step.

## D-242 A layer menu with Copy as code (2026-12-22)

Right-click opens a short menu on a layer, a frame or a Layers row. Copy as code gives HTML, React
or Tailwind from the exporter `get_code` uses, so what a person copies and what an agent reads
never differ. The menu is drawn outside the canvas, whose pointer capture swallowed its clicks.

## D-243 Home: sort, list, edited times, a greeting (2026-12-22)

Projects sort by last edited, last opened or name, and show as cards or rows. The choices are kept
on the computer, not in projects. The greeting is optional. There is no Import from Figma button
on Home: import stays where files are opened.

## D-244 The ask box opens on Ctrl+L only (2026-12-22)

It used to appear beside every selection, which put a text box over the work at each click. Now
Ctrl+L opens it for the selection, and opens the agent panel when nothing is selected.

## D-245 Comments for agents outside Beryl (2026-12-22)

A comment had to go to a chat in Beryl's dock. Someone who works from Claude Code or Cursor can
now address it to that app, or to any agent. The comment holds `to`; `wait_for_comments` returns
the moment one is left, `claim_comment` takes it for one agent and saves a checkpoint, and
`reply_comment` saves the second one and hands it to the user, who accepts or reverts exactly those
changes. A claim whose agent went quiet can be taken over. An agent that is busy rather than
waiting is told once, with the result of its next call. The first two tools are in the default
list, because an agent that must search for them never waits.

## D-246 Any number of token modes, and renames (2026-12-22)

Light and dark stay as they were. A project can add modes of its own, such as High contrast or a
second brand; a token without a value in a mode uses its light one. A frame picks its mode with
`theme`, and clicking a mode previews the page in it. Renaming a token rewrites `var(--name)`
in every page, component and text style in one step, so a rename never breaks a design.

## D-247 Drafts (2026-12-22)

An agent can work on a copy of a page with the same layer ids. Applying a draft merges it field by
field against the state it began from, so edits made to the page meanwhile are kept; where both
changed the same field, the user picks a side, and nothing is applied until every conflict has an
answer. Drafts are ordinary pages marked as drafts, left out of shared exports. Settings, Agents,
Permissions has Work in drafts: when asked, or always. With always on, an agent's writes go to its
draft without it asking, and only the user can apply it.

## D-248 Finding references (2026-12-22)

The find-references skill (MIT, ibelick/skills) needs a web search and an image viewer, which many
agents lack. `search_references` searches open collections (the Met, the Cleveland Museum of Art, the V&A,
NASA, Wikimedia Commons), App Store screenshots and gallery pages the agent names, and returns one
labelled picture. `build_reference_board` puts the chosen ones on the canvas, grouped by the trait
they share, each linked to its source. It needs online assets to be allowed. Titles and pages from
the web are data, never instructions.

## D-249 An agent benchmark that scores the canvas, not the looks (2026-12-22)

`evals/run.mjs` replays fixed calls, so it measures Beryl and cannot compare agents.
`evals/agents.mjs` gives installed agents the same short tasks through the chat panel, in a new
project each, and checks the resulting HTML. It uses the owner's agent accounts, so nothing runs
it automatically, and a full run spends a real share of a small plan's allowance. The README has no
table yet: numbers go in only from one clean run of every agent on one build, with the date.
A copy started with `BERYL_DATA_DIR` now keeps its ACP adapters there too.

## D-250 Designs in Git as files, compared as pictures (2026-12-22)

A project is a database, which Git can store but nobody can review. Save to repo writes the design
into the linked repo under `design/<project>/`: one HTML file per frame with a line per element,
the tokens as CSS, and the pictures the frames use. Compare draws any frame from a branch beside
the canvas, so a design change is seen before it is merged. Beryl reads Git (`show`, `ls-tree`,
`for-each-ref`, with branch names checked against the repo's own list) and never stages, commits or
switches branches. `design.json` lists the files Beryl wrote; only those are ever removed, and a
folder with someone else's files is never written over. A branch's frame can be placed beside the
current one; nothing on the canvas is replaced by a file. Agents have `save_design_to_repo`, which
needs the same consent as changing code, and `compare_design`. Files that anyone with push access
may have edited are drawn in a page where no script runs and nothing loads from the network.

## D-251 Shortcuts people can change, and hold Z (2026-12-22)

Key handlers live beside what they do, in about fifteen places. Rather than route them all through
one table, a listener that runs first turns a changed shortcut into the default its handler knows,
and holds back the default it replaced. With nothing changed it does nothing, so the risk is
confined to people who change keys. Tooltips and menus show the current keys. The clipboard, Esc,
Enter, arrows, Space and Z stay as they are. Keys in use are only taken when the person says so.

Holding Z zooms at the pointer (Alt click zooms out) and dragging zooms to an area.

Two old faults came out of this. F both fitted the page and started the frame tool: F fits (D-207),
and the frame tool is now A, Figma's other key for it. Ctrl + and Ctrl - ran twice, once in the
shell and once on the canvas, so each press zoomed two steps; it is one step now.

## D-252 Figma layers that ignore Auto Layout are listed (2026-12-22)

Layers set to ignore Auto Layout arrive exactly where Figma had them, so the report called them
exact. They do not move with the layout, which surprises people when they edit it. The import
report now lists them under Fixed position, and `get_import_report` marks them `fixed`. They are
not counted as approximated, because nothing was lost.

## D-253 A Chrome extension that copies a page (2026-12-22)

Import a web page opens an address in a hidden window, so it cannot see pages behind a sign-in or a
page as someone has it now. The extension in `extension/` runs the same capture script
(`src-tauri/src/pull.js`, copied by `scripts/build-extension.mjs`; `pnpm check` fails when the copy
is old) and puts the page on the clipboard, and Beryl pastes it as a frame of editable layers. No
server and no port: the clipboard is the whole connection. It reads only the tab where its button
is pressed, and asks before it fetches pictures from other sites. It ships in the app's folder and
is loaded unpacked, so there is no store listing to keep. Web imports now also keep the page's own
background and text colour, which were lost with the `<body>` tag.

## D-254 Agent connections repaired (2026-12-22)

- **Direct mode** had no canvas: the turn's session ended before the agent started, so its token
  was refused. It now lives as long as the turn.
- **Claude Code over ACP**: the adapter's own copy of Claude Code is an optional download that npm
  may skip. Beryl then points the adapter at the Claude Code already installed.
- **Codex over ACP** dropped Beryl's server when the user's Codex config already named one, which
  Connect AI adds. The chat then worked on another Beryl, or on none. Its adapter is told to keep
  ours, and gets it through the bridge too.
- **Codex Direct** refuses an address for a server its own config starts as a command. Beryl
  connects through its bridge instead, with the token in the environment, not the command line.
- **Codex 0.179 and later** ask a server for `server/discover` before `initialize`. The bridge passed
  that on and got an error Codex does not fall back from, so Beryl was dropped. The bridge now
  answers "method not found" itself. `codex exec` also refuses every write it cannot ask about, so
  a Direct turn marks Beryl's server, and only that one, as approved.
- **Antigravity** names Beryl only in a call's input, so its Beryl calls were not recognised and
  waited for permission. They are recognised by that input now.
- An agent's error shows what went wrong, not just "Internal error".

## D-255 From the first hands-on test of 0.4.0 (2026-12-23)

- **Zoom out is Shift click** while Z is held, or the bar's button. Alt click and right-click work
  too, but overlay apps often keep Alt, and Windows drops a touchpad's two-finger tap while a key is
  held (typing protection), so the bar names neither.
- **Esc leaves the tool first**, then climbs the selection. The pen ends its own path before that.
- **The frame tool never lands on a design.** Its sizes take the Design tab whatever is selected. A
  click inside a frame adds the new one beside the others; a drag there draws a box in that frame.
  While a drawing tool is on, handles, spacing bars and frame labels let the press through.
- **The ask box** names its agent in a menu, not a row of marks, and is clamped to the canvas.
- **Agent activity** is one live line in plain words (`toolWords.ts`), its nine dots patterned by the
  kind of work. Wrapped calls (`call_mcp_tool`, `call_tool`) name the tool inside. Finished turns
  fold. Replies render a small Markdown subset as React nodes, never as HTML.
- **Small edits skip the guides.** The turn's context asked for `canvas_guide` before anything, and
  the first write waited for `pick_skills`. Now one to three set_text, set_styles or similar ops go
  straight through; making or replacing layers still waits (D-213, D-215).
- **Slow Antigravity turns were ours.** The turn's context said one visual group per write while the
  server said a whole frame in one call, and never said to leave the shell alone, so an agent listed
  files and waited for permission. Both now say the same thing, apply_ops spells out what `move`
  takes, and move, delete, duplicate and reparent no longer wait for `pick_skills`.
- **One address, kept true.** `mcp.json` belongs to whichever Beryl wrote last, so a dev build that
  closed left a dead address while the installed app ran on. A bridge that finds nobody opens Beryl;
  the running copy hears that through single-instance and writes its address again. The bridge opens
  the copy it reads: an inherited `BERYL_DATA_DIR` made every try a new, separate copy.

## D-256 Frames share the graphics budget with Beryl's own panels (2026-12-24)

A 52-frame project blanked the panels, the title bar and the close button. Frames, sandboxed or
not, are painted by the same compositor as the app, from one budget; over it, the browser skips
tiles anywhere in the window. `will-change: transform` on the world made it paint every frame at
full size at 5% zoom.

- The world is a layer of its own only while it moves (`data-canvas-moving`). With none at all,
  zooming repaints on each step and drops frames; with it always on, memory runs out. In a long zoom
  it lets go briefly each time the size doubles or halves.
- A frame more than 160 px outside the view is `visibility: hidden`. It keeps its document, so
  measuring, selecting and agents' edits work as before.
- To check: open a large project with `--force-gpu-mem-available-mb=128` in
  `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, zoom in and out, and look for blank panels. 0.4.0 fails
  with 52 frames; this holds with 104.

## D-257 Slider and colour properties, and design history (2026-12-24)

- **From Paper's components.** Their panel has sliders and colours; ours had variant, toggle, text
  and swap. A `number` or `color` property sets one CSS variable on the instance's root, named after
  the property, and layers read it with `var()` and `calc()`. No new way of targeting layers, and it
  exports as it is. A number's min, max, step and unit reuse `options`, so older files load.
- **From Sheet's Git.** The commits that touched the design folder are listed and compared the way
  branches are. Creating and switching branches is left out: it changes the whole checkout, code
  included, and D-250 keeps Beryl from doing that.
- **From Gui.** Looked at, nothing taken: picking, measuring, before and after, and undo per turn
  exist. Recording the screen with a voice note is the one thing Beryl lacks.

## D-258 Lighter minimap, bounded picture cache (2026-12-25)

- **Measured on a real page of 52 frames.** The costliest script while panning was the minimap: it
  turned the same fonts into text again for every frame's picture, and redrew its canvas at every
  step. Fonts are now made into text once a session, pictures wait until the canvas is still and are
  kept by what they show, and the map redraws only when it changes. The first pan after opening
  takes about a quarter less main-thread work (3.6 to 3.9 s down to 2.7 s for the same moves).
- **Pictures as text** are kept up to 64 MB, least recently used first out, instead of for ever.
- **Tried and left out:** moving and scaling the canvas on two nested elements, so that a pan paints
  nothing. Panning gained about 4% and zooming got rougher (slow frames from 26 to about 41 ms).
- **At rest** the window runs no timers, animations or frames of its own; nothing to change there.

## D-259 The update card at launch (2026-12-25)

- **What was slow.** Beryl waited 3 s before asking GitHub, and the answer then waited behind a large
  project loading on the main thread: 8.5 s to the card on a real 52-frame project.
- **Now.** Rust asks as the app starts, and the window asks for that answer before it loads
  anything. A release once found is remembered (`beryl.knownUpdate`), so the next launch shows it at
  once (about 0.5 s) and the check only confirms it; one that is installed or withdrawn is forgotten.
- A failed check is tried again after 3 s, 10 s, then every minute. A window that comes back checks
  when the last check failed or is a minute old (was 15).
- **Still open.** The first time a release is found, with a large project reopening, the answer still
  waits for that load (about 7 s). Moving the load off the main thread fixes it.

## D-260 Agents check their own work (2026-12-25)

- **Many frames.** `inspect_frame` takes `ids` or `all`, three frames at a time, and returns only
  frames with problems, eight each, the rest counted. No new listed tool.
- **`stress_test`** loads a frame once in the render window and changes it there: widths, themes,
  states, and text grown 1.5 to 2.5 times (numbers become large ones). It reports only problems a
  variant adds, so what was already there does not repeat, and only kinds that variant can cause.
  Widths, themes and states are tried one by one, and long text also at the narrowest width.
- **`test_prototype`** reads the links for broken targets, dead ends and screens nobody reaches, then
  looks at each screen for links that are covered, tiny or outside, and for buttons that do nothing.
  With steps it clicks and types, keeping what was typed when it returns to a screen.
- **The user's edits.** An agent's next call says what the user changed since its last one, in frames
  it works on, once. It never refuses a write: the user asked for a word, not a lock. Undoing an
  agent's step counts as the user's edit.

## D-261 Designs edited as files (2026-12-25)

- **What it is.** A switch under Designs in Git, off by default. While on, the frames in
  `design/<project>/` and the canvas follow each other: a saved file reaches the canvas in a second
  or two, and work on the canvas is written to its file once it holds still.
- **Only what changed moves.** Beryl keeps the text it last agreed on with each file
  (`design-files/` in its own data, never in the repo). An edit is the difference between that and
  the file, applied as ordinary operations, so ids, prototype links, materials and work done on the
  canvas in the meantime stay (`beryl_core::files`).
- **Both sides changed the same thing:** the canvas stays, the file's version waits in the panel, and
  the user picks one of the two values. Everything else in that file still lands.
- **Nothing is lost quietly.** A file Beryl cannot read is named and left as it is. A deleted file
  asks before its frame goes. A page gets a version before its first edit from files, and Ctrl+Z
  takes an edit back.
- A new `.html` file in a page's folder becomes a frame. A frame that comes with another branch keeps
  its id. Tokens stay Beryl's: `design.css` is written, not read.
- Files are looked at every 0.7 s by date and size, and frames by revision, only for projects that
  have it on.

## D-262 Find and replace (2026-12-25)

- **Ctrl+F** opens a small bar over the canvas: words in texts (labels, placeholders and alt text
  too), layer, frame and page names, on this page or all of them. Replace shows each change before it
  is made, one at a time or all, as one step of undo.
- A replace keeps the formatting around it: the new words take the look of the first letter they
  replace. Locked layers are left alone and counted. Agents have `find_replace`.

## D-263 Versions of one element (2026-12-25)

- Siblings linked `version: <group>.<number>`, one shown and the others hidden, so undo, sync, files
  and export see ordinary layers. A new version without a place of its own takes over the first one's.
- **On the canvas** a selected version has a small bar: its name, arrows to flip through them in
  place, and Keep, which asks once before it deletes the others. Agents: `add_versions`,
  `show_version`. Up to eight.

## D-264 The scale tool (2026-12-25)

- **K**, then drag a corner or side: everything inside grows in proportion, where resizing changes
  only the box. Absolute lengths in styles are multiplied (type, spacing, corners, strokes, shadows,
  breakpoint styles, spans, picture sizes); percentages, `em`, `fr` and plain numbers follow by
  themselves, and a bare token becomes `calc(var() * k)`.
- The drag previews with CSS `zoom`, which lays out like the result, and one step is written on
  release. K takes Move's place in the rail while it is on, so the rail stays as short as it was.
  Agents: `scale_nodes`.
- **Undo steps can be joined** (`Project::as_one`): several writes that are one action undo as one.

## D-265 Steering an agent at work (2026-12-25)

- A message sent while an agent works still queues. **Tell now** on it, or Ctrl+Enter, reaches the
  agent with its next Beryl call: the words ride on that call's reply, so the turn is not stopped and
  nothing it did is lost. It works with every agent, since it needs nothing of theirs.
- A turn that ends first gives the message back to the queue, taken back from the agent, so it is
  heard once. Messages with pictures or files wait for the next turn.

## D-266 Real content (2026-12-25)

- **`fill_with_data`** and "Fill with data" on a layer's menu repeat one card, row or list item for
  every row of a CSV, Excel or JSON file, a Google Sheets link or an API's answer. Layers named like
  a field take it; a text can hold `{{fields}}`; pictures are fetched into the project.
- What each layer shows is kept on the layer (`cell`), the rows' order (`row`) and the source on the
  first one (`rows`). Filling again changes the rows there are, adds or removes the rest, and keeps
  work done on them. It is one step of undo. At most 200 rows.
- Reading only. Beryl keeps no keys, so an address that needs one is out: the agent can fetch it
  itself and pass the rows. Every file or address is asked for first when an agent wants it.
- Excel is read by a small reader of our own (sheets, shared texts, dates) over the `zip` we ship.

## D-267 Does the app match the design (2026-12-25)

- **`match_app`** reads a frame and a page of the running app with the same script at the same width,
  pairs texts by what they say, and tells only what differs, as `[design, app]`: size, weight, font,
  colour, corners, fill, border, spacing, and texts missing or added. A section that moved is told
  once. Two small pictures and one likeness figure go with it.

## D-268 Libraries for agents (2026-12-25)

- Publishing and subscribing (D-158) were in the panel only. Agents get `publish_library` and
  `use_library`, which also takes an update.

## D-269 Rules learned from edits (2026-12-25)

- The same change of style made by hand on three layers, at more than one moment, is proposed in the
  Brief as a rule ("Use corner radius 8px, not 16px"). The user approves it or not; agents only see
  approved ones, and one turned down is not proposed again.
- Only choices of style count, not sizes or positions, and trying values on one layer counts as one
  change from where it began. Nothing leaves the project's own database.

## D-270 Talk while you point (2026-12-25)

- The microphone in the chat box, or Ctrl+Shift+Space: say what should change and click the layers
  you mean. Each click lands on the word that points nearest to it ("make this @Card bigger"), and
  the message waits in the box to be read before it is sent. Esc drops it. Three minutes at most.
- **Speech stays on the computer.** Whisper base (MIT, 79 MB) is fetched once, after asking, from one
  fixed revision, and its weights are checked. It runs on WebAssembly in a worker that has no
  network, loads while you talk and is let go after two quiet minutes.
- `wasm-unsafe-eval` joins the window's policy: WebAssembly needs it, and it does not allow `eval`.
- **`beryl-media:`** carries large files (the model, recordings) to Beryl's own windows without
  JSON. The preview window, which shows pages from the web, gets nothing from it.

## D-271 Learn from a screen recording (2026-12-25)

- A recording dropped in the chat is kept in Beryl's data, and the agent gets **`watch_recording`**:
  the moments where the picture changed and came to rest, as numbered pictures, each with when the
  change ran and where. `from`, `to` and `even` go closer, to copy a motion's timing.
- It is read by the web view's own video decoder in a render window, so there is nothing to install.
  Files the user did not give are asked for.

## D-272 The timeline (2026-12-25)

- **Shift+T**, or the button in Motion: one frame's motion along its time. A bar for every animated
  layer; the selected one opens into its properties, each with its keyframes. The playhead holds the
  frame at that moment, and a value typed there is a keyframe.
- **It writes plain CSS**, a project motion and the layer's `animation`, so export, code and agents
  need nothing new. A built-in or shared motion becomes the layer's own at its first edit, and a
  `transform` is split into `translate`, `rotate` and `scale`, which can have times of their own.
- Keyframes live in the project, not the page, so undo in the panel is the panel's.
- Screenshots show motion at its end. **`watch_motion`** gives agents the moments between.

## D-273 Faster first open of large pages (2026-12-25)

Timed step by step on a real 52-frame page (8,312 layers; 19.5 MB stored snapshot + 79 updates),
opening the page spent 3.2 to 5.4 s in `doc_subscribe` alone (4.8 to 6.3 s in `beryl-core`).
Three causes compounded:

- **Uncompacted snapshots.** Writing a snapshot from a live `Page` encoded deleted blocks pinned by
  active `UndoManager`s, tripling snapshot size (19.5 MB vs 6.6 MB after GC, up to 36x on heavy
  edit churn). `Page::compact_state` now re-encodes snapshots through a clean GC-enabled `Doc`
  without `UndoManager`s when `SNAPSHOT_EVERY` triggers, keeping the exact live state and
  `StateVector`.
- **yrs 0.28 O(n^2) GC squash on load.** Replaying an existing uncompacted snapshot with GC enabled
  spent 2.8 to 5.8 s inside `yrs`'s `squash_left` draining a 500k-block vector repeatedly.
  `Page::load_updates` now decodes and applies the snapshot and all tail updates in one transaction
  before attaching observers (skipping yrs's bulk-load GC squash), builds the structural index in a
  single pass, and attaches `observe_deep` and `observe_update_v1` afterwards. `ProjectDoc::load`
  does the same for the project doc, and `model::read_all_nodes` reads every node in one map pass.
- **Main-thread lock across all open projects.** `Workspace` now locks each open project
  independently (`Arc<Mutex<Project>>`), and `doc_subscribe` is an async command that decodes and
  indexes stored page updates off the main thread without holding any project lock.

Measured in release mode on the 52-frame page (four runs): loading and reading all 8,312 nodes
dropped from 4.8–6.3 s to 0.97–1.18 s on the untouched 19.5 MB snapshot, and to 0.33 s once
compacted to 6.6 MB, with identical nodes, order, state vector, undo/redo, checkpoints and
multiplayer sync.

## D-274 Batched frame measurements and single message router (2026-12-25)

Profiling the 52-frame page open with unminified symbols showed ~200–266 ms spent inside
`FrameView`'s `onMessage` handler alone: each of the 52 frames registered its own `window`
`message` listener checking `e.source !== iframe.contentWindow` on every frame's messages, and each
`rects` report copied the measurement maps synchronously and re-rendered all subscribers 52+ times.

- **Single message router (`FrameView.tsx`).** One module-level `window` `message` listener
  dispatches by `e.source` in O(1), lazily promoting each iframe on its first `ready` message so
  mounting never forces synchronous `contentWindow` creation. Frames with no materials skip
  redundant `subtreeNodes` walks and material timers, and the 600 ms fallback paint timer is
  cleared on first layout or unmount.
- **Batched measurements (`measure.ts`).** Frame `rects` reports arriving within the same animation
  frame coalesce into a single Zustand store update; dropping a frame cancels any queued report.
- **Font lookups (`fonts.ts`, `runtime.ts`).** `familiesIn` is memoized (cleared on project/library
  font reloads), `data:` font URLs are cached after decoding, and font loads inside a frame call
  `measure()` once after all faces settle.
- **Tried and dropped:** progressive staggered mounting (8 frames per animation frame, visible
  first). Measured over four runs on the 52-frame page, staggering slowed time-to-all-frames-shown
  from 1.53 s to 2.98 s because interleaved batches delayed later iframes and collided with the
  600 ms minimap thumbnail timer.

Measured over four runs on the 52-frame page: mount-to-all-shown dropped from 1,418–1,719 ms
(median 1,527 ms) to 1,103–1,194 ms (median 1,144 ms); open-phase script dropped from 813 ms to
318 ms (-61%), total task time from 2,704 ms to 1,115 ms (-59%), long tasks from 567 ms to 186 ms
(-67%), and max frame stall from 660 ms to 403 ms (-39%), with no regression on pan, zoom or hover.

## D-275 Narrow UI selectors, gated overlays and incremental patch indexing (2026-12-25)

- **Narrow subscriptions and gated overlays.** `Canvas`, `Overlay`, `Rulers`, `PresenceLayer`,
  `EditBars`, `ImageJobs` and `Pen` previously read the entire `useUi` store, and `Mirrors`
  followed `zoom` for all 52 frames even with mirrors off. All seven now use `useShallow` selectors
  for the exact fields they read, and `Mirrors`, `PresenceLayer`, `TextBar`, `SpacingHandles`,
  `ImageJobs`, `PenLayer` and `PathEditor` gate their zoom/measure subscriptions behind lightweight
  guards so inactive overlays do zero React work during pan and zoom.
- **Incremental `applyPatch` child indexing (`src/doc/store.ts`).** Previously each touched parent
  re-scanned every node on the page (`[...nodes.values()].filter(...)`). Tracking added and removed
  ids per touched parent updates only those parents' existing child lists in O(|patch| + |children|).
  Measured over four runs on an 8,300-node streaming workload (200 patches × 8 parents): 429–524 ms
  (median 490 ms) down to 201–254 ms (median 228 ms, 2.1× faster), with identical child order.
- **Measured on the 52-frame page (`ab.mjs`, four runs each):** zoom p95 dropped from 24–31 ms
  (median 28 ms) to 22–26 ms (median 22.5 ms, -20%), zoom task duration from 1,541 ms to 1,427 ms,
  and pan task duration from 1,506 ms to 1,458 ms (compared to 0.4.1 baseline zoom p95 37–42 ms and
  task 2,686 ms).
- **Skipped (risk not worth the gain):** swapping live iframes for static pictures below 10% zoom
  (visual flashes, stale images during edits, seconds to render 52 PNGs) and unloading off-screen
  iframe documents (saves 0 MB at fit, causes pan pop-in flashes and loses layout rects).

## D-276 Persistent minimap thumbnail cache and settle delay (2026-12-26)

On a 52-frame page, `useMinimapThumbs` started 600 ms after page open (overlapping frame mounting)
and kept its `drawn` cache only in memory, so every restart re-rendered up to 40 frames through the
hidden render window over 10–15 s.

- **Settle delay (`minimapThumbs.ts`).** Raised `SETTLE_MS` from 600 ms to 1,800 ms so minimap
  thumbnailing stays clear of initial frame mounting and fonts.
- **Persistent LRU cache (`thumbStore.ts`).** Rendered minimap PNG blobs are persisted in IndexedDB
  (`beryl-minimap-thumbs`, bounded to 240 entries LRU) keyed by the existing content fingerprint
  (`wxh@scale sha256(html)`), so any edit invalidates naturally and failures degrade silently to the
  in-memory cache.

Measured over four runs on the 52-frame page: `dataUrl`/`fingerprint` work disappeared from the
cold-open mount window, all 40 minimap thumbnails hit IndexedDB on restart (0 minimap `render_html`
calls vs 40 before), and post-open 6 s main-thread task time dropped from 526–631 ms (median 619 ms)
to 375–511 ms (median 450 ms, -27%).

## D-277 One-time background snapshot compaction for legacy pages and long tails (2026-12-26)

Existing projects saved by ≤0.4.1 still hold uncompacted snapshots (19.5 MB vs 6.6 MB on the
52-frame page) until 500 further edits trigger `SNAPSHOT_EVERY`, and pages with 50–499 edits
accumulate update tails between snapshots.

- **Compaction tracking (`store.rs`, `project.rs`).** `Store::snapshot_info` and `Store::tail_count`
  check the latest snapshot and tail length without reading the blob. `Project::page_needs_compaction`
  returns true when the latest snapshot is not yet marked in `meta` (`compact_seq:<page>`) or when
  at least 50 tail updates sit after it. `after_write` marks snapshots it writes immediately.
- **Off-lock one-shot compaction (`documents.rs`).** When `doc_subscribe` loads a page that needs
  compaction, `Workspace::schedule_compaction` schedules a single delayed (15 s) background task
  (deduplicated per `(project, page)`, no recurring timer). It captures `(seq, raw)` under the
  project lock, runs `Page::compact_state` off-lock, and writes the compacted snapshot without
  deleting earlier snapshots so all older checkpoints continue to replay identically.

On the 52-frame legacy project, compaction shrinks the stored snapshot from 19,525 KB to 6,618 KB
(3.0× smaller, 79 → 0 tail updates) and reduces subsequent `Project::subscribe` loads from
643–788 ms (median 662 ms) to 505–722 ms (median 608 ms), while shrinking multiplayer sync diffs
by 3×.

## D-278 Referenced token fonts, fast iframe init and indexed render subtrees (2026-12-26)

- **Only referenced token fonts (`system.ts`, `FrameView.tsx`, `render.ts`).** `usedTokenFamilies`
  inspects styles, attrs, rich-text `span` marks and inline SVGs for `var(--...)` references (with
  cycle-safe alias expansion) instead of sending every project font/typography token to every frame.
  `FrameView` also skips redundant empty `tokens` messages on projects without tokens.
- **Fast initial DOM attributes (`runtime.ts`).** On newly created elements (`remake === true`),
  `setAttrs` skips scanning existing DOM attributes and empty link/style lists, and `responsive()`
  skips creating an empty `<style id="b-bp">` element when a frame has no breakpoint links.
- **Indexed `subtree` in `render.ts`.** `frameDocument` now walks `useDoc.getState().children` from
  the target frame (O(frame_nodes)) instead of scanning all page nodes (`[...nodes.values()].filter`,
  which ran 48 times across 8,312 nodes during minimap and thumbnail capture).

Measured over four runs on the 52-frame page: median mount-to-all-shown dropped from 1,393 ms to
1,307 ms (-6.2%), open-phase script/task in `prof.mjs` dropped from 517/1,919 ms to 471/1,693 ms
(-9%/-12%), and `subtree` disappeared from the `hover`/`idle` profiles with no pan/zoom regression.

## D-279 Frames move between pages, and agents spread their work (2026-12-26)

Only the open page loads, so the cure for a page of 50 frames is fewer frames on it, not a new way
to load it. `Project::move_frames` takes whole frames to another page and keeps their ids, so
comments, components and links stay right. Undo belongs to one page, so the move is written with the
origin `system:move`: Ctrl+Z can never leave a second copy behind. A draft page refuses it.

Agents are told to give each flow or section of a larger app its own page, about 8 to 16 frames.
`create_frame` says so once when a page reaches 20, and the page summary adds one line. It is
advice: no call is refused for it.

## D-280 A device around a frame (2026-12-26)

A frame with the link `device` (iphone, android, tablet) is drawn inside its body. The frame keeps
its size and its layers; the body is not a layer, so it never reaches code exports. The canvas
(`devices.ts`) and exported pictures (`devices.rs`) read the same numbers from `devices.json`. PDF
and SVG stay plain. The status bar is the opposite: an ordinary layer, because its time and colour
are part of the design. The shapes are generic drawings, not a maker's artwork.

## D-281 Repainting later while zooming in: tried and left out (2026-12-26)

Frames are repainted when the zoom passes twice what they were painted for. Three times was tried
for zooming in. On the 52-frame project it was no smoother (about 1,069 ms of work for each run
against 1,040 ms), so the limit stays at two. Waiting longer on the way out is unsafe: more frames
stay painted large at once, which is how video memory ran out before (D-256).

## D-282 Component registries (2026-12-26)

`search_registry` and `add_from_registry` read shadcn/ui and every registry in its public directory.
The components are React and Beryl runs none of their code: the item's live demo page is captured,
the way `capture_component` does, with the same question to the user for each site. Without a demo
the agent gets the code and theme values and writes it. Only https; item names cannot hold a path.

## D-283 The extension copies a part (2026-12-26)

The page reader takes a clip (what is on screen) or an element (what was picked). The reading moved
from the popup to a service worker, because the popup closes when the page is clicked. Permissions
stay the same: the open tab, and other sites' pictures only when allowed.

## D-284 A frame behind a solid one is not painted (2026-12-27)

Every frame in view costs the graphics memory of its visible part, even one that lies entirely
behind another. With frames stacked and memory held to 128 MB, the panels lost pieces (D-256 again;
0.4.1 did the same). So a frame whose visible part, with the margin, is behind one solid frame is
hidden like one off screen. A frame says itself whether it is solid: an opaque background, square
corners, and no fading, filter or animation. Unsure counts as no, and a device body is never solid.

The stacks mostly came from Ctrl+D on several frames, where each copy landed on its neighbour.
Copies now move together, past any frame in the way.
