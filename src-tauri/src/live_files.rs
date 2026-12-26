// SPDX-License-Identifier: AGPL-3.0-only
//! Designs edited as files (D-261): while the user has it on, the frames in `design/<project>/`
//! of the linked repo and the frames on the canvas follow each other. A file saved in an editor
//! changes its frame in about a second; a change on the canvas writes its file.
//!
//! Beryl keeps the text it last agreed on with each file, so it knows which side changed what
//! (`beryl_core::files`). Where both changed the same thing, the canvas stays, the file's version
//! waits here, and the user chooses.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use beryl_core::files::{self, Conflict};
use beryl_core::html::SerializeOpts;
use beryl_core::model::{FrameBox, Kind, TEXT_RUN_TAG};
use beryl_core::ops::{Op, OpsRequest, Position};
use beryl_core::page::Page;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager};

use crate::design_repo::{self as repo, Head};
use crate::documents::Workspace;

/// Edits from files are an agent's step to undo: Ctrl+Z takes them back.
const ORIGIN: &str = "agent:files";
const TICK: Duration = Duration::from_millis(700);
/// Larger files are not frames.
const MAX: u64 = 8 << 20;

type Stamp = (SystemTime, u64);

/// A frame's file as both sides last agreed on it.
#[derive(Default)]
struct Seen {
    rel: String,
    text: String,
    stamp: Option<Stamp>,
    /// The canvas revision `text` was written from; none before the first look.
    rev: Option<u64>,
}

/// One thing changed on both sides, waiting for the user.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Waiting {
    n: u32,
    frame: String,
    page: String,
    layer: String,
    c: Conflict,
}

/// What stays on this machine between runs.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    rels: BTreeMap<String, String>,
    css: String,
    waiting: Vec<Waiting>,
    next: u32,
}

#[derive(Default)]
struct Live {
    root: PathBuf,
    folder: String,
    frames: HashMap<String, Seen>,
    css: String,
    waiting: Vec<Waiting>,
    next: u32,
    /// File path → why its edits did not land.
    problems: BTreeMap<String, String>,
    /// Stamps from the last look: a file counts once it stops changing.
    settling: HashMap<String, Stamp>,
    /// Revisions from the last look, for the same reason.
    revs: HashMap<String, u64>,
    last: Option<FileEdit>,
    /// Pages with a version saved before their first edit from files.
    safe: HashSet<String>,
    problem: Option<String>,
}

#[derive(Default)]
pub struct LiveFiles {
    projects: Mutex<HashMap<String, Live>>,
    dir: PathBuf,
}

