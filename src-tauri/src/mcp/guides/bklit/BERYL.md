# Bklit UI's chart skills, on Beryl

Bklit UI (bklit.com, MIT) is a React chart library built on d3 and Motion, installed as source through the `@bklit` shadcn registry. Its own four skills follow, unchanged. They are written for code in a repo. On Beryl:

- **On the canvas a chart is SVG in a frame.** Draw it with `write_html`: an `<svg>` with a `viewBox`, real paths computed from the data (not eyeballed), and colours as `var(--chart-1)`…`var(--chart-5)`, `var(--chart-grid)` and `var(--chart-label)` declared on the frame. Bklit's taste rules (`bklit/design-taste`) hold on the canvas exactly as in code: one decorative layer, quiet backgrounds, the host's radius, few grid rows in small cards.
- **Motion:** the reveal Bklit animates (a line drawing in, bars growing, an arc sweeping) becomes CSS `@keyframes` on the SVG (`stroke-dashoffset`, `transform: scaleY()` from the baseline, `clip-path`), kept as project motions. Tooltips, crosshairs and brushes are states: show one as a second variant (`add_state`) rather than wiring hover.
- **Names:** when the user describes a chart without its name, translate with `bklit/vocabulary` first, then build. Name layers after Bklit's parts (Area, Grid, ChartTooltip, Background) so `push_to_code` can map them.
- **"Run the detector", "read components.json", "npx shadcn add"**: only in a linked repo (`canvas_guide("repo")`). Read the repo's CSS for `--chart-*`, `--radius` and the dark-mode strategy with `read_repo_tokens` (and `read_repo_component` for an existing chart); install and write charts with the user's consent through `push_to_code` / `write_repo_file`. Never import from `@bklitui/ui/charts`.
- **Dashboards:** read `canvas_guide("dashboards")` beside these; sparklines suit KPI cards and table cells.

Topics:

- `bklit/ui`: build, compose, theme and animate charts. Its rules: `bklit/ui-installation`, `bklit/ui-composition`, `bklit/ui-theming`, `bklit/ui-animation`, `bklit/ui-loading`, `bklit/ui-overlays`, `bklit/ui-tooltips`.
- `bklit/design`: turn "how it should look" into components and props. Its files: `bklit/design-taste`, `bklit/design-theming`, `bklit/design-vocabulary`, `bklit/design-recipes`.
- `bklit/vocabulary`: "what's it called when…" for charts. References: `bklit/vocabulary-library-crosswalk`, `bklit/vocabulary-recharts-phrasebook`.
- `bklit/migrate`: move a repo's charts from Recharts or TanStack Charts. References: `bklit/migrate-component-map`, `bklit/migrate-prop-map`, `bklit/migrate-examples`, `bklit/migrate-shadcn-chart`, `bklit/migrate-tanstack-charts`, `bklit/migrate-gaps`.

Where a skill names `rules/<x>.md` or `references/<x>.md`, read the topic `bklit/<skill>-<x>` (for example `rules/taste.md` in bklit-ui-design is `bklit/design-taste`). Its `scripts/*.mjs` are not bundled; in a linked repo, gather the same facts by hand as the skill describes.

---

