# Logo work on the Beryl canvas

This topic is the Logo Design skill by kaankiziltug (MIT; text unchanged below this section, see LICENSE beside it
and NOTICE). It applies to every logo, logotype, wordmark, monogram, brand mark, symbol, app icon and favicon, and to
naming or branding a product, whether or not the user says "logo". Follow its phases, principles, red flags and
concept checkpoint. Its Python scripts and its 1,400-logo library are not shipped with Beryl; use Beryl's tools in
their place:

| The skill says | In Beryl |
|---|---|
| Write the SVG (`viewBox="0 0 256 256"`, black first) | One frame per concept (`create_frame`, transparent background), the mark as an inline `<svg>` layer built from paths, never `<text>` in a final mark |
| `render_png.py`, "look at your work" | `get_screenshot` of the frame, then a one-line Verdict and fixes. Look every time you change the mark |
| `svg_audit.py` | Read the layer's SVG back (`get_html`) and check it against the red flags: no `<text>`, rasters, filters or masks; at most three colours; no detail smaller than 1/48 of the mark; exact angles; consistent stroke widths and radii |
| `preview_sheet.py` | A "Tests" frame: the mark at 256, 64, 32 and 16 px, on light and on dark, one-colour, reversed, mirrored. Screenshot it and judge each row |
| `concept_sheet.py` (the checkpoint) | A "Concepts" frame: each concept large, its lockup, the 64/32/16 px row, its name and one-line idea, your recommendation marked; greyscale first. Screenshot it, show it, ask which direction (`ask_user` in the dock), then stop |
| `search_library.py` (study and shelf test) | Not bundled (the library logos are other companies' trademarks). Use `search_logos` for real competitors' marks in a shelf test, and your knowledge of the category. Study only, never trace |
| `presentation_board.py` | Mockup frames built in HTML for the user's industry (a cup, a card, a README, a sign), each with the mark placed as a layer |
| `export_variants.py`, `render_png.py` deliverables | `export` the mark frames: SVG, PNG at the sizes asked, black, white and one-colour versions as their own frames |
| `references/<name>.md` | `canvas_guide("logo/<name>")`: principles, discovery-brief, mark-types, visual-techniques, color, typography, process, svg-construction, testing-checklist, presentation-delivery, identity-system, redesign, critique, library-guide |

Name the frames so the user can find them ("Logo · A · Concept", "Logo · Tests"). Lay concepts out side by side on one
page. When the user picks a direction, build the kit in new frames beside it; never overwrite an earlier iteration
(duplicate the frame first).

---