/// The last edit that came from a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FileEdit {
    pub frame: String,
    pub page: String,
    pub name: String,
    pub changes: u32,
    #[specta(type = f64)]
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FileChoice {
    pub n: u32,
    pub frame: String,
    pub page: String,
    /// The layer's name or text.
    pub layer: String,
    pub node: String,
    /// `text`, a CSS property, an attribute…
    pub what: String,
    pub file: String,
    pub canvas: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FileProblem {
    pub file: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatus {
    pub on: bool,
    /// The folder in the repo.
    pub folder: String,
    pub waiting: Vec<FileChoice>,
    pub problems: Vec<FileProblem>,
    pub last: Option<FileEdit>,
}

fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    m.is_file().then(|| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}

fn text_of(p: &Path) -> Result<String, String> {
    if std::fs::metadata(p).is_ok_and(|m| m.len() > MAX) {
        return Err("the file is too large".into());
    }
    std::fs::read_to_string(p).map(|t| t.replace("\r\n", "\n")).map_err(|e| e.to_string())
}

/// A layer's name for the user: its own, or its words.
fn label(pg: &Page, id: &str) -> String {
    let Some(n) = pg.node(id) else { return "A removed layer".into() };
    let words = n.name.clone().unwrap_or_else(|| pg.subtree(id).iter().filter_map(|i| pg.node(i)).map(|n| beryl_core::model::runs_text(&n.text)).find(|t| !t.trim().is_empty()).unwrap_or(n.tag));
    let words = words.trim();
    if words.chars().count() > 40 { format!("{}…", words.chars().take(39).collect::<String>()) } else { words.to_owned() }
}

impl LiveFiles {
    pub fn at(dir: PathBuf) -> LiveFiles {
        LiveFiles { projects: Mutex::default(), dir }
    }

    fn home(&self, project: &str) -> PathBuf {
        self.dir.join(project.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>())
    }

    /// What was agreed on before Beryl closed.
    fn load(&self, project: &str, live: &mut Live) {
        let home = self.home(project);
        let Some(k) = std::fs::read_to_string(home.join("state.json")).ok().and_then(|t| serde_json::from_str::<Kept>(&t).ok()) else { return };
        for (id, rel) in k.rels {
            if let Ok(text) = std::fs::read_to_string(home.join(format!("{id}.html"))) {
                live.frames.insert(id, Seen { rel, text, stamp: None, rev: None });
            }
        }
        (live.css, live.waiting, live.next) = (k.css, k.waiting, k.next);
    }

    fn keep(&self, project: &str, live: &Live, changed: &HashSet<String>) {
        let home = self.home(project);
        let _ = std::fs::create_dir_all(&home);
        for id in changed {
            let to = home.join(format!("{id}.html"));
            let _ = match live.frames.get(id) {
                Some(s) => std::fs::write(to, &s.text),
                None => std::fs::remove_file(to),
            };
        }
        let k = Kept { rels: live.frames.iter().map(|(i, s)| (i.clone(), s.rel.clone())).collect(), css: live.css.clone(), waiting: live.waiting.clone(), next: live.next };
        if let Ok(t) = serde_json::to_string(&k) {
            let _ = std::fs::write(home.join("state.json"), t);
        }
    }

    pub fn status(&self, ws: &Workspace, project: &str) -> LiveStatus {
        let on = ws.repo_link(project).is_some_and(|l| l.live_files);
        let all = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        let Some(l) = all.get(project).filter(|_| on) else { return LiveStatus { on, ..Default::default() } };
        let mut problems: Vec<FileProblem> = l.problems.iter().map(|(f, d)| FileProblem { file: f.clone(), detail: d.clone() }).collect();
        problems.extend(l.problem.iter().map(|d| FileProblem { file: l.folder.clone(), detail: d.clone() }));
        LiveStatus {
            on,
            folder: l.folder.clone(),
            waiting: l.waiting.iter().map(|w| FileChoice { n: w.n, frame: w.frame.clone(), page: w.page.clone(), layer: w.layer.clone(), node: w.c.id.clone(), what: w.c.what.clone(), file: w.c.file.clone(), canvas: w.c.canvas.clone() }).collect(),
            problems,
            last: l.last.clone(),
        }
    }

    /// Turns it on (the files become the canvas as it is now) or off (the files stay).
    pub fn set(&self, ws: &Workspace, project: &str, on: bool) -> Result<(), String> {
        let mut link = crate::repo::linked(ws, project)?;
        if link.live_files == on {
            return Ok(());
        }
        let mut all = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        all.remove(project);
        let home = self.home(project);
        if home.is_dir() {
            let _ = std::fs::remove_dir_all(&home);
        }
        if on {
            // Refused here when the folder is someone else's.
            repo::save(ws, project)?;
        }
        link.live_files = on;
        ws.set_repo_link(project, Some(&link))
    }

    /// The user's choice for one waiting change, or for all of them.
    pub fn choose(&self, ws: &Workspace, project: &str, n: Option<u32>, file: bool) -> Result<(), String> {
        let mut all = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        let live = all.get_mut(project).ok_or("editing as files is off")?;
        let (take, stay): (Vec<Waiting>, Vec<Waiting>) = std::mem::take(&mut live.waiting).into_iter().partition(|w| n.is_none_or(|n| n == w.n));
        live.waiting = stay;
        let mut failed = Ok(());
        if !file {
            // A deleted file is written again.
            for w in take.iter().filter(|w| w.c.what == "file") {
                live.frames.remove(&w.frame);
            }
        }
        if file {
            for w in take {
                let r = if w.c.what == "file" {
                    ws.with(project, |p| p.delete_frames(&w.page, ORIGIN, std::slice::from_ref(&w.frame)))
                } else {
                    ws.with(project, |p| p.apply_ops(&w.page, &OpsRequest { frame: w.frame.clone(), rev: None, ops: vec![w.c.op.clone()], mutation_id: None }, ORIGIN)).map(|_| ())
                };
                if r.is_err() {
                    failed = r.map_err(|e| format!("could not use the file's version: {e}"));
                    live.waiting.push(w);
                }
            }
        }
        self.keep(project, live, &HashSet::new());
        failed
    }

    /// One look at both sides of a project. Returns whether there is something new to show.
    pub fn sync(&self, ws: &Workspace, project: &str, settled: bool) -> Result<bool, String> {
        let link = crate::repo::linked(ws, project)?;
        let mut all = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        if !link.live_files {
            return Ok(all.remove(project).is_some());
        }
        let root = PathBuf::from(&link.path);
        if all.get(project).is_none_or(|l| l.root != root) {
            let mut live = Live { root, ..Default::default() };
            self.load(project, &mut live);
            all.insert(project.to_owned(), live);
        }
        let Some(live) = all.get_mut(project) else { return Ok(false) };
        let was = (live.waiting.len(), live.problems.clone(), live.last.clone(), live.problem.clone());
        let mut touched = HashSet::new();
        let r = live.look(ws, project, settled, &mut touched);
        live.problem = r.err();
        if !touched.is_empty() || was.0 != live.waiting.len() {
            self.keep(project, live, &touched);
        }
        Ok(was != (live.waiting.len(), live.problems.clone(), live.last.clone(), live.problem.clone()))
    }
}

/// A frame on the canvas at this look.
struct There {
    page: String,
    page_name: String,
    rev: u64,
}

impl Live {
    fn look(&mut self, ws: &Workspace, project: &str, settled: bool, touched: &mut HashSet<String>) -> Result<(), String> {
        let (folder, dir, name, css, mut there) = ws.with(project, |p| {
            let info = p.info();
            let drafts: Vec<String> = p.drafts().into_iter().map(|d| d.page).collect();
            let css = p.design_css().replace('}', "}\n");
            let mut there = HashMap::new();
            for page in p.pages().into_iter().filter(|x| !drafts.contains(&x.id)) {
                let pg = p.page(&page.id)?;
                for f in pg.frames() {
                    let rev = pg.rev(&f);
                    there.insert(f, There { page: page.id.clone(), page_name: page.name.clone(), rev });
                }
            }
            Ok((format!("design/{}", repo::slug(&info.name)), PathBuf::from(info.path), info.name, css, there))
        })?;
        self.folder = folder;
        let base = self.root.join(&self.folder);
        if !self.root.is_dir() {
            return Err("the linked repo is not there now".into());
        }
        // Just turned on: the files are written before anything in them counts as an edit.
        let first = self.frames.is_empty();
        if !first {
            self.take_files(ws, project, &base, &mut there, settled, touched)?;
        }
        self.put_files(ws, project, &base, &there, (dir, name, css), settled || first, touched)
    }

    /// Whether the file at `rel` changed since the last look and has stopped changing.
    fn ready(&mut self, base: &Path, rel: &str, known: Option<Stamp>, settled: bool) -> Option<Stamp> {
        let s = stamp(&base.join(rel))?;
        if Some(s) == known {
            self.settling.remove(rel);
            return None;
        }
        if settled || self.settling.insert(rel.to_owned(), s) == Some(s) {
            self.settling.remove(rel);
            return Some(s);
        }
        None
    }

    fn take_files(&mut self, ws: &Workspace, project: &str, base: &Path, there: &mut HashMap<String, There>, settled: bool, touched: &mut HashSet<String>) -> Result<(), String> {
        let ids: Vec<String> = self.frames.keys().filter(|i| there.contains_key(*i)).cloned().collect();
        let known: HashSet<String> = self.frames.values().map(|s| s.rel.clone()).collect();
        for id in ids {
            let (rel, was) = { let s = &self.frames[&id]; (s.rel.clone(), s.stamp) };
            if !base.join(&rel).exists() {
                self.file_gone(&id, &rel, &there[&id], base);
                continue;
            }
            // Back again, by Git or by hand.
            self.waiting.retain(|w| !(w.frame == id && w.c.what == "file"));
            let Some(now) = self.ready(base, &rel, was, settled) else { continue };
            let text = match text_of(&base.join(&rel)) {
                Ok(t) => t,
                Err(e) => {
                    self.problems.insert(rel, e);
                    continue;
                }
            };
            if text == self.frames[&id].text {
                self.problems.remove(&rel);
            } else if let Err(e) = self.take(ws, project, &id, &there[&id], &text, touched) {
                self.problems.insert(rel, e);
            } else {
                self.problems.remove(&rel);
            }
            if let Some(s) = self.frames.get_mut(&id) {
                s.stamp = Some(now);
            }
        }
        // New files: frames someone wrote by hand.
        let mut fresh = vec![];
        for d in std::fs::read_dir(base).into_iter().flatten().flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_dir()) && d.file_name() != "assets") {
            for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_file())) {
                let rel = format!("{}/{}", d.file_name().to_string_lossy(), f.file_name().to_string_lossy());
                if rel.ends_with(".html") && !known.contains(&rel) {
                    fresh.push(rel);
                }
            }
        }
        for rel in fresh {
            // One that did not work waits until it is saved again.
            if self.problems.contains_key(&rel) && self.settling.get(&rel).copied() == stamp(&base.join(&rel)) {
                continue;
            }
            let Some(now) = self.ready(base, &rel, None, settled) else { continue };
            let r = text_of(&base.join(&rel)).and_then(|t| self.add(ws, project, &rel, &t, there, touched));
            match r {
                // The frame's own file name comes with the next write, which removes this one.
                Ok(id) => {
                    self.problems.remove(&rel);
                    if let Some(s) = self.frames.get_mut(&id) {
                        (s.rel, s.stamp) = (rel, Some(now));
                    }
                }
                Err(e) => {
                    self.problems.insert(rel.clone(), e);
                    self.settling.insert(rel, now);
                }
            }
        }
        self.problems.retain(|rel, _| rel == "design.css" || base.join(rel).exists());
        Ok(())
    }

    /// A file that was deleted: the frame stays until the user says so.
    fn file_gone(&mut self, id: &str, rel: &str, t: &There, base: &Path) {
        if self.waiting.iter().any(|w| w.frame == id && w.c.what == "file") || !base.is_dir() {
            return;
        }
        let name = repo::read(&self.frames[id].text).map_or_else(|| rel.to_owned(), |(h, ..)| h.name);
        self.next += 1;
        let c = Conflict { id: id.to_owned(), what: "file".into(), file: "deleted".into(), canvas: "still there".into(), op: Op::Delete { ids: vec![] } };
        self.waiting.push(Waiting { n: self.next, frame: id.to_owned(), page: t.page.clone(), layer: name, c });
    }

    /// A version to go back to, once per page and run.
    fn guard(&mut self, ws: &Workspace, project: &str, page: &str) {
        if self.safe.insert(page.to_owned()) {
            let _ = ws.with(project, |p| p.checkpoint(page, "version", Some("Before edits from files"), Some(ORIGIN)));
        }
    }

    fn done(&mut self, frame: &str, page: &str, name: &str, changes: usize) {
        self.last = Some(FileEdit { frame: frame.to_owned(), page: page.to_owned(), name: name.to_owned(), changes: changes as u32, at: beryl_core::store::now_ms() });
    }

    /// Brings one edited file onto its frame.
    fn take(&mut self, ws: &Workspace, project: &str, id: &str, t: &There, text: &str, touched: &mut HashSet<String>) -> Result<(), String> {
        let (head, _, body) = repo::read(text).ok_or("the first lines Beryl wrote (its comment and <style>) were changed. Put them back")?;
        let (old, _, was) = repo::read(&self.frames[id].text).ok_or("Beryl's copy of this file is damaged")?;
        if head.id != id {
            return Err("the id in its first line was changed. Put it back".into());
        }
        let box_changed = (head.w, head.h) != (old.w, old.h) && [head.w, head.h].iter().all(|v| (1.0..=20_000.0).contains(v));
        let renamed = head.name != old.name && !head.name.trim().is_empty();
        self.guard(ws, project, &t.page);
        // Read, merged and written under one lock, so nothing the user does falls in between.
        let (m, names) = ws.with(project, |p| {
            let pg = p.page(&t.page)?;
            let now = pg.html(id, SerializeOpts { meta: true });
            let loose = |parent: &str, n: usize| pg.child_ids(Some(parent)).into_iter().filter(|k| pg.node(k).is_some_and(|d| d.kind == Kind::Text && d.tag == TEXT_RUN_TAG)).nth(n);
            let m = match files::merge(&was, &body, &now, &loose) {
                Ok(m) => m,
                Err(e) => return Ok(Err(e)),
            };
            let names: Vec<String> = m.conflicts.iter().map(|c| label(pg, &c.id)).collect();
            if !m.ops.is_empty() {
                p.apply_ops(&t.page, &OpsRequest { frame: id.to_owned(), rev: None, ops: m.ops.clone(), mutation_id: None }, ORIGIN)?;
            }
            if box_changed || renamed {
                let Some(mut b) = p.page(&t.page)?.node(id).and_then(|n| n.frame) else { return Ok(Ok((m, names))) };
                if box_changed {
                    (b.w, b.h) = (head.w, head.h);
                }
                p.update_frame(&t.page, ORIGIN, id, b, renamed.then_some(Some(head.name.trim())))?;
            }
            Ok(Ok((m, names)))
        })??;
        let changes = m.ops.len() + usize::from(box_changed) + usize::from(renamed);
        for (c, layer) in m.conflicts.into_iter().zip(names) {
            // A newer version of the same thing takes the place of the one that waits.
            self.waiting.retain(|w| !(w.frame == id && w.c.id == c.id && w.c.what == c.what));
            self.next += 1;
            self.waiting.push(Waiting { n: self.next, frame: id.to_owned(), page: t.page.clone(), layer, c });
        }
        if changes > 0 {
            self.done(id, &t.page, head.name.trim(), changes);
        }
        // Agreed: the canvas is written back next, with ids for what is new.
        if let Some(s) = self.frames.get_mut(id) {
            s.text = text.to_owned();
            s.rev = None;
        }
        touched.insert(id.to_owned());
        Ok(())
    }

    /// A new file becomes a new frame. Beryl's first line is optional: without it the file is
    /// plain HTML, named by its file name and placed on the page its folder names.
    fn add(&mut self, ws: &Workspace, project: &str, rel: &str, text: &str, there: &mut HashMap<String, There>, touched: &mut HashSet<String>) -> Result<String, String> {
        let (folder, file) = rel.split_once('/').ok_or("put the file in a page's folder")?;
        let (head, body) = match repo::read(text) {
            Some((h, _, b)) => (Some(h), b),
            None => (None, text.to_owned()),
        };
        // The same frame under another file name (a rename on disk) is still that frame.
        if let Some(h) = &head
            && let Some(t) = there.get(&h.id)
            && self.waiting.iter().any(|w| w.frame == h.id && w.c.what == "file")
        {
            self.waiting.retain(|w| !(w.frame == h.id && w.c.what == "file"));
            self.take(ws, project, &h.id, t, text, touched)?;
            return Ok(h.id.clone());
        }
        let name = head.as_ref().map(|h| h.name.clone()).unwrap_or_else(|| {
            let s = file.trim_end_matches(".html").replace(['-', '_'], " ");
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or(s)
        });
        // Beryl's own wrapper is the frame itself; its inside is what goes in.
        let parsed = beryl_core::sanitize::parse(&body);
        if parsed.roots.is_empty() {
            return Err("there is nothing to draw in this file".into());
        }
        let page = ws.with(project, |p| {
            let drafts: Vec<String> = p.drafts().into_iter().map(|d| d.page).collect();
            Ok(p.pages().into_iter().find(|x| !drafts.contains(&x.id) && repo::slug(&x.name) == folder).map(|x| (x.id, x.name)))
        })?;
        let (page, page_name) = page.ok_or_else(|| format!("no page is called {folder}. Put the file in a folder named like a page"))?;
        self.guard(ws, project, &page);
        let (w, h) = head.as_ref().map_or((1440.0, 900.0), |h| (h.w.clamp(1.0, 20_000.0), h.h.clamp(1.0, 20_000.0)));
        let id = ws.with(project, |p| {
            let pg = p.page(&page)?;
            let boxes: Vec<FrameBox> = pg.frames().iter().filter_map(|f| pg.node(f).and_then(|n| n.frame)).collect();
            let x = boxes.iter().map(|b| b.x + b.w).fold(f64::NEG_INFINITY, f64::max);
            let y = boxes.iter().map(|b| b.y).fold(f64::INFINITY, f64::min);
            let at = if boxes.is_empty() { FrameBox { x: 0.0, y: 0.0, w, h } } else { FrameBox { x: x + 80.0, y, w, h } };
            // The id it had, unless this is a copy of a frame that is here.
            let want = head.as_ref().map(|h| h.id.as_str()).filter(|i| !there.contains_key(*i));
            p.create_frame_as(&page, ORIGIN, want, Some(name.trim()), at)
        })?;
        let filled = ws.with(project, |p| {
            let now = p.page(&page)?.html(&id, SerializeOpts { meta: true });
            // Beryl's own wrapper is the frame: its styles go on the frame, its inside goes in it.
            let ops = match &head {
                Some(h) => match files::merge(&now, &body.replacen(&format!("data-b-id=\"{}\"", h.id), &format!("data-b-id=\"{id}\""), 1), &now, &|_, _| None) {
                    Ok(m) => m.ops,
                    Err(e) => return Ok(Err(e)),
                },
                None => vec![Op::InsertHtml { parent: id.clone(), html: body.clone(), position: Position::Last }],
            };
            if !ops.is_empty() {
                p.apply_ops(&page, &OpsRequest { frame: id.clone(), rev: None, ops, mutation_id: None }, ORIGIN)?;
            }
            Ok(Ok(p.page(&page)?.rev(&id)))
        });
        let rev = match filled.and_then(|r| r) {
            Ok(rev) => rev,
            Err(e) => {
                let _ = ws.with(project, |p| p.delete_frames(&page, ORIGIN, std::slice::from_ref(&id)));
                return Err(e);
            }
        };
        self.done(&id, &page, name.trim(), 1);
        there.insert(id.clone(), There { page, page_name, rev });
        self.frames.insert(id.clone(), Seen { rel: rel.to_owned(), text: text.to_owned(), stamp: None, rev: None });
        touched.insert(id.clone());
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    fn put_files(&mut self, ws: &Workspace, project: &str, base: &Path, there: &HashMap<String, There>, (dir, name, css): (PathBuf, String, String), settled: bool, touched: &mut HashSet<String>) -> Result<(), String> {
        let css_now = std::fs::read_to_string(base.join("design.css")).map(|t| t.replace("\r\n", "\n")).unwrap_or_default();
        if !css_now.is_empty() && css_now != self.css && css_now != css && !self.css.is_empty() {
            self.problems.insert("design.css".into(), "it is written from your tokens. Change them in Beryl".into());
        } else {
            self.problems.remove("design.css");
        }
        let restyled = css != self.css;
        // A frame is written once its revision holds still, so a drag writes one file, not fifty.
        let mut due: Vec<(String, String, String)> = vec![];
        for (id, t) in there {
            // Held as it is on disk: a file with a problem, or a deleted one the user has not
            // decided on.
            if self.frames.get(id).is_some_and(|s| self.problems.contains_key(&s.rel)) || self.waiting.iter().any(|w| w.frame == *id && w.c.what == "file") {
                continue;
            }
            let still = self.revs.insert(id.clone(), t.rev) == Some(t.rev);
            let seen = self.frames.get(id);
            let moved = seen.is_some_and(|s| !s.rel.starts_with(&format!("{}/", repo::slug(&t.page_name))));
            if (seen.is_none_or(|s| s.rev != Some(t.rev)) || moved || restyled) && (still || settled || seen.is_some_and(|s| s.rev.is_none())) {
                due.push((id.clone(), t.page.clone(), t.page_name.clone()));
            }
        }
        let gone: Vec<String> = self.frames.keys().filter(|i| !there.contains_key(*i)).cloned().collect();
        if due.is_empty() && gone.is_empty() && !restyled {
            return Ok(());
        }
        let tokens = ws.with(project, |p| Ok(p.tokens()))?;
        let mut write: HashMap<String, (String, String, u64)> = HashMap::new();
        for few in due.chunks(6) {
            // A few at a time, so nobody waits for the project behind a long write.
            ws.with(project, |p| {
                for (id, page, page_name) in few {
                    let pg = p.page(page)?;
                    if let Some((rel, text)) = repo::frame_file(pg, page_name, id, &tokens) {
                        write.insert(id.clone(), (rel, text, pg.rev(id)));
                    }
                }
                Ok(())
            })?;
        }
        // A file saved in this moment, or while Beryl was closed, is read first.
        let mut out = BTreeMap::new();
        let mut held = HashSet::new();
        for (id, s) in self.frames.iter().filter(|(i, _)| there.contains_key(*i)) {
            let at = base.join(&s.rel);
            let edited = match s.stamp {
                None => text_of(&at).is_ok_and(|t| t != s.text),
                was => at.exists() && stamp(&at) != was,
            };
            if edited || self.problems.contains_key(&s.rel) || !at.exists() && s.stamp.is_some() {
                held.insert(id.clone());
                if let Ok(t) = text_of(&at) {
                    out.insert(s.rel.clone(), t);
                }
            } else if !write.contains_key(id) {
                out.insert(s.rel.clone(), s.text.clone());
            }
        }
        for (id, (rel, text, _)) in write.iter().filter(|(i, _)| !held.contains(*i)) {
            // Someone's own line breaks stay when nothing else differs.
            let same = self.frames.get(id).filter(|s| s.rel == *rel && s.stamp.is_some()).and_then(|s| Some((repo::read(&s.text)?, repo::read(text)?))).is_some_and(|(a, b): ((Head, String, String), (Head, String, String))| a.0 == b.0 && a.1 == b.1 && files::same(&a.2, &b.2));
            out.insert(rel.clone(), if same { self.frames[id].text.clone() } else { text.clone() });
        }
        let pictures = repo::pictures(out.values().map(String::as_str));
        let mut all = out;
        all.insert("design.css".into(), css.clone());
        let d = repo::Design { folder: self.folder.clone(), files: all, pictures, dir, id: project.to_owned(), name };
        repo::write(&self.root, &d)?;
        self.css = css;
        for id in gone {
            self.frames.remove(&id);
            self.revs.remove(&id);
            self.waiting.retain(|w| w.frame != id);
            touched.insert(id);
        }
        for (id, (rel, _, rev)) in write.into_iter().filter(|(i, _)| !held.contains(i)) {
            let text = d.files.get(&rel).cloned().unwrap_or_default();
            let s = Seen { stamp: stamp(&base.join(&rel)), rel, text, rev: Some(rev) };
            // A file someone named themselves gives way to the frame's own.
            if let Some(old) = self.frames.insert(id.clone(), s)
                && old.rel != self.frames[&id].rel
                && repo::inside(&old.rel)
                && !self.frames.values().any(|s| s.rel == old.rel)
            {
                let _ = std::fs::remove_file(base.join(&old.rel));
            }
            touched.insert(id);
        }
        Ok(())
    }
}

