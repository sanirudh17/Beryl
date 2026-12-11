# Cape study and design skills: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the approved spec `docs/superpowers/specs/2026-12-10-cape-and-skills-design.md`:
- tabs you can drag, with a monochrome agent dot;
- tools at the bottom, with a setting;
- a minimize button on the floating dock;
- project folders;
- the design skills (extract-taste in full, the new MIT skills, `pick_skills`, the anti-slop list and polish loop);
- more shaders;
- an optional full-screen canvas.

**Architecture:**
- **Settings** are Rust-owned (`src-tauri/src/settings.rs`, specta bindings in `src/bindings.ts`), mirrored by `src/state/settings.ts`.
- **Shell layout** lives in `src/shell/Shell.tsx`. The canvas reserves its free area through `viewport` in `src/canvas/commands.ts`.
- **Folders** live in the app database (`src-tauri/crates/core/src/appdb.rs`) behind the `DocBackend` interface (`src/doc/backend.ts`), which has a Tauri and a preview implementation.
- **Skills** are guide topics in `src-tauri/src/mcp/guides/`, wired in `src-tauri/src/mcp/guide.rs`. MCP tools are declared and dispatched in `src-tauri/src/mcp/tools.rs`.

**Tech stack:** Tauri 2, Rust (rusqlite, specta), React 19, zustand, Tailwind, Radix, Playwright, Vitest, Biome.

## Global constraints

- Work in `C:\Users\sanir\Beryl-agent4` on branch `handoff/agent-4`. Decisions are numbered from D-193 in `docs/DECISIONS.md`.
- **Rust formatting:** never run `cargo fmt` on the crate; format only the touched files by hand.
- **Line endings:** write files with LF. When editing with Python, open with `newline=''`.
- **Scrollbars:** no native ones. Every new scroll area uses the app's thin auto-hiding scrollbar, so never set `scrollbar-width` on it.
- **Agent dot:** monochrome inks only (`ink-3` to `ink`). No agent brand colour, halo or pulse.
- **Bottom controls:** the bottom-right cluster (tasks, activity, minimap toggle), the zoom control and the minimap preview must never be covered or moved by the tool pill.
- **Reduced motion:** every new animation has a reduced-motion version.
- **UI design passes** use the bundled Impeccable and taste-skill guidance, plus the `impeccable` and `design-taste-frontend` skills.
- **Testing per milestone:**
  - the changed unit tests: `cargo test -p <crate> <filter>` and `npx vitest run <file>`;
  - the new Playwright spec: `npx playwright test e2e/<spec>`;
  - `npx biome check <files>`;
  - a live check in the dev app over CDP 9335 and over MCP as an agent would use it;
  - screenshots in all four appearances under `docs/screens/16-cape/`.
- **After each milestone:** a DECISIONS entry and a commit with the session attribution lines.
- **Dev app:** `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9335 BERYL_DEV_PORT=5181 npx tauri dev --config '{"build":{"devUrl":"http://localhost:5181"}}'`.

---

## Milestone 1: tabs you can drag, with the monochrome agent dot

### Task 1.1: Pointer-based tab reordering

**Files:**
- Create: `src/shell/useTabDrag.ts`
- Modify: `src/shell/TitleBar.tsx` (`Tabs()`: remove the HTML5 `draggable`, `onDragStart`, `onDragOver` and `onDrop`; use the hook)
- Modify: `src/ui/base.css` (`.tab[data-dragging]` and `.tab[data-shift]` transitions)
- Test: `src/shell/useTabDrag.test.ts` (Vitest, pure index maths), `e2e/tabs.spec.ts`

**Interfaces:**
- Produces: `targetIndex(centers: number[], from: number, x: number): number`. It returns the index the dragged tab would take given the other tabs' centre x positions.
- Produces: `useTabDrag(list: RefObject<HTMLElement>, count: number, onMove: (from: number, to: number) => void)`. It returns `{ onPointerDown(i: number, e: React.PointerEvent): void, dragging: number | null, offset: number, shiftFor(i: number): number }`.

- [ ] **Step 1: Write the failing unit test**

```ts
import { describe, expect, it } from 'vitest'
import { targetIndex } from './useTabDrag'

describe('targetIndex', () => {
  const centers = [50, 150, 250, 350]
  it('stays put inside its own half-widths', () => expect(targetIndex(centers, 1, 160)).toBe(1))
  it('moves right past the next centre', () => expect(targetIndex(centers, 1, 260)).toBe(2))
  it('moves left past the previous centre', () => expect(targetIndex(centers, 2, 40)).toBe(0))
  it('clamps to the ends', () => expect(targetIndex(centers, 0, 9999)).toBe(3))
})
```

