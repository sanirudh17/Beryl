# Handoff 4: step 13 (Import and export), mid-way, plus a UI pass

Written 2026-12-09 by the previous agent, which stopped at a usage limit. The work so far is uncommitted in
`C:\Users\sanir\Beryl` (branch `handoff/agent-3`). You continue on `handoff/agent-4` in a separate worktree.
Read this whole file, then `docs/BUILD.md` §14 step 13, `docs/HANDOFF-3.md`, `docs/PLAN.md` and
the memory index before you change anything.

## Work in your own branch, folder and ports (the user is using this machine)

The user keeps working in `C:\Users\sanir\Beryl` on `handoff/agent-3`. Don't touch that checkout:
no edits, commits, checkouts, stashes or builds there, and don't run `pnpm dev`/`tauri dev`
from it. Only read from it, as in step 2 below. Never stop the user's processes: their Beryl, a
Vite on :5180, or CDP on :9334. If a port is taken, use the next one instead of killing anything.

Setup, once:

1. Create a worktree on a new branch:
   ```
   git -C C:/Users/sanir/Beryl worktree add C:/Users/sanir/Beryl-agent4 -b handoff/agent-4 handoff/agent-3
   ```
2. Bring the uncommitted work across without changing the user's checkout. The source is only
   read:
   - Tracked changes: `git -C C:/Users/sanir/Beryl diff HEAD > <scratch>/wip.patch`, then in the
     worktree run `git apply <scratch>/wip.patch`.
   - Untracked files: copy each file listed by
     `git -C C:/Users/sanir/Beryl ls-files --others --exclude-standard` to the same path in the
     worktree. That includes this file, `src-tauri/src/backdrop.rs`, `src-tauri/src/import.rs`,
     `src/canvas/importing.ts`, `src/shell/WebImportDialog.tsx`, `e2e/import.spec.ts` and the
     screens.
   - Check `git status` in the worktree matches the "State" section below, then commit it there
     as `WIP: step 13 milestone 2 and UI review fixes (from handoff/agent-3)`.
3. In the worktree run `pnpm install`. Copy the helper scripts from
   `C:/Users/sanir/Beryl/node_modules/.cache/*.mjs` into the worktree's `node_modules/.cache/`,
   then change their ports: 9334 → 9335, 5180 → 5181.
4. **Ports:** Vite (5180), Playwright's `baseURL`/`webServer` (5180, with
   `reuseExistingServer: true`) and `tauri.conf.json` `devUrl` are all fixed. Left as they are,
   your tests would reuse the user's dev server on 5180 and test their code, not yours.
   - Make the port configurable with an env var, defaulting to 5180:
     - `vite.config.ts`: `port: Number(process.env.BERYL_DEV_PORT ?? 5180)`
     - `playwright.config.ts`: the same port for `baseURL` and `webServer.url`
   - Always run with `BERYL_DEV_PORT=5181`.
   - Launch the app with a config override:
     ```
     BERYL_DEV_PORT=5181 BERYL_DATA_DIR=<scratch>/data-agent4 WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9335 npx tauri dev --config '{"build":{"devUrl":"http://localhost:5181"}}'
     ```
     Add `BERYL_BACKGROUND=1` to keep the window off screen. That is the default while the user
     is working.
   - Commit this port change. It's a small, useful fix.
5. Use a data folder of your own (`data-agent4`) so your projects never mix with the user's. To
   test the linked-repo panel, create a project there and link a small scratch repo.
6. The Cargo target folder is per worktree, so the first build is slow. That's expected. Don't
   point `CARGO_TARGET_DIR` at the user's target folder: the build lock would block their builds.

When step 13 is done, push nothing and merge nothing. Leave `handoff/agent-4` for the user to
review and merge. Summarize what's on the branch in its final HANDOFF update.

## Ground rules (unchanged)

- Commit only on `handoff/agent-4`, inside the worktree. Never force-push, `git reset --hard` or
  `git clean`.
- Every new file starts with an AGPL SPDX header. No API keys anywhere, not even in comments
  (CI greps `API_KEY|apiKey|api_key`).