/// Watches both sides while a project has it on. Nothing runs for the others.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut idle = 0u32;
        loop {
            std::thread::sleep(TICK);
            idle += 1;
            let ws = app.state::<Arc<Workspace>>().inner().clone();
            let live = app.state::<Arc<LiveFiles>>().inner().clone();
            // With nothing on, a look at the links every 3 s is enough.
            let any = !live.projects.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
            if !any && !idle.is_multiple_of(4) {
                continue;
            }
            for p in ws.open_projects() {
                if ws.repo_link(&p.id).is_some_and(|l| l.live_files) && live.sync(&ws, &p.id, false).unwrap_or(true) {
                    changed(&app, &p.id);
                }
            }
        }
    });
}

fn changed(app: &AppHandle, project: &str) {
    crate::design::changed(app, project, "files");
    let _ = app.emit("live-files", project);
}

async fn off<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&Workspace, &LiveFiles) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<Arc<Workspace>>(), &app.state::<Arc<LiveFiles>>())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
#[specta::specta]
pub async fn live_files_status(app: AppHandle, project: String) -> Result<LiveStatus, String> {
    off(app, move |ws, l| Ok(l.status(ws, &project))).await
}

#[tauri::command]
#[specta::specta]
pub async fn live_files_set(app: AppHandle, project: String, on: bool) -> Result<LiveStatus, String> {
    off(app, move |ws, l| {
        l.set(ws, &project, on)?;
        l.sync(ws, &project, true)?;
        Ok(l.status(ws, &project))
    })
    .await
}

/// `n` is one waiting change, or none for all of them.
#[tauri::command]
#[specta::specta]
pub async fn live_files_choose(app: AppHandle, project: String, n: Option<u32>, file: bool) -> Result<LiveStatus, String> {
    off(app, move |ws, l| {
        l.choose(ws, &project, n, file)?;
        l.sync(ws, &project, true)?;
        Ok(l.status(ws, &project))
    })
    .await
}

#[cfg(test)]
#[path = "live_files_tests.rs"]
mod tests;