- [ ] **Step 2:** Run `npx vitest run src/shell/useTabDrag.test.ts`. Expected: FAIL (module not found).

- [ ] **Step 3: Implement**

```ts
// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Reorders tabs with pointer events. HTML5 drag-and-drop never reaches the page on Windows:
 * Tauri's file-drop handler takes it (D-193).
 */
import { type RefObject, useRef, useState } from 'react'

/** The index the dragged tab takes when its centre is at `x`, given every tab's resting centre. */
export function targetIndex(centers: number[], from: number, x: number): number {
  let to = from
  for (let i = from + 1; i < centers.length; i++) if (x > centers[i]) to = i
  for (let i = from - 1; i >= 0; i--) if (x < centers[i]) to = i
  return to
}

const SLOP = 4

export function useTabDrag(
  list: RefObject<HTMLElement | null>,
  count: number,
  onMove: (from: number, to: number) => void,
) {
  const [state, setState] = useState<{ from: number; to: number; offset: number; width: number } | null>(null)
  const startX = useRef(0)
  const onPointerDown = (i: number, e: React.PointerEvent) => {
    if (e.button !== 0 || count < 2) return
    const tabs = [...(list.current?.querySelectorAll<HTMLElement>('[role="tab"]') ?? [])]
    const rects = tabs.map((t) => t.getBoundingClientRect())
    const centers = rects.map((r) => r.left + r.width / 2)
    startX.current = e.clientX
    let live: { from: number; to: number; offset: number; width: number } | null = null
    const el = e.currentTarget as HTMLElement
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - startX.current
      if (!live && Math.abs(dx) < SLOP) return
      if (!live) el.setPointerCapture(ev.pointerId)
      const to = targetIndex(centers, i, centers[i] + dx)
      live = { from: i, to, offset: dx, width: rects[i].width + 4 }
      setState(live)
    }
    const end = (ev: PointerEvent) => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', end)
      window.removeEventListener('keydown', esc)
      if (live && ev.type === 'pointerup' && live.to !== live.from) onMove(live.from, live.to)
      if (live) {
        // A drag is not a click: swallow the click that follows the release.
        el.addEventListener('click', (c) => c.stopPropagation(), { capture: true, once: true })
      }
      setState(null)
    }
    const esc = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape') {
        live = null
        end(new PointerEvent('pointercancel'))
      }
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', end)
    window.addEventListener('keydown', esc)
  }
  /** How far tab `i` slides aside while another is dragged over its place. */
  const shiftFor = (i: number) => {
    if (!state || i === state.from) return 0
    if (state.from < i && i <= state.to) return -state.width
    if (state.to <= i && i < state.from) return state.width
    return 0
  }
  return { onPointerDown, dragging: state?.from ?? null, offset: state?.offset ?? 0, shiftFor }
}
```

- [ ] **Step 4: Wire it into `Tabs()`.**
  - `const tabDrag = useTabDrag(list, files.length, moveFile)`.
  - On each tab: remove `draggable` and the three drag handlers; add `onPointerDown={(e) => !leaving && tabDrag.onPointerDown(i, e)}`.
  - Add `data-dragging={tabDrag.dragging === i || undefined}`.
  - Style: `transform: translateX(${tabDrag.dragging === i ? tabDrag.offset : tabDrag.shiftFor(i)}px)`.
  - Hide the sliding pill while dragging (`pill && tabDrag.dragging === null`); the dragged active tab gets `tab-on` instead.
  - Keyboard: in `onKeyDown`, `if (e.ctrlKey && e.shiftKey && (e.key === 'PageUp' || e.key === 'PageDown'))` calls `moveFile(i, i ± 1)`, clamped.

- [ ] **Step 5: CSS** in `src/ui/base.css`:

```css
.tab { transition: transform var(--dur-fast, 160ms) var(--ease-out); }
.tab[data-dragging] { transition: none; z-index: 2; cursor: grabbing; }
@media (prefers-reduced-motion: reduce) { .tab { transition: none; } }
```

- [ ] **Step 6: Playwright** `e2e/tabs.spec.ts`:
  - open the preview with three tabs (`newTab` twice through the UI: the "+" button);
  - drag the first tab 200 px right with `page.mouse`;
  - expect the order of `[role=tab]` titles to change;
  - press Escape mid-drag and expect no change.
- [ ] **Step 7:** Run the Vitest and Playwright files. Expected: PASS. Run `npx biome check src/shell`.
- [ ] **Step 8:** Live: drag tabs in the dev app over CDP and take a screenshot mid-drag.

### Task 1.2: Monochrome agent dot

**Files:**
- Modify: `src/shell/TitleBar.tsx` (the `running` span)
- Modify: `src/ui/base.css` (`.agent-dots`)
- Create: `src/ui/AgentDots.tsx` (shared with the dock pill in Task 2.2)