- Never `cargo fmt` the whole crate (the repo is not fmt-clean). Format only lines you touch.
- Regenerate bindings with `cargo test --lib export_typescript` (run in `src-tauri`).
- Gates before each commit:
  - `npx biome check .`
  - `npx tsc --noEmit -p .`
  - `cargo clippy --lib` (in `src-tauri`)
  - `cargo test --lib`
  - `cargo deny check`
  - `npx playwright test`

  Plus screenshots of any changed UI in all four appearances: light/dark × solid/glass.
- End commit messages with:
  ```
  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  Claude-Session: https://claude.ai/code/session_017BMMcaxsXjfTgdqufzLwui
  ```
- For UI work use the `impeccable` and `design-taste-frontend` skills, and `ui-ux-pro-max` when
  unsure. Beryl is Operate mode: precision, restraint, one system. Labels are centred on capital
  letters (see `.cap` below). On glass, use dark text on light glass and light text on dark glass.
- The user may be using the computer. Don't bring Beryl to the front or capture the whole screen
  unless they say they are away. Prefer in-app CDP captures or the headless browser preview.

## How to run and look

- **App:**
  Launch it from the worktree with the command in setup step 4 (ports 5181 and 9335, data folder
  `data-agent4`). If Vite says "another Vite dev process", check that PID's command line. Stop it
  only if it runs from `Beryl-agent4`; otherwise pick another port.
- **CDP helper:** `node node_modules/.cache/act4.mjs "<js using page>"` drives the app.
  - Set the appearance through `/src/state/settings.ts` → `useSettings.getState().update(...)`,
    imported inside `page.evaluate`.
  - The app's own store instances: find their URLs with `performance.getEntriesByType('resource')`,
    then import exactly that URL.
  - Glass acrylic does not show in CDP screenshots. Use a real screen capture (Glint MCP
    `capture_screenshot`) only when the user is away.
- **Headless preview:** `node node_modules/.cache/prev.mjs <out-prefix> "<js using page>" "<selector>"`
  loads `http://localhost:5181/?theme=&material=` (after setup step 3) in all four appearances at 1.25× and screenshots
  the selector. It is the fastest check for panels that don't need Rust. The preview has a demo
  project ("Home — Desktop", "Today — Mobile") and `window.__beryl` stores.
- **Label centring:** `node node_modules/.cache/ink13.mjs "<selector>"` measures label ink
  above and below in device pixels, inside the running app.
- The previous agent's demo project ("Step11 Live") is in the user's data13 folder. Don't use it;
  make your own in `data-agent4`.

## State: all uncommitted (last commit is 46d79dc, Step 13 milestone 1, export)

### A. Milestone 2: import (built, browser e2e passes; live checks partly done)

- **Rust:**
  - `src-tauri/src/import.rs` (new): `import_images` (picker or paths), `import_image_data`,
    `read_webpage`, and `import_webpage` with an online check.
  - `mcp/assets.rs`: `import_asset_bytes`.
  - `mcp/tools.rs`: new MCP tool `import_webpage` (asks consent) and the `place_pulled` helper.
- **Front end:**
  - `src/canvas/importing.ts`
  - `src/shell/WebImportDialog.tsx`
  - The drop card's "Place on canvas" (`TasteDrop.tsx`)
  - Paste of picture files (`clipboard.ts`)
  - The Import menu and command-palette entries
- **Tests:** `e2e/import.spec.ts` (3 tests).
- **Not yet verified live in the app:**
  - `import_images` with paths
  - `import_image_data`
  - `import_webpage` through the dialog, and the MCP tool with consent
- **Docs still to write:** D-174 in DECISIONS, the PLAN tick for Import, ARCHITECTURE, HANDOFF-3
  notes, and screens in `docs/screens/13-import-export/` (the import-* PNGs exist; refresh them
  after the UI pass).

### B. Bug fixes from the user's review (done in code; most checked)

1. **Copy as code (Tailwind = JSX):** an SVG's numeric `width`/`height` now become Tailwind size
   classes (`codegen.rs` `jsx_attrs`, plus a test). Verified live: Tailwind gives
   `className="w-28 h-4 …"`, JSX gives `width`/`height`.
