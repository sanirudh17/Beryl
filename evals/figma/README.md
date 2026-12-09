# Figma, `.pen` and `.sketch` Fidelity Corpus

Regression corpus for Step 13 (`docs/BUILD.md` §14 step 13, `docs/DECISIONS.md` D-179).

## Contents

- `cases/` — 22 `.fig` files:
  - `01-checkout.fig` through `06-variable-override-precedence.fig`: real Figma-authored `.fig` fixtures from OpenPencil (MIT, credited in `NOTICE`).
  - `07-marketing-hero.fig` through `22-stress-1000-nodes.fig`: 16 Beryl-encoded `.fig` cases covering auto-layout stacks, wrapping, alignments, nested containers, freeform constraints, typography scales, linear/radial gradients, independent corner radii, strokes, multi-layer shadows, embedded PNG image fills, mobile screens, dark analytics, multi-frame flows, and a 1,000-node stress frame.
- `peers/` — 6 real peer-format fixtures from OpenPencil (MIT):
  - 4 pen.dev `.pen` files (`pen-layout-defaults.pen`, `pen-variables.pen`, `pencil_button.pen`, `pencil_simple.pen`).
  - 2 Sketch `.sketch` archives (`saved.sketch`, `stacks.sketch`).

## Running

- **CI / offline corpus gate** (runs in `cargo test --workspace` and `.github/workflows/ci.yml`):

  ```powershell
  cargo test --manifest-path src-tauri/Cargo.toml --test figma_corpus -- --nocapture
  node evals/figma/run.mjs --check
  ```

  Targets enforced on every PR:
  - `>= 20` `.fig` cases and `>= 6` `.pen`/`.sketch` peer fixtures
  - `0` failed nodes across the corpus
  - `>= 95%` exact nodes across the corpus
  - `< 1.5 s` import time on `22-stress-1000-nodes.fig` (1,000+ nodes)

- **Live MCP visual round-trip check** against a running Beryl instance:

  ```powershell
  node evals/figma/run.mjs --url http://127.0.0.1:<port>/mcp --token <bearer>
  ```

  Imports each `.fig` through MCP `import_figma`, captures a PNG via `get_screenshot`, exports back to `.fig` via `export`, re-imports, and computes pixel diff percentage (target `< 1%`).