**Interfaces:**
- Produces: `AgentDots({ label }: { label: string })`, a 14×6 px inline element with `role="img"`.

- [ ] **Step 1: Implement**

```tsx
// SPDX-License-Identifier: AGPL-3.0-only
/** Three quiet dots in the theme's inks; a light sweeps across them while an agent works (D-193). */
export function AgentDots({ label }: { label: string }) {
  return (
    <span role="img" aria-label={label} className="agent-dots tab-part">
      <i />
      <i />
      <i />
    </span>
  )
}
```

```css
.agent-dots { display: inline-flex; gap: 2px; align-items: center; }
.agent-dots i { width: 3px; height: 3px; border-radius: 9999px; background: var(--ink-3); animation: agent-sweep 1.2s var(--ease-in-out, ease-in-out) infinite; }
.agent-dots i:nth-child(2) { animation-delay: 0.15s; }
.agent-dots i:nth-child(3) { animation-delay: 0.3s; }
@keyframes agent-sweep { 0%, 60%, 100% { background: var(--ink-3); } 25% { background: var(--ink); } }
@media (prefers-reduced-motion: reduce) { .agent-dots i { animation: none; background: var(--ink-2); } }
```

- [ ] **Step 2:** Replace the `animate-pulse rounded-full bg-accent` span with `<AgentDots label={`${n} agent${n === 1 ? '' : 's'} working`} />`. Show it on the active tab too: the spec says "whenever a turn is running".
- [ ] **Step 3:** Check the variable names in `base.css`: use the existing ink tokens (`grep -n "\-\-ink" src/ui/base.css`) and easing tokens.
- [ ] **Step 4:** Live: start a turn over MCP (`set_status` or a real ACP turn). Screenshot the tab in dark and light, and zoom the screenshot to judge the contrast.
- [ ] **Step 5:** Write the DECISIONS entry D-193 (tab drag on pointer events, why HTML5 failed, monochrome dots). Commit.

---

## Milestone 2: tools at the bottom, and the floating dock's minimize button

### Task 2.1: The `tools` setting and the bottom pill

**Files:**
- Modify: `src-tauri/src/settings.rs`. Add `ToolsPosition { Bottom (default), Left }` and `CanvasMode { Framed (default), Full }`, and `tools` and `canvas` fields on `PanelLayout`, defaulting through `#[serde(default)]`. Add a serde round-trip unit test: old JSON without the fields gives Bottom and Framed.
- Modify: `src/bindings.ts`, regenerated by the debug build (`tauri dev` writes it), or hand-edited to match specta's output if the build is not run.
- Modify: `src/state/settings.ts` (`DEFAULT_SETTINGS.panels.tools = 'bottom'`, `canvas = 'framed'`)
- Modify: `src/shell/ToolRail.tsx` (`orientation: 'vertical' | 'horizontal'`; horizontal uses `flex-row`, `h-11`, vertical dividers `mx-1.5 h-6 w-px`, tooltips `tipSide="top"`)
- Modify: `src/shell/Shell.tsx`:
  - `RAIL` is counted in `left` only when `tools === 'left'`;
  - the bottom row becomes one flex row: a spacer, the centred pill, and the CanvasExtras column on the right.
- Modify: `src/shell/SettingsDialog.tsx`: in the Appearance section, a "Tools" switch (Bottom / Left) using the existing `Segmented`.
- Modify: `src/shell/CommandPalette.tsx`: the commands "Tools at the bottom" and "Tools on the left".
- Test: `e2e/tools.spec.ts`

**Bottom row layout** (replaces the `flex justify-end` row in Shell.tsx):

```tsx
<div className={cx('relative flex items-end', glass ? 'pb-2' : 'pb-1')}>
  {tools === 'bottom' && (
    // Centred in the canvas; it slides left only when the cluster would touch it.
    <div className="tool-dock pointer-events-none absolute inset-x-0 bottom-[inherit] flex justify-center" style={{ paddingRight: clusterW + 12 }}>
      <div className="pointer-events-auto" style={{ transform: `translateX(${nudge}px)` }}>
        <ToolRail orientation="horizontal" />
      </div>
    </div>
  )}
  <div className="ml-auto pointer-events-auto" ref={clusterRef}>
    <CanvasExtras />
  </div>
</div>
```

- **Centring:** `clusterW` is measured with a ResizeObserver on the cluster's bottom row (the zoom and tool islands, not the minimap above them). The pill centres on the full canvas width, but if `pillRight > rowWidth - clusterW - 12`, `nudge` moves it left by the overlap.
- **Minimap:** it opens above the cluster, so it never meets the pill row. Assert this in the test.
- **Compact mode:** below 640 px of free width, the pill drops its dividers (`data-compact`).
- **Fit:** the reserved space for fitting stays 64 px (`viewport.bottom` in `src/canvas/commands.ts` is already 64; the pill is 44 + 8). Assert that zoom-to-fit leaves the pill clear.