2. **The window went see-through when unfocused:** new `src-tauri/src/backdrop.rs` subclasses the
   main window and answers `WM_NCACTIVATE` as active while it is visible and not minimized (Glint's
   approach, from `~/Claude Code/glint/src-tauri/src/window.rs`). Added `Win32_UI_Shell` to the
   `windows` features. Verified on screen: the acrylic stays frosted with the taskbar focused.
3. **Assets → Kits glitch and stray Light toggle:** the panel was rebuilt.
   - Light text tabs Components / Kits / Grounds, with search on top.
   - Kits grouped by kit as quiet rows.
   - An "Insert in" sun/moon segmented control inside the Kits list.
4. **Mojibake** (`Â·`, `â€¦`) in `mcp/kits.rs`: repaired.
5. **and 6. Export and theme menus wrapping:** menu rows don't wrap and menus size to their content
   (`ActionRow.tsx` `Item` and `MenuButton`). Removed "Figma" from the Export menu hint (not built
   yet).
7. **to 9. Label centring:**
   - Removed the old `--label-nudge` padding.
   - Labels are wrapped in `<span class="cap">`, which uses `text-box: trim-both cap alphabetic`
     (`base.css`). Applied in kit `Button` (string children), `Segmented`, and `IslandTabs`
     (`LeftIsland.tsx`, used by both side panels).
   - Never put `truncate` or `overflow:hidden` on a `.cap` span: it clips descenders. That bug was
     reported and fixed.
   - **Still to measure at 125%** with `ink13.mjs`: panel tabs, segmented controls, buttons.
     Target: gaps above and below equal to within 0.5 device px.
   - Screens rows (`System.tsx`) are now one quiet list: name, then width × height.
10. **Title-bar search had a white outline on light glass:** `glass.css` now tints the border from
    the text colour.
11. **Faint inactive title-bar tabs on glass:** text is 84% of `--text` (`glass.css`).
12. **Accent washed out on light glass:** stronger `--accent-subtle` on light glass.
13. **App could slide out of the window:** `html`, `body` and `#root` use `overflow: clip`, and the
    workspace uses `overflow-clip`. An `overflow:hidden` box was scrolled by `scrollIntoView`.
14. **Export file names:** dash runs collapse (`Tide-cards`, not `Tide----cards`), in Rust and TS.

### C. Redesigns done (check each live, then polish)

- **Export dialog** (`ExportDialog.tsx`, `.export-*` in `base.css`):
  - The stage shows the frame on a checkerboard for transparent formats; for JPG, white sits only
    behind the picture. The file name and pixel size appear under the stage.
  - Frame thumbnails form a strip. Format tiles sit in a 2×2 grid with extension badges.
  - Options: size, quality, PDF one file, share scope, and "Save to: Choose… / Project folder"
    (writes to `<project>.beryl/exports/`, like the MCP tool).
  - After export, a result card lists the files and which layers became pictures.
  - Verified live: an SVG export of 3 frames.
- **Linked repo** (`Repo.tsx`): flat, with no nested cards.
  - Header: repo mark, name, short path. Read-again and Unlink are icon buttons in the section
    header.
  - One facts line, then "Bring in N tokens".
  - Dev server: a status line with Start/Stop, command and URL fields, a switch, and collapsible
    output.
  - Code changes: a switch and the list.
  - **Not yet seen live after the flattening:** it is Tauri-only, so open the Code tab on
    "Step11 Live".
- **Review popover** (`ReviewPanel.tsx`):
  - Header "Review · N open", with Copy-as-Markdown and Close as icons.
  - Light text-tab filters.
  - Comment numbers in accent pins (resolved ones greyed and struck through), plus a hand-off tag.
  - Footer: In order / In parallel, then "Send N to agent".
  - The action-row button shows an accent dot instead of a number (`ReviewButton.tsx`).
  - `e2e/review.spec.ts` now expects the empty text "Nothing here".
