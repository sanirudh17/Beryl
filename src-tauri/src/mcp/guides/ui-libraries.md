# UI libraries: which one, for what, and how it reaches the canvas

Eleven React component libraries people reach for. On the canvas, frames are static HTML and CSS, so a library's component reaches a design in one of three ways:

1. **An Effects pattern** (`search_assets("border beam")`, then `insert_asset`): Beryl's own zero-JS rebuild of an effect from an MIT library, adapted to the design's tokens.
2. **Drawn in its manner:** build the component with `write_html`, following the library's anatomy (sizes, states, motion), and name the source in a `create_annotation` so the developer installs the real one.
3. **Installed into a linked repo** (`canvas_guide("repo")`): with the user's consent, add the install command to your reply or run the component in through `write_repo_file`, then `preview_app`.

Pick by the job, not the brand: product UI first from shadcn/ui; one effect from the motion libraries per screen at most. Emil Kowalski's `canvas_guide("emil/pick-ui-library")` has the reasoning for choosing a primitive library.

| Library | Good for | Licence | Into a repo | On the canvas |
| --- | --- | --- | --- | --- |
| **shadcn/ui** (ui.shadcn.com) | The base of product UI: buttons, inputs, dialogs, menus, tables, forms, on Radix or Base UI with Tailwind | MIT | `npx shadcn@latest add <name>` | The `shadcn-ui-sdk` kit; draw the rest in its anatomy (h-9 controls, ring focus, muted foreground) |
| **Magic UI** (magicui.design) | Landing-page effects: marquee, border beam, shimmer button, dot and grid patterns, number ticker, animated beam, globe | MIT | `npx shadcn@latest add @magicui/<name>` | Effects: `fx-logo-marquee`, `fx-border-beam`, `fx-shimmer-button`, `fx-dot-field`, `fx-retro-grid`, `fx-word-reveal` |
| **Motion Primitives** (motion-primitives.com) | Small motion parts for product UI: text effect, text shimmer, morphing dialog, spotlight, glow, border trail, sliding number, infinite slider | MIT | The command on each component's page, or copy its file; needs `motion` | Effects: `fx-text-shimmer`, `fx-spotlight-card`, `fx-word-reveal`, `fx-logo-marquee` |
| **Cult UI** (cult-ui.com) | Tactile, characterful components: texture card, dynamic island, shift card, expandable, direction-aware tabs, device mockups | MIT | `npx shadcn@latest add @cult-ui/<name>` | Effects: `fx-texture-card`, `fx-dynamic-island`, `fx-shimmer-button` |
| **libraries.dev** (Jakub Antalik) | Five effect packages: Border Beam, Thinking Orbs, Liquid Gooey, Metal FX, Image FX | MIT | `npm install border-beam` (or `thinking-orbs`, `liquid-gooey`, `metal-fx`, `img-fx`); React 18+ | Effects: `fx-border-beam`, `fx-thinking-orb`, `fx-metal-badge` |
| **affectUI** (affectui.com) | Components, screens and motion for AI products and SaaS; each one `.tsx` file with its styles inside, no dependencies | 75 items free under MIT; the rest paid (Pro) | The shadcn CLI or its MCP server | Draw in its manner; only the free items may be copied |
| **React Bits** (reactbits.dev) | Text animations (split, blur, shiny, decrypted), animated backgrounds (aurora, silk, threads, particles), showpieces (dock, masonry, circular gallery) | MIT + Commons Clause: no redistributing the components, in a bundle or ported | `npx shadcn@latest add @react-bits/<Name>-TS-TW` | Not bundled. Draw the idea in your own CSS, or install it in the repo |
| **Animate UI** (animate-ui.com) | Radix, Base UI and React Aria primitives with Motion built in: tabs, accordions, dialogs that animate, counting numbers | MIT + Commons Clause: no redistributing the components | Its CLI, per its docs | Not bundled. Install in the repo |
| **Aceternity UI** (ui.aceternity.com) | Showy hero effects: spotlight, lamp, background beams, 3D card, sparkles, infinite moving cards, timeline | Its own licence: no redistributing the source files | The shadcn CLI, per its site | Not bundled. Use sparingly: these are the most recognisable effects on the web |
| **Bklit UI** (bklit.com) | Charts on d3 and Motion: line, area, bar, live line, composed, scatter, candlestick, pie, ring, radial, radar, gauge, heatmap, funnel, sankey, sunburst, choropleth, Gantt, waterfall, and sparklines for KPI cards and tables | MIT (Bklit Studio is proprietary and not bundled) | `npx shadcn@latest add @bklit/<name>`, e.g. `@bklit/line-chart` | SVG in a frame, drawn by its own skills: `canvas_guide("bklit/design")`, `("bklit/ui")`, `("bklit/vocabulary")`, `("bklit/migrate")` |
| **21st.dev** | A marketplace of community React and Tailwind components, templates and shaders | Per component, by its author | The command on each component's page (`npx @21st-dev/cli` sets up its MCP) | Not bundled. Read the component's terms first |

Rules that keep a library from making the design look generated:

- **One signature effect per screen.** A border beam, a marquee and a spotlight on one page is the template look the `polish` guide bans.
- **Retint everything.** Use the design's tokens, never the demo's purple-to-blue.
- **Motion with a reason.** Loops only for something live (sync, recording, thinking); entrances once; nothing that moves layout.
- **Credit and licence.** MIT code keeps its copyright line in the repo. Never paste a Commons Clause or Aceternity component into a kit, a pattern or a shared file.

Links Beryl suggests but does not bundle: `canvas_guide("references")`.
