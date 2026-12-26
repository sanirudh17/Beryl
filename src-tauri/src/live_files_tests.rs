// SPDX-License-Identifier: AGPL-3.0-only
//! Both directions on real folders, without the app around them.

use super::*;

struct Desk {
    ws: Workspace,
    live: LiveFiles,
    project: String,
    page: String,
    repo: PathBuf,
    _tmp: tempfile::TempDir,
}

impl Desk {
    fn new() -> Desk {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let ws = Workspace::new(&tmp.path().join("app.db"), tmp.path().join("projects")).unwrap();
        let project = ws.create_project(None, "Shop").unwrap().id;
        let page = ws.with(&project, |p| Ok(match p.pages().first() { Some(x) => x.id.clone(), None => p.create_page("Home")?.id })).unwrap();
        ws.with(&project, |p| p.rename_page(&page, "Home")).unwrap();
        crate::repo::link(&ws, &project, &repo.to_string_lossy(), None).unwrap();
        let live = LiveFiles::at(tmp.path().join("design-files"));
        Desk { ws, live, project, page, repo, _tmp: tmp }
    }
    fn frame(&self, name: &str, html: &str) -> String {
        self.ws.with(&self.project, |p| {
            let id = p.create_frame(&self.page, "user:local", Some(name), FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 })?;
            p.apply_ops(&self.page, &OpsRequest { frame: id.clone(), rev: None, ops: vec![Op::InsertHtml { parent: id.clone(), html: html.into(), position: Position::Last }], mutation_id: None }, "user:local")?;
            Ok(id)
        }).unwrap()
    }
    fn html(&self, id: &str) -> String {
        self.ws.with(&self.project, |p| Ok(p.page(&self.page)?.html(id, SerializeOpts { meta: true }))).unwrap()
    }
    fn frames(&self) -> Vec<String> {
        self.ws.with(&self.project, |p| Ok(p.page(&self.page)?.frames())).unwrap()
    }
    fn on(&self) {
        self.live.set(&self.ws, &self.project, true).unwrap();
        self.look();
    }
    fn look(&self) -> LiveStatus {
        self.live.sync(&self.ws, &self.project, true).unwrap();
        self.live.status(&self.ws, &self.project)
    }
    fn files(&self) -> Vec<PathBuf> {
        let mut v: Vec<_> = std::fs::read_dir(self.repo.join("design/shop/home")).map(|d| d.flatten().map(|f| f.path()).collect()).unwrap_or_default();
        v.sort();
        v
    }
    fn file(&self, id: &str) -> PathBuf {
        self.files().into_iter().find(|f| f.to_string_lossy().contains(id)).unwrap()
    }
    fn edit(&self, id: &str, from: &str, to: &str) {
        let f = self.file(id);
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.contains(from), "{from} in {t}");
        std::fs::write(f, t.replace(from, to)).unwrap();
    }
    fn styles(&self, id: &str, name: &str, value: &str) {
        self.ws.with(&self.project, |p| {
            let kid = p.page(&self.page)?.child_ids(Some(id))[0].clone();
            p.apply_ops(&self.page, &OpsRequest { frame: id.into(), rev: None, ops: vec![Op::SetStyles { id: kid, styles: beryl_core::ops::Entries(vec![(name.into(), Some(value.into()))]) }], mutation_id: None }, "user:local")
        }).unwrap();
    }
}

#[test]
fn turning_it_on_writes_files_and_adds_no_frames() {
    let d = Desk::new();
    let id = d.frame("Sign in", "<p>Hello</p>");
    d.on();
    d.look();
    assert_eq!((d.files().len(), d.frames()), (1, vec![id]));
    assert_eq!(d.look().last, None);
}

#[test]
fn a_saved_file_changes_the_canvas_and_the_canvas_changes_the_file() {
    let d = Desk::new();
    let id = d.frame("Sign in", r#"<div style="padding: 8px"><p>Hello</p></div>"#);
    d.on();
    d.edit(&id, "Hello", "Welcome back");
    d.edit(&id, "\"w\":400", "\"w\":420");
    let s = d.look();
    assert!(d.html(&id).contains("Welcome back"));
    assert_eq!(s.last.map(|l| (l.frame, l.changes)), Some((id.clone(), 2)));
    d.styles(&id, "padding", "20px");
    d.look();
    let t = std::fs::read_to_string(d.file(&id)).unwrap();
    assert!(t.contains("padding: 20px") && t.contains("Welcome back") && t.contains("\"w\":420"), "{t}");
}

#[test]
fn the_same_thing_on_both_sides_waits_for_a_choice() {
    let d = Desk::new();
    let id = d.frame("Sign in", r#"<div style="padding: 8px; color: red"><p>Hello</p></div>"#);
    d.on();
    d.styles(&id, "padding", "20px");
    d.edit(&id, "padding: 8px; color: red", "padding: 12px; color: blue");
    let s = d.look();
    assert!(d.html(&id).contains("padding: 20px; color: blue"), "{}", d.html(&id));
    assert_eq!(s.waiting.len(), 1);
    assert_eq!((s.waiting[0].what.as_str(), s.waiting[0].file.as_str(), s.waiting[0].canvas.as_str()), ("padding", "12px", "20px"));
    d.live.choose(&d.ws, &d.project, Some(s.waiting[0].n), true).unwrap();
    assert!(d.look().waiting.is_empty() && d.html(&id).contains("padding: 12px"));
    assert!(std::fs::read_to_string(d.file(&id)).unwrap().contains("padding: 12px"));
}

#[test]
fn an_edit_made_while_beryl_was_closed_lands() {
    let mut d = Desk::new();
    let id = d.frame("Sign in", "<p>Hello</p>");
    d.on();
    d.live = LiveFiles::at(d.live.dir.clone());
    d.edit(&id, "Hello", "Changed");
    d.look();
    assert!(d.html(&id).contains("Changed"));
    assert_eq!(d.frames().len(), 1);
}

#[test]
fn a_new_file_is_a_new_frame_and_a_deleted_one_asks() {
    let d = Desk::new();
    let id = d.frame("Sign in", "<p>Hello</p>");
    d.on();
    std::fs::write(d.repo.join("design/shop/home/order-done.html"), "<main style=\"padding: 24px\"><h1>Thank you</h1></main>").unwrap();
    d.look();
    assert_eq!((d.frames().len(), d.files().len()), (2, 2));
    let new = d.frames().into_iter().find(|f| *f != id).unwrap();
    assert!(d.html(&new).contains("Thank you") && d.file(&new).to_string_lossy().contains("order-done-"), "{:?}", d.files());
    // Deleting its file keeps the frame until the user agrees.
    std::fs::remove_file(d.file(&new)).unwrap();
    let s = d.look();
    assert_eq!((s.waiting.len(), d.frames().len()), (1, 2));
    d.live.choose(&d.ws, &d.project, None, false).unwrap();
    assert!(d.look().waiting.is_empty());
    assert_eq!(d.files().len(), 2, "kept on the canvas: written again");
    std::fs::remove_file(d.file(&new)).unwrap();
    d.look();
    d.live.choose(&d.ws, &d.project, None, true).unwrap();
    d.look();
    assert_eq!((d.frames(), d.files().len()), (vec![id], 1));
}

#[test]
fn a_broken_file_is_left_alone_and_named() {
    let d = Desk::new();
    let id = d.frame("Sign in", "<p>Hello</p>");
    d.on();
    let f = d.file(&id);
    std::fs::write(&f, "<p>only this</p>").unwrap();
    let s = d.look();
    assert_eq!(s.problems.len(), 1);
    d.styles(&id, "color", "red");
    d.look();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "<p>only this</p>", "someone's text is not written over");
    assert!(d.html(&id).contains("Hello"));
}

#[test]
fn a_frame_from_another_branch_keeps_its_id() {
    let d = Desk::new();
    let id = d.frame("Sign in", "<p>Hello</p>");
    let other = d.frame("Plan", "<p>Yours</p>");
    d.on();
    let text = std::fs::read_to_string(d.file(&other)).unwrap();
    let path = d.file(&other);
    d.ws.with(&d.project, |p| p.delete_frames(&d.page, "user:local", std::slice::from_ref(&other))).unwrap();
    d.look();
    assert_eq!(d.files().len(), 1, "its file goes with a deleted frame");
    std::fs::write(&path, text).unwrap();
    d.look();
    let mut got = d.frames();
    got.sort();
    let mut want = vec![id, other];
    want.sort();
    assert_eq!(got, want);
}
