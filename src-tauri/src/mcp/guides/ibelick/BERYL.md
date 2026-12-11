# ibelick's UI skills, on Beryl

Julien Thibeaut's (ibelick) skills, unchanged below. On Beryl:

- **baseline-ui, fixing-accessibility, fixing-motion-performance:** the rules apply to frames as written. Find the problems with `inspect_frame` and `lint` (`fix_lint` applies the mechanical fixes), fix the rest with `apply_ops`, and `get_screenshot` after each group. Code-only checks (event handlers, React state) apply to a linked repo (`canvas_guide("repo")`).
- **improve-ui:** it is read-only on product source. On Beryl, audit the frames (`get_tree_summary`, `get_computed_styles`, `get_screenshot`) and the linked repo (`read_repo_component`, `preview_app`); write the plan into the reply or a `save_decision`, and leave annotations (`create_annotation`) on the frames it is about. The plan template is `canvas_guide("ibelick/improve-ui-plan-template")`.
- **create-design-md:** `export_design_md` writes DESIGN.md from the project's tokens, taste and rules; use the skill to decide what it should say, and `set_guidelines` for what the export lacks.
- **component-canvas:** Beryl is already a pannable canvas. Lay out a component's variants as frames (`create_component`, `add_variant`, `add_state`), or pull them from a linked repo with `list_repo_components` and `pull_section_from_app`.

---