- [ ] **Step 1:** Write the failing Rust test in `settings.rs`: `serde_json::from_str::<Settings>("{}")` has `panels.tools == ToolsPosition::Bottom`. Run `cargo test -p beryl settings`; expect FAIL to compile.
- [ ] **Step 2:** Add the enums and fields; run the test. Expected: PASS.
- [ ] **Step 3:** Update the TS defaults and bindings; build the horizontal ToolRail and the Shell row as above.
- [ ] **Step 4: Playwright** `e2e/tools.spec.ts`:
  - by default `[role=toolbar][aria-label=Tools]` has `aria-orientation=horizontal`;
  - its bounding box does not intersect the zoom island or the minimap at 1280×800 and at 900×700;
  - with the minimap shown, there is still no overlap;
  - switching the setting to Left gives a vertical rail;
  - with the dock at the bottom, the pill sits above the dock.
- [ ] **Step 5: Design pass.** Read `canvas_guide("impeccable")` and `canvas_guide("taste")` (or invoke the `impeccable` and `design-taste-frontend` skills). Tune the pill's padding, the thumb, the dividers and the glass and solid fills to match the cluster islands (same height, 40 px, and radius). Screenshots in four appearances at 100% and 150% scaling.
- [ ] **Step 6:** Run the Rust, Playwright and Biome checks. Commit.

### Task 2.2: Floating dock minimize

**Files:**
- Modify: `src-tauri/src/settings.rs` (`DockLayout.minimized: bool`, default false; a round-trip test)
- Modify: `src/state/settings.ts` (the default `minimized: false`)
- Modify: `src/shell/AgentDock.tsx`:
  - `DockHeader` gains a Minimize `IconButton` (`I.minus`, label "Minimize", shown only when `dock.mode === 'floating'`), before Close;
  - `FloatingDock` renders `MinimizedDock` when `dock.minimized`.
- Modify: `src/ui/base.css` (`.dock-min` height transition)
- Test: `e2e/dock.spec.ts` (extend the existing spec if there is one: `ls e2e | grep -i dock`)

**MinimizedDock:**

```tsx
function MinimizedDock() {
  const { dock, set } = useDock()
  const drag = useDrag()
  const title = useThread((t) => t.title) // use the chat title selector ChatMenu already uses
  const busy = useAgentSession((s) => s.running) // same source as the dock's running state
  return (
    <div
      role="group"
      aria-label="Agent, minimized"
      data-drag
      onPointerDown={drag}
      onClick={() => set({ minimized: false })}
      className="pop glass-pop dock-min absolute z-30 flex h-10 w-60 cursor-pointer items-center gap-2 rounded-full pr-1 pl-3"
      style={{ left: dock.x, top: dock.y }}
    >
      <I.agent size={15} className="shrink-0 text-ink-2" />
      <span className="t-secondary min-w-0 flex-1 truncate text-ink">{title || 'Agent'}</span>
      {busy && <AgentDots label="Agent working" />}
      <IconButton icon={I.expand} label="Restore" className="size-8" onClick={(e) => { e.stopPropagation(); set({ minimized: false }) }} />
    </div>
  )
}
```

- **Selectors:** before writing, check the real selector names in `AgentDock.tsx` (`grep -n "useThread\|running" src/shell/AgentDock.tsx`) and use those; the names above are placeholders to replace with the file's own.
- **Ctrl+J:** when floating and minimized, Ctrl+J restores (`set({ minimized: false, open: true })`). Find the Ctrl+J handler (`grep -rn "Control+j\|'j'" src/shell`).
- **Drag vs click:** a drag must not count as a click. Reuse the "swallow click after drag" pattern from `useDrag` if it has one; otherwise add it there.

- [ ] **Step 1:** Write the Rust test (`{"mode":"floating"}` deserializes with `minimized == false`). Run it and expect it to fail to compile. Add the field and run it again.
- [ ] **Step 2:** Implement the Minimize button and `MinimizedDock`.
- [ ] **Step 3: Playwright.** Set the dock to floating, click Minimize and expect the pill visible with the dock body gone; click the pill and expect the dock back at the same x and y.
- [ ] **Step 4: Design pass** with Impeccable and taste-skill: the pill's weight against the canvas, the hover state, and the shrink animation (180 ms, ease-out; instant with reduced motion).
- [ ] **Step 5:** Screenshots in four appearances; write D-194 (bottom tools, setting, cluster rules, dock minimize). Commit.

