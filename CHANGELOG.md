# Changelog

All notable changes to Beryl. Versions follow [Semantic Versioning](https://semver.org).

## 0.5.0 (2026-12-27)

Agents can check their own work: stress a screen, click through a prototype and compare a design with
the running app. You get a motion timeline, designs as files, real content and voice, and large
pages open about twice as fast.

### Added

- Edit designs as files. Turn it on under Designs in Git and change frames in any editor: saving a
  file changes the canvas, and the canvas writes its files. When both changed the same thing, you
  pick which one to keep.
- Find and replace (Ctrl+F) across texts, layer names, frames and pages, with each change shown
  before you make it.
- Versions of one element. Keep a few takes of a hero or a card in the same place, flip between them
  on the canvas and keep one. Right-click a layer and choose Add a version.
- A scale tool (K). Everything inside a layer or a frame grows together: type, spacing, corners and
  shadows.
- Tell an agent something while it works. Press Ctrl+Enter, or Tell now on a queued message, and it
  hears you with its next step instead of after it is done.
- Fill a design with real content from a CSV, Excel or JSON file, a Google Sheets link or an API.
  One card becomes one for every row, and filling again brings in what changed.
- Beryl learns from your edits. Make the same style change a few times and it offers it as a rule for
  your agents. You approve it first.
- Talk instead of typing. Press the microphone in the chat, say what you want and click the layers
  you mean; the message names them where you pointed. Speech is recognized on your computer, with a
  79 MB model that Beryl downloads once if you say yes.
- Drop a screen recording in the chat and your agent can watch it, to rebuild a flow, copy a motion
  or find a bug.
- A timeline for motion (Shift+T). Move and stretch animations, add keyframes for opacity, position,
  scale, rotation, blur and colour, and scrub through a frame.
- Show a frame inside an iPhone, Android phone or tablet, on the canvas and in exported pictures,
  with a status bar you can edit.
- Snapping finds equal gaps between frames and layers, and can snap to a grid.
- The Chrome extension can copy only the part of a page you see, or one section you pick, as well as
  the whole page.
- Move frames to another page: right-click a frame and choose Move to page.

### Agents

- One call checks every frame on a page and returns only the frames with problems.
- Agents can stress a screen: other widths, each theme and state, long text and large numbers. They
  see what breaks, with pictures, and the canvas does not change.
- Agents can test a prototype. They find dead ends, covered links and buttons that do nothing, and
  click and type through it like a person.
- When you change something an agent is working on, it is told on its next call. Nothing is locked:
  its work goes through, and it builds on yours.
- Agents can check the running app against the design and get the exact values that differ.
- Agents can replace words everywhere at once, give an element versions, scale layers, fill designs
  with real data, and publish or use component libraries.
- Agents can see the motion they make, moment by moment.
- Agents spread a large app over several pages, one for each flow or section, instead of filling one
  page. They can also move frames that are already made.
- Agents can search shadcn/ui and hundreds of compatible registries, and add a component to the
  canvas as real layers.

### Faster

- Opening large pages is about twice as fast and no longer freezes the window or blocks other open
  projects while loading. Stored snapshots are now compacted without deleted undo history.
- Mounting pages with many frames uses less main-thread work by routing iframe messages through one
  handler and batching layout reports per animation frame.
- Panning, zooming and streaming agent edits on large pages do less interface work: inactive canvas
  overlays and frames without mirrors no longer re-render on every zoom step, and incoming patches
  update only the affected parents instead of scanning every layer.
- Minimap thumbnails are now cached across restarts and wait until a page finishes opening before
  drawing, avoiding repeated background renders when reopening large projects.
- Existing projects created by earlier versions automatically compact their stored snapshots in the
  background once opened, shrinking project files and speeding up subsequent opens and multiplayer
  joins.
- Frames now load only the project token fonts they actually reference, skip redundant attribute
  work during initial render, and walk only their own subtree when rendering previews.

### Fixed

- Panels no longer lose pieces when large frames are stacked on each other and graphics memory is low.
- Duplicating several frames keeps their arrangement and sets the copies in a clear space, instead of
  each one landing on its neighbour.
- An agent that opens a page and zooms to a frame lands on that frame, not on the whole page.
- On a narrow canvas, fitting the page keeps frames clear of the tools on the left edge.
- Pasting right after copying always pastes what you just copied, however fast you press the keys.
- Going back to a page while another one is still loading works at once; it used to be ignored.
- Components and pages copied from the web keep their full-width buttons.
- The update card appears as soon as Beryl opens once a release is known, and Beryl looks for new
  releases as it starts instead of after a few seconds. A failed check is tried again in seconds.

## 0.4.1 (2026-12-25)

Fixes the canvas, the panels and the window buttons going blank in projects with many frames, and
adds sliders and colours to components and a history of your design in Git.

### Fixed

- Large projects no longer lose the panels, the title bar or other frames. Beryl kept every frame
  painted at full size, however small it looked, until the graphics memory they share with Beryl's
  own panels ran out. Frames are now painted at the size you see them, and frames off screen are
  not painted at all.
- Copies of a frame keep its theme. Duplicating or pasting a dark frame gave a light one.
- Agents can give a slider's default and range as plain numbers.

### Faster

- Moving around right after opening a large page is smoother. The minimap now draws its pictures
  while the canvas is still, keeps them when you change page, and no longer redraws at every step.
- Pictures from projects you have left no longer stay in memory without limit.

### Components

- Two new properties: Slider and Colour. A slider changes corner radius, padding, gap, text size,
  width, height, opacity or rotation; a colour changes a fill, text or border. The design follows
  as you drag.
- Agents can use the same properties anywhere in a component, so one component gives many looks
  from its panel. The React code Beryl writes has them as typed props.

### Git

- History: the Code tab lists the commits that changed your design. Click one to see it beside the
  canvas, frame by frame, and place an older frame back on the canvas. Agents can compare with a
  commit too. Beryl still never commits or switches branches.

## 0.4.0 (2026-12-23)

Comments your own agents pick up, drafts you compare before they land, designs in Git, pages copied
from Chrome, token modes, shortcuts you can change, a better Home, and agent connections that work.

### Agents

- Leave a comment for Claude Code, Cursor or any other connected agent. It waits for comments,
  takes one, makes the change and replies; you accept or revert just that change. Two agents never
  take the same comment, and a busy one is told with its next call.
- Drafts: an agent works on a copy of a page. Compare the two with a slider or side by side, then
  apply or discard. What you changed on the page meanwhile is kept, and where both changed the same
  thing you choose. Settings, Agents, Permissions can make every agent work in drafts.
- Find references: give an agent a picture or a piece of UI and it searches museums, NASA,
  Wikimedia Commons, App Store screens and gallery pages, then builds a board on the canvas with
  every picture linked to its source.
- The ask box no longer appears beside everything you select. Press Ctrl+L to open it; with
  nothing selected, Ctrl+L opens the agent panel.
- The ask box has room to write, grows with longer requests, stays on screen, and keeps your agents
  in one menu.
- The agent panel shows work as it happens: what the agent is doing in plain words, with a small
  moving mark and the seconds so far. A finished turn folds to one line, such as "9 steps · 14 s",
  that opens to every step and its thinking. Replies show bold text, lists and code properly.
- Small edits take fewer calls: a word, a colour or a name no longer needs the design guides first.
- New screens take fewer calls too: agents write the whole screen at once and fix what the reply
  lists. They no longer reach for the shell for canvas work, and moving or removing a layer no
  longer waits for the design guides.
- create_frame takes a preset, such as iphone-16 or slide-16-9.

### Git and the web

- Designs in Git: save a project's frames into your linked repo as readable files, then compare the
  canvas with any branch, frame by frame, with a slider or side by side. Beryl never commits. Agents
  can save and compare too.
- Copy a whole page from Chrome, including one behind a sign-in, and paste it as a frame of
  editable layers. The extension comes with Beryl: Import, Web page, Copy it from Chrome instead.
- The Figma import report lists layers that ignore Auto Layout, so you know which ones will not
  move with it.

### Canvas and design system

- Hold Z to zoom: click to zoom in at the pointer, Shift click to zoom out, or drag to zoom to an
  area. A small bar says so while you hold it, and its buttons zoom too.
- Esc leaves any tool and goes back to the pointer.
- Change any shortcut in Settings, Shortcuts. Tooltips and menus follow.
- Frame presets for desktops, phones, tablets, watches, social posts and print, with a button that
  turns a frame between portrait and landscape.
- Right-click a layer to copy it as HTML, React or Tailwind.
- Token modes: add High contrast, a second brand or any other mode beside light and dark, and show
  a page or a frame in it.
- Rename a token and every layer that uses it follows.

### Home

- Sort by last edited, last opened or name, and switch between cards and a list. Cards have larger
  previews and say when a project was last edited. A greeting can be turned off in Settings,
  Appearance.

### Fixes

- The update card shows reliably. It used to look for an update once at launch and give up quietly
  if that failed. Now it keeps looking, and a version you dismiss stays dismissed until a newer one.
- Agents find the Beryl you have open again after a second copy, such as a development build, has
  closed. An agent waking Beryl never starts more than one copy.
- Agents in Direct mode can use the canvas again. Their access ended before they started.
- Claude Code over ACP starts when its adapter came without its own copy of Claude Code: it uses the
  one you have installed.
- Codex works on the project in front of you, in both modes, when your Codex config already lists
  Beryl. Direct mode did not connect, and ACP could reach a different Beryl.
- Colours an agent sets right after making a project show at once.
- An agent that mistypes the case of a layer id is told the right one.
- Newer Codex versions find Beryl again, in the app and through Connect AI, and can edit in Direct
  mode without an approval nobody could give.
- With many tabs open, the tab row scrolls instead of covering the search and window buttons.
- Antigravity no longer stops to ask permission for Beryl's own tools.
- When an agent fails, the message says why.
- Imported web pages keep the page's background and text colour.
- Reference search finds The Met's pictures again, after the museum changed its search address.
- The frame tool shows its sizes when a layer is selected too, and from any tab. Inside a design, a
  click adds the new frame beside it instead of on top, and a drag draws a box in it.
- With a drawing tool on, the selected layer's handles no longer catch your clicks.
- A request sent from the ask box opens the agent panel on that chat, so you see the work.
- F fits the page and no longer starts the frame tool as well. The frame tool is now A.
- Ctrl + and Ctrl - zoom one step instead of two.

### Development

- No more CI on GitHub. Beryl is built and released on Windows from this machine, so the same
  checks run here instead: pnpm ci:local before pushing, and pnpm ci:release before a release
  (engine speed budgets, cargo deny, every browser test and the eval harness check).

## 0.3.2 (2026-12-21)

Agents work without putting Beryl in front of you, Full access finally means no questions, the
problems agents reported are fixed, and picking a layer in Layers takes you to it.

### Agents

- An agent's question never brings Beryl's window forward. With Beryl open, the question shows in
  its window and the taskbar button flashes; running in the background, Beryl asks nobody and
  tells the agent at once, so it asks you in its own chat instead of waiting 50 seconds.
- Several agents connecting at once, or one connecting while Beryl starts, no longer opens the
  window.
- Settings, Agents, Permissions: Ask first or Full access, for every agent. Ask first asks before
  every step outside the canvas; Full access asks nothing, including deleting, replacing, changing
  a linked repo's code and running its dev server. It replaces the Library's install switch,
  which only covered library installs.
- A dock chat in Full access now skips Beryl's own questions too, not only the agent's.
- Every question offers Always allow, which switches to Full access and answers every waiting
  question.

### Fixes from agents' reports

- create_frame with html works again. Since 0.3.0 it refused every call and left an empty frame.
  If html fails now, the frame is kept and the error names its id, so the agent fixes it in place.
- Styles written in camelCase (justifyContent, columnGap) are accepted, and so are
  outline-offset, pointer-events, will-change, scroll-snap and the other properties agents use.
- A status dot inside a line of text stays a layer instead of vanishing.
- ARIA attributes (aria-selected, aria-controls and the rest), tabindex, lang and dir are kept,
  in html and in set_attributes.
- The slop lint no longer counts arrows or the copyright, registered and trademark signs as emoji.
- Five tool schemas that strict Gemini clients could refuse (a type given as a list, or no type
  at all) now use plain types, and a test holds every schema to what Gemini accepts. To clear a
  slot, a taste or a project's folder, pass an empty string; null still works.
- file_project finds a project by name, as open_canvas does.
- An agent's chat keeps its place when Beryl restarts: its project, page, pick_skills and the
  skills it read, so it never starts over.
- open_canvas finds a closed project by name among recent ones, and errors say how to reach the
  tools they name.
- write_html and apply_ops reply with what they made, as lines of tag, name, id and text.
- New: set_attributes_matching; replace_html on a frame replaces its contents; new_project takes
  the first page's name; rename_page takes a page's name.
- search_assets lists the project's own images with their beryl-asset: URLs.
- get_screenshot takes a region of a frame, so small text on a tall frame can be read.
- Small calls (set_status, list_pages and the like) no longer carry the design brief, pick_skills
  no longer offers web-font imports that frames cannot load, and upload_font says which project
  the font went into.

### Design quality

- New lint rule, card soup: a card inside a card, or most of a frame's text boxed in cards across
  three or more groups. One grid of product cards is not flagged.
- New kit, Borderless editorial: a hero, features, a quote, pricing and a footer in light and dark,
  set apart by space, hairlines and a serif face instead of cards. The card soup hint and the
  design guide point to it (search_assets("borderless editorial")).

### Canvas

- Picking a layer in Layers takes you to it at once: a layer in another frame always, and in the
  same frame when it is out of view. The zoom stays, unless the layer needs less to fit. This
  also works for a frame you have not looked at since it last changed, such as one an agent
  just built off screen: the view shows the frame at once, then settles on the layer as soon as
  the frame has laid it out. Before, such a pick could do nothing, and the first pick after launch
  could stop at the frame.

### Development

- Dev builds (pnpm tauri dev) run close to the installed app. Our crates build lightly optimised
  and dependencies fully, so reading a busy page for a tab switch takes about 35 ms instead of
  130 ms, and building one about 150 ms instead of 600 ms. The first dev build after updating
  rebuilds the dependencies once; release builds are unchanged.
- CI is steadier. Two Rust tests that shared a temporary folder no longer delete it under each
  other, a test no longer depends on the icon sets installed on the machine, and the dock slide
  test no longer loses a race on a busy runner; on CI a failed browser test is retried twice.
  pnpm ci:local and pnpm ci:release run the same checks as GitHub, before anything is pushed.

## 0.3.1 (2026-12-20)

A compatibility fix for Gemini-backed agents, including Antigravity through GOAT, when Beryl's
MCP server is connected.

### Fixed

- **Every MCP array parameter now declares its item schema.** The `set_component_props` tool
  published `props`, `states` and `variants` as bare `{"type": "array"}` JSON Schemas without
  `items`, and `add_variant` did the same for `when` and `deltas`. Gemini's
  `GenerateContentRequest` rejects function declarations like that with
  `HTTP 400 INVALID_ARGUMENT (... items: missing field)`, so every Antigravity turn failed while
  Beryl's MCP server was attached. The parameters now carry proper `items` schemas and
  descriptions:
  - `set_component_props`: `props` (array of prop objects), `variants` (array of variant
    objects) and `states` (array of state objects).
  - `add_variant`: `when` (array of `[prop, value]` string pairs) and `deltas` (array of delta
    objects).
- **MCP Registry metadata.** `server.json`'s description is back within the MCP Registry's
  100-character limit.

### Added

- **Schema regression test.** `mcp::tools::registry_tests::every_array_schema_declares_items`
  walks every tool schema in the registry and fails if any array schema omits `items`, so a new
  tool cannot reintroduce the Gemini rejection.

### Compatibility

- Tool names, inputs and behaviour are unchanged; only the JSON Schema metadata sent to MCP
  clients is corrected. The installers, `beryl.mcpb` bundle, CLI and desktop app all include the
  fix. Update Beryl and restart it so connected agents pick up the corrected tool list.

## 0.3.0 (2026-12-19)

Agents design in the open, faster and from anywhere; components become code; and Home is calmer
in a deeper dark.

### Agents at work, where you can see them

- A frame an agent is building carries a light in its colour while it writes; its changes
  crossfade in, and a frame it makes arrives softly.
- Its pill sits under that frame: a spinner, its name, what it is doing, a stop button and a
  check when it is done. Its pointer glides to each layer it touches, and frames name the agent
  that made them.
- The Activity panel opens on the agents at work, one row each; a click goes to where it works.
- "What should change?" under the selection asks an agent right there. Alt-click layers to point
  at them; Esc twice stops every agent in the window.
- A comment an agent is working on has a light turning round its pin.

### Comments and marks

- Draw on a comment's area: boxes, loops, arrows, text and pen, in hand-drawn strokes. Agents
  read the marks in words and get the area with the marks painted in.
- Comments, marks and pictures reach the built-in agents whole, over ACP and Direct; a quieter
  composer with Save and Send to agent.

### Components

- Components sync to real code: props, slots and variants under one set of names, and a file
  you wrote by hand is never overwritten.
- On the canvas, a component is a quiet tag, slot labels and a plain code card.

### Speed

- Screenshots take about 0.1 s instead of 1.5 s, and up to three render in parallel: with six
  agents, screenshots are about 5x faster and writes with a look about 7x.

### Any agent, with or without MCP

- `beryl tools`, `beryl call` (any tool, arguments from a file), `beryl render` (a frame to a
  PNG), `beryl man` and `beryl tokens`.
- The Claude Code plugin (skill and MCP server) is its own 9 KB folder.
- Agents make pictures with their own image tools; Beryl shows the prompt while it works, then
  places the image.

### For agents

- `find_nodes` at a point lists the layers under it; frame names work wherever an id goes;
  `get_node_info` says which layers it did not find.
- A reply names arguments a tool does not take, and the one meant (`width` is taken as `w`).
- `find_tools` is shorter; `search_icons` takes exact names; `pick_skills` matches products by
  whole words.
- `get_html` shortens inline images to stubs, and writing a stub back keeps the picture.
- Imports keep an element's own white-space, `object-position`, inline SVG's `xmlns` and the
  colour on styled `<b>` and `<i>`. `inspect_frame` no longer flags deliberate ellipses, cropped
  decoration or light text on glass.
- Screenshot text is smoothed in greyscale, so black text no longer turns blue.
- The MCP server, `beryl --version` and agent handshakes report the release version.

### Home

- Dark mode is near-black, with a faint cool light over Home.
- A sidebar with All, Recent, Pinned, Archive and your folders. New project (Ctrl+N) and search
  lead it, its highlight slides between rows, and Ctrl+B (or its button) folds it to a rail of
  icons. Archive puts a project away without deleting it.
- Folders are frosted glass. The title bar's search steps aside on Home, where the sidebar has
  its own.

### Fixes

- Two quick clicks on a layer's arrow (open, then close) no longer start a rename.
- A write whose end never came stops lighting its frame after 90 s; no "0 working".
- The component code card no longer opens under the inspector.

## 0.2.3 (2026-12-15)

Agents work with Beryl without putting it in front of you, and connections keep working across
updates.

### Agents

- When Beryl is closed, an agent's connection now opens it in the background, with no window.
  Opening Beryl from the Start menu shows that same copy; a question for you still brings it
  forward.
- Opened in the background, Beryl uses little memory: about 30 MB within a minute.
- Fixed: `beryl mcp` returned nothing to some MCP clients. The installer used to add a `beryl.cmd`
  wrapper, and through it the connection was lost. It now adds Beryl's folder to your PATH, so
  `beryl` is Beryl itself, and removes the wrapper. Apps that were open during the install find
  it after a restart; the full path, `%LOCALAPPDATA%\Beryl\beryl.exe`, always works.

### Connect AI

- No more disconnecting and connecting again. An app whose settings point at Beryl counts as
  connected, including apps set up by hand or in another harness, and after a reinstall.
- At each start Beryl brings its entry in each app's settings up to date, so an update never
  needs a reconnect.

### Updates

- The repository is public, so Beryl can download its updates without a GitHub sign-in.

### Development

- Continuous integration runs the essential checks on every push, in one Windows job; the slower
  checks (speed budgets, dependency licences, browser tests, evals) run before a release.

## 0.2.2 (2026-12-14)

Beryl always opens from the Start menu, any agent connects with no setup, and agents read the
right skills, fonts and colours before they design.

### Launch

- Fixed: after an agent had used Beryl, opening it from the Start menu sometimes did nothing
  until Beryl was ended in Task Manager. Closing Beryl's window left it running in the
  background whenever the hidden window agents use for screenshots was open, and every new launch
  went to that windowless copy. Closing the window now quits Beryl.

### Memory

- After 30 seconds in the background, or when minimised, Beryl hands back most of the memory its
  window holds; it returns to normal as soon as you switch back. On a test copy this took Beryl
  from 275 MB to 39 MB. Agents keep working while it is in the background.
- The hidden screenshot window closes 20 seconds after its last use, instead of 90.

### Agents

- Any app connects with `beryl mcp`. Nothing needs setting up in Beryl first; Beryl names the app
  from its own connection. `--client <name>` still works, and apps set up in Connect AI keep their
  own key.
- Agents get a design brief with their first call: the bar to meet (as good as Linear's website
  or Apple Notes: simple purpose, architecture, design and implementation, with no taglines or
  helper text), and how to choose a direction, type, colour and layout.
- Before its first design, an agent must read the core skills and ask Beryl for a kit for its
  task. The kit holds the skills for the kind of work (a website, a desktop app, a mobile app, a
  dashboard), the font pairings that fit, a style, palette and type from the design database, and
  matching backgrounds, materials and patterns. An agent that tries to design first is told
  exactly what to read.
- The frame check finds buttons whose label is off-centre, and buttons stretched far wider than
  their label.

### Settings

- Settings > Library > Core skills: the skills every agent reads before it designs. Impeccable,
  Taste and UI UX Pro Max to start with; remove any, or add any bundled skill or one from your
  library. A skill you uninstall is skipped, never blocking an agent.

### Documentation

- The README, the setup guide, the agent skill and `llms.txt` describe connecting with
  `beryl mcp` and the core skills.

## 0.2.1 (2026-12-14)

Beryl opens every time, agents find it and stay connected, and their work lands where you can
see it.

### Launch

- Only one Beryl runs at a time. Opening it again, from the Start menu or anywhere else, brings
  the open window forward instead of starting a second copy that fought the first over the
  connection agents use.
- The window always appears. If the interface does not report ready within 3 seconds, Beryl
  shows the window anyway instead of running with none. A normal launch takes about half a
  second.

### Agents (MCP)

- When Beryl is closed, an agent's connection opens it and carries on. Beryl no longer closes
  when the agent's command ends, and the connection survives Beryl restarting.
- The installer adds a `beryl` command, so agents in any terminal can find Beryl.
- One call now writes a frame and returns its screenshot and its layout problems, instead of
  three calls. Edits can do the same (`look: true`).
- Iterations stay together on the canvas: new frames go in rows of four, 80 px apart; copies go
  beside their original; a frame asked for far away or on top of another is put beside the rest.
- Separate work goes in its own project, and a new page opens on screen, so agent work is never
  hidden in a project you were not looking at. Projects can be renamed.
- New `list_fonts` tool: the 18 bundled families, your library and project fonts, and pairings.
- Materials and shaders can be set in the HTML itself (`data-b-material`), and survive copying a
  frame through HTML. SVG images (`data:image/svg+xml`) now load.
- The frame check also finds broken images, a heading's last word alone on its line, empty bands
  and generated-UI tells; lint sums its minor findings per rule.
- When an agent asks you something, Beryl comes to the front. An unanswered question goes away
  after 50 seconds and the agent is told why.

### Projects and pages

- Pages can be deleted from the Pages panel, after a confirm. A project keeps at least one page.
- Deleting a project moves its folder to the Recycle Bin and no longer writes a backup first.
  Its automatic daily copies go with it; backups you saved with Back up now stay.

## 0.2.0 (2026-12-13)

A smoother start, and Beryl now tells you when a new version is out.

### Launch

- Beryl no longer flashes a white window when it opens. The window starts in the colour of your
  theme (dark or light) instead of the WebView's default white; in Glass it stays clear for the
  backdrop.
- The window appears once, when the app is complete: your settings are applied, your open tabs
  are restored and the frames on screen have drawn. Before, it opened empty and then filled in
  over almost a second: a white window, an empty shell, an empty project, then the frames.
- Panels and lists no longer slide or fade in while Beryl opens. Animations start once the
  window has settled.
- If a project is slow to load, the window still opens after a few seconds rather than waiting.

### Updates

- When a new release is out, a card appears in the bottom-right corner a few seconds after Beryl
  opens. It names the new version and the version you are on, and offers Update now and Later.
- Update now downloads the signed installer, closes Beryl, installs the update and opens Beryl
  again.
- Dismissing the card hides it for that version. It comes back only when a newer release is
  published.
- The card uses your appearance: Solid or Glass, light or dark, and your accent colour.
- If the check fails, for example when you are offline, nothing is shown. Settings > About >
  Check for updates still works at any time.

### Installer

- Windows now lists Beryl's publisher as "Beryl" under Installed apps, instead of "beryl".

### Documentation

- The README no longer has a "What is new" section; the changelog is linked from the download
  section, and the main parts are separated more clearly.
- The setup guide describes the update card.

## 0.1.0 (2026-12-13)

The first release of Beryl: a local-first design canvas for Windows where you and your coding
agents design together, on real HTML and CSS. Setup is in the [setup guide](docs/SETUP.md).

### Canvas and editing

- Frames are sandboxed HTML documents. What you draw is real HTML and CSS, so it ships as it is.
- Pan and zoom from 2% to 6400%, smooth with 5,000 layers, and with trackpad pinch and scroll.
- Select, move, resize, marquee and nested selection (Enter and Shift+Enter), with snapping,
  smart guides, rulers and Alt to measure.
- Inline rich text editing, the pen tool with SVG path editing, and boolean operations.
- Flex and grid controls, with gap and padding handles on the canvas, and constraints.
- Gradients, filters and blend modes.
- Breakpoints, and "show at every screen" across Phone, Tablet and Desktop widths.
- Prototyping links, simple animation, built-in and project motions, and frame approval.
- States of a screen, and dials: sliders, colours and toggles bound to a frame's values, saved
  as one undoable step.
- Mermaid diagrams become editable layers.
- Copy, cut and paste of layers and frames, including HTML pasted from other apps.
- A per-page canvas colour with a dot grid that reads on light and dark canvases.
- A landscape minimap that eases as you move. Press it to go there, drag to move, use the wheel
  to zoom, or double-click to fit. The view is drawn as a window over the dimmed page.
- Zoom to fit (F) and zoom to selection (Shift F). Both are also in the zoom menu, and Shift 1
  and Shift 2 work on any keyboard layout.
- A full-screen canvas mode, and tools at the bottom or on the side.

### Projects

- Projects are folders on your disk (`<name>.beryl`), saved automatically, with version history
  and restore.
- A home screen with recent projects, project folders, search, Open and New project.
- Tabs across projects that open, close and reorder by dragging, with Ctrl+1 to Ctrl+9.
- A project switcher (Ctrl+P) and a command palette (Ctrl+K) that also finds settings.
- Project backups: automatic (Never, Daily or Weekly) or from a project's menu. Deleting a
  project always backs it up first, and Saved backups brings it back.
- Project folder names are safe on every Windows setup, including reserved names such as CON or
  NUL.

### Agents in Beryl

- The agent dock (Ctrl+J) runs Claude Code, Codex, OpenCode, Pi, Grok Build and Antigravity
  under your own sign-in, over ACP or their command lines.
- Each chat gets its own private connection to the canvas, which ends with the chat. No setup is
  needed.
- Several agents can work at once, up to 8. Each has a colour, a cursor and outlines on the
  layers it has claimed, and agents in background tabs keep working.
- Threads, `@layer` mentions, images, files and URLs, `/` commands (`/critique`, `/variants 3`),
  queued follow-ups, and pickers for agent, model, effort and access.
- Four access modes (Supervised, Auto-accept edits, Auto, Full access), with permission cards:
  Allow once, Always for this chat, or Deny.
- Streamed replies, collapsible thoughts, tool calls that select the layers they touched, and
  plans.
- Turn cards with Undo turn and Restore to here. Ctrl+Z also undoes agent work, newest first.
- Roles (Designer, Critic, Systems, Copy, Layout), variants in several directions, an activity
  feed and a task board.
- A detected-agents list with sign-in state, and Sign in opens a terminal for the agent.
- Agents that stay running between messages, so replies start faster.
- Bundled design skills that agents choose for themselves: Impeccable, taste-skill, UI UX Pro
  Max, frontend-design and Logo Design.

### Design system

- Tokens with light and dark values, an OKLCH colour picker with Add as token, and theme copy
  between projects.
- The token list groups tokens into foldable sections. Colours show as a palette of swatches,
  with a read-out of name and value, and names drop the prefix their group shares.
- Text styles, with family, size, weight, line height and tracking.
- Components with variants, properties, slots and states, working controls (Try it live), and
  cross-project libraries with update diffs.
- A project brief, decisions, style guides, pinned references and a rule distiller that agents
  read.
- Taste boards measure palette, type and rhythm from pictures, websites, frames and video
  stills. They turn into token sets and rules, and agents can apply them and check against them.
- A design library: agents install kits and assets you paste in.

### Materials and shaders

- Frosted glass, liquid glass (with displacement, dispersion, rim and frost), tints and grain as
  layer materials, with presets kept as tokens.
- Nine shader presets and custom GLSL layers. They play on the canvas and on shared pages, with
  still fallbacks for export.
- An automatic contrast layer, so text stays readable on materials.

### Review

- Comments and annotations pinned to layers, points or regions, which stay attached as layers
  change. Draw with pen, arrow, box, marker or callout.
- `@agent` in a comment, or Ctrl+Enter, starts a turn scoped to that comment, with a checkpoint
  for each comment.
- A before-and-after slider for every change.
- Lint for contrast, touch targets, type scale and generic "AI-made" patterns, with fixes.

### Linked repo

- Link a repo to read its components (React, Vue, Svelte) and tokens (CSS, `@theme`, token JSON,
  Tailwind config), and bring those tokens in.
- Copy as code: HTML, JSX, or JSX with Tailwind v4.
- Start the repo's dev server with your consent, and preview the running app at device widths,
  with console errors and sideways overflow reported.
- Pull a section of the running app onto the canvas as editable layers.
- Push changes to code with your consent. Each write can be undone, and files changed since are
  kept. `.git` is never read or written.

### Import and export

- Import Figma `.fig` files and Figma clipboard pastes, with an honest per-layer report (exact,
  approximated, rasterized or failed) and swaps for missing fonts. Also `.pen` and `.sketch`.
- Import web pages (it asks first), HTML pastes, images and SVG. Images can be vectorized.
- Export PNG, JPG, WebP and AVIF at 1x to 3x or a custom size, SVG, PDF (vector, or one
  combined file), `.fig` that opens in Figma, PPTX, Storybook stories, semantic HTML, JSX and
  Tailwind.
- Copy for Figma.
- Share a page or a whole project as one HTML file that opens offline, with states and prototype
  links.

### Working together

- LAN rooms found over mDNS, and WebRTC rooms through a self-hostable relay.
- End-to-end encryption (XChaCha20-Poly1305), with invite links that keep the key in the link
  fragment.
- Presence, follow mode, a shared task board and comments.

### Connecting other apps (MCP)

- A built-in MCP server on `127.0.0.1`, with 80+ tools. The core 25 are offered by default, and
  the rest are found on request.
- Settings > Connect AI sets up Claude Code, Codex, OpenCode, Antigravity and Cursor in one
  click, with a backup of each file it changes, and gives the command for Pi and Grok Build.
- Each app gets its own key. Disconnect revokes the key, and a live dot shows which app is
  working.
- A stdio bridge (`beryl mcp --client <name>`) for apps that only run stdio servers.
- Offline icons and logos (9,500+ icons from Lucide, Tabler and Phosphor, and 3,400+ logos from Simple Icons). Online Iconify,
  svgl, Openverse and Wikimedia search can be turned off and needs no keys.
- `llms.txt`, an agent skill, and an MCP Registry manifest.

### Command line

- `beryl tree | find | query | lint | export` on project folders, without the app.
- `--app` runs a command in the open app instead, and `--json` prints JSON.

### Appearance

- Solid or Glass (Mica and Acrylic), light, dark or system, five accent presets or a custom
  OKLCH accent kept at readable contrast, and Neutral, Cool or Warm chrome.
- A custom title bar with real tabs, panels you can resize and collapse (Ctrl+\), and
  Hugeicons throughout.
- Checked at 100%, 125%, 150% and 200% display scaling.
- A three-step welcome on first run: look, agents and connected apps.

### Updates

- Signed updates from GitHub Releases. A card in the corner announces a new release once; Update
  now downloads, installs and restarts Beryl, and dismissing it waits for the next release. Settings
  > About > Check for updates works any time.

### Privacy

- No account, no API keys and no telemetry. Agents use your own sign-in, and Beryl never sees
  their credentials.
