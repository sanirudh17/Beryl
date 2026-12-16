# Solid Glass on the Beryl canvas

Solid Glass (deeplethe/solid-glass, MIT) is a design kit here: `search_assets("solid glass")` lists
its patterns (card, menu, composer, ask card, tool steps, a whole agent workspace) in light and dark,
and `insert_asset` places one. For any layer, the material presets `solid` and `solid-dark` give the
frosted pane; the exact edge is the box-shadow recipe below, which the patterns use:

- Card: `inset 0 1px 0 <rim>, inset 0 0 0 1px <inner>, 0 0 0 1px <edge>, 0 1px 2px <contact>, 0 12px 32px -14px <shade>` over a smoked fill with `backdrop-filter: blur(26px) saturate(180%)`.
- Light: page #e4e6eb, card rgba(247,248,251,.6), popover rgba(249,250,252,.96), rim rgba(255,255,255,.9), inner rgba(255,255,255,.35), edge rgba(59,66,83,.1), shade rgba(31,45,76,.28).
- Dark: page #111111, card rgba(48,48,48,.46), popover rgba(27,27,27,.96), rim rgba(255,255,255,.16), inner rgba(255,255,255,.04), edge rgba(255,255,255,.06), shade rgba(0,0,0,.6).
- Primary button: ink at 86–88 %, `inset 0 1px 0 <primary rim>, inset 0 -1px 0 <primary under>`, and the shade it stands on.
- **Restraint rule:** Glass belongs on the window shell or floating container, never stacked onto every button or row inside it; buttons on glass must be quiet, flat/hairline surfaces with zero outer glow.

The rest is its own account of the material:

