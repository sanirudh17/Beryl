// SPDX-License-Identifier: AGPL-3.0-only
//! Mermaid becomes a frame of ordinary layers (D-164): nothing is dropped by the sanitizer.

use beryl_core::html::SerializeOpts;
use beryl_core::project::Project;

#[test]
fn a_flowchart_becomes_editable_layers() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "Diagrams").unwrap();
    let page = p.pages()[0].id.clone();
    let src = "flowchart LR\n A[Cart] --> B{Paid?}\n B -->|yes| C([Receipt])\n B -->|no| A";
    let (f, built) = p.create_diagram(&page, src, None, None, "agent:a/turn:1").unwrap();
    let pg = p.page(&page).unwrap();
    let kids = pg.child_ids(Some(&f));
    // 3 boxes + 3 connectors + 2 labels, each its own layer.
    assert_eq!(kids.len(), 8, "{kids:?}");
    assert_eq!((built.boxes, built.connectors), (3, 3));
    let html = pg.html(&f, SerializeOpts { meta: true });
    for name in ["Cart → Paid?", "Paid? → Receipt", "Paid? → Cart", "Label · yes"] {
        assert!(html.contains(&format!("data-b-name=\"{name}\"")), "{name} in {html}");
    }
    assert!(html.contains("<path"), "connectors keep their paths");
    assert_eq!(pg.node(&f).unwrap().name.as_deref(), Some("Diagram · flowchart"));
    // A second diagram goes to the right of the first.
    let (g, _) = p.create_diagram(&page, "sequenceDiagram\n A->>B: Hi", Some("Hello"), None, "user:local").unwrap();
    let (a, b) = (p.page(&page).unwrap().node(&f).unwrap().frame.unwrap(), p.page(&page).unwrap().node(&g).unwrap().frame.unwrap());
    assert!(b.x >= a.x + a.w);
}
