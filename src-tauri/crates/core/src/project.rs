// SPDX-License-Identifier: AGPL-3.0-only
//! A project on disk (BUILD §5): `<Name>.beryl/` holding `project.json`, `beryl.db`, `assets/`
//! and `exports/`, so a project can live inside a git repo.
//!
//! The project owns the store, the project doc (page list, claims and the other shared maps of
//! ARCHITECTURE §2.1) and the pages, loaded on first use. Every write goes through here so it is
//! persisted (update log + ops log), compacted, and broadcast as a `DocPatch` to subscribers.

use crate::components::{self as comp, Component, l as cl};
use crate::design::{self, Mode, Screen, Theme, Token};
use crate::memory::{self, Brief, Decision, Pin, Rule, RuleStatus, StyleGuide};
use crate::history::{self, NodeChange, Snapshot};
use crate::html::SerializeOpts;
use crate::model::{FrameBox, NodeData};
use crate::ops::{self, Claims, OpsError, OpsRequest, OpsResult};
use crate::page::{Changes, Page, TreeLine, author_of, is_beryl_origin};
use crate::tasks::Task;
use crate::taste;
use crate::store::{Checkpoint, LogEntry, Store, StoreError, ThreadSummary, now_ms};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use yrs::updates::decoder::Decode;
use yrs::{Any, Doc, Map, MapPrelim, MapRef, Out, ReadTxn, StateVector, Transact, Update};

pub const FORMAT: u32 = 1;
pub const PROJECT_PAGE: &str = "project";
/// Compact a page's log into a snapshot every N updates (ARCHITECTURE §2.6).
pub const SNAPSHOT_EVERY: u32 = 500;
/// Fold tails of at least this many updates when compacting in the background.
pub const COMPACT_TAIL_THRESHOLD: i64 = 50;
/// How long a mutation id is remembered (ARCHITECTURE §3).
pub const MUTATION_TTL_MS: i64 = 10 * 60 * 1000;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Store(#[from] StoreError),
    #[error("project.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0} already exists")]
    Exists(String),
    #[error("{0} is not a Beryl project (no project.json)")]
    NotAProject(String),
    #[error("no page {0}")]
    NoPage(String),
    #[error("no frame {0}")]
    NoFrame(String),
    #[error("no checkpoint {0}")]
    NoCheckpoint(String),
    #[error("{0}")]
    Ops(#[from] OpsError),
    #[error("stored history is damaged: {0}")]
    Doc(String),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, ProjectError>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFile {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub created: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub id: String,
    pub name: String,
    pub order: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FrameRev {
    pub frame: String,
    pub rev: u32,
}

/// Node-level changes for every open view (D-008): whole nodes that were created or changed,
/// and ids that were removed. Views key their DOM by `data-b-id` and never receive HTML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DocPatch {
    pub page: String,
    pub frames: Vec<FrameRev>,
    pub put: Vec<NodeData>,
    pub del: Vec<String>,
}

/// A view's patch sink; it returns false once the view is gone, and is then dropped.
pub type Subscriber = Box<dyn Fn(&DocPatch) -> bool + Send>;

/// A multiplayer sync sink notified with `(doc_id, origin, raw_yrs_v1_update)` on every write.
/// Returns false once the session ends, and is then dropped.
pub type SyncSink = Box<dyn Fn(&str, &str, &[u8]) -> bool + Send>;

/// A claim on a subtree (ARCHITECTURE §2.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    pub node: String,
    pub owner: String,
    #[specta(type = f64)]
    pub until: i64,
}

/// File-system-safe folder name for a project.
pub fn folder_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(['.', ' ']).to_owned();
    let base = if cleaned.is_empty() {
        "Untitled".to_owned()
    } else if reserved_on_windows(&cleaned) {
        // "CON.beryl" is still the console device on Windows: keep the name, make the folder legal.
        format!("{cleaned}-")
    } else {
        cleaned
    };
    format!("{base}.beryl")
}

/// Windows device names (CON, PRN, AUX, NUL, COM1–9, LPT1–9), which no file or folder can use,
/// whatever follows a dot.
fn reserved_on_windows(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
}

#[cfg(test)]
mod folder_name_tests {
    use super::folder_name;

    #[test]
    fn windows_device_names_get_a_legal_folder() {
        assert_eq!(folder_name("CON"), "CON-.beryl");
        assert_eq!(folder_name("nul"), "nul-.beryl");
        assert_eq!(folder_name("com1"), "com1-.beryl");
        assert_eq!(folder_name("Console"), "Console.beryl");
        assert_eq!(folder_name("COM0"), "COM0.beryl");
        assert_eq!(folder_name("a/b:c?"), "a-b-c-.beryl");
    }
}

/// The project-wide CRDT doc: pages, claims, and the shared maps later steps fill in.
pub struct ProjectDoc {
    doc: Doc,
    pages: MapRef,
    claims: MapRef,
    tasks: MapRef,
    pending: PendingUpdates,
}

type PendingUpdates = Arc<Mutex<Vec<(Option<String>, Vec<u8>)>>>;

pub const PROJECT_MAPS: &[&str] = &[
    "pages",
    "claims",
    "tokens",
    "components",
    "tastes",
    "guidelines",
    "decisions",
    "comments",
    "annotations",
    "tasks",
    "links",
    "screens",
    "modes",
    "drafts",
    "brief",
    "pins",
    "rules",
    "libraries",
    "motions",
    "dials",
];

impl ProjectDoc {
    fn attach_observer(doc: &Doc, pending: &PendingUpdates) {
        let p = pending.clone();
        doc.observe_update_v1("beryl-store", move |txn, e| {
            let o = txn
                .origin()
                .and_then(|o| std::str::from_utf8(o.as_ref()).ok().map(str::to_owned));
            p.lock().expect("pending").push((o, e.update.clone()));
        })
        .expect("no transaction open");
    }

    fn new() -> ProjectDoc {
        let doc = Doc::with_options(yrs::Options {
            offset_kind: yrs::OffsetKind::Utf16,
            ..yrs::Options::default()
        });
        for m in PROJECT_MAPS {
            doc.get_or_insert_map(*m);
        }
        let pages = doc.get_or_insert_map("pages");
        let claims = doc.get_or_insert_map("claims");
        let tasks = doc.get_or_insert_map("tasks");
        let pending: PendingUpdates = Arc::default();
        ProjectDoc::attach_observer(&doc, &pending);
        ProjectDoc {
            doc,
            pages,
            claims,
            tasks,
            pending,
        }
    }

    fn load(store: &Store) -> Result<ProjectDoc> {
        let (snap, updates) = read_raw_updates(store, PROJECT_PAGE, None)?;
        let snap_u = snap
            .as_deref()
            .map(Update::decode_v1)
            .transpose()
            .map_err(|e| ProjectError::Doc(e.to_string()))?;
        let mut tail_u = Vec::with_capacity(updates.len());
        for u in &updates {
            tail_u.push(Update::decode_v1(u).map_err(|e| ProjectError::Doc(e.to_string()))?);
        }
        let doc = Doc::with_options(yrs::Options {
            offset_kind: yrs::OffsetKind::Utf16,
            ..yrs::Options::default()
        });
        for m in PROJECT_MAPS {
            doc.get_or_insert_map(*m);
        }
        let pages = doc.get_or_insert_map("pages");
        let claims = doc.get_or_insert_map("claims");
        let tasks = doc.get_or_insert_map("tasks");
        if snap_u.is_some() || !tail_u.is_empty() {
            let mut txn = doc.transact_mut_with("system:load");
            if let Some(u) = snap_u {
                txn.apply_update(u)
                    .map_err(|e| ProjectError::Doc(e.to_string()))?;
            }
            for u in tail_u {
                txn.apply_update(u)
                    .map_err(|e| ProjectError::Doc(e.to_string()))?;
            }
        }
        let pending: PendingUpdates = Arc::default();
        ProjectDoc::attach_observer(&doc, &pending);
        Ok(ProjectDoc {
            doc,
            pages,
            claims,
            tasks,
            pending,
        })
    }

    fn take_pending(&self) -> Vec<(Option<String>, Vec<u8>)> {
        std::mem::take(&mut *self.pending.lock().expect("pending"))
    }

    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    fn pages(&self) -> Vec<PageInfo> {
        let txn = self.doc.transact();
        let mut v: Vec<PageInfo> = self
            .pages
            .iter(&txn)
            .filter_map(|(id, v)| match v {
                Out::YMap(m) => Some(PageInfo {
                    id: id.to_owned(),
                    name: crate::model::str_of(m.get(&txn, "name")).unwrap_or_default(),
                    order: crate::model::str_of(m.get(&txn, "order")).unwrap_or_default(),
                }),
                _ => None,
            })
            .collect();
        v.sort_by(|a, b| (&a.order, &a.id).cmp(&(&b.order, &b.id)));
        v
    }

    fn claim(&self, node: &str, now: i64) -> Option<Claim> {
        let txn = self.doc.transact();
        match self.claims.get(&txn, node) {
            Some(Out::Any(Any::Map(m))) => {
                let owner = match m.get("owner") {
                    Some(Any::String(s)) => s.to_string(),
                    _ => return None,
                };
                let until = match m.get("until") {
                    Some(Any::Number(n)) => n.as_f64().unwrap_or(0.0) as i64,
                    _ => 0,
                };
                (until > now).then(|| Claim {
                    node: node.to_owned(),
                    owner,
                    until,
                })
            }
            _ => None,
        }
    }
}

struct ClaimView<'a>(&'a ProjectDoc, i64);

impl Claims for ClaimView<'_> {
    fn owner(&self, id: &str) -> Option<String> {
        self.0.claim(id, self.1).map(|c| c.owner)
    }
}

/// A layer the user changed or removed on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct UserEdit {
    pub seq: u64,
    pub page: String,
    pub id: String,
    /// The frame it is in; none once it is gone.
    pub frame: Option<String>,
}

/// How many of the user's edits are remembered.
const USER_EDITS: usize = 400;

pub struct Project {
    pub dir: PathBuf,
    file: ProjectFile,
    store: Store,
    pdoc: ProjectDoc,
    pages: HashMap<String, Page>,
    mutations: HashMap<String, (i64, OpsResult)>,
    subs: HashMap<String, Vec<(u64, Subscriber)>>,
    sync_sinks: Vec<(u64, SyncSink)>,
    next_sub: u64,
    since_snapshot: HashMap<String, u32>,
    /// The user's latest edits, newest last, so an agent hears of them (D-260). Not saved.
    user_edits: std::collections::VecDeque<UserEdit>,
    edit_seq: u64,
    /// Components being synced right now (their instance writes do not trigger them again).
    syncing: Vec<String>,
}

/// A layer and the links to set on it (`None` clears one).
type LinkWrite = (String, Vec<(String, Option<String>)>);

/// The origin of writes that bring instances in line with their main components.
pub const SYNC_ORIGIN: &str = "system:components";

/// A page's latest stored snapshot (if any) and the updates after it, ready to decode off-lock.
pub type RawPageUpdates = (Option<Vec<u8>>, Vec<Vec<u8>>);

fn read_raw_updates(store: &Store, page: &str, upto: Option<i64>) -> Result<RawPageUpdates> {
    let (after, snap) = match store.snapshot(page, upto)? {
        Some((seq, state)) => (seq, Some(state)),
        None => (0, None),
    };
    let updates = store
        .updates(page, after, upto)?
        .into_iter()
        .map(|(_, u)| u)
        .collect();
    Ok((snap, updates))
}

/// What [`Project::adopt_instance`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adoption {
    /// The layers are now an instance.
    Linked,
    /// The layers differ from the main from this main layer down; nothing changed.
    Differs(String),
    /// Already part of a component, or the main is gone; nothing changed.
    Unsuitable,
}

impl Project {
    /// Creates `<parent>/<Name>.beryl/` with one empty page.
    pub fn create(parent: &Path, name: &str) -> Result<Project> {
        let dir = parent.join(folder_name(name));
        if dir.exists() {
            return Err(ProjectError::Exists(dir.display().to_string()));
        }
        std::fs::create_dir_all(dir.join("assets"))?;
        std::fs::create_dir_all(dir.join("exports"))?;
        let file = ProjectFile {
            format: FORMAT,
            id: crate::id::token(12),
            name: name.trim().to_owned(),
            created: now_ms(),
        };
        std::fs::write(
            dir.join("project.json"),
            serde_json::to_string_pretty(&file)? + "\n",
        )?;
        let store = Store::open(&dir.join("beryl.db"))?;
        store.set_meta("project_id", &file.id)?;
        let mut p = Project::assemble(dir, file, store, ProjectDoc::new());
        p.create_page("Page 1")?;
        Ok(p)
    }

    /// Creates an empty guest project folder with zero pages, ready to receive a host's
    /// project doc and page docs over multiplayer sync without creating a duplicate Page 1.
    pub fn create_blank(parent: &Path, name: &str, id: &str) -> Result<Project> {
        let dir = parent.join(folder_name(name));
        if dir.exists() {
            return Err(ProjectError::Exists(dir.display().to_string()));
        }
        std::fs::create_dir_all(dir.join("assets"))?;
        std::fs::create_dir_all(dir.join("exports"))?;
        let file = ProjectFile {
            format: FORMAT,
            id: id.to_owned(),
            name: name.trim().to_owned(),
            created: now_ms(),
        };
        std::fs::write(
            dir.join("project.json"),
            serde_json::to_string_pretty(&file)? + "\n",
        )?;
        let store = Store::open(&dir.join("beryl.db"))?;
        store.set_meta("project_id", &file.id)?;
        Ok(Project::assemble(dir, file, store, ProjectDoc::new()))
    }

    /// Opens an existing project folder.
    pub fn open(dir: &Path) -> Result<Project> {
        let pj = dir.join("project.json");
        if !pj.is_file() {
            return Err(ProjectError::NotAProject(dir.display().to_string()));
        }
        let file: ProjectFile = serde_json::from_str(&std::fs::read_to_string(&pj)?)?;
        if file.format > FORMAT {
            return Err(ProjectError::Invalid(format!(
                "{} was saved by a newer Beryl",
                dir.display()
            )));
        }
        let store = Store::open(&dir.join("beryl.db"))?;
        let pdoc = ProjectDoc::load(&store)?;
        let mut p = Project::assemble(dir.to_owned(), file, store, pdoc);
        p.migrate_memory()?;
        Ok(p)
    }

    fn assemble(dir: PathBuf, file: ProjectFile, store: Store, pdoc: ProjectDoc) -> Project {
        Project {
            dir,
            file,
            store,
            pdoc,
            pages: HashMap::new(),
            mutations: HashMap::new(),
            subs: HashMap::new(),
            sync_sinks: Vec::new(),
            next_sub: 1,
            since_snapshot: HashMap::new(),
            user_edits: Default::default(),
            edit_seq: 0,
            syncing: Vec::new(),
        }
    }

    pub fn info(&self) -> ProjectInfo {
        ProjectInfo {
            id: self.file.id.clone(),
            name: self.file.name.clone(),
            path: self.dir.display().to_string(),
        }
    }

    /// Renames the project (its project.json; the folder keeps its name).
    pub fn rename(&mut self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 120 {
            return Err(ProjectError::Invalid("a project name is 1 to 120 characters".into()));
        }
        let mut file = self.file.clone();
        file.name = name.to_owned();
        std::fs::write(self.dir.join("project.json"), serde_json::to_string_pretty(&file)? + "\n")?;
        self.file = file;
        Ok(())
    }

    pub fn project_doc(&self) -> &ProjectDoc {
        &self.pdoc
    }

    fn flush_project(&mut self) -> Result<()> {
        let pending = self.pdoc.take_pending();
        if pending.is_empty() {
            return Ok(());
        }
        let rows: Vec<(String, Vec<u8>)> = pending
            .into_iter()
            .map(|(o, u)| {
                (
                    o.filter(|o| is_beryl_origin(o))
                        .unwrap_or_else(|| "system:project".into()),
                    u,
                )
            })
            .collect();
        self.store.append_updates(PROJECT_PAGE, &rows)?;
        self.notify_sync(PROJECT_PAGE, &rows);
        Ok(())
    }

    fn notify_sync(&mut self, doc_id: &str, rows: &[(String, Vec<u8>)]) {
        if self.sync_sinks.is_empty() {
            return;
        }
        for (origin, update) in rows {
            self.sync_sinks.retain(|(_, f)| f(doc_id, origin, update));
        }
    }

    /// Registers a multiplayer sync sink notified on every persisted project or page update.
    pub fn add_sync_sink(&mut self, f: SyncSink) -> u64 {
        let id = self.next_sub;
        self.next_sub += 1;
        self.sync_sinks.push((id, f));
        id
    }

    pub fn remove_sync_sink(&mut self, id: u64) {
        self.sync_sinks.retain(|(i, _)| *i != id);
    }

    // ---------- pages ----------

    pub fn pages(&self) -> Vec<PageInfo> {
        self.pdoc.pages()
    }

