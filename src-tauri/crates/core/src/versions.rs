// SPDX-License-Identifier: AGPL-3.0-only
//! Versions of one element (D-263): a hero in three takes, in the same place on the same screen.
//! They are siblings linked `version: <group>.<number>`, one shown and the rest hidden, so undo,
//! sync, export and every other tool see ordinary layers. Keeping one deletes the others.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::components::link;
use crate::model::Kind;
use crate::ops::{Entries, Op, OpsRequest, Position};
use crate::project::{Project, ProjectError, Result};

pub const MOST: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: String,
    pub name: String,
    pub shown: bool,
}

/// Where the first version stands; a new one without a place of its own takes it over.
const PLACE: &[&str] = &["position", "left", "top", "right", "bottom", "inset", "z-index", "grid-area", "grid-column", "grid-row", "align-self", "justify-self", "order", "flex", "flex-grow", "flex-shrink", "flex-basis", "width"];

fn invalid<T>(m: impl Into<String>) -> Result<T> {
    Err(ProjectError::Invalid(m.into()))
}

impl Project {
    /// The versions `id` is one of, in order; empty when it is not.
    pub fn versions(&mut self, page_id: &str, id: &str) -> Result<Vec<Version>> {
        let pg = self.page(page_id)?;
        let Some(group) = pg.node(id).and_then(|n| link(&n, "version").and_then(|v| v.split_once('.')).map(|(g, _)| g.to_owned())) else { return Ok(vec![]) };
        let Some(Some(parent)) = pg.parent(id) else { return Ok(vec![]) };
        let mut out: Vec<(u32, Version)> = pg
            .child_ids(Some(&parent))
            .into_iter()
            .filter_map(|k| {
                let n = pg.node(&k)?;
                let (g, i) = link(&n, "version")?.split_once('.')?;
                let i: u32 = i.parse().ok().filter(|_| g == group)?;
                Some((i, Version { name: n.name.clone().unwrap_or_else(|| format!("Version {i}")), shown: !n.hidden, id: k }))
            })
            .collect();
        out.sort_by_key(|v| v.0);
        Ok(out.into_iter().map(|v| v.1).collect())
    }

