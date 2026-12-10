# Impeccable on the Beryl canvas

Impeccable (pbakaus/impeccable, Apache-2.0) is bundled: the skill below and its reference
playbooks. Beryl has no `impeccable` launcher, so translate as you go:

- Setup step 1 (`scripts/impeccable context`, PRODUCT.md, DESIGN.md): read `get_brief`,
  `get_guidelines` and `get_design_system` instead; they hold the product and design context.
  When the user settles one, write it back with `update_brief` or `save_decision`.
- A link to `reference/<name>.md` is `canvas_guide("impeccable/<name>")`. Read the playbook the
  request names (`polish`, `bolder`, `quieter`, `critique`, `typeset`, `colorize`, `layout`,
  `animate`, `distill`, `harden`, `onboard`, `adapt`, `audit`…), and `impeccable/craft-floor`
  before any edit.
- Looking at the result (`impeccable shot`): `get_screenshot(id)` at every width the design ships
  at, then `inspect_frame` for overflow, clipped text and contrast. Its detector's findings are
  yours to make by eye with the audit and critique playbooks.
- Edits are Beryl writes (`write_html`, `apply_ops`), in small visible steps.
- Not bundled: the launcher, live mode, hooks, the doctor and the font index.

---