    pub fn create_page(&mut self, name: &str) -> Result<PageInfo> {
        let id = crate::id::token(10);
        let last = self.pages().last().map(|p| p.order.clone());
        let order = crate::order::between_jittered(last.as_deref(), None);
        {
            let mut txn = self.pdoc.doc.transact_mut_with("user:local");
            self.pdoc.pages.insert(
                &mut txn,
                id.as_str(),
                MapPrelim::from([
                    ("name", yrs::In::from(name.trim())),
                    ("order", yrs::In::from(order.as_str())),
                ]),
            );
        }
        self.flush_project()?;
        self.pages.insert(id.clone(), Page::new(id.clone()));
        Ok(PageInfo {
            id,
            name: name.trim().to_owned(),
            order,
        })
    }

    pub fn rename_page(&mut self, id: &str, name: &str) -> Result<()> {
        {
            let mut txn = self.pdoc.doc.transact_mut_with("user:local");
            let Some(Out::YMap(m)) = self.pdoc.pages.get(&txn, id) else {
                return Err(ProjectError::NoPage(id.into()));
            };
            m.insert(&mut txn, "name", name.trim());
        }
        self.flush_project()
    }

    /// Removes a page from the project's list. Its history stays in the store, so an older
    /// version of the project still opens it; the last page can never go.
    pub fn delete_page(&mut self, id: &str) -> Result<()> {
        if !self.known_page(id) {
            return Err(ProjectError::NoPage(id.into()));
        }
        if self.pages().len() <= 1 {
            return Err(ProjectError::Invalid(
                "a project keeps at least one page".into(),
            ));
        }
        {
            let mut txn = self.pdoc.doc.transact_mut_with("user:local");
            self.pdoc.pages.remove(&mut txn, id);
        }
        self.flush_project()?;
        self.pages.remove(id);
        Ok(())
    }

    fn known_page(&self, id: &str) -> bool {
        self.pages.contains_key(id) || self.pdoc.pages.get(&self.pdoc.doc.transact(), id).is_some()
    }

    pub fn has_page(&self, id: &str) -> bool {
        self.known_page(id)
    }

    pub fn has_page_loaded(&self, id: &str) -> bool {
        self.pages.contains_key(id)
    }

    /// Reads the stored snapshot and tail updates for a page so it can be decoded off-lock.
    pub fn read_page_raw(&self, id: &str) -> Result<RawPageUpdates> {
        if !self.known_page(id) {
            return Err(ProjectError::NoPage(id.into()));
        }
        read_raw_updates(&self.store, id, None)
    }

    /// Installs a page decoded off-lock unless another caller already loaded or mutated it.
    pub fn insert_loaded_page_if_absent(&mut self, id: &str, page: Page) -> Result<()> {
        if !self.known_page(id) {
            return Err(ProjectError::NoPage(id.into()));
        }
        self.pages.entry(id.to_owned()).or_insert(page);
        Ok(())
    }

    fn compact_meta_key(page_id: &str) -> String {
        format!("compact_seq:{page_id}")
    }

    /// Whether `page_id` has an uncompacted legacy snapshot or a long update tail worth folding.
    pub fn page_needs_compaction(&self, page_id: &str) -> Result<bool> {
        let latest = self.store.snapshot_info(page_id)?;
        let after = latest.map_or(0, |(seq, _)| seq);
        if let Some((snap_seq, _)) = latest {
            let marked = self
                .store
                .meta(&Project::compact_meta_key(page_id))?
                .and_then(|s| s.parse::<i64>().ok());
            if marked != Some(snap_seq) {
                return Ok(true);
            }
        }
        Ok(self.store.tail_count(page_id, after)? >= COMPACT_TAIL_THRESHOLD)
    }

    /// Captures `(seq, raw_state)` for an already-loaded page so `Page::compact_state` can run
    /// off-lock, returning `None` if no compaction is needed.
    pub fn snapshot_for_compaction(&self, page_id: &str) -> Result<Option<(i64, Vec<u8>)>> {
        let Some(page) = self.pages.get(page_id) else {
            return Ok(None);
        };
        if !self.page_needs_compaction(page_id)? {
            return Ok(None);
        }
        let seq = self.store.max_seq(page_id)?;
        if seq <= 0 {
            return Ok(None);
        }
        Ok(Some((seq, page.encode_state())))
    }

    /// Writes a GC-compacted snapshot at `seq` and marks it compacted without removing earlier
    /// snapshots (so older checkpoints still replay from their nearest prior snapshot).
    pub fn finish_compaction(&self, page_id: &str, seq: i64, compacted: &[u8]) -> Result<()> {
        self.store.put_snapshot(page_id, seq, compacted)?;
        self.store
            .set_meta(&Project::compact_meta_key(page_id), &seq.to_string())?;
        Ok(())
    }

    /// The page, loaded from the store on first use.
    pub fn page(&mut self, id: &str) -> Result<&mut Page> {
        if !self.pages.contains_key(id) {
            if !self.known_page(id) {
                return Err(ProjectError::NoPage(id.into()));
            }
            let page = self.load_page(id, None)?;
            self.pages.insert(id.to_owned(), page);
        }
        Ok(self.pages.get_mut(id).expect("just inserted"))
    }

    fn load_page(&self, id: &str, upto: Option<i64>) -> Result<Page> {
        let (snap, updates) = read_raw_updates(&self.store, id, upto)?;
        let slices: Vec<&[u8]> = updates.iter().map(Vec::as_slice).collect();
        Page::load_updates(id, None, snap.as_deref(), &slices).map_err(ProjectError::Doc)
    }

    // ---------- writing ----------

    /// Persists what `page` wrote and tells subscribers. `fallback` labels transactions that
    /// carry no Beryl origin (an UndoManager's own).
    pub(crate) fn after_write(&mut self, page_id: &str, ch: &Changes, fallback: &str) -> Result<()> {
        let page = self
            .pages
            .get(page_id)
            .ok_or_else(|| ProjectError::NoPage(page_id.into()))?;
        let pending = page.take_pending();
        if !pending.is_empty() {
            let rows: Vec<(String, Vec<u8>)> = pending
                .into_iter()
                .map(|p| {
                    (
                        p.origin
                            .filter(|o| is_beryl_origin(o))
                            .unwrap_or_else(|| fallback.to_owned()),
                        p.update,
                    )
                })
                .collect();
            let n = rows.len() as u32;
            let seq = self.store.append_updates(page_id, &rows)?;
            self.notify_sync(page_id, &rows);
            let count = self.since_snapshot.entry(page_id.to_owned()).or_insert(0);
            *count += n;
            if *count >= SNAPSHOT_EVERY {
                *count = 0;
                let raw = self.pages[page_id].encode_state();
                let state = Page::compact_state(&raw).unwrap_or(raw);
                self.store.put_snapshot(page_id, seq, &state)?;
                self.store
                    .set_meta(&Project::compact_meta_key(page_id), &seq.to_string())?;
            }
        }
        if !ch.is_empty() {
            if fallback.starts_with("user:") {
                self.note_user_edit(page_id, ch);
            }
            self.broadcast(page_id, ch);
            // A local edit inside a main component reaches its instances (peers sync their own).
            if !fallback.starts_with("remote:") && !fallback.starts_with("system:load") {
                self.follow_components(page_id, ch)?;
            }
        }
        Ok(())
    }

    fn note_user_edit(&mut self, page_id: &str, ch: &Changes) {
        self.edit_seq += 1;
        for id in ch.put.iter().chain(&ch.del) {
            self.user_edits.retain(|e| e.id != *id);
            let frame = self.pages.get(page_id).and_then(|p| p.frame_of(id));
            self.user_edits.push_back(UserEdit { seq: self.edit_seq, page: page_id.to_owned(), id: id.clone(), frame });
        }
        while self.user_edits.len() > USER_EDITS {
            self.user_edits.pop_front();
        }
    }

    /// The user's edits on a page after `since`, oldest first, and the number to ask from next time.
    pub fn user_edits(&self, page_id: &str, since: u64) -> (u64, Vec<UserEdit>) {
        (self.edit_seq, self.user_edits.iter().filter(|e| e.page == page_id && e.seq > since).cloned().collect())
    }

    fn broadcast(&mut self, page_id: &str, ch: &Changes) {
        if self.subs.get(page_id).is_none_or(|s| s.is_empty()) {
            return;
        }
        let page = &self.pages[page_id];
        let txn = page.read();
        let patch = DocPatch {
            page: page_id.to_owned(),
            frames: ch
                .frames
                .iter()
                .map(|(f, r)| FrameRev {
                    frame: f.clone(),
                    rev: *r as u32,
                })
                .collect(),
            put: ch
                .put
                .iter()
                .filter_map(|id| crate::model::read_node(&txn, page.nodes(), id))
                .collect(),
            del: ch.del.clone(),
        };
        drop(txn);
        if let Some(subs) = self.subs.get_mut(page_id) {
            subs.retain(|(_, f)| f(&patch));
        }
    }

    /// Registers a view; returns its id and every node on the page (the initial state).
    pub fn subscribe(&mut self, page_id: &str, f: Subscriber) -> Result<(u64, Vec<NodeData>)> {
        let page = self.page(page_id)?;
        let txn = page.read();
        let nodes = crate::model::read_all_nodes(&txn, page.nodes());
        drop(txn);
        let id = self.next_sub;
        self.next_sub += 1;
        self.subs
            .entry(page_id.to_owned())
            .or_default()
            .push((id, f));
        Ok((id, nodes))
    }

    pub fn unsubscribe(&mut self, sub: u64) {
        for list in self.subs.values_mut() {
            list.retain(|(id, _)| *id != sub);
        }
    }

    /// `apply_ops` with idempotent retries, claims, persistence and broadcast.
    pub fn apply_ops(
        &mut self,
        page_id: &str,
        req: &OpsRequest,
        origin: &str,
    ) -> Result<OpsResult> {
        let now = now_ms();
        self.mutations
            .retain(|_, (t, _)| now - *t < MUTATION_TTL_MS);
        if let Some(m) = &req.mutation_id
            && let Some((_, r)) = self.mutations.get(m)
        {
            return Ok(OpsResult {
                replayed: true,
                ..r.clone()
            });
        }
        self.page(page_id)?;
        for op in &req.ops {
            if let ops::Op::SetLink { link, .. } = op {
                for (_, v) in link.0.iter().filter(|(k, _)| k == "theme") {
                    self.check_mode(v.as_deref())?;
                }
            }
        }
        let owner = author_of(origin).to_owned();
        let marks = self.override_marks(page_id, req);
        // `@keyframes` in written HTML become project motions rather than being dropped (D-160).
        let found: Vec<(String, crate::motion::Motion)> = req
            .ops
            .iter()
            .filter_map(|op| match op {
                ops::Op::InsertHtml { html, .. } | ops::Op::ReplaceHtml { html, .. } if html.contains("@keyframes") => Some(crate::motion::in_html(html)),
                _ => None,
            })
            .flatten()
            .map(|m| (m.name.clone(), m))
            .collect();
        let mut result = {
            let claims = ClaimView(&self.pdoc, now);
            let page = self.pages.get_mut(page_id).expect("loaded above");
            ops::apply_ops(page, req, origin, &owner, &claims)?
        };
        if result.applied {
            let summary = serde_json::json!({
                "frame": req.frame,
                "ops": req.ops.iter().map(op_name).collect::<Vec<_>>(),
                "created": result.created.len(),
                "changed": result.changed.len(),
                "deleted": result.deleted.len(),
            });
            self.store
                .log(page_id, origin, "apply_ops", &summary.to_string())?;
            let ch = Changes {
                put: result
                    .created
                    .iter()
                    .chain(&result.changed)
                    .cloned()
                    .collect(),
                del: result.deleted.clone(),
                frames: vec![(req.frame.clone(), result.rev)],
            };
            self.after_write(page_id, &ch, origin)?;
            self.after_instance_edits(page_id, req, &result, &marks, origin)?;
            // An approved frame (D-162) is the user's sign-off: say so when an agent changes it.
            if origin.starts_with("agent:")
                && self.pages.get(page_id).and_then(|p| p.node(&req.frame)).is_some_and(|n| n.link.iter().any(|(k, v)| k == "approval" && v == "approved"))
            {
                result.warnings.push("This frame is approved. Tell the user what you changed, or ask before changing an approved frame.".into());
            }
            if !found.is_empty() {
                self.put_entries("motions", &found, &[], origin)?;
            }
        }
        if let Some(m) = &req.mutation_id {
            self.mutations.insert(m.clone(), (now, result.clone()));
        }
        Ok(result)
    }

    pub fn create_frame(
        &mut self,
        page_id: &str,
        origin: &str,
        name: Option<&str>,
        b: FrameBox,
    ) -> Result<String> {
        self.create_frame_as(page_id, origin, None, name, b)
    }

    /// Like `create_frame`, with the id the frame had in its file when that one is free.
    pub fn create_frame_as(&mut self, page_id: &str, origin: &str, want: Option<&str>, name: Option<&str>, b: FrameBox) -> Result<String> {
        let (id, ch) = self.page(page_id)?.create_frame_as(origin, want, name, b);
        self.store.log(
            page_id,
            origin,
            "create_frame",
            &serde_json::json!({ "frame": id }).to_string(),
        )?;
        self.after_write(page_id, &ch, origin)?;
        Ok(id)
    }

    pub fn update_frame(
        &mut self,
        page_id: &str,
        origin: &str,
        id: &str,
        b: FrameBox,
        name: Option<Option<&str>>,
    ) -> Result<()> {
        let ch = self
            .page(page_id)?
            .update_frame(origin, id, b, name)
            .ok_or_else(|| ProjectError::NoFrame(id.into()))?;
        self.after_write(page_id, &ch, origin)
    }

    pub fn delete_frames(&mut self, page_id: &str, origin: &str, ids: &[String]) -> Result<()> {
        let ch = self.page(page_id)?.delete_frames(origin, ids);
        self.store.log(
            page_id,
            origin,
            "delete_frames",
            &serde_json::json!({ "frames": ids }).to_string(),
        )?;
        self.after_write(page_id, &ch, origin)
    }

    pub(crate) fn log_move(&self, from: &str, to: &str, frames: &[String], origin: &str) -> Result<()> {
        self.store.log(from, origin, "move_frames", &serde_json::json!({ "frames": frames, "to": to }).to_string())?;
        Ok(())
    }

    /// Undoes `author`'s last change on the page. Returns false when there was nothing to undo.
    pub fn undo(&mut self, page_id: &str, author: &str) -> Result<bool> {
        let ch = self.page(page_id)?.undo(author);
        let Some(ch) = ch else { return Ok(false) };
        self.store.log(page_id, author, "undo", "{}")?;
        self.after_write(page_id, &ch, &format!("{author}/undo"))?;
        Ok(true)
    }

    /// Ctrl+Z: the page's most recent step by `user` or any agent, whoever made it.
    pub fn undo_latest(&mut self, page_id: &str, user: &str) -> Result<bool> {
        let r = self
            .page(page_id)?
            .undo_latest(|a| a == user || a.starts_with("agent:"));
        let Some((author, ch)) = r else {
            return Ok(false);
        };
        self.store.log(page_id, &author, "undo", "{}")?;
        // The user took back an agent's step: theirs to hear about.
        if !author.starts_with("user:") {
            self.note_user_edit(page_id, &ch);
        }
        self.after_write(page_id, &ch, &format!("{author}/undo"))?;
        Ok(true)
    }

    pub fn redo_latest(&mut self, page_id: &str) -> Result<bool> {
        let r = self.page(page_id)?.redo_latest();
        let Some((author, ch)) = r else {
            return Ok(false);
        };
        self.store.log(page_id, &author, "redo", "{}")?;
        if !author.starts_with("user:") {
            self.note_user_edit(page_id, &ch);
        }
        self.after_write(page_id, &ch, &format!("{author}/redo"))?;
        Ok(true)
    }

    pub fn redo(&mut self, page_id: &str, author: &str) -> Result<bool> {
        let ch = self.page(page_id)?.redo(author);
        let Some(ch) = ch else { return Ok(false) };
        self.store.log(page_id, author, "redo", "{}")?;
        self.after_write(page_id, &ch, &format!("{author}/redo"))?;
        Ok(true)
    }

    /// Applies an update from a peer, repairs cycles and orphans, persists and broadcasts.
    pub fn apply_remote(&mut self, page_id: &str, update: &[u8], peer: &str) -> Result<()> {
        let origin = format!("remote:{peer}");
        let page = self.page(page_id)?;
        let mut ch = page
            .apply_update(update, &origin)
            .map_err(ProjectError::Doc)?;
        let fix = history::repair(page, "system:repair");
        ch.put.extend(fix.put);
        ch.del.extend(fix.del);
        ch.frames.extend(fix.frames);
        self.after_write(page_id, &ch, &origin)
    }

    // ---------- reading ----------

    pub fn html(&mut self, page_id: &str, id: &str, meta: bool) -> Result<String> {
        let page = self.page(page_id)?;
        if !page.exists(id) {
            return Err(ProjectError::Invalid(format!("no layer {id}")));
        }
        Ok(page.html(id, SerializeOpts { meta }))
    }

