# References: what Beryl points to but does not bundle

Links you may suggest to the user. Beryl does not copy their content, either because it is closed, paid, or because its licence forbids redistributing it. Use them for inspiration and as install sources in a linked repo; never paste their components into a frame as if they were Beryl's.

**Inspiration galleries (closed)**
- uizze (uizze.com) and inspora (inspora.app): curated product UI and site references. Suggest them when the user wants to browse real interfaces; build in the manner of what they pick, through `extract_taste`.

**Animation references**
- transitions.dev: a catalogue of interface transitions. Its licence forbids redistributing it as a kit, so describe the transition in your own CSS instead.

**Component sets that cannot be bundled**
- React Bits (reactbits.dev): MIT with a Commons Clause that forbids redistributing the components "in a bundle, or as a ported version". Install into a linked repo with `npx shadcn@latest add @react-bits/<Name>-TS-TW`.
- Animate UI (animate-ui.com): MIT with a Commons Clause; same rule. Install into a linked repo with its CLI.
- Aceternity UI (ui.aceternity.com): its licence forbids redistributing the source files. Install with the shadcn CLI from its site.
- 21st.dev: a marketplace; each component has its own author and terms. Read the component's page before installing.
- Paid tiers (affectUI Pro, Aceternity Pro, beUI and Panelo Pro): only when the user owns a licence.
- rareui and Sesama UI: no licence Beryl could read. Do not copy from them.

See `canvas_guide("ui-libraries")` for what each library is good for and the MIT ones Beryl does recreate.