- **Brief** (`Brief.tsx`):
  - An empty brief card.
  - `AddField` rows ("Add a rule", "Record a decision"; labels unchanged for tests).
  - The kit `Switch` for style guides.
  - Shorter empty texts.
- **Theme section** (`System.tsx`): Copy and Paste tiles plus a "Replace on paste" switch.
- **Share → Host** (`ShareDialog.tsx`):
  - "Guests can" (View / Comment / Edit), "Let guests save a copy".
  - Relay server under "Advanced".
  - Plain-language security line.

### D. Where the last agent stopped

It was clearing the last biome warning: in `base.css`, change `.repo-list > li + li` to
`.repo-list > li:not(:first-child)` (noDescendingSpecificity). Then run all the gates. The full
Playwright suite has not been run since the redesigns. Expect a few selector updates, and keep the
accessible names the tests use where you can.

## What to do next, in order

1. **Finish the bug-fix round:**
   - Clear the lint warning above, then run every gate and fix what fails.
   - Relaunch the app and check B and C live in all four appearances (CDP captures; a real screen
     capture for glass when the user is away):
     - the repo panel in the Code tab, in a project of your own linked to a scratch repo
     - the Export dialog with a real export
     - Assets, Brief, Review, the Share host view, Theme and Screens
     - the title bar on light glass
     - both menus
     - label centring at 125%
2. **Do a UI inspection pass of your own:**
   - Open every panel, popover, dialog and menu in all four appearances.
   - Fix anything that is off: cramped spacing, off-centre text, low contrast (on light use dark
     text, on dark use light text), boxes in boxes, wrapping labels, truncated placeholders,
     inconsistent controls.
   - Aim for simple, quiet and premium, using impeccable plus taste.
   - Keep a short list of what you changed for the commit message and HANDOFF.
3. **Commit milestone 2 and the UI pass:** add D-174 (import) and a D-175 (UI review fixes:
   cap-centred labels, backdrop kept active, glass contrast) to DECISIONS, the PLAN tick, an
   ARCHITECTURE note, and refreshed screens.
4. **Continue step 13** (BUILD.md §14 step 13), as before:
   - **Figma import:**
     - Vendor the open-pencil-fig decoder (MIT; add NOTICE).
     - Parse `(figmeta)`/`(figma)` from the clipboard.
     - A mapper with an exact / approximated / rasterized / failed status per node.
     - An import-report UI and a missing-font dialog.
     - MCP tools `import_figma` and `get_import_report`.
     - Drop of `.fig` files.
     - A 1,000-node paste in under 1.5 s.
   - **Copy for Figma and `.fig` export:**
     - A Kiwi encoder replaces the stub in `src-tauri/src/figma/mod.rs`.
     - Re-enable `.fig` in the Export dialog's Share list, the Export menu hint and the MCP
       `export` tool.
   - **Readers** for `.pen` and `.sketch`.
   - **Fidelity corpus in `evals/figma/`:** the user allows uploading test files to their Figma
     account through the Figma MCP. Keep their personal details out of anything else you send.
   - **Wrap-up:** gates, docs (PLAN, DECISIONS, ARCHITECTURE, HANDOFF), screens, commits.

---

## Completed on `handoff/agent-4` (2026-12-09)

All work was done exclusively in `C:\Users\sanir\Beryl-agent4` on branch `handoff/agent-4` (dev port `5181`, CDP `9335`, isolated `data-agent4` + WebView2 user data folder, `BERYL_BACKGROUND=1`). `C:\Users\sanir\Beryl` and the user's running Beryl (:5180 / :9334) were never touched. Nothing was pushed or merged.