    /// A layer as code (D-168): clean HTML, JSX, or JSX with Tailwind classes, named after it.
    /// For main components, emits a real typed React component with props, variants and named
    /// slots; for instances, emits the real JSX invocation (`<Card variant="tile" />`).
    pub fn code(&mut self, page_id: &str, id: &str, format: crate::codegen::Format) -> Result<String> {
        let node = self
            .page(page_id)?
            .node(id)
            .ok_or_else(|| ProjectError::Invalid(format!("no layer {id}")))?;
        if format != crate::codegen::Format::Html {
            if let Some(cid) = comp::link(&node, cl::COMPONENT).map(str::to_owned)
                && let Some(c) = self.component(&cid)
            {
                let tree = self.main_tree(&c)?;
                if !tree.is_empty() {
                    return Ok(crate::codegen::generate_component(&c, &tree, format));
                }
            }
            if let Some(cid) = comp::link(&node, cl::INSTANCE).map(str::to_owned)
                && let Some(c) = self.component(&cid)
            {
                let page = self.page(page_id)?;
                let inst: Vec<NodeData> = page.subtree(id).iter().filter_map(|nid| page.node(nid)).collect();
                if !inst.is_empty() {
                    let names: std::collections::HashMap<String, String> =
                        self.components().into_iter().map(|x| (x.id, x.name)).collect();
                    let swap_name = |id: &str| names.get(id).cloned();
                    return Ok(crate::codegen::generate_instance_usage(&c, &inst, format, &swap_name));
                }
            }
        }
        let html = self.html(page_id, id, false)?;
        let name = Some(node.name.clone().unwrap_or_else(|| if node.kind == crate::model::Kind::Frame { "Frame".into() } else { node.tag.clone() }));
        let size = node.frame.as_ref().map(|f| (f.w, f.h));
        Ok(crate::codegen::generate(&html, format, name.as_deref(), size))
    }

    pub fn tree(&mut self, page_id: &str, id: &str, depth: u32) -> Result<Vec<TreeLine>> {
        Ok(self.page(page_id)?.tree_summary(id, depth, 400))
    }

    pub fn log(&self, page_id: &str, limit: u32) -> Result<Vec<LogEntry>> {
        Ok(self.store.log_entries(page_id, limit)?)
    }

    // ---------- checkpoints ----------

    /// Records the page's current state (turn start/end, comment start/end, manual, version).
    pub fn checkpoint(
        &mut self,
        page_id: &str,
        kind: &str,
        label: Option<&str>,
        origin: Option<&str>,
    ) -> Result<Checkpoint> {
        let sv = {
            use yrs::updates::encoder::Encode;
            self.page(page_id)?.state_vector().encode_v1()
        };
        let parts = origin.map(crate::store::parse_origin).unwrap_or_default();
        let cp = Checkpoint {
            id: crate::id::token(12),
            kind: kind.to_owned(),
            page_id: page_id.to_owned(),
            upto_seq: self.store.max_seq(page_id)?,
            ts: now_ms(),
            label: label.map(str::to_owned),
            turn_id: parts.turn,
            comment_id: parts.comment,
        };
        self.store.put_checkpoint(&cp, &sv)?;
        Ok(cp)
    }

    pub fn threads(&self) -> Result<Vec<ThreadSummary>> {
        Ok(self.store.threads()?)
    }

    pub fn thread(&self, id: &str) -> Result<Option<String>> {
        Ok(self.store.thread(id)?)
    }

    pub fn put_thread(&self, id: &str, title: &str, data: &str) -> Result<()> {
        Ok(self.store.put_thread(id, title, data)?)
    }

    pub fn delete_thread(&self, id: &str) -> Result<()> {
        Ok(self.store.delete_thread(id)?)
    }

    pub fn checkpoints(&self, page_id: &str) -> Result<Vec<Checkpoint>> {
        Ok(self.store.checkpoints(page_id)?)
    }

    /// The page's nodes as they were at a checkpoint (snapshot + replay, D-007).
    pub fn snapshot_at(&self, cp_id: &str) -> Result<(String, Snapshot)> {
        let cp = self
            .store
            .checkpoint(cp_id)?
            .ok_or_else(|| ProjectError::NoCheckpoint(cp_id.into()))?;
        let page = self.load_page(&cp.page_id, Some(cp.upto_seq))?;
        Ok((cp.page_id, page.snapshot()))
    }

    /// Makes the page look as it did at the checkpoint, as a new transaction.
    pub fn restore(&mut self, cp_id: &str) -> Result<()> {
        let (page_id, snap) = self.snapshot_at(cp_id)?;
        let origin = "system:restore";
        let ch = history::restore(self.page(&page_id)?, &snap, origin);
        self.store.log(
            &page_id,
            origin,
            "restore",
            &serde_json::json!({ "checkpoint": cp_id }).to_string(),
        )?;
        self.after_write(&page_id, &ch, origin)
    }

    /// Reverts what happened between two checkpoints, keeping later edits (undo turn, comment revert).
    pub fn revert(&mut self, before: &str, after: &str) -> Result<()> {
        let (page_id, b) = self.snapshot_at(before)?;
        let (page_after, a) = self.snapshot_at(after)?;
        if page_id != page_after {
            return Err(ProjectError::Invalid(
                "checkpoints are on different pages".into(),
            ));
        }
        let origin = "system:revert";
        let ch = history::revert(self.page(&page_id)?, &b, &a, origin);
        self.store.log(
            &page_id,
            origin,
            "revert",
            &serde_json::json!({ "before": before, "after": after }).to_string(),
        )?;
        self.after_write(&page_id, &ch, origin)
    }

    pub fn diff(&self, before: &str, after: &str) -> Result<Vec<NodeChange>> {
        let (_, b) = self.snapshot_at(before)?;
        let (_, a) = self.snapshot_at(after)?;
        Ok(history::diff(&b, &a))
    }

    // ---------- claims ----------

    pub fn claim(&mut self, ids: &[String], owner: &str, ttl_ms: i64) -> Result<Vec<Claim>> {
        let now = now_ms();
        let mut taken = Vec::new();
        for id in ids {
            if let Some(c) = self.pdoc.claim(id, now)
                && c.owner != owner
            {
                return Err(ProjectError::Invalid(format!(
                    "{id} is claimed by {}",
                    c.owner
                )));
            }
        }
        {
            let mut txn = self
                .pdoc
                .doc
                .transact_mut_with(format!("{owner}/claim").as_str());
            for id in ids {
                let until = now + ttl_ms.clamp(1_000, 3_600_000);
                let v = Any::from(HashMap::from([
                    ("owner".to_owned(), Any::from(owner)),
                    ("until".to_owned(), Any::from(until as f64)),
                ]));
                self.pdoc.claims.insert(&mut txn, id.as_str(), v);
                taken.push(Claim {
                    node: id.clone(),
                    owner: owner.to_owned(),
                    until,
                });
            }
        }
        self.flush_project()?;
        Ok(taken)
    }

    pub fn release(&mut self, ids: &[String], owner: &str) -> Result<()> {
        let now = now_ms();
        // Read before opening the write transaction: yrs transactions do not nest.
        let mine: Vec<&String> = ids
            .iter()
            .filter(|id| self.pdoc.claim(id, now).is_none_or(|c| c.owner == owner))
            .collect();
        {
            let mut txn = self
                .pdoc
                .doc
                .transact_mut_with(format!("{owner}/claim").as_str());
            for id in mine {
                self.pdoc.claims.remove(&mut txn, id);
            }
        }
        self.flush_project()
    }

    /// A project note (guidelines, decisions): free text the project keeps for its agents.
    pub fn note(&self, key: &str) -> Result<Option<String>> {
        Ok(self.store.meta(&format!("note:{key}"))?)
    }

    pub fn set_note(&self, key: &str, value: &str) -> Result<()> {
        Ok(self.store.set_meta(&format!("note:{key}"), value)?)
    }

    pub fn claim_of(&self, id: &str) -> Option<Claim> {
        self.pdoc.claim(id, now_ms())
    }

    /// Every claim still in force, for the canvas's outlines.
    pub fn claims(&self) -> Vec<Claim> {
        let now = now_ms();
        let ids: Vec<String> = {
            let txn = self.pdoc.doc.transact();
            self.pdoc.claims.keys(&txn).map(str::to_owned).collect()
        };
        ids.iter().filter_map(|id| self.pdoc.claim(id, now)).collect()
    }

    // ---------- tasks ----------

    /// The task board, oldest first.
    pub fn tasks(&self) -> Vec<Task> {
        let txn = self.pdoc.doc.transact();
        let mut v: Vec<Task> = self
            .pdoc
            .tasks
            .iter(&txn)
            .filter_map(|(_, v)| match v {
                Out::Any(Any::String(s)) => serde_json::from_str(&s).ok(),
                _ => None,
            })
            .collect();
        v.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
        v
    }

    pub fn task(&self, id: &str) -> Option<Task> {
        let txn = self.pdoc.doc.transact();
        match self.pdoc.tasks.get(&txn, id) {
            Some(Out::Any(Any::String(s))) => serde_json::from_str(&s).ok(),
            _ => None,
        }
    }

    /// Adds or replaces a card, stamping `updated`.
    pub fn put_task(&mut self, mut t: Task, origin: &str) -> Result<Task> {
        if t.title.trim().is_empty() {
            return Err(ProjectError::Invalid("a task needs a title".into()));
        }
        t.updated = now_ms();
        if t.created == 0 {
            t.created = t.updated;
        }
        let json = serde_json::to_string(&t).map_err(|e| ProjectError::Invalid(e.to_string()))?;
        {
            let mut txn = self.pdoc.doc.transact_mut_with(format!("{origin}/task").as_str());
            self.pdoc.tasks.insert(&mut txn, t.id.as_str(), Any::from(json));
        }
        self.flush_project()?;
        Ok(t)
    }

    pub fn remove_task(&mut self, id: &str, origin: &str) -> Result<()> {
        {
            let mut txn = self.pdoc.doc.transact_mut_with(format!("{origin}/task").as_str());
            self.pdoc.tasks.remove(&mut txn, id);
        }
        self.flush_project()
    }

    /// Moves a task through `f` (claim, complete, retry) and saves it.
    pub fn move_task(
        &mut self,
        id: &str,
        origin: &str,
        f: impl FnOnce(Task, i64) -> std::result::Result<Task, crate::tasks::TaskError>,
    ) -> Result<Task> {
        let t = self.task(id).ok_or_else(|| ProjectError::Invalid(format!("no task {id}")))?;
        let t = f(t, now_ms()).map_err(|e| ProjectError::Invalid(e.to_string()))?;
        self.put_task(t, origin)
    }

    // ---------- JSON entries: the design system and design memory (step 10, D-156) ----------

    fn json_map(&self, map: &str) -> Result<MapRef> {
        if !PROJECT_MAPS.contains(&map) {
            return Err(ProjectError::Invalid(format!("no project map {map}")));
        }
        Ok(self.pdoc.doc.get_or_insert_map(map))
    }

