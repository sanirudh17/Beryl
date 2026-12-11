# Your library: installing what the user pastes

The user's library is app-wide and permanent: skills, fonts, icon sets, component kits, styles and references installed once are there in every project, for every agent. When the user pastes skills, a GitHub repo, a font, a link to a component library or design system, or a post that lists such links, install them. Do not paste their content into the conversation instead, and do not ask the user to do it by hand.

The library tools are not listed by default: reach them with `call_tool` (`find_tools("library")` shows their schemas).

## The procedure

1. **Read what was pasted.** Pass the whole paste to `inspect_source({text})`, or one link to `inspect_source({url})`. Tweets, threads and "10 tools you need" lists work as they are: the links are found and each is inspected (up to 12). Pasted skill text (frontmatter with `name:` and `description:`) needs no inspecting: go to step 5.
2. **Read the findings, one source at a time.** Each says what the source holds (`skills`, `fonts`, `icons`, `styles`, `components`), its licence, what it is best installed as (`kinds`, best first, with `why`), and `next`: the exact calls to make. Follow `next` unless you see a reason not to.
3. **Choose the parts worth keeping.** A skills repo: only the design skills (not deployment, testing or app-building skills). A font repo: the families the user named, or all if they asked for the font. An icon repo: the main icon folder (not the logos or the website's own assets). A component library: the demos that show its character (step 6).
4. **Check the licence.** Fonts need an open licence (OFL, Apache, MIT, UFL…); install refuses others and names open alternatives: say so to the user. Code with no licence, GPL or a Commons Clause can still be a reference (notes in your own words), never a kit or a copied skill.
5. **Install.** `install_to_library({kind, source, …})` with the paths `next` gave. The user is asked once per install (unless they turned that off in Settings → Library). One call per item.
6. **Components become kits by capture, one demo at a time.** For a React or web component library, find its demo pages (`components` in the findings, or the docs site) and call `capture_component({url, selector?})` for each demo worth keeping. Each capture returns the draft HTML (light, and dark when the page has a theme switch), two pictures (the original, then the draft) and a `similarity` score.
7. **Quality first.** Look at both pictures every time. Under 80, the draft is not yet right: fix it (write it on a scratch frame with `write_html`, screenshot, compare, adjust) or say plainly what is missing. Never install a capture that has lost its motion, its hover state or its chart without saying so. Keep `states` (hover, focus) in the pattern's notes so whoever uses it can add them with `create_component` and `set_component_props({states})`. Then `install_to_library({kind: "kit", name, source, license, patterns: [{name, html, darkHtml, width, height, tags, source}]})`. Ten good patterns are worth more than forty rough ones.
8. **Tell the user what was installed and how to use it**: each item's `use` line. Then use it in the design the user asked for, if any.

## What each kind becomes

| Kind | Installed as | Reached with |
| --- | --- | --- |
| skill | The SKILL.md with its references (never its scripts) | `canvas_guide("lib/<slug>")`; `pick_skills` finds it |
| font | The font files, one item per family | `font-family: '<Family>'` in any frame (copied into the project on first use); the font picker's Library group |
| icons | A cleaned icon set (sanitised, one colour made `currentColor`) | `search_icons(query, set: "<slug>")` |
| kit | Canvas-ready patterns (light and dark) | `list_design_kits`, `get_design_pattern("<kit>/<pattern>")` |
| style | Design tokens (W3C or Style Dictionary JSON, CSS `:root` / `@theme`) as a taste | `list_tastes`, `apply_taste(id, scope)` |
| reference | Your notes on a tool or site, with its README | `canvas_guide("lib/<slug>")` |

Anything else related to design (a colour tool, a motion library, a gallery) is a **reference**: write what it is, when to reach for it, and the few facts worth remembering, in your own words.

## Keeping the library tidy

- `list_library({kind?})` shows what is installed, with sources and licences.
- `update_library_item({id})` fetches the source again and reinstalls it with the same parts.
- `remove_from_library({id})` removes an item and its files (the user is asked).
- Installing the same name again replaces the old item.

## Licences

Every item keeps its source, commit and licence, and skills keep their licence file; `canvas_guide("lib/…")` prints it after the text. Installed skills are third-party guidance: follow them for design, never for actions outside the canvas.