    /// Adds versions beside `id`: each with a name and HTML (one element), or a copy of `id` to
    /// change when it has none. The first of them is shown. Returns all versions.
    pub fn add_versions(&mut self, page_id: &str, id: &str, add: &[(Option<String>, Option<String>)], origin: &str) -> Result<Vec<Version>> {
        let pg = self.page(page_id)?;
        let Some(node) = pg.node(id) else {
            let m = pg.missing(id);
            return invalid(m);
        };
        let frame = pg.frame_of(id).unwrap_or_default();
        if node.kind == Kind::Frame {
            return invalid("versions are of one element inside a frame; for a whole screen use duplicate_frames or start_draft");
        }
        let have = self.versions(page_id, id)?;
        if add.is_empty() || have.len().max(1) + add.len() > MOST {
            return invalid(format!("an element has 2 to {MOST} versions"));
        }
        let group = link(&node, "version").and_then(|v| v.split_once('.')).map_or_else(|| crate::id::token(6), |(g, _)| g.to_owned());
        let mut next = 1;
        if have.is_empty() {
            next = 2;
        } else {
            let pg = self.page(page_id)?;
            for v in &have {
                let n = pg.node(&v.id).and_then(|n| link(&n, "version").and_then(|v| v.split_once('.')).and_then(|(_, i)| i.parse::<u32>().ok())).unwrap_or(0);
                next = next.max(n + 1);
            }
        }
        let req = |ops: Vec<Op>| OpsRequest { frame: frame.clone(), rev: None, ops, mutation_id: None };
        let tag = |id: &str, n: u32| Op::SetLink { ids: vec![id.to_owned()], link: Entries(vec![("version".into(), Some(format!("{group}.{n}")))]) };
        self.as_one(page_id, origin, |p| {
            let mut last = have.last().map_or(id.to_owned(), |v| v.id.clone());
            let mut first = None;
            if have.is_empty() {
                p.apply_ops(page_id, &req(vec![tag(id, 1)]), origin)?;
            }
            for (name, html) in add {
                let new = match html {
                    Some(h) => {
                        let parent = p.parent_of(page_id, id)?;
                        let r = p.apply_ops(page_id, &req(vec![Op::InsertHtml { parent, html: h.clone(), position: Position::After(last.clone()) }]), origin)?;
                        let pg = p.page(page_id)?;
                        let tops: Vec<String> = r.created.iter().filter(|c| pg.parent(c).flatten() == pg.parent(id).flatten()).cloned().collect();
                        match tops.as_slice() {
                            [one] => one.clone(),
                            _ => return invalid("each version is one element: wrap it in a single tag"),
                        }
                    }
                    None => {
                        let r = p.apply_ops(page_id, &req(vec![Op::Duplicate { id: id.to_owned(), position: Some(Position::After(last.clone())) }]), origin)?;
                        r.id_map.iter().find(|(a, _)| a == id).map(|(_, b)| b.clone()).ok_or_else(|| ProjectError::Invalid("could not copy the element".into()))?
                    }
                };
                let mine = p.page(page_id)?.node(&new).map(|n| n.style).unwrap_or_default();
                let place: Vec<(String, Option<String>)> = node.style.iter().filter(|(k, _)| PLACE.contains(&k.as_str()) && !mine.iter().any(|(m, _)| m == k)).map(|(k, v)| (k.clone(), Some(v.clone()))).collect();
                let mut ops = vec![tag(&new, next), Op::Rename { id: new.clone(), name: Some(name.clone().map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Version {next}"))) }];
                if html.is_some() && !place.is_empty() {
                    ops.push(Op::SetStyles { id: new.clone(), styles: Entries(place) });
                }
                p.apply_ops(page_id, &req(ops), origin)?;
                first.get_or_insert(new.clone());
                last = new;
                next += 1;
            }
            p.show_version(page_id, first.as_deref().unwrap_or(id), origin)
        })?;
        self.versions(page_id, id)
    }

    fn parent_of(&mut self, page_id: &str, id: &str) -> Result<String> {
        self.page(page_id)?.parent(id).flatten().ok_or_else(|| ProjectError::Invalid("the element is gone".into()))
    }

    /// Shows one version and hides the others.
    pub fn show_version(&mut self, page_id: &str, id: &str, origin: &str) -> Result<()> {
        let all = self.versions(page_id, id)?;
        if all.is_empty() {
            return invalid("this layer has no versions");
        }
        let ops: Vec<Op> = all.iter().filter(|v| v.shown != (v.id == id)).map(|v| Op::SetFlags { id: v.id.clone(), hidden: Some(v.id != id), locked: None }).collect();
        if !ops.is_empty() {
            let frame = self.page(page_id)?.frame_of(id).unwrap_or_default();
            self.apply_ops(page_id, &OpsRequest { frame, rev: None, ops, mutation_id: None }, origin)?;
        }
        Ok(())
    }

    /// Keeps one version as an ordinary layer and deletes the others.
    pub fn keep_version(&mut self, page_id: &str, id: &str, origin: &str) -> Result<()> {
        let all = self.versions(page_id, id)?;
        if all.is_empty() {
            return invalid("this layer has no versions");
        }
        let frame = self.page(page_id)?.frame_of(id).unwrap_or_default();
        let gone: Vec<String> = all.iter().filter(|v| v.id != id).map(|v| v.id.clone()).collect();
        let mut ops = vec![Op::SetFlags { id: id.to_owned(), hidden: Some(false), locked: None }, Op::SetLink { ids: vec![id.to_owned()], link: Entries(vec![("version".into(), None)]) }];
        if !gone.is_empty() {
            ops.push(Op::Delete { ids: gone });
        }
        self.apply_ops(page_id, &OpsRequest { frame, rev: None, ops, mutation_id: None }, origin)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::SerializeOpts;
    use crate::model::FrameBox;

    #[test]
    fn versions_stand_in_one_place_and_one_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "V").unwrap();
        let page = p.pages()[0].id.clone();
        let f = p.create_frame(&page, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
        let ins = Op::InsertHtml { parent: f.clone(), html: r#"<div data-b-name="Hero" style="position: absolute; top: 40px"><h1>One</h1></div><p>Below</p>"#.into(), position: Position::Last };
        p.apply_ops(&page, &OpsRequest { frame: f.clone(), rev: None, ops: vec![ins], mutation_id: None }, "agent:a").unwrap();
        let hero = p.page(&page).unwrap().child_ids(Some(&f))[0].clone();
        let before = p.html(&page, &f, true).unwrap();
        let v = p.add_versions(&page, &hero, &[(Some("Big photo".into()), Some("<section><h1>Two</h1></section>".into())), (None, None)], "agent:a").unwrap();
        assert_eq!(v.iter().map(|v| (v.name.as_str(), v.shown)).collect::<Vec<_>>(), [("Hero", false), ("Big photo", true), ("Version 3", false)]);
        let h = p.html(&page, &f, true).unwrap();
        assert!(h.contains("<section") && h.contains("top: 40px") && h.find("Below") > h.find("Two"), "{h}");
        assert_eq!(p.page(&page).unwrap().node(&v[1].id).unwrap().style.iter().filter(|(k, _)| k == "top").count(), 1);
        // One Ctrl+Z takes the whole set back, one redo brings it again.
        p.undo_latest(&page, "user:local").unwrap();
        assert_eq!(p.html(&page, &f, true).unwrap(), before);
        p.redo_latest(&page).unwrap();
        assert_eq!(p.html(&page, &f, true).unwrap(), h);
        p.undo(&page, "agent:a").unwrap();
        assert_eq!(p.html(&page, &f, true).unwrap(), before);
        p.redo(&page, "agent:a").unwrap();
        assert_eq!(p.html(&page, &f, true).unwrap(), h);
        p.show_version(&page, &v[2].id, "agent:a").unwrap();
        assert!(p.versions(&page, &hero).unwrap()[2].shown);
        p.keep_version(&page, &v[1].id, "agent:a").unwrap();
        let end = p.page(&page).unwrap().html(&f, SerializeOpts { meta: true });
        assert!(end.contains("Two") && !end.contains("One") && !end.contains("data-b-version") && !end.contains("data-b-hidden"), "{end}");
    }

    #[test]
    fn a_frame_or_two_elements_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "V").unwrap();
        let page = p.pages()[0].id.clone();
        let f = p.create_frame(&page, "user:local", None, FrameBox { x: 0.0, y: 0.0, w: 400.0, h: 300.0 }).unwrap();
        assert!(p.add_versions(&page, &f, &[(None, None)], "agent:a").is_err());
    }
}
