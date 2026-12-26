// SPDX-License-Identifier: AGPL-3.0-only
//! Moving frames to another page (D-279). A project loads one page at a time, so spreading a large
//! project over pages is what keeps it fast. Layer ids stay the same: components, comments, dials
//! and prototype links still find their layers, and moving a frame back restores everything.

use serde::Serialize;
use specta::Type;

use crate::model::{FrameBox, Kind};
use crate::project::{Project, ProjectError, Result};

/// The space above frames that land under what the page already holds.
const BELOW: f64 = 160.0;
const ORIGIN: &str = "system:move";

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MovedFrames {
    pub page: String,
    pub frames: Vec<String>,
    /// Prototype links that now lead to another page. They are kept, and work again when both
    /// frames share a page.
    pub links: u32,
}

impl Project {
    /// Moves whole frames from one page to another, keeping how they stand to each other.
    pub fn move_frames(&mut self, from: &str, to: &str, ids: &[String], origin: &str) -> Result<MovedFrames> {
        let bad = |m: &str| Err(ProjectError::Invalid(m.into()));
        if from == to {
            return bad("the frames are already on that page");
        }
        for page in [from, to] {
            if self.drafts().iter().any(|d| d.page == page || d.of == page) {
                return bad("a page with an open draft keeps its frames: apply or discard the draft first");
            }
        }
        let there = self.page(to)?;
        let taken: std::collections::HashSet<String> = there.all_ids().into_iter().collect();
        let boxes: Vec<FrameBox> = there.frames().iter().filter_map(|f| there.node(f).and_then(|n| n.frame)).collect();
        let last = there.child_orders(None).last().map(|(o, _)| o.clone());

        let here = self.page(from)?;
        let mut frames: Vec<String> = Vec::new();
        for id in ids {
            if here.kind(id) != Some(Kind::Frame) {
                return Err(ProjectError::Invalid(format!("{id} is not a frame on this page")));
            }
            if !frames.contains(id) {
                frames.push(id.clone());
            }
        }
        if frames.is_empty() {
            return bad("choose at least one frame");
        }
        // In the page's own order, so they stack and list as they did.
        let order = here.frames();
        frames.sort_by_key(|f| order.iter().position(|o| o == f));
        let mut nodes = Vec::new();
        for f in &frames {
            for id in here.subtree(f) {
                if let Some(n) = here.node(&id) {
                    nodes.push(n);
                }
            }
        }
        if nodes.iter().any(|n| taken.contains(&n.id)) {
            return bad("that page already holds a layer with the same id");
        }
        let moving: std::collections::HashSet<&String> = frames.iter().collect();
        let mut links = 0;
        for id in here.all_ids() {
            let Some(n) = here.node(&id) else { continue };
            let Some((_, go)) = n.link.iter().find(|(k, _)| k == "go") else { continue };
            let inside = here.frame_of(&id).is_some_and(|f| moving.contains(&f));
            if here.kind(go) == Some(Kind::Frame) && inside != moving.contains(go) {
                links += 1;
            }
        }

        // Together they keep their arrangement, under whatever the page already holds.
        let mine: Vec<FrameBox> = nodes.iter().filter_map(|n| n.frame).collect();
        let left = |b: &[FrameBox]| b.iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
        let (dx, dy) = if boxes.is_empty() {
            (-left(&mine), -mine.iter().map(|b| b.y).fold(f64::INFINITY, f64::min))
        } else {
            let bottom = boxes.iter().map(|b| b.y + b.h).fold(f64::NEG_INFINITY, f64::max);
            (left(&boxes) - left(&mine), bottom + BELOW - mine.iter().map(|b| b.y).fold(f64::INFINITY, f64::min))
        };
        let mut after = last;
        for n in nodes.iter_mut().filter(|n| n.frame.is_some()) {
            if let Some(b) = &mut n.frame {
                b.x += dx;
                b.y += dy;
            }
            n.order = crate::order::between_jittered(after.as_deref(), None);
            after = Some(n.order.clone());
        }

        // The page they land on is written first: a crash in between leaves a copy, never a loss.
        let ((), ch) = self.page(to)?.write(ORIGIN, |txn, map| {
            for n in &nodes {
                crate::model::write_node(txn, map, n);
            }
        });
        self.after_write(to, &ch, ORIGIN)?;

        let ids: std::collections::HashSet<&String> = nodes.iter().map(|n| &n.id).collect();
        for mut c in self.components() {
            if c.page == from && ids.contains(&c.main) {
                c.page = to.to_owned();
                self.put_entry("components", &c.id.clone(), &c, origin)?;
            }
        }
        for mut c in self.comments() {
            if c.page == from && ids.contains(&c.anchor.frame) {
                c.page = to.to_owned();
                self.put_entry("comments", &c.id.clone(), &c, origin)?;
            }
        }
        let ch = self.page(from)?.delete_frames(ORIGIN, &frames);
        self.after_write(from, &ch, ORIGIN)?;
        self.log_move(from, to, &frames, origin)?;
        Ok(MovedFrames { page: to.to_owned(), frames, links })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::{Entries, Op, OpsRequest, Position};

    #[test]
    fn frames_move_with_their_ids_components_and_links_and_can_come_back() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "S").unwrap();
        let (a, b) = (p.pages()[0].id.clone(), p.create_page("Settings").unwrap().id);
        let at = |x: f64, y: f64| FrameBox { x, y, w: 400.0, h: 300.0 };
        let one = p.create_frame(&a, "user:local", Some("One"), at(1000.0, 500.0)).unwrap();
        let two = p.create_frame(&a, "user:local", Some("Two"), at(1500.0, 500.0)).unwrap();
        let three = p.create_frame(&a, "user:local", Some("Three"), at(0.0, 0.0)).unwrap();
        let there = p.create_frame(&b, "user:local", Some("There"), at(50.0, 0.0)).unwrap();
        for f in [&one, &two] {
            let r = OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::InsertHtml { parent: f.clone(), html: "<button><span>Go</span></button>".into(), position: Position::Last }], mutation_id: None };
            p.apply_ops(&a, &r, "agent:a").unwrap();
        }
        let button = |p: &mut Project, page: &str, f: &str| p.page(page).unwrap().child_ids(Some(f))[0].clone();
        let (b1, b2) = (button(&mut p, &a, &one), button(&mut p, &a, &two));
        // One leads to Two (they go together) and Two to Three (which stays).
        for (f, id, go) in [(&one, &b1, &two), (&two, &b2, &three)] {
            let r = OpsRequest { frame: f.clone(), rev: None, ops: vec![Op::SetLink { ids: vec![id.clone()], link: Entries(vec![("go".into(), Some(go.clone()))]) }], mutation_id: None };
            p.apply_ops(&a, &r, "agent:a").unwrap();
        }
        let c = p.create_component(&a, &b1, Some("Button"), "user:local").unwrap();
        let before = p.html(&a, &one, true).unwrap();

        let m = p.move_frames(&a, &b, &[two.clone(), one.clone()], "agent:a").unwrap();
        assert_eq!((m.frames.clone(), m.links), (vec![one.clone(), two.clone()], 1));
        assert_eq!(p.page(&a).unwrap().frames(), vec![three.clone()]);
        assert_eq!(p.page(&b).unwrap().frames(), vec![there, one.clone(), two.clone()]);
        assert_eq!(p.html(&b, &one, true).unwrap(), before);
        let spot = |p: &mut Project, f: &str| p.page(&b).unwrap().node(f).unwrap().frame.unwrap();
        let (x, y) = (spot(&mut p, &one), spot(&mut p, &two));
        assert_eq!((x.x, x.y, y.x, y.y), (50.0, 460.0, 550.0, 460.0));
        assert_eq!(p.component(&c.id).unwrap().page, b);
        // Ctrl+Z on the old page never brings back a second copy.
        while p.undo_latest(&a, "user:local").unwrap() {}
        assert!(!p.page(&a).unwrap().exists(&one));

        // Reopened, it is as it was left; and it can go back.
        let dir = p.dir.clone();
        drop(p);
        let mut p = Project::open(&dir).unwrap();
        assert_eq!(p.html(&b, &one, true).unwrap(), before);
        p.move_frames(&b, &a, std::slice::from_ref(&one), "user:local").unwrap();
        assert!(p.page(&a).unwrap().exists(&one) && !p.page(&b).unwrap().exists(&one));
    }

    #[test]
    fn a_page_with_a_draft_keeps_its_frames() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "S").unwrap();
        let (a, b) = (p.pages()[0].id.clone(), p.create_page("B").unwrap().id);
        let f = p.create_frame(&a, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 10.0, h: 10.0 }).unwrap();
        p.start_draft(&a, None, "agent:a").unwrap();
        assert!(p.move_frames(&a, &b, &[f], "user:local").unwrap_err().to_string().contains("draft"));
        assert!(p.move_frames(&a, &a, &[], "user:local").is_err());
    }
}
