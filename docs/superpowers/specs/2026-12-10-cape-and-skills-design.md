# Cape study and design skills: design

Date: 2026-12-10. Status: approved by the user on 2026-12-10, with the amendments below folded in.

Sources:
- The Cape demo video (`wcn6rALUzSHDPZxb.mp4`), studied frame by frame, and the user's screenshot.
- ibelick's `extract-taste` and the rest of the ibelick/skills repo.
- Subframe, Tidy, ShaderPad, Motion Canvas, Glyphr, draw.io and HyperFrames.
- The tweet "how to get Claude to ship high-taste interfaces".

The user chose:
- The tools at the bottom, with a setting to move them back to the left.
- Project folders.
- An agent dot on tabs.
- Shader layers.
- A full-screen canvas as an option.

Work happens on `handoff/agent-4` (worktree `Beryl-agent4`). Decisions go in DECISIONS.md from D-193.

## 1. Tabs you can drag (fix)

Today the tabs use HTML5 drag-and-drop (`TitleBar.tsx`). On Windows, Tauri's file-drop handler swallows HTML5 drag events, so reordering never works.

- **Pointer events instead.** A drag starts after 4 px of movement. The dragged tab follows the pointer horizontally. The others slide out of its way with a FLIP animation (160 ms, ease-out).
- **Dropping** calls the existing `moveFile` and keeps the order. Esc cancels and the tab slides back.
- **A plain click** still activates the tab. A middle click still closes it.
- **Keyboard:** Ctrl+Shift+PageUp/PageDown moves the active tab.
- **Reduced motion:** no sliding; tabs jump to their places.

## 2. Agent dot on tabs

A small mark sits before the tab's name whenever an agent turn is running for that tab's project, using the per-project `running` count that Home already reads.

- **Monochrome (user, 2026-12-10).** Three tiny dots in the theme's own inks, never the agent's brand colour.
  - A light sweeps across them in sequence over 1.2 s, from `ink-3` to `ink` and back, so it reads as quiet silver on dark and graphite on light.
  - It must be noticeable at a glance but never loud: no colour, no halo, no pulse.
- The tooltip names the agent and what it is doing.
- Reduced motion shows the dots still, at `ink-2`.
- It is gone as soon as the turn ends.
- Designed with the bundled Impeccable and taste-skill guidance (the user asked for both).

## 3. Tools at the bottom, with a setting

There is a new setting under Settings › Appearance: **Tools: Bottom (default) / Left**. It is also in the command palette.

- **Bottom:**
  - A floating pill, centred on the canvas, 12 px above its lower edge. It is glass or solid to match the appearance.
  - It has the same tools as the rail, in groups with hairline dividers: Move, Hand | Frame, Rectangle, Ellipse, Pen, Text | Comment, Select area.
  - Tooltips open upwards, with the shortcut.
- **The bottom-right cluster comes first (user, 2026-12-10).** The canvas already has things at the bottom: the cluster of Tasks/Activity, History and the Minimap toggle; the zoom control; and the minimap preview, which opens above them. None of them may be covered, clipped or pushed out of place.
  - The pill and the cluster share one bottom bar layout: the pill is centred in the space left of the cluster, with at least 12 px between them.
  - The minimap preview keeps its place above the cluster. It stays clear of the pill because the pill never reaches the cluster's column.
  - With the agent dock at the bottom, everything sits above the dock, as the cluster does now.
  - Checked at 100/125/150/200% scaling, at narrow and wide windows, and with the minimap open, in all four appearances.
- Designed with the bundled Impeccable and taste-skill guidance.
- **Layout around it:**
  - The zoom and history cluster stays bottom-right.
  - If the canvas gets narrow enough that the pill would touch that cluster, the pill moves left so it stays clear. Below 640 px of canvas, it drops the group labels and dividers so it stays compact.
  - It re-centres when the agent dock or a side panel opens or closes.
- **Left:** the current vertical rail, unchanged.
- **Unchanged either way:** shortcuts and tool state.
- Fit-to-screen and zoom-to-selection leave room for the pill, so frames are never framed under it.

## 4. Project folders on the home screen

Folders are Beryl's own grouping of projects, kept in the app database. A project's folder on disk is never moved or renamed.

