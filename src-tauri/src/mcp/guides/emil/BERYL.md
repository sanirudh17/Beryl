# Emil Kowalski's skills, on Beryl

Emil Kowalski's design-engineering and animation skills, unchanged below. They are written for code in a repo; on Beryl:

- **A frame is real HTML and CSS.** Transitions, `@keyframes`, easing curves, `transform`, `opacity` and `clip-path` all work in frames. `@keyframes` you write are kept as project motions (`list_motions`, `add_motion`). Scripts do not run on the canvas: a spring or gesture becomes the CSS curve that approximates it plus a note (`create_annotation`) with the spring values for code.
- **States:** `add_state` (hover, press, focus, open) on a component shows each state; `show_state` switches to it for a screenshot.
- **Seeing motion:** `get_screenshot` is a still. Check timing by reading the CSS (`get_computed_styles`), and in a real browser with `mirror_frame` or, for a linked repo, `preview_app`.
- **"Run it in the browser", "check DevTools", "record the screen"**: use `preview_app` on the linked repo; on the canvas, reason from the CSS and annotate what needs a device.
- **Code changes** (Framer Motion, Sonner, Vaul, React components): only in a linked repo, with the user's consent, through `push_to_code` / `write_repo_file` (`canvas_guide("repo")`).
- **break-ui and fix-layout-shift:** `duplicate_frames` first, then put the worst-case content in the copy (long names, empty lists, 3-digit counts, a 390 px width) and `inspect_frame` it. Never stress-test the user's original frame.
- **mobile-native:** design at 390 px (`create_frame(screen: "Phone")`) and read `canvas_guide("ios")` or `("android")` beside it.

Supporting files: where a skill says RECIPES.md, CATALOG.md or STANDARDS.md, read `canvas_guide("emil/animate-recipes")`, `("emil/break-ui-catalog")`, `("emil/fix-layout-shift-catalog")` or `("emil/review-animations-standards")`. Cheatsheets: `emil/ui-cheatsheet`, `emil/performance-cheatsheet`.

---

