# UI UX Pro Max on the Beryl canvas

UI UX Pro Max (nextlevelbuilder/ui-ux-pro-max-skill, MIT) is bundled with its design database.
Search it with `search_design_data(domain, query, limit?)`:

| Where the skill says | Call |
|---|---|
| `search.py "<q>" --design-system` | `search_design_data(domain: "design-system", query: q)` |
| `search.py "<q>" --domain product` | `search_design_data(domain: "product", query: q)` |
| `--domain style`, `color`, `typography`, `landing`, `chart`, `ux`, `icons`, `motion` | the same domain name |
| app-interface rules, UI reasoning rules | `domain: "app"`, `domain: "reasoning"` |

Not bundled: `--stack` (the canvas is HTML; the export picks the stack), `google-fonts` (use
`typography`), `--persist`, `--preview` and `--tokens` (save what you choose with `set_tokens`
and `save_decision`). The references are `canvas_guide("ui-ux-pro-max/quick-reference")` and
`canvas_guide("ui-ux-pro-max/pro-rules")`. Verify every result against the brief before you use it.

---