- **Storage:** a new table `project_folders(id, name, created_at, position)` and a nullable `folder_id` on `recent_projects`. Deleting a folder sets its projects' `folder_id` to null; projects are never deleted.
- **Folder card:**
  - A folder shape (back panel with a tab, front panel) holding up to three of its newest project thumbnails as sheets.
  - The footer reads "3 projects · 4 minutes ago" (the newest project's time) under the folder's name.
  - On hover the sheets lift and fan apart (220 ms, ease-out).
- **Filing:**
  - Drag a project card onto a folder: the folder's front tips open and the sheets rise. Dropping files the project.
  - Dropping a project onto another project makes a new folder holding both, with the name selected for typing.
  - These drags also use pointer events (see §1).
- **Inside a folder:**
  - The header reads "Projects › Marketing", with the same grid.
  - Dragging a project onto the "Projects" crumb takes it out.
- **Controls:**
  - "New folder" sits next to New project.
  - Rename by double-clicking the name or from a right-click menu. Delete is in the same menu and says the projects are kept.
  - A Grid/List switch; the choice is kept.
  - Search covers the projects inside folders and shows the folder name under each.
- **Agents:**
  - `list_projects` returns each project's folder.
  - `new_project` takes an optional `folder`.
  - A new tool, `file_project(project, folder)`, creates the folder if it is missing and files the project there. `folder: null` takes the project out.
  - Errors name the project or folder that was not found.

## 5. Shaders

Beryl already has shader layers (D-165: mesh, aurora and noise, drawn by its own WebGL2 renderer, D-030). This step adds to them:

- **Six new presets** in the same renderer: grain gradient, waves, dither, halftone dots, liquid metal and warp. Each takes up to four colours and a speed, like the others.
- **Custom shaders:**
  - `set_material(kind: "shader", shader: "custom", glsl: "…")` takes a fragment shader that uses ShaderPad's uniforms (`u_time`, `u_resolution`, `u_mouse`).
  - It is compiled in the editor before it is accepted. A compile error comes back to the agent with its line number.
  - Length is capped at 16 KB.
- **Export:**
  - HTML export and the one-file share play shaders live with ShaderPad (MIT, about 6 KB gzipped, bundled and credited in NOTICE).
  - PNG, PDF and the other formats keep the still frame, as now.
- **Guide:** a `shaders` guide topic covers the presets, the uniforms, two short custom examples and when a shader suits the page. Shaders suit tech, gaming and software pages, not every page; that rule comes from taste-skill.

## 6. Full-screen canvas (option)

There is a new setting under Settings › Appearance: **Canvas: Framed (default) / Full screen**. It is also in the command palette.

- **Full screen:**
  - The canvas fills the window under the title bar.
  - The Layers and Design panels float over it as islands, 8 px in from the edges: glass in glass mode, solid in solid mode.
  - Frames pan under the panels, and the canvas shows in the gutters.
- Fit and zoom-to-selection fit frames into the area between the panels, not under them.
- **Minimap:** while panning, a minimap fades in at the bottom right and fades out 1.5 s after panning stops. This applies in either mode. Its existing toggle still pins it on.
- **Framed:** the current layout.

## 6b. Floating agent dock: minimize (user, 2026-12-10)

The floating dock gets a visible **Minimize** button in its header, next to Close. Today the only way to shrink it is "Collapse to a bubble", hidden in the layout menu.

- **Minimized**, the dock shrinks in place to a compact pill about 240 × 40 px, anchored where its header was. The pill shows:
  - the agent mark;
  - the chat's title, cut short;
  - the monochrome working dots (§2) while a turn runs;
  - a Restore button.
- Clicking the pill, Restore or Ctrl+J brings the full dock back at the same place and size. The pill can still be dragged.
- The pill always stays visible. It is not closed, and it never moves to the edge.
- The state persists as `dock.minimized`. Docked modes ignore it.
- "Collapse to a bubble" stays in the menu for people who use it.
- Shrinking and restoring animate the height in 180 ms (ease-out). Reduced motion swaps them instantly.

## 7. Design skills

### 7.1 extract-taste, bundled in full

The `extract_taste` tool ports the method (D-159), but the skill itself was never bundled, and parts of it are missing from the tool.

- **Bundling:**
  - Bundle `extract-taste/SKILL.md` as guide topic `extract-taste` (MIT, ibelick/skills), with its licence after the page.
  - Its `BERYL.md` preface maps the skill onto Beryl:
    - `M site`, `M image`, `M crop` and `M pick` → `extract_taste` with a URL, picture, video or frame, then `get_screenshot`.
    - `canvas/` and `<template>` pieces → the taste board on Beryl's canvas.
    - `M check` and "shoot at 1:1" → screenshots and `inspect_frame`.
    - The report → the taste panel and `set_taste`.
- **Audit `extract_taste` against the skill** and close the gaps:
  - Motion pieces: a small looping demo per movement the source really makes, with a pause between runs, a Pause control and a reduced-motion end state.
  - Video timing read from frames at 10 fps.
  - The fixed order for checking and comparing: size and weight, line height and tracking, ink levels, hairlines and radii, spacing, states and timing.
  - One Application piece.
  - Feels and Swaps lines.
  - Values read by eye marked `≈`.
  - Element states: rest, hover, press, focus, selected and disabled.
- The topic is listed first for "in the style of", "extract", "study" and "capture the look" tasks.

### 7.2 New bundled skills (all MIT; each licence file is read before bundling)

Each skill keeps its text unchanged and gets a `BERYL.md` preface that maps its browser and CLI steps to Beryl's tools:

- **Emil Kowalski** (emilkowalski/skills): `emil-design-eng`, `animate`, `review-animations`, `animation-performance`, `break-ui`, `fix-layout-shift`, `mobile-native`.
- **Jakub Krehel:** `make-interfaces-feel-better` (concentric radius, optical alignment, tabular numbers, hit areas).
- **ibelick** (the same repo as extract-taste): `baseline-ui`, `fixing-accessibility`, `fixing-motion-performance`, `improve-ui`, `create-design-md`, `component-canvas`.

### 7.3 Agents choose their skills themselves

- **The skill index.** The first `canvas_guide()` call of a thread ends with a short "Skills" index: one line per bundled skill, naming it and saying when to use it.
- **New tool `pick_skills(task)`.**
  - It takes the agent's own description of the task, scores it against each skill's triggers and returns the 2–4 topics to load, each with a one-line reason.
  - Scoring is keyword matching weighted by name and by trigger, like `search_design_data`.
  - It is deterministic and quick.
  - Logo work always includes `logo`. Building "in the style of" something always includes `extract-taste`.
- **The workflow.** It says: at the start of each design task, call `pick_skills` and read what it returns before the first write. The server instructions say so in one line.
- **Shared copies.** `skills/beryl/SKILL.md` and `llms.txt` list the same index.

### 7.4 Anti-slop list and the polish loop

- **The ban list.** The `polish` guide gains the tweet's ban list: purple gradients, three equal feature cards, eyebrow text over headings, pulsing icons, glowing text, emoji, an icon on every line, fake hero dashboards, walls of text and stock fake names ("Sarah Chen", "Marcus Chen" and the like).
- **New lint rules** for `inspect_frame` and `lint`, for the items that can be checked:
  - a violet-to-purple gradient fill;
  - an emoji in a heading or button;
  - a text-shadow glow;
  - three or more same-size sibling cards with an icon, title and line;
  - a short uppercase tracked line directly above a heading;
  - a name from a stock-names list.
- **The polish loop.** The `polish` stage runs Emil's loop in order, mapped to the canvas:
  1. break-ui: worst-case content on a duplicate frame.
  2. Layout shift: checked on live frames and preview_app.
  3. Phone feel: the 390 px breakpoint.
  4. Motion review.
  5. The final detail pass.

### 7.5 Not bundled, and why

- **uizze, inspora:** closed. They are listed in a `references` guide as links an agent can suggest to the user.
- **transitions.dev:** custom licence that forbids redistributing it as a kit. Listed as a reference.
- **Pro tiers of beUI, Panelo and affectUI:** paid.
- **rareui:** licence unread.
- **Sesama UI:** names no licence.
- **Subframe:** its repo is a CLI and plugin for its own service. Its idea of syncing components into the user's repo is already covered by Beryl's linked repo (step 12).
- **Tidy, draw.io, HyperFrames:** studied for ideas only.
- **Free MIT component sets (beUI, Panelo free, affectUI free):** possible later design kits. Not in this round.

## Order of work

1. Tab dragging and the agent dot.
2. Tools at the bottom with the setting.
3. Project folders.
4. Skills: extract-taste, new skills, `pick_skills`, ban list and polish loop.
5. Shaders.
6. Full-screen canvas.
7. Floating dock minimize (small, may be done alongside 2).

Each milestone ends with the same steps:
- unit tests for what can be tested without the UI (folder table, `pick_skills` ranking, GLSL checks, the new lint rules);
- Playwright tests for tab dragging, toolbar position, folders and full screen;
- a live run over MCP as an agent would use it;
- screenshots in all four appearance combinations;
- a DECISIONS entry and a commit.

## Testing and errors

- **Agent-facing errors** name the input that was wrong and what to do:
  - a GLSL compile error with its line;
  - an unknown folder;
  - a skill topic that does not exist, answered with the closest names.
- **Drags** (tabs, projects) have no effect if the pointer is released outside a target, and they never trigger the OS file drop.
- **New scroll areas** (the folder list, the list view) use the app's thin auto-hiding scrollbar.