    /// Every `(key, json)` entry of a project map, sorted by key.
    pub fn entries_json(&self, map: &str) -> Result<Vec<(String, String)>> {
        let m = self.json_map(map)?;
        let txn = self.pdoc.doc.transact();
        let mut out: Vec<(String, String)> = m
            .iter(&txn)
            .filter_map(|(k, v)| match v {
                Out::Any(Any::String(s)) => Some((k.to_owned(), s.to_string())),
                _ => None,
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    /// The typed entries of a project map; entries that no longer parse are skipped.
    pub fn entries<T: serde::de::DeserializeOwned>(&self, map: &str) -> Result<Vec<T>> {
        Ok(self.entries_json(map)?.into_iter().filter_map(|(_, j)| serde_json::from_str(&j).ok()).collect())
    }

    pub fn entry<T: serde::de::DeserializeOwned>(&self, map: &str, key: &str) -> Result<Option<T>> {
        let m = self.json_map(map)?;
        let txn = self.pdoc.doc.transact();
        Ok(match m.get(&txn, key) {
            Some(Out::Any(Any::String(s))) => serde_json::from_str(&s).ok(),
            _ => None,
        })
    }

    /// Writes several entries of one map in one transaction (one undo step, one sync update).
    pub fn put_entries<T: Serialize>(&mut self, map: &str, items: &[(String, T)], removed: &[String], origin: &str) -> Result<()> {
        let m = self.json_map(map)?;
        {
            let mut txn = self.pdoc.doc.transact_mut_with(format!("{origin}/{map}").as_str());
            for (k, v) in items {
                let json = serde_json::to_string(v).map_err(|e| ProjectError::Invalid(e.to_string()))?;
                m.insert(&mut txn, k.as_str(), Any::from(json));
            }
            for k in removed {
                m.remove(&mut txn, k);
            }
        }
        self.flush_project()
    }

    pub fn put_entry<T: Serialize>(&mut self, map: &str, key: &str, value: &T, origin: &str) -> Result<()> {
        let v = serde_json::to_value(value).map_err(|e| ProjectError::Invalid(e.to_string()))?;
        self.put_entries(map, &[(key.to_owned(), v)], &[], origin)
    }

    pub fn remove_entry(&mut self, map: &str, key: &str, origin: &str) -> Result<()> {
        self.put_entries::<()>(map, &[], &[key.to_owned()], origin)
    }

    /// The design tokens, by name.
    pub fn tokens(&self) -> Vec<Token> {
        let mut v: Vec<Token> = self.entries("tokens").unwrap_or_default();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    /// Adds or replaces a token after checking it. Renaming passes the old name in `was`.
    pub fn put_token(&mut self, t: Token, was: Option<&str>, origin: &str) -> Result<Token> {
        let mut t = design::validate(t).map_err(ProjectError::Invalid)?;
        t.updated = now_ms();
        t.by = Some(author_of(origin).to_owned());
        self.ensure_modes(std::slice::from_ref(&t), &[], origin)?;
        let was = was.map(|w| w.trim_start_matches("--").to_owned()).filter(|w| *w != t.name && self.tokens().iter().any(|x| x.name == *w));
        if let Some(was) = &was {
            if self.tokens().iter().any(|x| x.name == t.name) {
                return Err(ProjectError::Invalid(format!("there is already a token named {}", t.name)));
            }
            self.put_entries("tokens", &[(t.name.clone(), &t)], std::slice::from_ref(was), origin)?;
            self.rename_var(was, &t.name.clone(), origin)?;
            return Ok(t);
        }
        self.put_entries("tokens", &[(t.name.clone(), &t)], &[], origin)?;
        Ok(t)
    }

    /// Points everything that used the token `old` at `new` (D-246): layers on every page, other
    /// tokens, components, motions and dials. Each page is one step to undo.
    fn rename_var(&mut self, old: &str, new: &str, origin: &str) -> Result<()> {
        for map in ["tokens", "components", "motions", "dials"] {
            let mut items = Vec::new();
            for (k, j) in self.entries_json(map)? {
                if let Some(v) = design::rename_var(&j, old, new).and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok()) {
                    items.push((k, v));
                }
            }
            if !items.is_empty() {
                self.put_entries(map, &items, &[], origin)?;
            }
        }
        for info in self.pages() {
            let page = self.page(&info.id)?;
            let mut changed: Vec<NodeData> = Vec::new();
            for mut n in page.snapshot().into_values() {
                let mut hit = false;
                for (k, v) in n.style.iter_mut().chain(n.mat.iter_mut()).chain(n.link.iter_mut()) {
                    for s in [k, v] {
                        if let Some(x) = design::rename_var(s, old, new) {
                            *s = x;
                            hit = true;
                        }
                    }
                }
                for s in n.attrs.iter_mut().map(|(_, v)| v).chain(n.svg.iter_mut()).filter(|s| s.contains("var(")) {
                    if let Some(x) = design::rename_var(s, old, new) {
                        *s = x;
                        hit = true;
                    }
                }
                if hit {
                    changed.push(n);
                }
            }
            if changed.is_empty() {
                continue;
            }
            changed.sort_by(|a, b| a.id.cmp(&b.id));
            let ((), ch) = page.write(origin, |txn, nodes| {
                for n in &changed {
                    crate::model::overwrite_node(txn, nodes, n);
                }
            });
            self.after_write(&info.id, &ch, origin)?;
        }
        Ok(())
    }

    /// The project's own modes, beside light and dark (D-246).
    pub fn modes(&self) -> Vec<Mode> {
        let mut v: Vec<Mode> = self.entries("modes").unwrap_or_default();
        v.sort_by(|a, b| a.order.total_cmp(&b.order).then(a.id.cmp(&b.id)));
        v
    }

    /// Whether a frame can be in this mode: light, dark or one of the project's own.
    pub fn check_mode(&self, id: Option<&str>) -> Result<()> {
        let id = id.map(str::trim).unwrap_or_default();
        if matches!(id, "" | "light" | "dark") {
            return Ok(());
        }
        let modes = self.modes();
        if modes.iter().any(|m| m.id == id) {
            return Ok(());
        }
        let own: String = modes.iter().map(|m| format!(", {}", m.id)).collect();
        Err(ProjectError::Invalid(format!("theme is light or dark{own}, not {id:?} (set_tokens adds a mode)")))
    }

    /// Adds a mode, or renames the one with `id`.
    pub fn put_mode(&mut self, id: Option<&str>, name: &str, origin: &str) -> Result<Mode> {
        let name = name.trim();
        let made = design::mode_id(name).map_err(ProjectError::Invalid)?;
        let modes = self.modes();
        if name.chars().count() > 40 {
            return Err(ProjectError::Invalid("a mode's name has at most 40 characters".into()));
        }
        let m = match id {
            Some(id) => {
                let m = modes.iter().find(|m| m.id == id).ok_or_else(|| ProjectError::Invalid(format!("no mode {id}")))?;
                Mode { name: name.to_owned(), ..m.clone() }
            }
            None if modes.iter().any(|m| m.id == made) => return Err(ProjectError::Invalid(format!("there is already a mode named {name}"))),
            None => Mode { id: made, name: name.to_owned(), order: modes.last().map_or(0.0, |m| m.order + 1.0) },
        };
        self.put_entry("modes", &m.id.clone(), &m, origin)?;
        Ok(m)
    }

    /// Removes a mode: its values leave the tokens, and frames in it go back to light.
    pub fn remove_mode(&mut self, id: &str, origin: &str) -> Result<()> {
        if !self.modes().iter().any(|m| m.id == id) {
            return Err(ProjectError::Invalid(format!("no mode {id}")));
        }
        let tokens: Vec<(String, Token)> = self
            .tokens()
            .into_iter()
            .filter(|t| t.modes.contains_key(id))
            .map(|mut t| {
                t.modes.remove(id);
                (t.name.clone(), t)
            })
            .collect();
        if !tokens.is_empty() {
            self.put_entries("tokens", &tokens, &[], origin)?;
        }
        self.remove_entry("modes", id, origin)?;
        for info in self.pages() {
            let page = self.page(&info.id)?;
            let frames: Vec<NodeData> = page
                .snapshot()
                .into_values()
                .filter(|n| n.link.iter().any(|(k, v)| k == "theme" && v == id))
                .map(|mut n| {
                    n.link.retain(|(k, _)| k != "theme");
                    n
                })
                .collect();
            if frames.is_empty() {
                continue;
            }
            let ((), ch) = page.write(origin, |txn, nodes| {
                for n in &frames {
                    crate::model::overwrite_node(txn, nodes, n);
                }
            });
            self.after_write(&info.id, &ch, origin)?;
        }
        Ok(())
    }

    /// Adds the modes these tokens have values in, with the names `named` gives them.
    fn ensure_modes(&mut self, tokens: &[Token], named: &[Mode], origin: &str) -> Result<()> {
        let have = self.modes();
        let mut order = have.last().map_or(0.0, |m| m.order + 1.0);
        let mut add: Vec<(String, Mode)> = Vec::new();
        for id in named.iter().map(|m| &m.id).chain(tokens.iter().flat_map(|t| t.modes.keys())) {
            if have.iter().any(|m| &m.id == id) || add.iter().any(|(k, _)| k == id) || design::mode_id(id).ok().as_ref() != Some(id) {
                continue;
            }
            let name = named.iter().find(|m| &m.id == id).map(|m| m.name.clone()).unwrap_or_else(|| {
                let s = id.replace('-', " ");
                s[..1].to_uppercase() + &s[1..]
            });
            add.push((id.clone(), Mode { id: id.clone(), name, order }));
            order += 1.0;
        }
        if add.is_empty() { Ok(()) } else { self.put_entries("modes", &add, &[], origin) }
    }

    pub fn remove_token(&mut self, name: &str, origin: &str) -> Result<()> {
        self.remove_entry("tokens", name.trim_start_matches("--"), origin)
    }

    /// The CSS custom properties every frame of this project gets.
    pub fn tokens_css(&self) -> String {
        design::tokens_css(&self.tokens())
    }

    /// The screens the design system declares; the defaults until the project sets its own.
    pub fn screens(&self) -> Vec<Screen> {
        let mut v: Vec<Screen> = self.entries("screens").unwrap_or_default();
        if v.is_empty() {
            return design::default_screens();
        }
        v.sort_by(|a, b| a.order.total_cmp(&b.order).then(a.width.total_cmp(&b.width)));
        v
    }

    /// Replaces the project's screens.
    pub fn set_screens(&mut self, screens: Vec<Screen>, origin: &str) -> Result<Vec<Screen>> {
        let mut seen = Vec::new();
        for s in &screens {
            if s.name.trim().is_empty() || !(s.width >= 1.0 && s.width <= 20_000.0) || !(s.height >= 1.0 && s.height <= 50_000.0) {
                return Err(ProjectError::Invalid(format!("{:?} is not a usable screen", s.name)));
            }
            if seen.contains(&s.id) {
                return Err(ProjectError::Invalid(format!("two screens share the id {}", s.id)));
            }
            seen.push(s.id.clone());
        }
        let old: Vec<String> = self.entries_json("screens")?.into_iter().map(|(k, _)| k).filter(|k| !seen.contains(k)).collect();
        let items: Vec<(String, Screen)> = screens.into_iter().map(|s| (s.id.clone(), s)).collect();
        self.put_entries("screens", &items, &old, origin)?;
        Ok(self.screens())
    }

    /// The theme to copy into another project.
    pub fn theme(&self) -> Theme {
        Theme { modes: self.modes(), ..Theme::new(self.tokens(), self.screens()) }
    }

    /// Pastes a theme: tokens merge (or replace), screens are taken when the theme has them.
    /// Returns the names of tokens a replace removed.
    pub fn apply_theme(&mut self, theme: &Theme, replace: bool, origin: &str) -> Result<Vec<String>> {
        let mut incoming = Vec::new();
        for t in &theme.tokens {
            incoming.push(design::validate(t.clone()).map_err(ProjectError::Invalid)?);
        }
        self.ensure_modes(&incoming, &theme.modes, origin)?;
        let (tokens, removed) = design::merge_tokens(&self.tokens(), &incoming, replace);
        let items: Vec<(String, Token)> = tokens.into_iter().map(|t| (t.name.clone(), t)).collect();
        self.put_entries("tokens", &items, &removed, origin)?;
        if !theme.screens.is_empty() {
            self.set_screens(theme.screens.clone(), origin)?;
        }
        Ok(removed)
    }

    // ---------- components (step 10, D-158) ----------

    pub fn components(&self) -> Vec<Component> {
        let mut v: Vec<Component> = self.entries("components").unwrap_or_default();
        v.sort_by_key(|c| c.name.to_lowercase());
        v
    }

    pub fn component(&self, id: &str) -> Option<Component> {
        self.entry("components", id).ok().flatten()
    }

    /// The main's layers, root first, parents before children (empty when the main is gone).
    pub fn main_tree(&mut self, c: &Component) -> Result<Vec<NodeData>> {
        let page = self.page(&c.page)?;
        if !page.exists(&c.main) {
            return Ok(Vec::new());
        }
        Ok(page.subtree(&c.main).iter().filter_map(|id| page.node(id)).collect())
    }

    /// The main as an instance with `values` sees it, with swapped-in components.
    fn resolved(&mut self, c: &Component, values: &[(String, String)], depth: u32) -> Result<Vec<NodeData>> {
        let main = self.main_tree(c)?;
        let mut r = comp::resolve(&main, c, values);
        if depth > 4 {
            return Ok(r);
        }
        for p in c.props.iter().filter(|p| p.kind == comp::PropKind::Swap) {
            let v = comp::value(p, values).to_owned();
            if v.is_empty() || v == c.id {
                continue;
            }
            let Some(other) = self.component(&v) else { continue };
            let with = self.resolved(&other, &[], depth + 1)?;
            for t in &p.targets {
                r = comp::swap_in(r, t, &with);
            }
        }
        Ok(r)
    }

    /// The component whose main holds `id` (the main's root or any layer in it).
    pub fn main_of(&mut self, page_id: &str, id: &str) -> Result<Option<String>> {
        let page = self.page(page_id)?;
        let mut cur = Some(id.to_owned());
        while let Some(c) = cur {
            let Some(n) = page.node(&c) else { break };
            if let Some(cid) = comp::link(&n, cl::COMPONENT) {
                return Ok(Some(cid.to_owned()));
            }
            cur = n.parent;
        }
        Ok(None)
    }

    /// The instance root at or above `id`, if any.
    pub fn instance_of(&mut self, page_id: &str, id: &str) -> Result<Option<(String, String)>> {
        let page = self.page(page_id)?;
        let mut cur = Some(id.to_owned());
        while let Some(c) = cur {
            let Some(n) = page.node(&c) else { break };
            if let Some(cid) = comp::link(&n, cl::INSTANCE) {
                return Ok(Some((c, cid.to_owned())));
            }
            cur = n.parent;
        }
        Ok(None)
    }

    /// Whether `cid`'s main (or what it nests) uses component `other`.
    fn uses(&mut self, cid: &str, other: &str, depth: u32) -> Result<bool> {
        if cid == other {
            return Ok(true);
        }
        let Some(c) = self.component(cid) else { return Ok(false) };
        if depth > 8 {
            return Ok(true);
        }
        let nested: Vec<String> =
            self.main_tree(&c)?.iter().filter_map(|n| comp::link(n, cl::INSTANCE).map(str::to_owned)).collect();
        for n in nested {
            if self.uses(&n, other, depth + 1)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Makes a layer a main component.
    pub fn create_component(&mut self, page_id: &str, node: &str, name: Option<&str>, origin: &str) -> Result<Component> {
        let n = self.page(page_id)?.node(node).ok_or_else(|| ProjectError::Invalid(format!("no layer {node}")))?;
        if n.kind == crate::model::Kind::Frame {
            return Err(ProjectError::Invalid("make a component from a layer inside a frame, not the frame".into()));
        }
        if ops::is_text_run(&n) {
            return Err(ProjectError::Invalid("make a component from an element, not a bare text run".into()));
        }
        if let Some(c) = self.main_of(page_id, node)? {
            return Err(ProjectError::Invalid(format!("{node} is already part of the main component {c}")));
        }
        if self.instance_of(page_id, node)?.is_some() {
            return Err(ProjectError::Invalid(format!("{node} is in an instance; detach it first")));
        }
        let cid = format!("c{}", crate::id::new_id());
        let name = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or(n.name.clone())
            .unwrap_or_else(|| {
                let mut t = n.tag.clone();
                if let Some(f) = t.get_mut(..1) {
                    f.make_ascii_uppercase();
                }
                t
            });
        let ((), ch) = self.page(page_id)?.write(origin, |txn, nodes| {
            if let Some(m) = crate::model::node_map(txn, nodes, node) {
                crate::model::set_link(txn, &m, cl::COMPONENT, Some(&cid));
            }
        });
        let c = Component {
            id: cid.clone(),
            name,
            page: page_id.to_owned(),
            main: node.to_owned(),
            description: None,
            props: Vec::new(),
            variants: Vec::new(),
            states: Vec::new(),
            behaviour: None,
            code: None,
            library: None,
            updated: now_ms(),
            by: Some(author_of(origin).to_owned()),
        };
        self.put_entry("components", &cid, &c, origin)?;
        self.after_write(page_id, &ch, origin)?;
        Ok(c)
    }

    /// Edits a component's name, description, properties, variants, states, behaviour or code
    /// link (its main stays where it is), then brings its instances in line.
    pub fn put_component(&mut self, mut c: Component, origin: &str) -> Result<Component> {
        let cur = self.component(&c.id).ok_or_else(|| ProjectError::Invalid(format!("no component {}", c.id)))?;
        c.page = cur.page.clone();
        c.main = cur.main.clone();
        c.library = cur.library.clone();
        let ids: Vec<String> = self.main_tree(&c)?.into_iter().map(|n| n.id).collect();
        comp::validate(&c, &ids).map_err(ProjectError::Invalid)?;
        for p in c.props.iter().filter(|p| p.kind == comp::PropKind::Swap) {
            if !p.default.is_empty() && self.uses(&p.default, &c.id, 0)? {
                return Err(ProjectError::Invalid(format!("{}: a component cannot swap in itself", p.name)));
            }
        }
        // The main shows its sliders and colours at their defaults (D-257).
        let mut dials: Vec<(String, Option<String>)> = Vec::new();
        let mut dial_frame = String::new();
        for p in cur.props.iter().filter(|p| p.kind.is_dial()) {
            if !c.props.iter().any(|n| n.kind.is_dial() && n.css_var() == p.css_var()) {
                dials.push((p.css_var(), None));
            }
        }
        for p in c.props.iter_mut().filter(|p| p.kind.is_dial()) {
            p.default = p.dial_value(&p.default).map_err(ProjectError::Invalid)?;
            dials.push((p.css_var(), Some(p.css_value(&p.default))));
        }
        if !dials.is_empty() {
            let main = self.page(&c.page)?.node(&c.main);
            dial_frame = main.as_ref().and_then(|n| n.root.clone()).unwrap_or_default();
            let main = main.map(|n| n.style).unwrap_or_default();
            dials.retain(|(k, v)| main.iter().find(|(n, _)| n == k).map(|(_, v)| v) != v.as_ref());
        }
        if !dials.is_empty() {
            let op = crate::ops::Op::SetStyles { id: c.main.clone(), styles: crate::ops::Entries(dials) };
            self.apply_ops(&c.page.clone(), &OpsRequest { frame: dial_frame, rev: None, ops: vec![op], mutation_id: None }, origin)?;
        }
        c.updated = now_ms();
        c.by = Some(author_of(origin).to_owned());
        self.put_entry("components", &c.id.clone(), &c, origin)?;
        self.sync_component(&c.id)?;
        Ok(c)
    }

    /// Forgets a component: its main becomes a plain layer and its instances are detached.
    pub fn remove_component(&mut self, cid: &str, origin: &str) -> Result<()> {
        let Some(c) = self.component(cid) else { return Ok(()) };
        if self.page(&c.page)?.exists(&c.main) {
            let ((), ch) = self.page(&c.page)?.write(origin, |txn, nodes| {
                if let Some(m) = crate::model::node_map(txn, nodes, &c.main) {
                    crate::model::set_link(txn, &m, cl::COMPONENT, None);
                }
            });
            self.after_write(&c.page.clone(), &ch, origin)?;
        }
        for (page_id, root) in self.instances_of(cid)? {
            self.detach_instance(&page_id, &root, origin)?;
        }
        self.remove_entry("components", cid, origin)?;
        Ok(())
    }

    /// Every instance of `cid`: `(page, root)`.
    pub fn instances_of(&mut self, cid: &str) -> Result<Vec<(String, String)>> {
        let mut out = Vec::new();
        for p in self.pages() {
            let page = self.page(&p.id)?;
            for (id, n) in page.snapshot() {
                if comp::link(&n, cl::INSTANCE) == Some(cid) {
                    out.push((p.id.clone(), id));
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// Places an instance of `cid` in `parent` (at `index` among its children, else last).
    pub fn create_instance(
        &mut self,
        page_id: &str,
        parent: &str,
        cid: &str,
        index: Option<usize>,
        values: &[(String, String)],
        origin: &str,
    ) -> Result<String> {
        let c = self.component(cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        let p = self.page(page_id)?.node(parent).ok_or_else(|| ProjectError::Invalid(format!("no layer {parent}")))?;
        if p.kind == crate::model::Kind::Text || p.kind == crate::model::Kind::Svg {
            return Err(ProjectError::Invalid(format!("{parent} cannot hold an instance")));
        }
        if let Some(host) = self.main_of(page_id, parent)?
            && self.uses(cid, &host, 0)?
        {
            return Err(ProjectError::Invalid(format!("{} would contain itself", c.name)));
        }
        let resolved = self.resolved(&c, values, 0)?;
        if resolved.is_empty() {
            return Err(ProjectError::Invalid(format!("the main component of {} was deleted", c.name)));
        }
        let page = self.page(page_id)?;
        let frame = page.frame_of(parent).unwrap_or_else(|| parent.to_owned());
        let kids = page.child_orders(Some(parent));
        let at = index.unwrap_or(kids.len()).min(kids.len());
        let before = at.checked_sub(1).and_then(|i| kids.get(i)).map(|(o, _)| o.as_str());
        let after = kids.get(at).map(|(o, _)| o.as_str());
        let order = crate::order::between(before, after);
        let mut used = std::collections::HashSet::new();
        let mut fresh = || loop {
            let id = page.fresh_id();
            if used.insert(id.clone()) {
                break id;
            }
        };
        let nodes = comp::materialize(cid, c.behaviour, &resolved, comp::At { parent, frame: &frame, order: &order }, values, &mut fresh);
        let root = nodes[0].id.clone();
        let ((), ch) = page.write(origin, |txn, map| {
            for n in &nodes {
                crate::model::write_node(txn, map, n);
            }
        });
        self.store.log(page_id, origin, "create_instance", &serde_json::json!({ "component": cid, "id": root }).to_string())?;
        self.after_write(page_id, &ch, origin)?;
        Ok(root)
    }

    /// Links layers that already copy component `cid` (an importer's copy of an instance) as an
    /// instance of it. Each layer pairs with the main's layer at the same place in the tree, and
    /// whatever differs (styles, text, visibility, attributes, name) is kept as an override, so
    /// the instance looks exactly as before and still follows later edits to its main.
    /// Changes nothing when the layers are already part of a component, or when the trees do not
    /// line up ([`Adoption::Differs`] names the main's layer where they part).
    /// `values` are its property values (a variant's, say), which the main is resolved with.
    pub fn adopt_instance(&mut self, page_id: &str, root: &str, cid: &str, values: &[(String, String)], origin: &str) -> Result<Adoption> {
        let c = self.component(cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        let main = self.resolved(&c, values, 0)?;
        let page = self.page(page_id)?;
        let inst: Vec<NodeData> = page.subtree(root).iter().filter_map(|id| page.node(id)).collect();
        if inst.is_empty() {
            return Err(ProjectError::Invalid(format!("no layer {root}")));
        }
        let linked = |n: &NodeData| n.link.iter().any(|(k, _)| matches!(k.as_str(), cl::COMPONENT | cl::INSTANCE | cl::SRC));
        if main.is_empty() || inst.iter().any(linked) || inst.iter().any(|n| n.id == c.main) {
            return Ok(Adoption::Unsuitable);
        }
        let pairs = match comp::pair_trees(&inst, &main) {
            Ok(p) => p,
            Err(at) => return Ok(Adoption::Differs(at)),
        };
        let writes: Vec<LinkWrite> = pairs
            .iter()
            .enumerate()
            .map(|(i, (n, m))| {
                let ov = comp::differences(n, m, i == 0);
                let ov = (!ov.is_empty()).then(|| ov.join(","));
                let mut w = vec![(cl::OV.to_owned(), ov)];
                if i == 0 {
                    w.push((cl::INSTANCE.to_owned(), Some(cid.to_owned())));
                    for (k, v) in values {
                        w.push((format!("{}{k}", cl::PROP), Some(v.clone())));
                    }
                } else {
                    w.push((cl::SRC.to_owned(), Some(m.id.clone())));
                }
                if let Some(slot) = comp::link(m, cl::SLOT) {
                    w.push((cl::SLOT.to_owned(), Some(slot.to_owned())));
                }
                (n.id.clone(), w)
            })
            .collect();
        let ((), ch) = page.write(origin, |txn, nodes| {
            for (id, links) in &writes {
                if let Some(m) = crate::model::node_map(txn, nodes, id) {
                    for (k, v) in links {
                        crate::model::set_link(txn, &m, k, v.as_deref());
                    }
                }
            }
        });
        self.after_write(page_id, &ch, origin)?;
        Ok(Adoption::Linked)
    }

    /// Records layer `layer` (a copy of `cid`'s main that differs only in styles, text or
    /// visibility) as the variant `when` of `cid`. `Ok(false)`, changing nothing, when it differs
    /// in more than that.
    pub fn add_variant_from(&mut self, page_id: &str, cid: &str, layer: &str, when: &[(String, String)], origin: &str) -> Result<bool> {
        let mut c = self.component(cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        let main = self.main_tree(&c)?;
        let page = self.page(page_id)?;
        let variant: Vec<NodeData> = page.subtree(layer).iter().filter_map(|id| page.node(id)).collect();
        let Some(deltas) = comp::variant_deltas(&variant, &main) else { return Ok(false) };
        c.variants.retain(|v| v.when != when);
        c.variants.push(comp::Variant { when: when.to_vec(), deltas });
        self.put_component(c, origin)?;
        Ok(true)
    }

    /// Sets an instance's property values (`None` goes back to the default) and its state.
    pub fn set_instance_props(
        &mut self,
        page_id: &str,
        root: &str,
        values: &[(String, Option<String>)],
        state: Option<Option<&str>>,
        origin: &str,
    ) -> Result<()> {
        let n = self.page(page_id)?.node(root).ok_or_else(|| ProjectError::Invalid(format!("no layer {root}")))?;
        let cid = comp::link(&n, cl::INSTANCE).ok_or_else(|| ProjectError::Invalid(format!("{root} is not an instance")))?.to_owned();
        let c = self.component(&cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        for (k, v) in values {
            let p = c.props.iter().find(|p| &p.name == k).ok_or_else(|| ProjectError::Invalid(format!("{} has no property {k}", c.name)))?;
            if let Some(v) = v {
                match p.kind {
                    comp::PropKind::Variant if !p.options.contains(v) => {
                        return Err(ProjectError::Invalid(format!("{k} is one of {}", p.options.join(", "))));
                    }
                    comp::PropKind::Boolean if !matches!(v.as_str(), "true" | "false") => {
                        return Err(ProjectError::Invalid(format!("{k} is true or false")));
                    }
                    comp::PropKind::Swap if !v.is_empty() && (self.component(v).is_none() || self.uses(v, &cid, 0)?) => {
                        return Err(ProjectError::Invalid(format!("{v} cannot be swapped into {}", c.name)));
                    }
                    comp::PropKind::Number | comp::PropKind::Color => {
                        p.dial_value(v).map_err(ProjectError::Invalid)?;
                    }
                    _ => {}
                }
            }
        }
        if let Some(Some(s)) = state
            && !comp::STATES.contains(&s)
            && s != "default"
        {
            return Err(ProjectError::Invalid(format!("{s} is not a state")));
        }
        let ((), ch) = self.page(page_id)?.write(origin, |txn, nodes| {
            if let Some(m) = crate::model::node_map(txn, nodes, root) {
                for (k, v) in values {
                    crate::model::set_link(txn, &m, &format!("{}{k}", cl::PROP), v.as_deref());
                }
                if let Some(s) = state {
                    crate::model::set_link(txn, &m, cl::STATE, s.filter(|s| *s != "default"));
                }
            }
        });
        self.after_write(page_id, &ch, origin)?;
        self.sync_instance(page_id, root, &c)?;
        Ok(())
    }

    /// Drops an instance's overrides (all of them, or on one layer) and re-syncs it.
    pub fn reset_instance(&mut self, page_id: &str, root: &str, only: Option<&str>, origin: &str) -> Result<()> {
        let n = self.page(page_id)?.node(root).ok_or_else(|| ProjectError::Invalid(format!("no layer {root}")))?;
        let cid = comp::link(&n, cl::INSTANCE).ok_or_else(|| ProjectError::Invalid(format!("{root} is not an instance")))?.to_owned();
        let c = self.component(&cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        let page = self.page(page_id)?;
        let ids: Vec<String> = match only {
            Some(one) => vec![one.to_owned()],
            None => page.subtree(root),
        };
        let ((), ch) = page.write(origin, |txn, nodes| {
            for id in &ids {
                if let Some(m) = crate::model::node_map(txn, nodes, id) {
                    crate::model::set_link(txn, &m, cl::OV, None);
                }
            }
        });
        self.after_write(page_id, &ch, origin)?;
        self.sync_instance_as(page_id, root, &c, origin)?;
        Ok(())
    }

    /// Saves an instance's overrides into its component: as the variant its variant values
    /// name, or (with `state`) as that state's styles. The instance then drops them.
    pub fn capture_instance(&mut self, page_id: &str, root: &str, state: Option<&str>, origin: &str) -> Result<Component> {
        let page = self.page(page_id)?;
        let inst: Vec<NodeData> = page.subtree(root).iter().filter_map(|id| page.node(id)).collect();
        let r = inst.first().ok_or_else(|| ProjectError::Invalid(format!("no layer {root}")))?;
        let cid = comp::link(r, cl::INSTANCE).ok_or_else(|| ProjectError::Invalid(format!("{root} is not an instance")))?.to_owned();
        let mut c = self.component(&cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        let deltas = comp::capture(&c.main, &inst, state.is_some());
        if deltas.is_empty() {
            return Err(ProjectError::Invalid("the instance has no overrides to save".into()));
        }
        match state {
            Some(s) => match c.states.iter_mut().find(|x| x.state == s) {
                Some(x) => comp::merge_deltas(&mut x.deltas, deltas),
                None => c.states.push(comp::StateDef { state: s.to_owned(), deltas }),
            },
            None => {
                let values = comp::instance_values(r);
                let when: Vec<(String, String)> = c
                    .props
                    .iter()
                    .filter(|p| p.kind == comp::PropKind::Variant)
                    .map(|p| (p.name.clone(), comp::value(p, &values).to_owned()))
                    .collect();
                if when.is_empty() {
                    return Err(ProjectError::Invalid("add a variant property first".into()));
                }
                match c.variants.iter_mut().find(|v| v.when == when) {
                    Some(v) => comp::merge_deltas(&mut v.deltas, deltas),
                    None => c.variants.push(comp::Variant { when, deltas }),
                }
            }
        }
        let page = self.page(page_id)?;
        let ids = page.subtree(root);
        let ((), ch) = page.write(origin, |txn, nodes| {
            for id in &ids {
                if let Some(m) = crate::model::node_map(txn, nodes, id) {
                    crate::model::set_link(txn, &m, cl::OV, None);
                }
            }
        });
        self.after_write(page_id, &ch, origin)?;
        self.put_component(c, origin)
    }

    /// Makes an instance plain layers.
    pub fn detach_instance(&mut self, page_id: &str, root: &str, origin: &str) -> Result<()> {
        let page = self.page(page_id)?;
        let ids = page.subtree(root);
        let snapshot: Vec<NodeData> = ids.iter().filter_map(|id| page.node(id)).collect();
        let ((), ch) = page.write(origin, |txn, nodes| {
            for n in &snapshot {
                if let Some(m) = crate::model::node_map(txn, nodes, &n.id) {
                    for (k, _) in &n.link {
                        if matches!(k.as_str(), cl::INSTANCE | cl::SRC | cl::OV | cl::STATE | cl::BEHAVIOUR) || k.starts_with(cl::PROP) {
                            crate::model::set_link(txn, &m, k, None);
                        }
                    }
                }
            }
        });
        self.after_write(page_id, &ch, origin)?;
        Ok(())
    }

    /// Makes an instance one of another component (overrides are dropped).
    pub fn swap_instance(&mut self, page_id: &str, root: &str, cid: &str, origin: &str) -> Result<()> {
        let c = self.component(cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        if let Some(host) = self.main_of(page_id, root)?
            && self.uses(cid, &host, 0)?
        {
            return Err(ProjectError::Invalid(format!("{} would contain itself", c.name)));
        }
        let page = self.page(page_id)?;
        let n = page.node(root).ok_or_else(|| ProjectError::Invalid(format!("no layer {root}")))?;
        if comp::link(&n, cl::INSTANCE).is_none() {
            return Err(ProjectError::Invalid(format!("{root} is not an instance")));
        }
        let ids = page.subtree(root);
        let ((), ch) = page.write(origin, |txn, nodes| {
            if let Some(m) = crate::model::node_map(txn, nodes, root) {
                for (k, _) in &n.link {
                    if k.starts_with(cl::PROP) || k == cl::STATE {
                        crate::model::set_link(txn, &m, k, None);
                    }
                }
                crate::model::set_link(txn, &m, cl::INSTANCE, Some(cid));
                crate::model::set_str(txn, &m, crate::model::f::NAME, Some(&c.name));
            }
            for id in &ids {
                if let Some(m) = crate::model::node_map(txn, nodes, id) {
                    crate::model::set_link(txn, &m, cl::OV, None);
                }
            }
        });
        self.after_write(page_id, &ch, origin)?;
        self.sync_instance_as(page_id, root, &c, origin)
    }

    /// Lists all named slots inside a component's main tree.
    pub fn component_slots(&mut self, cid: &str) -> Result<Vec<comp::SlotInfo>> {
        let c = self.component(cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        let main = self.main_tree(&c)?;
        Ok(comp::slots_in(&main))
    }

    /// Marks or unmarks a layer inside a main component as a named slot, then syncs all instances
    /// so slot boundaries propagate cleanly while preserving existing instance content.
    pub fn set_component_slot(
        &mut self,
        page_id: &str,
        layer_id: &str,
        slot: Option<&str>,
        origin: &str,
    ) -> Result<(String, Vec<comp::SlotInfo>)> {
        let cid = self
            .main_of(page_id, layer_id)?
            .ok_or_else(|| ProjectError::Invalid(format!("{layer_id} is not inside a main component")))?;
        let c = self.component(&cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        if layer_id == c.main {
            return Err(ProjectError::Invalid("the component's root layer cannot be a slot; pick a container layer inside it".into()));
        }
        let n = self.page(page_id)?.node(layer_id).ok_or_else(|| ProjectError::Invalid(format!("no layer {layer_id}")))?;
        if n.kind == crate::model::Kind::Text || n.kind == crate::model::Kind::Svg {
            return Err(ProjectError::Invalid(format!("{layer_id} is a text/SVG layer; slots must be container elements (e.g. div, section)")));
        }
        let clean = match slot {
            Some(raw) if !raw.trim().is_empty() => Some(comp::check_slot_name(raw).map_err(ProjectError::Invalid)?),
            _ => None,
        };
        if let Some(name) = &clean
            && let Some(other) = self.component_slots(&cid)?.into_iter().find(|x| x.id != layer_id && x.name.eq_ignore_ascii_case(name))
        {
            return Err(ProjectError::Invalid(format!("{} already has a slot named “{name}” ({}); give this one another name", c.name, other.id)));
        }
        let ((), ch) = self.page(page_id)?.write(origin, |txn, nodes| {
            if let Some(m) = crate::model::node_map(txn, nodes, layer_id) {
                crate::model::set_link(txn, &m, cl::SLOT, clean.as_deref());
            }
        });
        self.after_write(page_id, &ch, origin)?;
        self.sync_component(&cid)?;
        let slots = self.component_slots(&cid)?;
        Ok((cid, slots))
    }

    /// Pushes an instance's overrides straight to its main component so every other instance
    /// updates immediately, then clears the instance's local override flags.
    pub fn push_instance_overrides(&mut self, page_id: &str, root: &str, origin: &str) -> Result<Vec<String>> {
        let page = self.page(page_id)?;
        let inst: Vec<NodeData> = page.subtree(root).iter().filter_map(|id| page.node(id)).collect();
        let r = inst.first().ok_or_else(|| ProjectError::Invalid(format!("no layer {root}")))?;
        let cid = comp::link(r, cl::INSTANCE)
            .ok_or_else(|| ProjectError::Invalid(format!("{root} is not an instance")))?
            .to_owned();
        let c = self.component(&cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        let deltas = comp::capture(&c.main, &inst, false);
        if deltas.is_empty() {
            return Err(ProjectError::Invalid("the instance has no overrides to push to main".into()));
        }
        let mut updated_layers = Vec::new();
        let ((), ch_main) = self.page(&c.page)?.write(origin, |txn, nodes| {
            for d in &deltas {
                let Some(m) = crate::model::node_map(txn, nodes, &d.node) else { continue };
                for (k, v) in &d.styles {
                    crate::model::set_style(txn, &m, k, (!v.is_empty()).then_some(v.as_str()));
                }
                if let Some(t) = &d.text {
                    crate::model::set_runs(txn, &m, &crate::ops::text_runs(t));
                }
                if let Some(h) = d.hidden {
                    crate::model::set_flag(txn, &m, "hidden", h);
                }
                updated_layers.push(d.node.clone());
            }
        });
        let main_page = c.page.clone();
        self.after_write(&main_page, &ch_main, origin)?;
        // A text property's default wins over its layer's text on every instance, so pushed text
        // on a property's layer becomes that property's default too.
        let mut with_defaults = c.clone();
        for d in &deltas {
            let Some(t) = &d.text else { continue };
            for p in with_defaults.props.iter_mut().filter(|p| p.kind == comp::PropKind::Text && p.targets.contains(&d.node)) {
                p.default = t.clone();
            }
        }
        if with_defaults.props != c.props {
            self.put_component(with_defaults, origin)?;
        }

        // Clear the pushed overrides on the source instance.
        let ids: Vec<String> = inst.iter().map(|n| n.id.clone()).collect();
        let ((), ch_inst) = self.page(page_id)?.write(origin, |txn, nodes| {
            for id in &ids {
                if let Some(m) = crate::model::node_map(txn, nodes, id) {
                    crate::model::set_link(txn, &m, cl::OV, None);
                }
            }
        });
        self.after_write(page_id, &ch_inst, origin)?;
        self.sync_component(&cid)?;
        Ok(updated_layers)
    }

    /// Creates a clean, labeled Variant Matrix frame on `page_id` showcasing every variant and
    /// state of component `cid` side-by-side (Paper Components style).
    pub fn create_variant_matrix(
        &mut self,
        page_id: &str,
        cid: &str,
        x: f64,
        y: f64,
        origin: &str,
    ) -> Result<(String, Vec<String>)> {
        let c = self.component(cid).ok_or_else(|| ProjectError::Invalid(format!("no component {cid}")))?;
        struct Combo {
            label: String,
            vals: Vec<(String, String)>,
            state: Option<String>,
        }
        let mut combos: Vec<Combo> = Vec::new();
        // Collect combinations from the first two variant props (capped at 12 cards for clarity).
        let vprops: Vec<&comp::PropDef> = c.props.iter().filter(|p| p.kind == comp::PropKind::Variant).collect();
        if vprops.is_empty() {
            combos.push(Combo { label: "Default".into(), vals: Vec::new(), state: None });
        } else if vprops.len() == 1 {
            for opt in &vprops[0].options {
                combos.push(Combo {
                    label: format!("{} = {opt}", vprops[0].name),
                    vals: vec![(vprops[0].name.clone(), opt.clone())],
                    state: None,
                });
            }
        } else {
            for a in &vprops[0].options {
                for b in &vprops[1].options {
                    if combos.len() >= 12 {
                        break;
                    }
                    combos.push(Combo {
                        label: format!("{a} · {b}"),
                        vals: vec![(vprops[0].name.clone(), a.clone()), (vprops[1].name.clone(), b.clone())],
                        state: None,
                    });
                }
            }
        }
        for s in &c.states {
            if combos.len() >= 16 {
                break;
            }
            combos.push(Combo { label: format!("State: {}", s.state), vals: Vec::new(), state: Some(s.state.clone()) });
        }

        let cols = combos.len().clamp(1, 4) as f64;
        let rows = ((combos.len() as f64) / cols).ceil().max(1.0);
        let w = (cols * 320.0 + 96.0).clamp(420.0, 1440.0);
        let h = (rows * 260.0 + 132.0).clamp(320.0, 2400.0);
        let frame_name = format!("{} — Variants", c.name);
        let fid = self.create_frame(page_id, origin, Some(&frame_name), FrameBox { x, y, w, h })?;
        let header_html = format!(
            "<div data-b-name=\"Matrix header\" style=\"display:flex;align-items:center;justify-content:space-between;padding:0 0 16px 0;border-bottom:1px solid rgba(15,23,42,0.08)\"><div style=\"display:flex;align-items:center;gap:8px\"><p style=\"padding:3px 9px;border-radius:999px;background:rgba(139,92,246,0.12);color:#7c3aed;font-size:12px;font-weight:600\">◎ {}</p><p style=\"font-size:12px;color:#64748b\">{} variations</p></div></div><div data-b-name=\"Variants grid\" style=\"display:flex;flex-wrap:wrap;gap:20px;align-items:flex-start;padding-top:20px\"></div>",
            c.name.replace('&', "&amp;").replace('<', "&lt;"),
            combos.len()
        );
        let setup = self.apply_ops(
            page_id,
            &OpsRequest {
                frame: fid.clone(),
                rev: None,
                mutation_id: None,
                ops: vec![
                    ops::Op::SetStyles {
                        id: fid.clone(),
                        styles: ops::Entries::from([
                            ("background", Some("#f8fafc")),
                            ("padding", Some("32px")),
                            ("display", Some("flex")),
                            ("flex-direction", Some("column")),
                            ("font-family", Some("Geist, Inter, sans-serif")),
                        ]),
                    },
                    ops::Op::InsertHtml { parent: fid.clone(), html: header_html, position: ops::Position::Last },
                ],
            },
            origin,
        )?;
        let grid_id = {
            let page = self.page(page_id)?;
            setup
                .created
                .iter()
                .find(|id| page.node(id).and_then(|n| n.name).as_deref() == Some("Variants grid"))
                .cloned()
                .ok_or_else(|| ProjectError::Invalid("could not create matrix grid".into()))?
        };
        let mut instance_ids = Vec::new();
        for Combo { label, vals, state } in combos {
            let cell_html = format!(
                "<div data-b-name=\"{}\" style=\"display:flex;flex-direction:column;gap:10px;padding:16px;border-radius:12px;background:#ffffff;border:1px solid rgba(15,23,42,0.08);min-width:240px\"><p style=\"font-size:11px;font-weight:500;color:#7c3aed\">◎ {}</p><div data-b-name=\"Preview\" style=\"display:flex;align-items:center\"></div></div>",
                label.replace('"', "&quot;"),
                label.replace('&', "&amp;").replace('<', "&lt;")
            );
            let cell_res = self.apply_ops(
                page_id,
                &OpsRequest {
                    frame: fid.clone(),
                    rev: None,
                    mutation_id: None,
                    ops: vec![ops::Op::InsertHtml { parent: grid_id.clone(), html: cell_html, position: ops::Position::Last }],
                },
                origin,
            )?;
            let preview_id = {
                let page = self.page(page_id)?;
                cell_res
                    .created
                    .iter()
                    .find(|id| page.node(id).and_then(|n| n.name).as_deref() == Some("Preview"))
                    .cloned()
            };
            let Some(cell_id) = preview_id else { continue };
            let inst_id = self.create_instance(page_id, &cell_id, cid, None, &vals, origin)?;
            if let Some(st) = state {
                let _ = self.set_instance_props(page_id, &inst_id, &[], Some(Some(&st)), origin);
            }
            instance_ids.push(inst_id);
        }
        Ok((fid, instance_ids))
    }

    fn sync_instance(&mut self, page_id: &str, root: &str, c: &Component) -> Result<()> {
        self.sync_instance_as(page_id, root, c, SYNC_ORIGIN)
    }

    fn sync_instance_as(&mut self, page_id: &str, root: &str, c: &Component, origin: &str) -> Result<()> {
        let page = self.page(page_id)?;
        let inst: Vec<NodeData> = page.subtree(root).iter().filter_map(|id| page.node(id)).collect();
        let Some(r) = inst.first() else { return Ok(()) };
        let values = comp::instance_values(r);
        let resolved = self.resolved(c, &values, 0)?;
        if resolved.is_empty() {
            return Ok(());
        }
        let page = self.page(page_id)?;
        let mut used = std::collections::HashSet::new();
        let mut fresh = || loop {
            let id = page.fresh_id();
            if used.insert(id.clone()) {
                break id;
            }
        };
        let plan = comp::reconcile(&c.id, c.behaviour, &inst, &resolved, &mut fresh);
        if plan.put.is_empty() && plan.delete.is_empty() {
            return Ok(());
        }
        let ((), ch) = page.write(origin, |txn, nodes| {
            for n in &plan.put {
                crate::model::overwrite_node(txn, nodes, n);
            }
            for d in &plan.delete {
                nodes.remove(txn, d);
            }
        });
        self.syncing.push(c.id.clone());
        let r = self.after_write(page_id, &ch, origin);
        self.syncing.pop();
        r
    }

    /// Brings every instance of `cid` in line with its main.
    pub fn sync_component(&mut self, cid: &str) -> Result<()> {
        if self.syncing.iter().any(|c| c == cid) {
            return Ok(());
        }
        let Some(c) = self.component(cid) else { return Ok(()) };
        for (page_id, root) in self.instances_of(cid)? {
            self.sync_instance(&page_id, &root, &c)?;
        }
        Ok(())
    }

    /// After a local write: components whose main was touched re-sync their instances.
    fn follow_components(&mut self, page_id: &str, ch: &Changes) -> Result<()> {
        let mut todo = Vec::new();
        for c in self.components() {
            if c.page != page_id || self.syncing.contains(&c.id) {
                continue;
            }
            let page = self.page(page_id)?;
            if !page.exists(&c.main) {
                continue;
            }
            let ids: std::collections::HashSet<String> = page.subtree(&c.main).into_iter().collect();
            if ch.put.iter().any(|id| ids.contains(id)) || !ch.del.is_empty() {
                todo.push(c.id);
            }
        }
        for cid in todo {
            self.syncing.push(cid.clone());
            let r = (|| -> Result<()> {
                let Some(c) = self.component(&cid) else { return Ok(()) };
                for (page_id, root) in self.instances_of(&cid)? {
                    self.sync_instance(&page_id, &root, &c)?;
                }
                Ok(())
            })();
            self.syncing.pop();
            r?;
        }
        Ok(())
    }

    /// What an op batch will change on instance layers, so those fields become overrides.
    fn override_marks(&mut self, page_id: &str, req: &OpsRequest) -> Vec<(String, Vec<String>)> {
        use crate::ops::Op;
        let Ok(page) = self.page(page_id) else { return Vec::new() };
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let in_instance = |id: &str| {
            page.node(id).is_some_and(|n| comp::link(&n, cl::SRC).is_some() || comp::link(&n, cl::INSTANCE).is_some())
        };
        for op in &req.ops {
            let (id, fields): (&str, Vec<String>) = match op {
                Op::SetStyles { id, styles } => (id, styles.0.iter().map(|(k, _)| format!("style:{k}")).collect()),
                Op::ApplyToken { id, property, .. } => (id, vec![format!("style:{property}")]),
                Op::SetText { id, .. } => (id, vec!["text".into()]),
                Op::SetAttributes { id, attributes } => (id, attributes.0.iter().map(|(k, _)| format!("attr:{k}")).collect()),
                Op::SetFlags { id, hidden: Some(_), .. } => (id, vec!["hidden".into()]),
                Op::Rename { id, .. } => (id, vec!["name".into()]),
                Op::SetRole { id, .. } => (id, vec!["role".into()]),
                Op::SetMaterial { ids, .. } => {
                    for i in ids {
                        if in_instance(i) {
                            out.push((i.clone(), vec!["mat".into()]));
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            if in_instance(id) {
                out.push((id.to_owned(), fields));
            }
        }
        out
    }

    fn after_instance_edits(
        &mut self,
        page_id: &str,
        req: &OpsRequest,
        result: &OpsResult,
        marks: &[(String, Vec<String>)],
        origin: &str,
    ) -> Result<()> {
        use crate::ops::Op;
        // Duplicating a main component makes an instance of it.
        let mut dup_mains: Vec<(String, String)> = Vec::new();
        for op in &req.ops {
            if let Op::Duplicate { id, .. } = op
                && let Some(n) = self.page(page_id)?.node(id)
                && let Some(cid) = comp::link(&n, cl::COMPONENT)
            {
                dup_mains.push((id.clone(), cid.to_owned()));
            }
        }
        let page = self.page(page_id)?;
        let mut writes: Vec<LinkWrite> = Vec::new();
        for (id, fields) in marks {
            if let Some(n) = page.node(id)
                && let Some(ov) = comp::add_overrides(&n, fields)
            {
                writes.push((id.clone(), vec![(cl::OV.to_owned(), Some(ov))]));
            }
        }
        for (main, cid) in &dup_mains {
            let subtree: std::collections::HashSet<String> = page.subtree(main).into_iter().collect();
            for (old, new) in &result.id_map {
                if !subtree.contains(old) {
                    continue;
                }
                if old == main {
                    writes.push((new.clone(), vec![(cl::COMPONENT.to_owned(), None), (cl::INSTANCE.to_owned(), Some(cid.clone()))]));
                } else {
                    let mut w = vec![(cl::SRC.to_owned(), Some(old.clone()))];
                    if let Some(n) = page.node(new)
                        && comp::link(&n, cl::INSTANCE).is_some()
                    {
                        // A nested instance inside the main is copied as plain layers of this one.
                        w.push((cl::INSTANCE.to_owned(), None));
                    }
                    writes.push((new.clone(), w));
                }
            }
        }
        if writes.is_empty() {
            return Ok(());
        }
        let ((), ch) = page.write(origin, |txn, nodes| {
            for (id, links) in &writes {
                if let Some(m) = crate::model::node_map(txn, nodes, id) {
                    for (k, v) in links {
                        crate::model::set_link(txn, &m, k, v.as_deref());
                    }
                }
            }
        });
        self.after_write(page_id, &ch, origin)
    }

    // ---------- libraries (D-158) ----------

    /// Writes `library.json` beside the project: its own components and its tokens.
    pub fn publish_library(&mut self) -> Result<(PathBuf, u32)> {
        let version = self.note("library_version")?.and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) + 1;
        let mut components = Vec::new();
        for c in self.components().into_iter().filter(|c| c.library.is_none()) {
            let nodes = self.main_tree(&c)?;
            if !nodes.is_empty() {
                components.push(comp::LibraryComponent { component: c, nodes });
            }
        }
        let file = comp::LibraryFile {
            kind: comp::LIBRARY_KIND.into(),
            id: self.file.id.clone(),
            name: self.file.name.clone(),
            version,
            tokens: self.tokens(),
            components,
        };
        let path = self.dir.join("library.json");
        std::fs::write(&path, serde_json::to_string_pretty(&file).map_err(|e| ProjectError::Invalid(e.to_string()))?)?;
        self.set_note("library_version", &version.to_string())?;
        Ok((path, version))
    }

    pub fn libraries(&self) -> Vec<comp::Library> {
        self.entries("libraries").unwrap_or_default()
    }

    fn read_library(path: &Path) -> Result<comp::LibraryFile> {
        let path = if path.is_dir() { path.join("library.json") } else { path.to_owned() };
        let text = std::fs::read_to_string(&path).map_err(|e| ProjectError::Invalid(format!("cannot read {}: {e}", path.display())))?;
        let f: comp::LibraryFile = serde_json::from_str(&text).map_err(|e| ProjectError::Invalid(format!("not a Beryl library: {e}")))?;
        if f.kind != comp::LIBRARY_KIND {
            return Err(ProjectError::Invalid("not a Beryl library".into()));
        }
        Ok(f)
    }

    /// Subscribes to another project's library (its folder or `library.json`): its components
    /// arrive on a page of their own and its tokens merge in.
    pub fn subscribe_library(&mut self, path: &Path, origin: &str) -> Result<comp::Library> {
        let f = Self::read_library(path)?;
        if f.id == self.file.id {
            return Err(ProjectError::Invalid("a project cannot subscribe to its own library".into()));
        }
        if let Some(l) = self.libraries().into_iter().find(|l| l.id == f.id) {
            return Ok(l);
        }
        let page = self.create_page(&format!("Library · {}", f.name))?;
        let lib = comp::Library {
            id: f.id.clone(),
            name: f.name.clone(),
            path: path.display().to_string(),
            version: 0,
            page: page.id,
            hashes: Vec::new(),
        };
        self.put_entry("libraries", &lib.id.clone(), &lib, origin)?;
        self.import_library(lib, &f, origin)
    }

    /// Libraries whose file has a newer version than the one accepted here.
    pub fn library_updates(&mut self) -> Vec<comp::LibraryUpdate> {
        let mut out = Vec::new();
        let tokens = self.tokens();
        for lib in self.libraries() {
            let Ok(f) = Self::read_library(Path::new(&lib.path)) else { continue };
            if f.version <= lib.version {
                continue;
            }
            let mut u = comp::LibraryUpdate {
                library: lib.id.clone(),
                name: lib.name.clone(),
                from: lib.version,
                to: f.version,
                added: Vec::new(),
                changed: Vec::new(),
                removed: Vec::new(),
                tokens: Vec::new(),
            };
            for lc in &f.components {
                match lib.hashes.iter().find(|(id, _)| *id == lc.component.id) {
                    None => u.added.push(lc.component.name.clone()),
                    Some((_, h)) if *h != comp::fingerprint(lc) => u.changed.push(lc.component.name.clone()),
                    _ => {}
                }
            }
            for (id, _) in &lib.hashes {
                if !f.components.iter().any(|lc| &lc.component.id == id) {
                    u.removed.push(self.component(id).map_or_else(|| id.clone(), |c| c.name));
                }
            }
            for t in &f.tokens {
                if tokens.iter().find(|x| x.name == t.name).is_none_or(|x| x.light != t.light || x.dark != t.dark || x.modes != t.modes || x.typography != t.typography) {
                    u.tokens.push(t.name.clone());
                }
            }
            out.push(u);
        }
        out
    }

    /// Takes a library's current version: components added, changed (instances follow) and
    /// removed (their instances are detached), tokens merged.
    pub fn accept_library_update(&mut self, id: &str, origin: &str) -> Result<comp::Library> {
        let lib = self.libraries().into_iter().find(|l| l.id == id).ok_or_else(|| ProjectError::Invalid(format!("no library {id}")))?;
        let f = Self::read_library(Path::new(&lib.path))?;
        self.import_library(lib, &f, origin)
    }

    fn import_library(&mut self, mut lib: comp::Library, f: &comp::LibraryFile, origin: &str) -> Result<comp::Library> {
        self.apply_theme(&Theme { kind: design::THEME_KIND.into(), version: 1, tokens: f.tokens.clone(), screens: Vec::new(), modes: Vec::new() }, false, origin)?;
        // The library's page holds one frame for its mains.
        let page_id = lib.page.clone();
        let frame = match self.page(&page_id)?.frames().into_iter().next() {
            Some(fr) => fr,
            None => self.create_frame(&page_id, origin, Some(&format!("{} components", f.name)), FrameBox { x: 0.0, y: 0.0, w: 1200.0, h: 900.0 })?,
        };
        for (cid, _) in &lib.hashes {
            if !f.components.iter().any(|lc| &lc.component.id == cid) {
                if let Some(c) = self.component(cid) {
                    for (pg, root) in self.instances_of(cid)? {
                        self.detach_instance(&pg, &root, origin)?;
                    }
                    let main = c.main.clone();
                    let ids = self.page(&page_id)?.subtree(&main);
                    let ((), ch) = self.page(&page_id)?.write(origin, |txn, nodes| {
                        for i in &ids {
                            nodes.remove(txn, i);
                        }
                    });
                    self.after_write(&page_id, &ch, origin)?;
                }
                self.remove_entry("components", cid, origin)?;
            }
        }
        let orders = crate::order::n_between(self.page(&page_id)?.child_orders(Some(&frame)).last().map(|(o, _)| o.as_str()), None, f.components.len().max(1));
        let mut hashes = Vec::new();
        for (i, lc) in f.components.iter().enumerate() {
            let cid = lc.component.id.clone();
            let existing = self.component(&cid);
            let Some(root) = lc.nodes.first() else { continue };
            let page = self.page(&page_id)?;
            let mut nodes = lc.nodes.clone();
            let (parent, order) = match &existing {
                Some(c) if page.exists(&c.main) => {
                    let cur = page.node(&c.main).expect("exists");
                    (cur.parent.unwrap_or_else(|| frame.clone()), cur.order)
                }
                _ => (frame.clone(), orders.get(i).cloned().unwrap_or_else(|| crate::order::between(None, None))),
            };
            for n in &mut nodes {
                n.root = Some(frame.clone());
            }
            nodes[0].parent = Some(parent);
            nodes[0].order = order;
            let keep: std::collections::HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
            let stale: Vec<String> = match &existing {
                Some(c) => page.subtree(&c.main).into_iter().filter(|id| !keep.contains(id.as_str())).collect(),
                None => Vec::new(),
            };
            let ((), ch) = page.write(origin, |txn, map| {
                for n in &nodes {
                    crate::model::overwrite_node(txn, map, n);
                }
                for s in &stale {
                    map.remove(txn, s);
                }
            });
            let mut c = lc.component.clone();
            c.page = page_id.clone();
            c.main = root.id.clone();
            c.library = Some(comp::LibraryRef { library: lib.id.clone(), version: f.version });
            self.put_entry("components", &cid, &c, origin)?;
            self.after_write(&page_id, &ch, origin)?;
            self.sync_component(&cid)?;
            hashes.push((cid, comp::fingerprint(lc)));
        }
        lib.version = f.version;
        lib.name = f.name.clone();
        lib.hashes = hashes;
        self.put_entry("libraries", &lib.id.clone(), &lib, origin)?;
        Ok(lib)
    }

    /// The design CSS frames get: tokens, then component states.
    pub fn design_css(&self) -> String {
        format!("{}{}{}", self.tokens_css(), comp::states_css(&self.components()), crate::motion::css(&self.motions()))
    }

    // ---------- diagrams (step 11, D-164) ----------

    /// Draws Mermaid as a new frame of ordinary layers, to the right of the page's frames unless
    /// a position is given. Returns the frame id and what was drawn.
    pub fn create_diagram(&mut self, page_id: &str, src: &str, name: Option<&str>, at: Option<(f64, f64)>, origin: &str) -> Result<(String, crate::diagram::Built)> {
        let built = crate::diagram::build(src).map_err(ProjectError::Invalid)?;
        let (x, y) = match at {
            Some(p) => p,
            None => {
                let pg = self.page(page_id)?;
                let boxes: Vec<FrameBox> = pg.child_ids(None).iter().filter_map(|id| pg.node(id).and_then(|n| n.frame)).collect();
                let right = boxes.iter().map(|b| b.x + b.w).fold(f64::NEG_INFINITY, f64::max);
                let top = boxes.iter().map(|b| b.y).fold(f64::INFINITY, f64::min);
                if boxes.is_empty() { (0.0, 0.0) } else { (right + 120.0, top) }
            }
        };
        let title = name.map(str::to_owned).unwrap_or_else(|| format!("Diagram · {}", built.kind));
        let frame = self.create_frame(page_id, origin, Some(&title), FrameBox { x, y, w: built.w.ceil(), h: built.h.ceil() })?;
        let req = OpsRequest {
            frame: frame.clone(),
            rev: None,
            ops: vec![
                ops::Op::SetStyles { id: frame.clone(), styles: ops::Entries(vec![("position".into(), Some("relative".into())), ("background".into(), Some("#fafafa".into()))]) },
                ops::Op::InsertHtml { parent: frame.clone(), html: built.html.clone(), position: ops::Position::Last },
            ],
            mutation_id: None,
        };
        self.apply_ops(page_id, &req, origin)?;
        Ok((frame, built))
    }

    // ---------- dials (step 11, D-163) ----------

    pub fn dials(&self) -> Vec<crate::motion::Dials> {
        self.entries("dials").unwrap_or_default()
    }

    pub fn put_dials(&mut self, d: crate::motion::Dials, origin: &str) -> Result<crate::motion::Dials> {
        crate::motion::check_dials(&d).map_err(ProjectError::Invalid)?;
        self.put_entry("dials", &d.frame.clone(), &d, origin)?;
        Ok(d)
    }

    pub fn remove_dials(&mut self, frame: &str, origin: &str) -> Result<()> {
        self.remove_entry("dials", frame, origin)
    }

    // ---------- states of a screen (step 11, D-163) ----------

    /// A frame's states: its child containers linked `screen-state`, with whether each is shown.
    pub fn screen_states(&mut self, page_id: &str, frame: &str) -> Result<Vec<(String, String, bool)>> {
        let pg = self.page(page_id)?;
        Ok(pg
            .child_ids(Some(frame))
            .into_iter()
            .filter_map(|id| {
                let n = pg.node(&id)?;
                let name = n.link.iter().find(|(k, _)| k == "screen-state")?.1.clone();
                Some((id, name, !n.hidden))
            })
            .collect())
    }

    /// Runs several writes on a page as one step of undo.
    pub fn as_one<T>(&mut self, page_id: &str, origin: &str, f: impl FnOnce(&mut Project) -> Result<T>) -> Result<T> {
        let mark = self.page(page_id)?.step_mark();
        let r = f(self);
        let author = author_of(origin).to_owned();
        self.page(page_id)?.join_steps(&author, mark);
        r
    }

    /// Adds a state to a frame as a copy of the one shown, and shows it. The first call wraps the
    /// frame's content as `default` (a `display: contents` container, so layout is unchanged).
    /// Returns the new state's container id.
    pub fn add_state(&mut self, page_id: &str, frame: &str, name: &str, origin: &str) -> Result<String> {
        let name = name.trim().to_lowercase().replace(' ', "-");
        if name.is_empty() || name.len() > 64 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Err(ProjectError::Invalid(format!("{name:?} is not a state name")));
        }
        let mut states = self.screen_states(page_id, frame)?;
        if states.iter().any(|(_, n, _)| *n == name) {
            return Err(ProjectError::Invalid(format!("the frame already has a state {name:?}")));
        }
        let req = |ops: Vec<ops::Op>| OpsRequest { frame: frame.to_owned(), rev: None, ops, mutation_id: None };
        if states.is_empty() {
            let kids = self.page(page_id)?.child_ids(Some(frame));
            let r = self.apply_ops(page_id, &req(vec![ops::Op::InsertHtml { parent: frame.to_owned(), html: "<div style=\"display: contents\"></div>".into(), position: ops::Position::First }]), origin)?;
            let wrap = r.created.first().cloned().ok_or_else(|| ProjectError::Invalid("could not wrap the frame".into()))?;
            let mut moves: Vec<ops::Op> = kids.iter().map(|k| ops::Op::Reparent { id: k.clone(), parent: wrap.clone(), position: ops::Position::Last }).collect();
            moves.push(ops::Op::SetLink { ids: vec![wrap.clone()], link: ops::Entries(vec![("screen-state".into(), Some("default".into()))]) });
            moves.push(ops::Op::Rename { id: wrap.clone(), name: Some("State · default".into()) });
            self.apply_ops(page_id, &req(moves), origin)?;
            states = self.screen_states(page_id, frame)?;
        }
        let shown = states.iter().find(|s| s.2).or(states.first()).map(|s| s.0.clone()).expect("at least one state");
        let r = self.apply_ops(page_id, &req(vec![ops::Op::Duplicate { id: shown.clone(), position: None }]), origin)?;
        let copy = r.id_map.iter().find(|(a, _)| *a == shown).map(|(_, b)| b.clone()).ok_or_else(|| ProjectError::Invalid("could not copy the state".into()))?;
        self.apply_ops(
            page_id,
            &req(vec![
                ops::Op::SetLink { ids: vec![copy.clone()], link: ops::Entries(vec![("screen-state".into(), Some(name.clone()))]) },
                ops::Op::Rename { id: copy.clone(), name: Some(format!("State · {name}")) },
            ]),
            origin,
        )?;
        self.show_state(page_id, frame, &name, origin)?;
        Ok(copy)
    }

    /// Shows one state of a frame and hides the others, as one write.
    pub fn show_state(&mut self, page_id: &str, frame: &str, name: &str, origin: &str) -> Result<()> {
        let states = self.screen_states(page_id, frame)?;
        if !states.iter().any(|(_, n, _)| n == name) {
            return Err(ProjectError::Invalid(format!("the frame has no state {name:?}")));
        }
        let ops: Vec<ops::Op> = states
            .iter()
            .filter(|(_, n, shown)| (n == name) != *shown)
            .map(|(id, n, _)| ops::Op::SetFlags { id: id.clone(), hidden: Some(n != name), locked: None })
            .collect();
        if !ops.is_empty() {
            self.apply_ops(page_id, &OpsRequest { frame: frame.to_owned(), rev: None, ops, mutation_id: None }, origin)?;
        }
        Ok(())
    }

    // ---------- motion (step 11, D-160) ----------

    /// The project's own motions (built-ins are not stored).
    pub fn motions(&self) -> Vec<crate::motion::Motion> {
        let mut v: Vec<crate::motion::Motion> = self.entries("motions").unwrap_or_default();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    /// Built-ins, then the project's (which replace a built-in of the same name).
    pub fn all_motions(&self) -> Vec<crate::motion::Motion> {
        let own = self.motions();
        let mut all: Vec<_> = crate::motion::builtins().into_iter().filter(|b| !own.iter().any(|m| m.name == b.name)).collect();
        all.extend(own);
        all
    }

    pub fn put_motion(&mut self, name: &str, keyframes: &str, note: &str, origin: &str) -> Result<crate::motion::Motion> {
        let keyframes = crate::motion::normalize(name, keyframes).map_err(ProjectError::Invalid)?;
        let m = crate::motion::Motion { name: name.to_owned(), keyframes, note: note.trim().to_owned(), builtin: false };
        self.put_entry("motions", name, &m, origin)?;
        Ok(m)
    }

    pub fn remove_motion(&mut self, name: &str, origin: &str) -> Result<()> {
        self.remove_entry("motions", name, origin)
    }

    // ---------- design memory (step 10, D-157) ----------

    /// Guidelines and decisions used to be per-machine notes; they now live in the project doc so
    /// they sync. Moves them once, then clears the notes.
    fn migrate_memory(&mut self) -> Result<()> {
        if let Some(g) = self.note("guidelines")?.filter(|g| !g.trim().is_empty()) {
            if self.style_guides().is_empty() {
                let guide = StyleGuide {
                    id: "project".into(),
                    name: "Project guidelines".into(),
                    text: g,
                    active: true,
                    updated: now_ms(),
                    by: None,
                };
                self.put_entry("guidelines", "project", &guide, "system:migrate")?;
            }
            self.set_note("guidelines", "")?;
        }
        if let Some(d) = self.note("decisions")?.filter(|d| !d.trim().is_empty()) {
            for (i, line) in d.lines().enumerate() {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
                let what = v.get("what").and_then(|x| x.as_str()).unwrap_or_default();
                if what.trim().is_empty() {
                    continue;
                }
                let at = v.get("at").and_then(serde_json::Value::as_i64).unwrap_or(0);
                let dec = Decision {
                    id: format!("d-{at:x}-{i}"),
                    what: what.to_owned(),
                    why: v.get("why").and_then(|x| x.as_str()).map(str::to_owned),
                    by: v.get("by").and_then(|x| x.as_str()).map(str::to_owned),
                    at,
                };
                self.put_entry("decisions", &dec.id.clone(), &dec, "system:migrate")?;
            }
            self.set_note("decisions", "")?;
        }
        Ok(())
    }

    pub fn brief(&self) -> Brief {
        self.entry("brief", "brief").ok().flatten().unwrap_or_default()
    }

    pub fn set_brief(&mut self, text: &str, origin: &str) -> Result<Brief> {
        if text.len() > memory::BRIEF_MAX {
            return Err(ProjectError::Invalid(format!("a brief is at most {} characters", memory::BRIEF_MAX)));
        }
        let b = Brief { text: text.to_owned(), updated: now_ms(), by: Some(author_of(origin).to_owned()) };
        self.put_entry("brief", "brief", &b, origin)?;
        Ok(b)
    }

    pub fn pins(&self) -> Vec<Pin> {
        let mut v: Vec<Pin> = self.entries("pins").unwrap_or_default();
        v.sort_by_key(|p| p.at);
        v
    }

    pub fn put_pin(&mut self, mut pin: Pin, origin: &str) -> Result<Pin> {
        if pin.frame.trim().is_empty() || pin.page.trim().is_empty() {
            return Err(ProjectError::Invalid("a pin names a page and a frame".into()));
        }
        if pin.id.is_empty() {
            pin.id = format!("pin-{}", pin.frame);
        }
        if pin.at == 0 {
            pin.at = now_ms();
        }
        pin.by.get_or_insert_with(|| author_of(origin).to_owned());
        self.put_entry("pins", &pin.id.clone(), &pin, origin)?;
        Ok(pin)
    }

    pub fn decisions(&self) -> Vec<Decision> {
        let mut v: Vec<Decision> = self.entries("decisions").unwrap_or_default();
        v.sort_by_key(|d| d.at);
        v
    }

    pub fn save_decision(&mut self, what: &str, why: Option<&str>, origin: &str) -> Result<Decision> {
        let what = what.trim();
        if what.is_empty() {
            return Err(ProjectError::Invalid("a decision says what was decided".into()));
        }
        let at = now_ms();
        let d = Decision {
            id: format!("d-{at:x}-{:x}", memory::fnv(what) & 0xffff),
            what: what.to_owned(),
            why: why.map(str::trim).filter(|w| !w.is_empty()).map(str::to_owned),
            by: Some(author_of(origin).to_owned()),
            at,
        };
        self.put_entry("decisions", &d.id.clone(), &d, origin)?;
        Ok(d)
    }

    pub fn style_guides(&self) -> Vec<StyleGuide> {
        let mut v: Vec<StyleGuide> = self.entries("guidelines").unwrap_or_default();
        v.sort_by_key(|g| g.name.to_lowercase());
        v
    }

    pub fn put_style_guide(&mut self, mut g: StyleGuide, origin: &str) -> Result<StyleGuide> {
        g.name = g.name.trim().to_owned();
        if g.name.is_empty() {
            return Err(ProjectError::Invalid("a style guide needs a name".into()));
        }
        if g.text.len() > memory::BRIEF_MAX {
            return Err(ProjectError::Invalid(format!("a style guide is at most {} characters", memory::BRIEF_MAX)));
        }
        if g.id.is_empty() {
            g.id = format!("g-{:x}", memory::fnv(&format!("{}{}", g.name, now_ms())));
        }
        g.updated = now_ms();
        g.by = Some(author_of(origin).to_owned());
        self.put_entry("guidelines", &g.id.clone(), &g, origin)?;
        Ok(g)
    }

    pub fn rules(&self) -> Vec<Rule> {
        let mut v: Vec<Rule> = self.entries("rules").unwrap_or_default();
        v.sort_by(|a, b| a.at.cmp(&b.at).then(a.id.cmp(&b.id)));
        v
    }

    /// A rule proposed by an agent or written by the user (users' rules start approved).
    pub fn propose_rule(&mut self, text: &str, why: Option<&str>, origin: &str) -> Result<Rule> {
        let text = text.trim();
        if text.is_empty() || text.len() > 300 {
            return Err(ProjectError::Invalid("a rule is one line of at most 300 characters".into()));
        }
        let keys = memory::keywords(text);
        if let Some(r) = self.rules().into_iter().find(|r| memory::similarity(&memory::keywords(&r.text), &keys) >= 0.85) {
            return Ok(r);
        }
        let author = author_of(origin).to_owned();
        let r = Rule {
            id: format!("r-{:x}", memory::fnv(text)),
            text: text.to_owned(),
            why: why.map(str::trim).filter(|w| !w.is_empty()).map(str::to_owned),
            status: if author.starts_with("user:") { RuleStatus::Approved } else { RuleStatus::Proposed },
            source: author,
            evidence: Vec::new(),
            count: 1,
            at: now_ms(),
        };
        self.put_entry("rules", &r.id.clone(), &r, origin)?;
        Ok(r)
    }

    pub fn set_rule_status(&mut self, id: &str, status: RuleStatus, text: Option<&str>, origin: &str) -> Result<Rule> {
        let mut r: Rule = self.entry("rules", id)?.ok_or_else(|| ProjectError::Invalid(format!("no rule {id}")))?;
        r.status = status;
        if let Some(t) = text.map(str::trim).filter(|t| !t.is_empty()) {
            r.text = t.to_owned();
        }
        self.put_entry("rules", id, &r, origin)?;
        Ok(r)
    }

    /// Reads the user's words in this project's chats and decisions, and stores new proposals.
    pub fn distill_rules(&mut self, origin: &str) -> Result<Vec<Rule>> {
        let mut feedback = Vec::new();
        for t in self.threads()? {
            if let Some(json) = self.thread(&t.id)? {
                feedback.extend(memory::thread_feedback(&t.id, &json));
            }
        }
        for d in self.decisions() {
            let text = match &d.why {
                Some(w) => format!("{}. {w}", d.what),
                None => d.what.clone(),
            };
            feedback.push(memory::Feedback { text, from: d.id.clone() });
        }
        let found = memory::distill(&feedback, &self.rules(), now_ms());
        if !found.is_empty() {
            let items: Vec<(String, Rule)> = found.iter().map(|r| (r.id.clone(), r.clone())).collect();
            self.put_entries("rules", &items, &[], origin)?;
        }
        Ok(found)
    }

    // ---------- the review layer (step 11, D-166) ----------

    /// Every comment, note, question, annotation and sticky note, by number.
    pub fn comments(&self) -> Vec<crate::review::Comment> {
        let mut v: Vec<crate::review::Comment> = self.entries("comments").unwrap_or_default();
        v.sort_by_key(|c| c.number);
        v
    }

    /// Adds or updates a comment; a new one gets the next number.
    pub fn put_comment(&mut self, mut c: crate::review::Comment, origin: &str) -> Result<crate::review::Comment> {
        crate::review::check(&c).map_err(ProjectError::Invalid)?;
        let existing: Option<crate::review::Comment> = self.entry("comments", &c.id)?;
        c.number = match &existing {
            Some(e) => e.number,
            None => self.comments().iter().map(|x| x.number).max().unwrap_or(0) + 1,
        };
        if c.created == 0.0 {
            c.created = existing.as_ref().map_or(now_ms() as f64, |e| e.created);
        }
        c.updated = now_ms() as f64;
        self.put_entry("comments", &c.id.clone(), &c, origin)?;
        Ok(c)
    }

    pub fn comment(&self, id: &str) -> Result<Option<crate::review::Comment>> {
        self.entry("comments", id)
    }

    /// Takes a comment for an agent outside Beryl (D-245): it becomes `working` under that agent's
    /// name, so no second agent starts on it, and the page is checkpointed so what the agent
    /// changes from here can be accepted or reverted on its own.
    pub fn claim_comment(&mut self, id: &str, client: &str, origin: &str) -> Result<crate::review::Comment> {
        let mut c = self.comment(id)?.ok_or_else(|| ProjectError::Invalid(format!("no comment {id}")))?;
        crate::review::can_claim(&c, client, now_ms() as f64).map_err(ProjectError::Invalid)?;
        if c.status == "working" && c.agent.as_deref() == Some(client) {
            return Ok(c);
        }
        let label = format!("Comment {}", c.number);
        c.before = Some(self.checkpoint(&c.page.clone(), "comment", Some(&label), Some(origin))?.id);
        c.after = None;
        c.after_crop = None;
        c.status = "working".into();
        c.agent = Some(client.to_owned());
        c.to.get_or_insert_with(|| client.to_owned());
        self.put_comment(c, origin)
    }

    /// An agent's reply. When the agent claimed the comment and hands it back, the page is
    /// checkpointed again: before and after are the change the user accepts or reverts.
    pub fn reply_comment(&mut self, id: &str, text: String, status: &str, client: &str, origin: &str) -> Result<crate::review::Comment> {
        let mut c = self.comment(id)?.ok_or_else(|| ProjectError::Invalid(format!("no comment {id}")))?;
        if c.to.is_some() && c.status == "working" && c.agent.as_deref() == Some(client) && status != "working" && c.before.is_some() {
            let label = format!("Comment {}", c.number);
            c.after = Some(self.checkpoint(&c.page.clone(), "comment", Some(&label), Some(origin))?.id);
        }
        c.replies.push(crate::review::Reply { author: origin.to_owned(), text, at: now_ms() as f64 });
        c.status = status.to_owned();
        self.put_comment(c, origin)
    }

    pub fn remove_comment(&mut self, id: &str, origin: &str) -> Result<()> {
        self.remove_entry("comments", id, origin)
    }

    /// Reverts what happened to some layers between two checkpoints (change review: reject one
    /// change and keep the rest).
    pub fn revert_some(&mut self, before: &str, after: &str, ids: &[String]) -> Result<()> {
        let (page_id, b) = self.snapshot_at(before)?;
        let (page_after, a) = self.snapshot_at(after)?;
        if page_id != page_after {
            return Err(ProjectError::Invalid("checkpoints are on different pages".into()));
        }
        // "Before" is the after state with only these layers put back.
        let mut only = a.clone();
        for id in ids {
            match b.get(id) {
                Some(n) => {
                    only.insert(id.clone(), n.clone());
                }
                None => {
                    only.remove(id);
                }
            }
        }
        let origin = "system:revert";
        let ch = history::revert(self.page(&page_id)?, &only, &a, origin);
        self.store.log(&page_id, origin, "revert", &serde_json::json!({ "before": before, "after": after, "ids": ids }).to_string())?;
        self.after_write(&page_id, &ch, origin)
    }

    /// A frame as it was at a checkpoint, as HTML (change review's before and after pictures).
    pub fn frame_html_at(&self, cp: &str, frame: &str) -> Result<Option<(String, FrameBox)>> {
        let (_, snap) = self.snapshot_at(cp)?;
        let Some(fb) = snap.get(frame).and_then(|n| n.frame) else { return Ok(None) };
        let mut scratch = Page::with_client("scratch", Some(1));
        history::restore(&mut scratch, &snap, "system:scratch");
        Ok(Some((scratch.html(frame, crate::html::SerializeOpts { meta: false }), fb)))
    }

    /// The project doc's state vector (sync, step 9).
    pub fn project_state_vector(&self) -> StateVector {
        self.pdoc.doc.transact().state_vector()
    }

    /// The project doc's diff for a peer (sync, step 9).
    pub fn project_diff(&self, sv: &StateVector) -> Vec<u8> {
        self.pdoc.doc.transact().encode_state_as_update_v1(sv)
    }

    /// A page doc's state vector (sync, step 9).
    pub fn page_state_vector(&mut self, page_id: &str) -> Result<StateVector> {
        Ok(self.page(page_id)?.state_vector())
    }

    /// A page doc's diff for a peer (sync, step 9).
    pub fn page_diff(&mut self, page_id: &str, sv: &StateVector) -> Result<Vec<u8>> {
        Ok(self.page(page_id)?.encode_diff(sv))
    }

    /// Applies an encoded project-doc update from a remote peer (`remote:<peer>`), persists it,
    /// and returns which shared project maps changed (e.g. `pages`, `claims`, `tasks`, `comments`).
    pub fn apply_remote_project(&mut self, update: &[u8], peer: &str) -> Result<Vec<String>> {
        use yrs::DeepObservable as _;
        let up = Update::decode_v1(update).map_err(|e| ProjectError::Doc(e.to_string()))?;
        let touched: Arc<Mutex<Vec<String>>> = Arc::default();
        let mut keys = Vec::new();
        for name in PROJECT_MAPS {
            let map = self.pdoc.doc.get_or_insert_map(*name);
            let t = touched.clone();
            let n = (*name).to_owned();
            let sub_key = format!("beryl-remote-watch-{name}");
            map.observe_deep(sub_key.clone(), move |_, events| {
                if events.iter().next().is_some() {
                    let mut list = t.lock().expect("touched");
                    if !list.contains(&n) {
                        list.push(n.clone());
                    }
                }
            });
            keys.push((*name, sub_key));
        }
        let origin = format!("remote:{peer}");
        let res = {
            let mut txn = self.pdoc.doc.transact_mut_with(origin.as_str());
            txn.apply_update(up).map_err(|e| ProjectError::Doc(e.to_string()))
        };
        for (name, sub_key) in keys {
            let map = self.pdoc.doc.get_or_insert_map(name);
            map.unobserve_deep(sub_key);
        }
        res?;
        self.flush_project()?;
        let changed = std::mem::take(&mut *touched.lock().expect("touched"));
        Ok(changed)
    }

    /// Verifies whether a project-doc update only touches `comments` / `annotations` (for
    /// comment-only guest enforcement on the host, BUILD §9 & ARCHITECTURE §2.8).
    pub fn is_comment_only_project_update(&self, update: &[u8]) -> Result<bool> {
        use yrs::DeepObservable as _;
        let scratch = ProjectDoc::new();
        let base = self.project_diff(&StateVector::default());
        let base_up = Update::decode_v1(&base).map_err(|e| ProjectError::Doc(e.to_string()))?;
        scratch
            .doc
            .transact_mut_with("system:check")
            .apply_update(base_up)
            .map_err(|e| ProjectError::Doc(e.to_string()))?;

        let forbidden = Arc::new(std::sync::atomic::AtomicBool::new(false));
        for name in PROJECT_MAPS {
            if matches!(*name, "comments" | "annotations") {
                continue;
            }
            let map = scratch.doc.get_or_insert_map(*name);
            let flag = forbidden.clone();
            map.observe_deep(format!("check-{name}"), move |_, events| {
                if events.iter().next().is_some() {
                    flag.store(true, std::sync::atomic::Ordering::Release);
                }
            });
        }
        let incoming = Update::decode_v1(update).map_err(|e| ProjectError::Doc(e.to_string()))?;
        scratch
            .doc
            .transact_mut_with("remote:check")
            .apply_update(incoming)
            .map_err(|e| ProjectError::Doc(e.to_string()))?;
        Ok(!forbidden.load(std::sync::atomic::Ordering::Acquire))
    }
}

fn op_name(o: &ops::Op) -> String {
    serde_json::to_value(o)
        .ok()
        .and_then(|v| v.get("op").and_then(|s| s.as_str().map(str::to_owned)))
        .unwrap_or_default()
}

// ---------- tastes (step 10, D-159) ----------

impl Project {
    pub fn tastes(&self) -> Vec<taste::Taste> {
        let mut v: Vec<taste::Taste> = self.entries("tastes").unwrap_or_default();
        v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
        v
    }

    pub fn taste(&self, key: &str) -> Option<taste::Taste> {
        let all = self.tastes();
        all.iter().find(|t| t.id == key).or_else(|| all.iter().find(|t| t.name.eq_ignore_ascii_case(key.trim()))).cloned()
    }

    /// The taste agents design in by default.
    pub fn active_taste(&self) -> Option<taste::Taste> {
        self.tastes().into_iter().find(|t| t.active)
    }

    /// Adds or replaces a taste after checking it; its values become the token group
    /// `taste-<slug>` (the old group goes when the name changes).
    pub fn put_taste(&mut self, t: taste::Taste, origin: &str) -> Result<taste::Taste> {
        let mut t = taste::validate(t).map_err(ProjectError::Invalid)?;
        let was = if t.id.is_empty() { None } else { self.taste(&t.id) };
        if t.id.is_empty() {
            t.id = format!("t{}", crate::id::new_id());
        }
        if let Some(w) = &was {
            t.board = t.board.clone().or(w.board.clone());
        }
        // A slug another taste already uses gets a number.
        let others: Vec<String> = self.tastes().into_iter().filter(|o| o.id != t.id).map(|o| o.slug()).collect();
        let base = t.name.clone();
        let mut n = 2;
        while others.contains(&t.slug()) {
            t.name = format!("{base} {n}");
            n += 1;
        }
        t.updated = now_ms();
        t.by = Some(author_of(origin).to_owned());
        let group = format!("taste-{}", t.slug());
        let stale: Vec<String> = self
            .tokens()
            .into_iter()
            .filter(|k| was.as_ref().is_some_and(|w| k.group.as_deref() == Some(&format!("taste-{}", w.slug()))))
            .map(|k| k.name)
            .collect();
        let mut fresh = Vec::new();
        let now = self.tokens();
        for mut k in taste::tokens(&t) {
            // A taste holds light and dark values; the project's own modes stay on its tokens.
            if let Some(old) = now.iter().find(|x| x.name == k.name && x.kind == k.kind) {
                k.modes = old.modes.clone();
            }
            k.updated = t.updated;
            k.by = t.by.clone();
            fresh.push((k.name.clone(), design::validate(k).map_err(|e| ProjectError::Invalid(format!("taste value: {e}")))?));
        }
        let names: Vec<&String> = fresh.iter().map(|(n, _)| n).collect();
        let removed: Vec<String> = stale.into_iter().filter(|s| !names.contains(&s)).collect();
        debug_assert!(fresh.iter().all(|(_, k)| k.group.as_deref() == Some(group.as_str())));
        self.put_entries("tokens", &fresh, &removed, origin)?;
        self.put_entry("tastes", &t.id.clone(), &t, origin)?;
        Ok(t)
    }

    /// Removes a taste and its token group; its board page stays (it is ordinary frames).
    pub fn remove_taste(&mut self, id: &str, origin: &str) -> Result<()> {
        let Some(t) = self.taste(id) else { return Ok(()) };
        let group = format!("taste-{}", t.slug());
        let gone: Vec<String> = self.tokens().into_iter().filter(|k| k.group.as_deref() == Some(group.as_str())).map(|k| k.name).collect();
        self.put_entries::<Token>("tokens", &[], &gone, origin)?;
        self.remove_entry("tastes", &t.id, origin)
    }

    /// Makes one taste the project's (or none).
    pub fn set_active_taste(&mut self, id: Option<&str>, origin: &str) -> Result<()> {
        let key = match id {
            Some(k) => Some(self.taste(k).ok_or_else(|| ProjectError::Invalid(format!("no taste {k}")))?.id),
            None => None,
        };
        let changed: Vec<(String, taste::Taste)> = self
            .tastes()
            .into_iter()
            .filter(|t| t.active != (Some(&t.id) == key.as_ref()))
            .map(|mut t| {
                t.active = Some(&t.id) == key.as_ref();
                (t.id.clone(), t)
            })
            .collect();
        self.put_entries("tastes", &changed, &[], origin)
    }

    /// Applies a taste to frames (their `taste` link), for variants in another taste.
    pub fn apply_taste_to_frames(&mut self, page_id: &str, frames: &[String], id: Option<&str>, origin: &str) -> Result<()> {
        let key = match id {
            Some(k) => Some(self.taste(k).ok_or_else(|| ProjectError::Invalid(format!("no taste {k}")))?.id),
            None => None,
        };
        for f in frames {
            let n = self.page(page_id)?.node(f).ok_or_else(|| ProjectError::Invalid(format!("no frame {f}")))?;
            if n.kind != crate::model::Kind::Frame {
                return Err(ProjectError::Invalid(format!("{f} is not a frame")));
            }
            self.apply_ops(
                page_id,
                &OpsRequest {
                    frame: f.clone(),
                    rev: None,
                    ops: vec![ops::Op::SetLink { ids: vec![f.clone()], link: ops::Entries(vec![("taste".into(), key.clone())]) }],
                    mutation_id: None,
                },
                origin,
            )?;
        }
        Ok(())
    }

    /// The taste a frame is designed in: its own link, else the active taste.
    pub fn taste_for(&mut self, page_id: &str, frame: &str) -> Option<taste::Taste> {
        let linked = self.page(page_id).ok()?.node(frame).and_then(|n| comp::link(&n, "taste").map(str::to_owned));
        linked.and_then(|k| self.taste(&k)).or_else(|| self.active_taste())
    }

    /// Builds (or rebuilds) a taste's board: a page "Taste · <name>" with one frame per piece.
    /// Returns the page id and the frames.
    pub fn build_taste_board(&mut self, id: &str, origin: &str) -> Result<(String, Vec<String>)> {
        let mut t = self.taste(id).ok_or_else(|| ProjectError::Invalid(format!("no taste {id}")))?;
        let title = format!("Taste · {}", t.name);
        let page = match t.board.clone().filter(|p| self.pages().iter().any(|q| &q.id == p)) {
            Some(p) => {
                // Rebuild in place: the old pieces go.
                let tops = self.page(&p)?.child_ids(None);
                self.delete_frames(&p, origin, &tops)?;
                self.rename_page(&p, &title)?;
                p
            }
            None => self.create_page(&title)?.id,
        };
        let pieces = taste::board(&t);
        let at = taste::pack(&pieces, 80.0, 80.0, 1560.0, 64.0);
        let mut frames = Vec::new();
        for (p, (x, y)) in pieces.iter().zip(at) {
            let f = self.create_frame(&page, origin, Some(&p.name), FrameBox { x, y, w: p.w, h: p.h })?;
            self.apply_ops(
                &page,
                &OpsRequest {
                    frame: f.clone(),
                    rev: None,
                    ops: vec![
                        ops::Op::SetStyles { id: f.clone(), styles: ops::Entries(vec![("background".into(), Some(p.ground.clone()))]) },
                        ops::Op::SetLink { ids: vec![f.clone()], link: ops::Entries(vec![("taste".into(), Some(t.id.clone()))]) },
                        ops::Op::InsertHtml { parent: f.clone(), html: p.html.clone(), position: ops::Position::Last },
                    ],
                    mutation_id: None,
                },
                origin,
            )?;
            frames.push(f);
        }
        t.board = Some(page.clone());
        self.put_entry("tastes", &t.id.clone(), &t, origin)?;
        Ok((page, frames))
    }

    /// The project's design language as DESIGN.md.
    pub fn design_md(&self) -> String {
        let rules: Vec<String> = self.rules().into_iter().filter(|r| r.status == RuleStatus::Approved).map(|r| r.text).collect();
        let guides: Vec<(String, String)> = self.style_guides().into_iter().filter(|g| g.active && !g.text.trim().is_empty()).map(|g| (g.name, g.text)).collect();
        let screens: Vec<(String, f64)> = self.screens().into_iter().map(|s| (s.name, s.width)).collect();
        let tokens = self.tokens();
        let tastes = self.tastes();
        let components = self.components();
        let info = self.info();
        let mut md = taste::design_md(&taste::DesignMdInput {
            project: &info.name,
            tokens: &tokens,
            tastes: &tastes,
            rules: &rules,
            guides: &guides,
            components: &components,
            screens: &screens,
        });
        // Hand-off notes from the review layer (D-166) travel with the design language.
        let notes: Vec<String> = self.comments().into_iter().filter(|c| c.handoff).map(|c| format!("- {}", c.text.trim())).collect();
        if !notes.is_empty() {
            if !md.ends_with('\n') {
                md.push('\n');
            }
            md.push_str(&format!("\n## Hand-off notes\n\n{}\n", notes.join("\n")));
        }
        md
    }
}