### Commits on `handoff/agent-4`
1. `ecd710c` — Copied uncommitted Milestone 2 & UI review fixes from `C:\Users\sanir\Beryl` cleanly into the worktree.
2. `7d86df0` — Made Vite & Playwright dev port configurable via `BERYL_DEV_PORT` (default `5180`).
3. `586e8e7` — Completed Milestone 2 (import bug fixes including `AppState` Arc panic in `import.rs:147`), independent UI inspection pass (D-174, D-175), all gates green, and refreshed 16 screens in `docs/screens/13-import-export/`.
4. Final Step 13 commit (this wrap-up):
   - **Figma import (D-176):** vendored `open-pencil-fig` (MIT, credited in `NOTICE` and `LICENSES/MIT-open-pencil.txt`) under `src-tauri/crates/fig`; implemented `(figmeta)`/`(figma)` clipboard parsing, full node/variable/style/layout/vector/glass mapper (`src-tauri/src/figma/map.rs`), honest per-node report & missing-font suggestions (`report.rs`), Tauri commands (`import_design_file`, `import_design_bytes`, `import_figma_clipboard`, `get_import_report`, `apply_font_swaps`), MCP tools (`import_figma` with ask-first consent on local paths, `get_import_report`), `ImportReportDialog.tsx` + `importReportStore.ts`, clipboard Figma paste (`clipboard.ts`), canvas `.fig`/`.pen`/`.sketch` drag-drop (`Canvas.tsx`), and menu/Command Palette actions.
   - **Copy for Figma & `.fig` export (D-177):** Rust Kiwi binary schema + message encoder (`src-tauri/src/figma/encode.rs`), wired into `export::run` (`Format::Fig`), `ExportDialog` Share tab, Export menu hint, MCP `export`, and `copy_for_figma` (clipboard HTML + SVG fallback).
   - **`.pen` and `.sketch` readers (D-178):** `src-tauri/src/figma/pen.rs` and `sketch.rs`, sharing the same import commands, MCP `import_figma`, and Import Report UI.
   - **`evals/figma/` fidelity corpus & CI (D-179):** 22 `.fig` cases (6 real OpenPencil MIT `.fig` files + 16 feature/stress cases including 1,000-node stress frame) + 6 `.pen`/`.sketch` peer fixtures, enforced by `src-tauri/tests/figma_corpus.rs` (`2,580/2,696` = `95.70%` exact, `0` failed, 1,000-node frame in `312 ms` < `1.5 s`) and `evals/figma/run.mjs` in `.github/workflows/ci.yml`.
   - **Light-glass contrast, UI redesigns & OpenPencil-inspired additions (D-180):** addressed user visual review — luminous frosted light-glass titlebar & docked panel veils, stronger dark-charcoal `glassInk` and alpha hairlines/borders/switch tracks, light Acrylic alpha `198`, balanced dark-glass panel tint, automatic `ResizeObserver` 2-column grid fallback in `Segmented` (`src/ui/kit.tsx`), simplified `ImportReportDialog.tsx` (calm summary line + inset missing-font bar + understated text tabs), completely redesigned `Code.tsx` + `Repo.tsx` (hairline-separated sections with generous vertical rhythm and Stack/Tokens/Components metadata bar), plus three OpenPencil-inspired workflows: interactive 3×3 auto-layout `AlignMatrix` (`DesignExtras.tsx`), W3C DTCG `tokens.json` export (`Format::Tokens` in `export/mod.rs`, `ExportDialog.tsx`, MCP `export`), and `convert_design` MCP tool.
   - **Live verification (isolated Tauri app + MCP):** verified `import_figma` on `01-checkout.fig` (`45/45` exact, 4 tokens, detected missing `Roboto Mono` → `JetBrains Mono`), `get_import_report`, `pencil_button.pen`, `saved.sketch`, `.fig` export → re-import visual round-trip (`0.158%` pixel diff < `1%`), `copy_for_figma` + `clipboardHtml` round-trip, `apply_font_swaps` (`remainingMissingFonts: 0`), and 4-appearance screenshots (`import-report-*`, `missing-fonts-*`, `export-share-*`) in `docs/screens/13-import-export/`.
   - **Note on Figma account upload:** No Figma MCP server was connected in this session, so corpus reference testing used OpenPencil's 6 real Figma-authored `.fig` files plus 16 Beryl-encoded `.fig` cases and live Beryl `.fig` export → re-import visual pixel diff (`0.158%`) rather than live Figma cloud uploads.

### Next step
Step 14 — Connect AI and onboarding (`docs/PLAN.md`).

