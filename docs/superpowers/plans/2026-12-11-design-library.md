# Design Library Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Agents install whatever design material the user pastes (skills, font repos, icon sets, component and effect libraries, tokens, anything design-related, or a post full of links) into one app-wide library that every project and every agent can use from then on.

**Architecture:**
- A new Rust module `src-tauri/src/library/` owns these parts:
  - the store (`%APPDATA%\app.beryl.desktop\library\` with `library.json`);
  - fetching sources (https, GitHub as a codeload zip, read into memory);
  - classifying what a source holds;
  - one installer per kind.
- The existing modules then read the library alongside their bundled data:
  - `guide`, `skills` (pick_skills), `icons`, `kits`, the font picker and tastes.
- `capture_component` extends the hidden preview window's `pull.js`. In "component" mode it keeps `@keyframes`, `::before`/`::after` and hover rules, so a React library's live demo becomes a faithful static pattern.
- Six MCP tools expose all of this. Settings gains a Library page.

**Tech Stack:** Rust (Tauri 2, ureq, zip, serde, beryl_core::sanitize), the preview window (WebView2) with pull.js, React 19 + zustand + Tailwind v4, Vitest and Playwright.

**Spec:** `docs/superpowers/specs/2026-12-11-design-library-design.md` (D-200).

## Global Constraints

- **Storage:**
  - Library root: `app.path().app_config_dir()/library` (on Windows, `%APPDATA%\app.beryl.desktop\library`).
  - The manifest is `library.json`. Write it to a temporary file, then rename it into place.
- **Sources:**
  - Only `https://` sources are allowed. GitHub `owner/repo[/tree/<ref>/<path>]` is fetched from `https://codeload.github.com/<owner>/<repo>/zip/<ref or HEAD>`.
  - Nothing from a source is ever executed.
- **Caps:**
  - 50 MB per download and 5,000 files per repo.
  - 2 MB per skill text, 10 MB per font file and 1 MB per pattern.
- **Licences:**
  - A font must pass `assets::check_font_license`. A font with no licence found is refused.
  - Every other item records the licence that was found, or `"unknown"`.
- **Consent:** one `mcp.ask` per install, update and removal, unless the setting `library_without_asking` is on (default off).
- **Patterns:** `beryl_core::sanitize::parse(html).dropped` must be empty.
- **Library topics:** named `lib/<slug>` and `lib/<slug>/<file>`.
- **Labelling:** served skill and reference text starts with the third-party line from the spec.
- **Tool descriptions:**
  - Each stays under 400 characters (`registry_tests`).
  - The new tools are not listed by default (group `library`). `canvas_guide("library")` and the server instructions point to them.
- **Code style:**
  - Edits in Python use `newline=''`. Never run `cargo fmt` on the whole crate.
  - Run Biome on the changed TS files. No native scrollbars.
- **Release gate:** no installers, releases or registry publishing.

## File structure

| File | Responsibility |
| --- | --- |
| `src-tauri/src/library/mod.rs` | Types (`Item`, `Kind`, `Manifest`), `root(app)`, load/save, `list`, `remove`, `find`; Tauri commands `library_list`, `library_remove`, `library_fonts` |
| `src-tauri/src/library/source.rs` | `Source` parsing (GitHub repo/tree/blob, raw URL), `extract_links(text)`, `fetch(source) -> Tree` (zip or single file), a 10-minute cache |
| `src-tauri/src/library/inspect.rs` | `inspect(tree) -> Findings`: skills, fonts, icons, styles, components (demo URLs), readme, `next` calls |
| `src-tauri/src/library/install.rs` | `install_skill`, `install_fonts`, `install_icons`, `install_kit`, `install_style`, `install_reference`; each returns an `Item` |
| `src-tauri/src/library/fontname.rs` | Reads the family, subfamily and weight from a TTF/OTF `name` and `OS/2` table; falls back to the file name for WOFF/WOFF2 |
| `src-tauri/src/capture.js` | pull.js in component mode: keyframes, pseudo elements, hover variants, demo-element picking |
| `src-tauri/src/devserver.rs` | `capture(app, url, selector, width, theme)`: runs capture.js and screenshots the source element and the result |
| `src-tauri/src/mcp/tools.rs` | The six tools, consent, and the library group |
| `src-tauri/src/mcp/guide.rs` | Topic `library`; `topic()` answers `lib/…`; an instructions line |
| `src-tauri/src/mcp/skills.rs` | `pick` and `index` include library skills and references |
| `src-tauri/src/mcp/icons.rs` | Sets = bundled + library |
| `src-tauri/src/mcp/kits.rs` | Kits and patterns = bundled + library |
| `src/panels/FontPicker.tsx`, `src/canvas/fonts.ts` | A "Library" group; choosing a font installs it into the project |
| `src/shell/LibrarySettings.tsx` | Settings → Library page |
| `src/shell/SettingsDialog.tsx`, `src/state/ui.ts` | The new section |
| `e2e/library.spec.ts`, `e2e/capture.spec.ts` | E2E for the page and the capture script |

---

### Task 1: The library store

**Files:**
- Create: `src-tauri/src/library/mod.rs`
- Modify: `src-tauri/src/lib.rs` (`mod library;`, register commands)

**Interfaces:**
- Produces:

```rust
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Type)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Skill, Font, Icons, Kit, Style, Reference }

#[derive(Serialize, Deserialize, Clone, Debug, Type)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,          // "<kind>:<slug>"
    pub kind: Kind,
    pub slug: String,
    pub name: String,
    pub summary: String,     // one line: what it is / when to use it
    pub source: String,      // URL, or "pasted"
    pub commit: Option<String>,
    pub license: String,
    pub files: Vec<String>,  // paths relative to the kind's folder
    pub triggers: Vec<String>,
    pub installed: f64,      // ms since epoch
    pub updated: f64,
    pub detail: serde_json::Value, // per kind: font families, icon count, pattern ids…
}
pub struct Library { pub root: PathBuf }
impl Library {
    pub fn at(root: PathBuf) -> Self;
    pub fn open(app: &AppHandle) -> Result<Self, String>; // app_config_dir/library
    pub fn items(&self) -> Vec<Item>;
    pub fn find(&self, id_or_slug: &str) -> Option<Item>;
    pub fn dir(&self, kind: Kind) -> PathBuf;              // root/<kind>s
    pub fn upsert(&self, item: Item) -> Result<Item, String>;
    pub fn remove(&self, id: &str) -> Result<Item, String>; // deletes its files too
}
pub fn slug(s: &str) -> String; // lowercase, a-z0-9 and '-', at most 48 chars
```

- [ ] **Step 1: Failing tests** (in `mod.rs`, using `tempfile::tempdir()`):
  - `upsert_then_items_round_trips`: upsert two items, reopen `Library::at`, and both come back in install order.
  - `upsert_replaces_by_id`: same id, new name; one item remains.
  - `remove_deletes_files`: write `skills/x/SKILL.md`, upsert an item whose files include `x/SKILL.md`, call `remove`; the dir is gone and `items()` is empty.
  - `remove_unknown_names_the_choices`: the error contains "list_library".
  - `slug_is_safe`: `slug("Bklit UI / Charts!")` gives `"bklit-ui-charts"`; `slug("../etc")` gives `"etc"`.
- [ ] **Step 2:** `cargo test -q --lib library::` → FAIL (module missing).
- [ ] **Step 3: Implement.**
  - The manifest is `{ "version": 1, "items": [...] }`.
  - `save` writes `library.json.tmp`, then renames it into place.
  - `remove` deletes each file under `dir(kind)` and then empty parent dirs. It never follows `..`: reject any path containing a `..` component.
  - Tauri commands:
    - `library_list() -> Vec<Item>`;
    - `library_remove(id) -> Item`;
    - `library_fonts() -> Vec<LibraryFont>`, with `LibraryFont { family, weight, style, file, license, data_url }` (data URL only for the picker preview, made lazily).
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit: "Library store (D-200)".

### Task 2: Sources: links in text, GitHub as a zip, the tree

**Files:**
- Create: `src-tauri/src/library/source.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    GitHub { owner: String, repo: String, reference: Option<String>, path: Option<String> },
    Url(String),                  // any other https URL (docs, demo, raw file, zip)
}
pub fn parse(raw: &str) -> Option<Source>;             // accepts "owner/repo", github.com URLs, https URLs, bare domains ("bklit.com")
pub fn extract_links(text: &str) -> Vec<Source>;       // every link in a post, deduped, in order
pub struct Tree { pub label: String, pub commit: Option<String>, pub files: BTreeMap<String, Vec<u8>> } // paths relative to the repo (or given path) root, '/' separated
pub fn fetch(src: &Source) -> Result<Tree, String>;    // GitHub → codeload zip; URL → zip if it is one, else a one-file tree; caps apply
pub fn tree_from_zip(bytes: &[u8], sub: Option<&str>) -> Result<Tree, String>; // strips the top folder GitHub adds
```

- [ ] **Step 1: Failing tests:**
  - `parse("bklit/bklit-ui")` gives a GitHub source with no ref.
  - `parse("https://github.com/ibelick/skills/tree/main/skills/extract-taste")` gives ref `main` and path `skills/extract-taste`.
  - `parse("https://github.com/x/y/blob/main/SKILL.md")` gives a GitHub source with the path.
  - `parse("http://tidydesign.co")` gives `Url("https://tidydesign.co")` (upgraded).
  - `parse("ftp://x")` gives None.
  - `extract_links` on the real tweet text from the spec ("1. http://tidydesign.co\n2. http://sesamaui.zihni.design …") returns 7 sources in order. On "the 10 UI libraries … 4. shadcn/ui\nhttp://ui.shadcn.com" it returns the URLs and does not treat `shadcn/ui` as a repo. Only `owner/repo` shapes on their own line, or after "github", count as repos.
  - `tree_from_zip`: build a zip in memory with `repo-main/README.md` and `repo-main/skills/a/SKILL.md`; the files are `README.md` and `skills/a/SKILL.md`. With `sub = Some("skills/a")` the only file is `SKILL.md`.
  - Caps: a zip declaring 5,001 entries gives an error naming the cap.
- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implement.**
  - Use `assets::http_agent()` (make it `pub(crate)`) and a new `assets::fetch_bytes_capped(url, max)`. The commit comes from the zip comment (GitHub writes the SHA there) when present.
  - The cache is a `Mutex<HashMap<String, (Instant, Arc<Tree>)>>`, 10 minutes, at most 4 entries.
  - Skip `node_modules/`, `.git/`, and binaries over 10 MB.
- [ ] **Step 4:** PASS. **Step 5:** Commit.

### Task 3: Inspect: what a source holds

**Files:**
- Create: `src-tauri/src/library/inspect.rs`, `src-tauri/src/library/fontname.rs`

**Interfaces:**
- Consumes: `Tree` (Task 2).
- Produces:

```rust
#[derive(Serialize)] #[serde(rename_all = "camelCase")]
pub struct Findings {
    pub source: String, pub commit: Option<String>, pub license: Option<LicenseFound>,
    pub skills: Vec<SkillFound>,       // { path, name, description }
    pub fonts: Vec<FamilyFound>,       // { family, faces: [{ path, weight, style, format }], license }
    pub icons: Vec<IconsFound>,        // { folder, count, sample: [names] }
    pub styles: Vec<String>,           // token / theme files
    pub components: Vec<ComponentFound>, // { name, demo: Option<url>, source_path: Option<String> }
    pub readme: String,                // first ~1,500 chars, markdown
    pub kinds: Vec<&'static str>,      // best first, with evidence in `why`
    pub why: Vec<String>,
    pub next: Vec<String>,             // exact calls, e.g. install_to_library({kind:"skill", source:"…", paths:["skills/a"]})
}
pub fn inspect(tree: &Tree, page_html: Option<&str>) -> Findings;
pub struct LicenseFound { pub spdx: String, pub path: String } // "OFL-1.1", "MIT", "Apache-2.0", "CC0-1.0", "ISC", "BSD-3-Clause", "unknown"
pub fn detect_license(text: &str) -> Option<String>;
pub fn face(bytes: &[u8], path: &str) -> Option<FaceFound>;     // fontname.rs
```

- **Rules:**
  - **Skills:** every `SKILL.md` (case-insensitive), with frontmatter `name` and `description`. A tree whose root holds markdown with a frontmatter `name:` counts too.
  - **Fonts:**
    - Collect `.woff2`, `.woff`, `.ttf` and `.otf` files. Group them by family.
    - Prefer `fonts/webfonts` or `woff2` folders. When `variable/` exists, keep only the variable faces.
    - The licence comes from `OFL.txt`, `LICENSE*` or `FONTLOG*`.
  - **Icons:** a folder holding 20 or more `.svg` files and no other kind of file (besides json and md).
  - **Styles:** `tokens*.json`, `*.tokens.json`, `tailwind.config.*`, `theme.css`, or a CSS file with 8+ `--` custom properties at `:root`.
  - **Components:** for `.tsx` files under `components/`, `registry/`, `src/components`, or `packages/*/src`, the name comes from the file. Demo URLs come from the README and from `page_html` links whose path contains `/docs/components/`, `/components/` or `/r/`.
  - **`next`:** one line per finding. Components point to `capture_component(demo)`.
- [ ] **Step 1: Failing tests** with in-memory trees:
  - A skills collection (two SKILL.md files) gives 2 skills.
  - A font repo gives one family:
    - Fixture: `fonts/ttf/Inter-Regular.ttf` and `Inter-Bold.ttf`, as minimal TTF bytes built in the test from a hand-written `name` table and `OS/2` weight class, plus `OFL.txt`.
    - Result: one family "Inter" with weights 400 and 700, licence OFL-1.1.
  - 25 SVGs in `icons/` give an icon set of 25.
  - `tokens.json` gives a style.
  - `detect_license` recognises the MIT, OFL and Apache headers, and returns None for "All rights reserved".
  - `next` for the skill case contains `install_to_library({kind:"skill"`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS. **Step 5:** Commit.

### Task 4: Installers

**Files:**
- Create: `src-tauri/src/library/install.rs`

**Interfaces:**
- Consumes: `Library`, `Tree`, `Findings`.
- Produces:

```rust
pub struct Req { pub kind: Kind, pub name: Option<String>, pub source: String, pub commit: Option<String>,
                 pub paths: Vec<String>, pub text: Option<String>, pub triggers: Vec<String>,
                 pub license: Option<String>, pub summary: Option<String>, pub patterns: Vec<PatternIn> }
pub struct PatternIn { pub name: String, pub html: String, pub dark_html: Option<String>, pub width: f64, pub height: f64, pub tags: Vec<String>, pub source: Option<String> }
pub fn install(lib: &Library, tree: Option<&Tree>, req: Req) -> Result<Vec<Item>, String>; // a collection may yield several skills
```

Per kind:
- **Skill:**
  - Copy the SKILL.md and every `.md` under the same folder (references, rules) to `skills/<slug>/`, keeping relative paths. Scripts are not copied. Pasted `text` becomes `SKILL.md`.
  - Triggers are the agent's `triggers` plus the 2–4-word phrases in the description that follow "Use when" or "e.g.", lowercased, at most 24.
  - The summary is the description's first sentence.
- **Font:**
  - Each family becomes one item, `font:<family-slug>`. Faces go to `fonts/<slug>/<file>`.
  - `detail = { families: [{ family, faces: [{ file, weight, style }] }] }`.
  - The licence must pass `check_font_license`; if not, return its refusal text as the error.
- **Icons:**
  - Each SVG goes through `beryl_core::sanitize::parse` (drop scripts, handlers and external hrefs). Keep the inner body and the viewBox. The `currentColor` stroke and fill attributes on the root are kept as the set's `attrs`.
  - Write `icons/<slug>.json.z` in the bundled `Set` format: `{id, name, license, url, viewBox, attrs, icons: [[name, tags, body]]}`.
- **Kit:**
  - Every `PatternIn` must pass the zero-drop gate (the error names the pattern and what was dropped) and be at most 1 MB.
  - Write `kits/<slug>/kit.json` (`DesignKit` fields plus pattern metas) and `kits/<slug>/<pattern-slug>.light.html` / `.dark.html`.
- **Style:**
  - Map W3C/Style-Dictionary JSON (`$value`/`value`, colour, dimension, fontFamily) or CSS `--vars` into a `beryl_core::taste::Taste`: values by role, using the key names; `ground`, `ink` and `accent` are guessed by lightness and chroma.
  - Rules: "Use these tokens as `var(--<slug>-<role>)`".
  - `validate`, then write `styles/<slug>.json`.
- **Reference:** write `references/<slug>.md` from `text` (required): the agent's summary followed by the readme excerpt.

- [ ] **Step 1: Failing tests** (tempdir library, in-memory trees from Task 3's fixtures):
  - A skill install writes `skills/extract-taste/SKILL.md` and its `references/*.md`, but not `scripts/x.mjs`.
  - A pasted skill text with frontmatter is installed under its `name:`.
  - A font install with "All rights reserved" is refused with an OFL alternative in the error.
  - An icon install strips an `onload` attribute, and the set file loads with the same `Set` type `icons.rs` uses.
  - A kit with a `<script>` in one pattern fails, naming that pattern.
  - A kit with `@keyframes` passes.
  - A style from `tokens.json` with `color.bg #0b0b0c`, `color.text #f5f5f5`, `color.brand #ff5a1f` gives ground `#0b0b0c`, ink `#f5f5f5`, accent `#ff5a1f`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS. **Step 5:** Commit.

### Task 5: The library reaches guides, pick_skills, icons, kits and tastes

**Files:**
- Modify: `src-tauri/src/mcp/guide.rs`, `src-tauri/src/mcp/skills.rs`, `src-tauri/src/mcp/icons.rs`, `src-tauri/src/mcp/kits.rs`, and `apply_taste` / `list_tastes` in `tools.rs`.

**Interfaces:**
- `guide::topic_owned(name: Option<&str>, lib: Option<&Library>) -> Result<String, String>`:
  - bundled topics as today;
  - `lib/<slug>` gives the third-party line, then the SKILL.md or reference, then a list of its files as `lib/<slug>/<file>` topics, then its licence line;
  - unknown `lib/…` errors list the library's topics.
- `skills::pick_with(task, limit, extra: &[LibSkill])` and `skills::index_with(extra)`, where `LibSkill { topic: String, name: String, when: String, triggers: Vec<String> }`. Library entries score the same way as bundled ones. The index gets a "Your library" block when the library isn't empty.
- `icons::search_icons_with(query, set, limit, size, stroke, extra: &[Set])`. `Set` becomes `pub(crate)`, along with `load_set(bytes) -> Result<Set, String>`.
- `kits::list_kits_json_with(category, extra)` and `kits::get_pattern_with(query, theme, extra)`. Library kits are read from `kit.json`.
- `list_tastes` shows library styles with `"library": true`. `apply_taste` with a library style's id copies it into the project first.

- [ ] **Step 1: Failing tests:**
  - A library with a skill `lib/acme-motion` (triggers "spring physics"):
    - `pick_with("tune the spring physics of the sheet")` includes `lib/acme-motion`;
    - `index_with` contains "Your library";
    - `topic_owned(Some("lib/acme-motion"))` starts with "Installed from".
  - A library icon set "acme" is found by `search_icons_with("arrow", Some("acme"))`.
  - A library kit pattern is returned by `get_pattern_with("acme/card")`.
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implement. Wire the tool handlers in `tools.rs` to pass `Library::open(&ctx.app).ok()`.
- [ ] **Step 4:** PASS. **Step 5:** Commit.

### Task 6: capture_component

**Files:**
- Create: `src-tauri/src/capture.js`
- Modify: `src-tauri/src/devserver.rs` (`pub async fn capture(...)`)
- Test: `e2e/capture.spec.ts` (runs capture.js on fixture pages in Chromium, like `lint-slop.spec.ts`)

**Behaviour of capture.js** (`CAPTURE_ARGS = { selector, theme }`):
1. If the page has a theme switch (`html.dark` class or `[data-theme]`), set the requested theme. Wait for `document.fonts.ready` and two rAFs.
2. Pick the element:
   - the selector if given;
   - otherwise the largest element in the main content that holds an `svg`, `canvas` or a component root, and whose box is 120–1600 px wide. Preference order: `[data-preview]`, `[class*=preview]`, `[class*=demo]`, `figure`, then the largest `div` with a bordered or rounded box.
3. Serialise it:
   - Reuse pull.js's computed-style serialiser (factor the shared part into `pull.js` functions; `capture.js` is pull.js plus the extras below).
   - Classes are kept as `data-c` hashes. Rules are deduplicated into one `<style>` block of `.c<n>{…}` classes, instead of inline styles on every element.
   - **Keyframes:** for every element whose computed `animation-name` isn't `none`, copy the matching `CSSKeyframesRule.cssText` from `document.styleSheets` (cross-origin sheets are skipped with a note). Keep `animation` longhands on the element.
   - **Pseudo elements:** for `::before` and `::after` whose `content` isn't `none`/`normal`, insert a real `<span data-pseudo="before">` as the first or last child, with that computed style and content text.
   - **Hover:** for each style rule whose selector contains `:hover` or `:focus-visible` and matches the element once the pseudo-class is stripped, emit `.c<n>.is-hover{…}` / `.is-focus`. The pattern then shows these with `add_state`.
   - **SVG:** inline as is. Computed `fill`/`stroke` that come from CSS variables are written out as values, and the variable names are kept as `var(--x, value)` when the variable is defined on `:root`.
   - **Images:** inlined as data URLs (the existing pull path).
   - **Not kept:** `canvas`, `video`, `iframe`, WebGL. Their presence fills `notes` with "draws on a <canvas>: …".
4. Return `{ html, width, height, notes, keyframes: n, pseudo: n, hover: n, theme }`.

`devserver::capture`:
- Open the URL at `width` (default 1280).
- Screenshot the picked element's box (`render::platform::capture` plus a crop).
- Run capture.js, sanitise the result, render it in a scratch frame window and screenshot that.
- Compute the similarity: mean absolute difference over a 64×64 greyscale thumbnail, mapped to 0–100.
- Returns `Captured { html, dark_html, width, height, notes, similarity, original_png, result_png }`.
- Both themes are captured when the page has a dark switch.

- [ ] **Step 1: Failing e2e fixtures** (`page.setContent`):
  - (a) A button with `::before` content "→" and a `:hover` background rule: the output has a `data-pseudo` span and an `.is-hover` rule.
  - (b) A div animated by `@keyframes spin`: the output contains `@keyframes spin`.
  - (c) An inline SVG chart using `fill: var(--chart-1)` with `--chart-1` on `:root`: the output keeps `var(--chart-1, rgb(…))`.
  - (d) A `<canvas>`: the notes mention canvas.
- [ ] **Step 2:** FAIL. **Step 3:** Implement capture.js and `devserver::capture`. **Step 4:** PASS.
- [ ] **Step 5:** A Rust test that `sanitize::parse` of fixture (b)'s output drops nothing.
- [ ] **Step 6:** Commit.

### Task 7: MCP tools, consent, guide topic

**Files:**
- Modify: `src-tauri/src/mcp/tools.rs`, `src-tauri/src/mcp/guide.rs`, `src-tauri/src/lib.rs` (setting `library_without_asking` in `Settings`, default false)

**Tools** (group `library`, not listed by default):
- `inspect_source({url?, text?})`:
  - needs Online asset search on;
  - text gives `extract_links`, inspecting each (at most 12);
  - non-GitHub URLs are read as pages: `view_website`-style HTML for links and demo URLs, plus raw zip/file when the URL is one;
  - returns `{sources: [Findings | {source, error}]}`.
- `install_to_library({kind, source?, text?, name?, paths?, triggers?, license?, summary?, patterns?})`:
  - asks "Add to your Beryl library?" with the detail "<kind> · <name> · <source> · <licence> · N files" (unless the setting allows it);
  - returns the items, each with `use`: how to reach it.
- `capture_component({url, selector?, width?})`:
  - asks "Open this page to capture a component?" the first time per host per session;
  - returns `{draft: {html, darkHtml, width, height}, notes, similarity}` plus two images (`Out::Images`, or the existing multi-image output).
- `list_library({kind?})`, `remove_from_library({id})` (asks), `update_library_item({id})` (re-fetches, re-installs with the same paths; asks).
- After an install or removal, emit `library-changed` to the main window.
- **Guide topic `library`:**
  - the paste procedure, in 8 numbered steps;
  - "quality first": capture one demo at a time; look at both images; similarity under 80 means fix the draft (`write_html` on a scratch frame, compare again) or say why; never install a capture that has lost its motion without saying so;
  - what each kind becomes and how to use it;
  - licences.
- **Instructions:** "When the user pastes skills, fonts, design repos or links, install them into the library: canvas_guide('library')."
- [ ] **Step 1: Failing tests:**
  - `registry_tests` still passes (descriptions under 400, listed count unchanged);
  - `guide::has_topic("library")`;
  - the instructions contain "canvas_guide('library')".
- [ ] **Step 2:** Implement. **Step 3:** `cargo test -q --lib mcp::` passes. **Step 4:** Commit.

### Task 8: Fonts in the picker

**Files:**
- Modify: `src/canvas/fonts.ts`, `src/panels/FontPicker.tsx`, `src/agents/bridge.tsx` (refresh on `library-changed`)

- **The "Library" group** sits between project fonts and bundled fonts, and is loaded with `commands.libraryFonts()`. Previews use `@font-face` from `data_url`, loaded on first open.
- **Choosing a library font** calls a new Tauri command `library_font_to_project(project, family)`. It copies the faces through `assets::upload_font(dir, path, family, license, weight, style)` (local path), then applies the family as usual.
- **Agents get the same behaviour.** `write_html` and `apply_ops` styles that name a library family not yet in the project get it copied in automatically (a check in `place`/`apply` that reads the families in the new HTML), so exports embed it.
- [ ] **Steps:**
  - A Vitest test for the picker grouping function: project, then library, then bundled, with no duplicates by family.
  - An e2e test with the preview backend's stub library font.
  - Implement. Biome. Commit.

### Task 9: Settings → Library

**Files:**
- Create: `src/shell/LibrarySettings.tsx`
- Modify: `src/shell/SettingsDialog.tsx` (section `library`, icon `I.library` or the closest existing icon), `src/state/ui.ts`, `src/doc/backend.ts` + `preview.ts` (`libraryList`, `libraryRemove`)
- Test: `e2e/library.spec.ts`

- **Layout:**
  1. A paste box (textarea, 4 rows, auto-grow to 10) with "Install with agent".
     - It opens the dock (`useUi.setDock(true)`) and starts a turn through the dock's session API: `startTurn`-based `sendPrompt(text)`, exported from `src/agents/session.ts`.
     - The prompt: "Install these into the Beryl library (canvas_guide('library')):\n\n<paste>".
     - With no agent configured, the button reads "Connect an agent first", with a link to Agents.
  2. The switch "Let agents install to the library without asking".
  3. Sections Skills, Fonts, Icons, Kits, Styles, References. Each row shows the name, the summary, the source host as a link, the licence, the install date, Update and Remove. Remove asks inline ("Remove? Projects keep fonts already used").
  4. Empty state per section, in one line.
- **House rules:** thin auto-hide scrollbars, all four appearances, no crowded column (sections).
- [ ] **Steps:**
  - E2E: the preview backend seeds two items; the page lists them by section; Remove takes one away; the paste box sends text to the dock (assert the dock opens with the message queued).
  - Implement. Biome. Commit.

### Task 10: Live run, Bklit chart kit, decision, screens

- [ ] **Live over MCP against the running app, as an agent would:**
  - `inspect_source({text})` with a tweet-style list:
    - `https://github.com/ibelick/skills` (skills);
    - an OFL font repo (`https://github.com/rsms/inter`, or a smaller OFL repo if Inter's zip is over the cap: `https://github.com/googlefonts/plus-jakarta-sans`);
    - `https://github.com/lucide-icons/lucide` (only if under the cap; otherwise `https://github.com/tabler/tabler-icons` subfolder `icons/outline`);
    - `bklit.com`.
  - Install each. Use the font on a frame and check that the export embeds it. Insert an icon from the new set. Read `canvas_guide("lib/…")`. `pick_skills` picks a library skill.
- [ ] **Bklit charts:**
  - `capture_component` on Bklit's area, bar, line, ring and radial chart and sparkline demos (`https://bklit.com/docs/components/<slug>`).
  - Review each pair of images; fix drafts until similarity is ≥ 85 and the motion survives.
  - Ship them as a built-in kit `bklit-charts`: `src-tauri/src/mcp/kits/bklit/*.html`, in light and dark, credited MIT in NOTICE. Add the kit to the `bklit/BERYL.md` preface and to the ui-libraries table.
- [ ] **Docs and screens:**
  - D-200 in DECISIONS.
  - `docs/screens/17-library/`: the Library page with items, the paste box sent, the font picker's Library group and a captured Bklit chart on the canvas, each in four appearances.
  - Update PLAN.md, ARCHITECTURE.md (the library module) and NOTICE.
- [ ] **Gates and commit:**
  - `cargo test -q --lib`, the core tests, `npx vitest run`, the new e2e specs, Biome on the changed files, and clippy on the changed crate.
  - Commit.
