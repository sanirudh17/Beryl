# Websites: personal sites, portfolios, product and company pages

Read `direction` first, `web-interface` for the interaction details and `craft`/`polish` while you
build. This topic is the structure and the bar.

## The bar
A site a good studio would ship: it says plainly who or what this is in the first screen, shows
the real work (photographs, real UI, real projects), and looks made for this person, not from a
template. If a stranger could swap the name and reuse the page, it is not done.

## Frames
- Design desktop first at **1440** wide, then **1024**, **768** and **390** frames of the same page
  (`create_frame(screen: ...)` or duplicate and adapt). Every visual renders at every width.
- One frame per page; long pages are fine (a frame grows with its content). Name sections
  (`data-b-name="Hero"`, `"Work"`, `"About"`, `"Contact"`).

## Structure
- **Equal edges:** one content width (1120–1240 at 1440) and the same left and right margin on
  every section; full-bleed only for images and grounds.
- **One idea per screen:** the hero alone in the first 900 px; each section one or two screens
  tall at 1440×900. Section padding 120–160 px desktop, 72–96 px on 390.
- **Hero:** one sentence that says what this is (not a slogan), one line under it, one primary
  action, and the real thing: a portrait, the best project, the product UI. No stock gradients
  standing in for content.
- **Personal / portfolio order:** hero (name, what you do, where) → selected work (3–6 projects,
  each a real image, title, one-line outcome, role/year) → about (a real photo, 2–3 short
  paragraphs) → experience or clients → writing or side projects (optional) → contact (email
  as text, socials as real icons) → small footer.
- **Product / company order:** hero → proof (logos, a number, a quote) → 3–4 feature sections
  with real UI → how it works → pricing or plans → FAQ → final call to action → footer.

## Type and colour
- One family, or a display face plus one text face; never three. Display 56–96 px with tight
  tracking (-0.02 to -0.04em), body 16–18 px at 1.5–1.65 line height, max 65–72 characters a line.
- A neutral ground, one ink, one accent used for actions and one moment; dark only when the
  subject asks for it. Check contrast (`inspect_frame`).

## Imagery and detail
- Real photographs and real screenshots beat illustration; crop them deliberately (`object-fit:
  cover` with a chosen focal point) and give images a radius consistent with cards.
- Icons: one set, one stroke weight. Brand logos via `search_assets("logo <name>")`.
- No captions under images, no lorem ipsum, no "Welcome to my website", no fake testimonials.

## Motion and states (for the coded site)
- The hero enters once (fade and rise 8–16 px, 400–600 ms), links underline on hover, cards lift
  2 px, buttons press. Note them with `create_annotation` so they
  survive export; honour reduced motion.

## Ship it
- `export` as HTML, JSX or Tailwind; `push_to_code` into a linked repo; check the result with
  `preview_app(path, widths: [390, 1440])`.
- Before you say done: every width screenshotted, `inspect_frame` clean, nothing overflows
  sideways at 390, every link and button has a real label.
