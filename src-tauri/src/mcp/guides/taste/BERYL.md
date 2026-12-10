# taste-skill on the Beryl canvas

taste-skill (Leonxlnx/taste-skill, MIT) is bundled: the skill below and its references. Its
scripts, assets folder and Stop hook are not: the canvas has its own tools. Translate as you go:

- A reference named `references/<name>.md` (or just `<name>.md`) is `canvas_guide("taste/<name>")`.
- `start.mjs deal` (palettes and type pairings for the trade): `search_design_data(domain:
  "color" | "typography", query: the trade)`, or `domain: "design-system"` for the whole set; pick
  the first that fits the brief and say why.
- `layout/deal.mjs` and `moments.mjs` (heroes and moments): choose from `taste/layout-v4`,
  `taste/sections`, `taste/sections-library` and `taste/moments` by the rules there.
- `photos.mjs`: `search_images` then `import_asset` (the user is asked). `icons.mjs`:
  `search_icons` and `search_logos`.
- `gate.mjs` (the finish gate): frames at 1440, 1024, 768 and 390, `get_screenshot` each,
  `inspect_frame` each, and the checks in `taste/gate` done by eye. Nothing is done until they pass.
- Static designs: motion and hover states are notes (`create_annotation`) and CSS keyframes; the
  coded site gets them on export.

---