---

## Milestone 3: project folders

### Task 3.1: Folders in the app database

**Files:**
- Modify: `src-tauri/crates/core/src/appdb.rs`:
  - in `init`: `CREATE TABLE IF NOT EXISTS project_folders (id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL, position INTEGER NOT NULL DEFAULT 0)`;
  - `ALTER TABLE recent_projects ADD COLUMN folder_id TEXT`, guarded by a `pragma_table_info` check;
  - `RecentProject.folder: Option<String>`;
  - methods `folders()`, `create_folder(name) -> Folder`, `rename_folder(id, name)`, `delete_folder(id)` (which sets its projects' `folder_id` to NULL), `set_project_folder(path, Option<id>)`, and `folder_by_name(name)`.
- Test: unit tests at the bottom of `appdb.rs` with `AppDb::in_memory()`.

**Interfaces:**
- Produces: `pub struct Folder { pub id: String, pub name: String, pub created_at: f64, pub position: i64 }`.
- Ids come from `crate::id` (`grep -n "pub fn" src-tauri/crates/core/src/id.rs` to pick the generator).

- [ ] **Step 1: Failing tests**

```rust
#[test]
fn folders_group_projects_and_deleting_keeps_them() {
    let db = AppDb::in_memory().unwrap();
    db.touch("C:/p/a", "A").unwrap();
    db.touch("C:/p/b", "B").unwrap();
    let f = db.create_folder("Marketing").unwrap();
    db.set_project_folder("C:/p/a", Some(&f.id)).unwrap();
    let r = db.recent(10).unwrap();
    assert_eq!(r.iter().find(|p| p.name == "A").unwrap().folder.as_deref(), Some(f.id.as_str()));
    db.delete_folder(&f.id).unwrap();
    assert!(db.folders().unwrap().is_empty());
    assert!(db.recent(10).unwrap().iter().all(|p| p.folder.is_none()));
    assert_eq!(db.recent(10).unwrap().len(), 2);
}

#[test]
fn old_databases_gain_the_folder_column() {
    // A database made before folders: the ALTER runs once and is skipped the second time.
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE recent_projects (path TEXT PRIMARY KEY, name TEXT NOT NULL, opened_at INTEGER NOT NULL, pinned INTEGER NOT NULL DEFAULT 0);").unwrap();
    let db = AppDb::init(conn).unwrap();
    db.touch("C:/p/a", "A").unwrap();
    assert!(db.recent(5).unwrap()[0].folder.is_none());
}
```

  `init` may need to be `pub(crate)` for the second test; match the real `CREATE TABLE` column list (read lines 40–60 of `appdb.rs`).
- [ ] **Step 2:** Run `cargo test -p beryl-core appdb` (check the crate name in `src-tauri/crates/core/Cargo.toml`). Expected: FAIL.
- [ ] **Step 3:** Implement. Run the tests again. Expected: PASS.

### Task 3.2: Commands, backend and MCP

**Files:**
- Modify: `src-tauri/src/documents.rs`:
  - `RecentEntry` carries `folder`;
  - new commands `project_folders`, `folder_create(name)`, `folder_rename(id, name)`, `folder_delete(id)`, `project_set_folder(path, folder: Option<String>)`;
  - register them where `project_pin` is registered (`grep -n "project_pin" src-tauri/src/lib.rs`).
- Modify: `src/doc/backend.ts`:
  - `RecentItem.folder: string | null`;
  - `DocBackend` gains `folders()`, `createFolder(name)`, `renameFolder(id, name)`, `deleteFolder(id)` and `setProjectFolder(path, folder | null)`.
- Modify: `src/doc/preview.ts` with in-memory equivalents.
- Modify: `src/state/workspace.ts`:
  - `folders: FolderItem[]`, loaded with `recent`;
  - actions `createFolder`, `renameFolder`, `deleteFolder`, `fileProject`.
- Modify: `src-tauri/src/mcp/tools.rs`:
  - `list_projects` output names each project's folder;
  - `new_project` takes `folder?`;
  - a new tool `file_project(project, folder | null)`, which creates the folder by name when it is missing.
  - Errors: "No project at <path>; list_projects shows them" and "Folder names cannot be empty".
- Test: Rust unit tests for `file_project` argument handling, following the pattern of the existing `tools.rs` tests (`grep -n "#\[test\]" src-tauri/src/mcp/tools.rs | head`).

- [ ] **Step 1:** Write a failing Rust test for `file_project`: create the folder, file the project, then null it.
- [ ] **Step 2:** Implement the commands, backend, store and tool.
- [ ] **Step 3:** Run the tests. Live over MCP: `list_projects`, `file_project`, `new_project(folder)`.

### Task 3.3: The Home screen with folders

**Files:**
- Create: `src/shell/HomeFolders.tsx`, containing:
  - `FolderCard`: the folder shape, up to three sheets, fan-out on hover, drop target;
  - `useProjectDrag`: pointer drag of project cards with a ghost, hit-tests folders and project cards;
  - `ViewSwitch`: Grid and List.
- Modify: `src/shell/Home.tsx`:
  - top level shows folders first, then unfiled projects;
  - `openFolder` state with the "Projects › <name>" breadcrumb (the crumb is a drop target that unfiles);
  - a "New folder" button;
  - a list view;
  - rename by double-clicking the folder name, plus a right-click menu with Rename and Delete; Delete says its projects are kept;
  - search covers everything and shows the folder name.
- Modify: `src/ui/base.css` (`.folder-card`, `.folder-sheet`, `.folder-front` transforms, hover fan, open-on-drag-over, reduced motion)
- Modify: the settings or `localStorage` key for the Grid/List choice. Use `localStorage` `beryl.home.view`: it is a per-machine view preference.
- Test: `e2e/home-folders.spec.ts`

**Folder card geometry:**
- A back panel with a tab: an SVG path; the tab is 38% wide with a 10 px radius.
- Up to three sheets: the project thumbnails at 70% width, stacked with −4°, 0° and 3° rotation, peeking 22 px above the front.
- A front panel covering the lower 78%, `backdrop-filter` in glass mode.
- The footer reads "N projects · <ago>" and the name.
- On hover the sheets rise 10 px and fan to −9°, 0° and 8° (220 ms, ease-out).
- While a project is dragged over it, the front tips open (`rotateX(-14deg)`, origin at the bottom).

- [ ] **Step 1: Playwright spec first.**
  - Create a folder with New folder and type "Marketing".
  - Drag a project card onto it; expect "1 project" on the card.
  - Open the folder; expect the breadcrumb.
  - Drag the card onto "Projects"; expect it back at the top level.
  - Drop one project onto another; expect a new folder with its name field focused.
  - Delete the folder; expect both projects still listed.
- [ ] **Step 2:** Implement until the spec passes.
- [ ] **Step 3: Design pass** with Impeccable and taste-skill, against the Cape frames at 0:02–0:05. Make it Beryl's own, not a copy: Beryl's inks, the hairline language, the Lens-era silver.
- [ ] **Step 4:** Screenshots in four appearances, including hover and drag-over. Write D-195. Commit.

---

## Milestone 4: design skills

### Task 4.1: Fetch and bundle the skills

**Files:**
- Create: `src-tauri/src/mcp/guides/extract-taste/` (`SKILL.md` unchanged, `LICENSE`, `BERYL.md`)
- Create: `src-tauri/src/mcp/guides/emil/` (`emil-design-eng`, `animate`, `review-animations`, `animation-performance`, `break-ui`, `fix-layout-shift`, `mobile-native`, each as `<name>.md`; `LICENSE`; `BERYL.md`)
- Create: `src-tauri/src/mcp/guides/feel-better/` (`SKILL.md`, `LICENSE`, `BERYL.md`)
- Create: `src-tauri/src/mcp/guides/ibelick/` (`baseline-ui.md`, `fixing-accessibility.md`, `fixing-motion-performance.md`, `improve-ui.md`, `create-design-md.md`, `component-canvas.md`, the shared `LICENSE`, `BERYL.md`)
- Modify: `src-tauri/src/mcp/guide.rs` (licence macros like `taste_licence!`; topic match arms `extract-taste`, `emil/<name>`, `feel-better`, `ibelick/<name>`; the topic list)
- Modify: `NOTICE` and `LICENSES/` (one entry per source)
- Create: `src-tauri/src/mcp/guides/references.md`, the `references` topic. It holds the links an agent may suggest to the user but Beryl does not bundle (uizze, inspora, transitions.dev, the beUI, Panelo and affectUI free sets, Sesama UI), each with why it is not bundled.
- Test: the guide tests in `guide.rs`; every new topic resolves and ends with its licence.

- [x] **Step 1:** Download each repo into an empty folder under the scratchpad with `git clone --depth 1`. Read every LICENSE file. Bundle only files under MIT or Apache-2.0. Copy the SKILL.md texts unchanged.
- [x] **Step 2: Write each `BERYL.md`.** It maps the skill's shell, browser and CLI steps onto Beryl tools (`get_screenshot`, `inspect_frame`, `lint`, `preview_app`, `extract_taste`, `set_taste`, `apply_ops`) and says which steps do not apply on a canvas.
- [x] **Step 3:** Add a failing guide test: `topic("extract-taste")` contains "Measure" and the MIT text; `topic("emil/break-ui")` resolves.
- [x] **Step 4:** Wire the topics. Run `cargo test -p beryl guide`. Expected: PASS.

### Task 4.2: Audit `extract_taste` against the skill

**Files:**
- Modify: `src-tauri/src/taste.rs` and `src-tauri/crates/core/src/taste.rs`. Read both fully first and list each skill rule each one meets or misses in DECISIONS.
- Gaps to close, each with a unit test in `core/src/taste.rs`:
  - a Motion piece per measured movement, looping with a pause between runs, a Pause control and a reduced-motion end state;
  - video timing at 10 fps;
  - a single Application piece;
  - Feels and Swaps lines;
  - `≈` on values read by eye;
  - state rows (rest, hover, press, focus, selected, disabled) on interface elements;
  - the check-and-compare order written into the board's notes.
- [x] Write the tests for the missing parts, implement them, and run `cargo test -p beryl-core taste`.
- [x] Live: `extract_taste` on https://paper.design and on the Cape screenshot (`C:\Users\sanir\AppData\Local\com.glint.app\attachments\glint-44e000595d3094e7-693766.png`) over MCP, then screenshot the boards.

### Task 4.3: `pick_skills` and the skill index

**Files:**
- Create: `src-tauri/src/mcp/skills.rs`:
  - `pub struct Skill { topic: &'static str, name: &'static str, when: &'static str, triggers: &'static [&'static str] }`;
  - `pub const SKILLS: &[Skill]` with every bundled guide topic;
  - `pub fn pick(task: &str, limit: usize) -> Vec<(&'static Skill, String)>`;
  - `pub fn index() -> String`.
- Modify: `src-tauri/src/mcp/tools.rs` (declare `pick_skills(task, limit?)` and dispatch it)
- Modify: `src-tauri/src/mcp/guide.rs`:
  - the first `canvas_guide()` output ends with `skills::index()`;
  - `INSTRUCTIONS` gains: "Before designing, pick_skills(\"<your task>\") and read what it returns."
- Modify: `skills/beryl/SKILL.md` and `llms.txt` (the same index)

**Scoring:**
- Lowercase the task and split it into words.
- A trigger phrase found in the task scores 3. A word matching the skill's name scores 2. A word matching `when` scores 1.
- **Forced picks:**
  - any of logo, wordmark, monogram, icon, favicon → `logo` first;
  - "in the style of", "like <site>", extract, study, reference, inspired → `extract-taste` first;
  - any design task → also `impeccable` if fewer than two picks.
- Return the top `limit` (default 3, at most 4), each with a reason naming the matched words.

- [x] **Step 1: Failing tests**

```rust
#[test]
fn logo_tasks_get_the_logo_skill_first() {
    assert_eq!(pick("design a logo for a coffee brand", 3)[0].0.topic, "logo");
}
#[test]
fn style_tasks_get_extract_taste_first() {
    assert_eq!(pick("build a pricing page in the style of linear.app", 3)[0].0.topic, "extract-taste");
}
#[test]
fn motion_tasks_get_animation_skills() {
    assert!(pick("make the modal animation feel better", 3).iter().any(|(s, _)| s.topic.starts_with("emil/")));
}
#[test]
fn every_skill_topic_exists() {
    for s in SKILLS { assert!(crate::mcp::guide::has_topic(s.topic), "{}", s.topic); }
}
```

  Add `has_topic` to `guide.rs` if it is missing.
- [x] **Step 2:** Implement. Run `cargo test -p beryl skills`. Expected: PASS.
- [x] **Step 3:** Live over MCP: `canvas_guide()` shows the index, and `pick_skills("redesign the hero of a SaaS landing page")` returns sensible topics.

### Task 4.4: Anti-slop list and lint rules, and the polish loop

**Files:**
- Modify: the `polish` guide text in `src-tauri/src/mcp/guide.rs`: the ban list, and the five-step polish loop mapped to Beryl tools.
- Modify: `src-tauri/src/mcp/lint.rs`. Read its rule shape first (`grep -n "fn rule\|Rule {" src-tauri/src/mcp/lint.rs`). New rules:
  - `slop-purple-gradient`: a gradient whose stops are all violet or purple (hue 255°–300°, chroma above 0.08 in OKLCH);
  - `slop-emoji`: an emoji code point in a heading, button or link;
  - `slop-glow-text`: a `text-shadow` with blur ≥ 8 px and no offset;
  - `slop-feature-trio`: three or more same-size siblings, each with an icon, a heading and a paragraph;
  - `slop-eyebrow`: an uppercase text node of 4 words or fewer, letter-spacing ≥ 0.05em, directly before a heading;
  - `slop-stock-name`: a text containing one of the bundled stock names (Sarah Chen, Marcus Chen, John Doe, Jane Doe, Alex Johnson, Emily Carter, David Kim, and so on).
- Test: one unit test per rule in `lint.rs`, with a positive and a negative HTML fixture.

- [x] Write the failing tests, implement, and run `cargo test -p beryl lint`.
- [x] Live: `lint` on a frame that has a purple gradient and "Sarah Chen"; both are flagged.
- [x] Write D-196 (skills, pick_skills, lint). Commit.

---

## Milestone 5: shaders

### Task 5.1: Six new presets

**Files:**
- Modify: `src-tauri/crates/core/src/material.rs` (`SHADERS` gains `grain`, `waves`, `dither`, `halftone`, `metal`, `warp`; the tests accept them)
- Modify: `src/design/shaders.ts` (one fragment program per preset, sharing the existing uniforms for colours, speed and time)
- Modify: `src/panels/MaterialSection.tsx` (the preset picker shows them)
- Test: the Rust material tests; a Vitest case checking that every preset in `SHADERS` has a program in `shaders.ts` (export the program map).

- [ ] Write the failing tests, implement, and run them.
- [ ] Live: `set_material` with each preset, screenshot them, and judge them with taste-skill's shader rules.

### Task 5.2: Custom GLSL and live export

**Files:**
- Modify: `material.rs` (accept `shader: "custom"` with a `glsl` setting, a string up to 16 KB)
- Modify: `src/design/shaders.ts`:
  - `compileCustom(glsl): { ok: true } | { ok: false, line: number, message: string }`, which compiles in an offscreen WebGL2 context and maps ShaderPad's uniforms (`u_time`, `u_resolution`, `u_mouse`) onto Beryl's.
- Modify: the `set_material` path in `tools.rs`. Custom GLSL is checked by the editor before it is accepted: the MCP call asks the webview to compile, following how screenshots ask the webview (`grep -n "render_request\|ask_webview" src-tauri/src/mcp`). A compile error is returned with its line.
- Modify: the HTML and share export (`src-tauri/src/export/mod.rs`, `src-tauri/crates/core/src/codegen.rs`). Layers with a shader material get a `<canvas data-shader>` and ShaderPad's runtime (vendored at `src-tauri/resources/shaderpad.min.js`, MIT, with its licence in `LICENSES/`), and the still frame stays as the poster.
- Create: the `shaders` guide topic (`src-tauri/src/mcp/guides/shaders.md`).
- Test: a Rust test that HTML export of a shader layer contains `data-shader` and the runtime once per document; a Vitest test that `compileCustom` returns the line of a syntax error (jsdom has no WebGL, so mark the test to skip without WebGL2, and cover it in Playwright instead).

- [ ] Write the failing tests, implement, run them, check live over MCP and in an exported HTML opened in Edge. Write D-197. Commit.

---

## Milestone 6: full-screen canvas (option)

### Task 6.1: Canvas mode

**Files:**
- Modify: `src/shell/Shell.tsx`. With `panels.canvas === 'full'`:
  - `<Canvas inset={undefined}>`, so the canvas fills `main`;
  - `free` stays the panels' inner edges, so fitting avoids them;
  - the panel islands get `data-floating`, glass or solid by material.
- Modify: `src/ui/glass.css` and `src/ui/base.css` (`[data-floating]` islands: shadow, hairline, 8 px inset)
- Modify: `src/shell/SettingsDialog.tsx` (the "Canvas: Framed / Full screen" switch) and `CommandPalette.tsx` (the command)
- Modify: `src/shell/CanvasExtras.tsx`:
  - the minimap fades in while `useUi` reports panning (`grep -n "panning\|isPanning" src/state/ui.ts`; add a `panning` flag set by the canvas pan handlers if missing);
  - it fades out 1.5 s after panning ends;
  - when the minimap setting is on, it stays pinned.
- Test: `e2e/canvas-mode.spec.ts`. In full mode the canvas element's box equals `main`'s box. Zoom-to-fit keeps the selected frame inside the free area (not under the panels). Panning shows the minimap, which hides after 1.5 s when it is unpinned.

- [ ] Write the Playwright spec, implement, and run it.
- [ ] Design pass (Impeccable and taste-skill). Screenshots in four appearances, both modes.
- [ ] Write D-198. Update PLAN.md with a "Cape study" section listing these milestones as done. Commit.

---

## Final check

- [ ] Full gates:
  - `cargo clippy --workspace -- -D warnings`;
  - `cargo test --workspace`;
  - `npx vitest run`;
  - `npx playwright test`;
  - `npx biome check .`
- [ ] Restart the dev app for the user and send screenshots: tabs mid-drag, the agent dots, the bottom pill with the minimap open, the minimized dock, folders on hover, a custom shader and the full-screen canvas.
