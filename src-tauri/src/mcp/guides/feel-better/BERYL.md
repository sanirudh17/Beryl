# Make interfaces feel better (Jakub Krehel), on Beryl

Jakub Krehel's skill, unchanged below. Every rule applies directly to frames, which are real HTML and CSS: concentric radius (outer = inner + padding), optical alignment, `font-variant-numeric: tabular-nums`, `text-wrap: balance`, layered shadows, image outlines, hit areas of at least 40 × 40 px, and interruptible transitions. Make the changes with `apply_ops` (`set_styles`), check each with `get_screenshot(id)`, and run `inspect_frame` for small hit areas and contrast.

Where it points to animations.md, surfaces.md, typography.md, icons.md or performance.md, read `canvas_guide("feel-better/animations")`, `("feel-better/surfaces")`, `("feel-better/typography")`, `("feel-better/icons")` or `("feel-better/performance")`. Code-only advice (React hooks, Motion props) goes into a linked repo with `push_to_code`, or into a `create_annotation` beside the frame.

---

