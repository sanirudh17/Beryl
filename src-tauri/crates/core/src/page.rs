// SPDX-License-Identifier: AGPL-3.0-only
//! One page = one yrs Doc (ARCHITECTURE §2.1). The page keeps, beside the CRDT:
//! - an incremental structural index (parent, order, children), fed by a deep observer, so every
//!   tool addresses nodes in O(1) and lists children without scanning the map;
//! - per-frame revisions (D-005), local and never synced;
//! - the encoded update of every transaction, for the store, whatever made it (local op, undo,
//!   remote peer);
//! - one UndoManager per local author, scoped by origin (D-006).

use crate::html::{SerializeOpts, Source};
use crate::model::{self, FrameBox, Kind, META, NODES, NodeData};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use yrs::types::{Event, PathSegment};
use yrs::undo::{Options as UndoOptions, UndoManager};
use yrs::updates::decoder::Decode;
use yrs::{DeepObservable, Doc, Map, MapRef, OffsetKind, Options, Out, ReadTxn, StateVector, Transact, Transaction, TransactionMut, Update};

/// The encoded update of one transaction, waiting to be written to the store.
#[derive(Debug, Clone)]
pub struct Pending {
    pub origin: Option<String>,
    pub update: Vec<u8>,
}

/// What one or more transactions changed, in node terms.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    /// Nodes created or modified (still present).
    pub put: Vec<String>,
    /// Nodes removed.
    pub del: Vec<String>,
    /// Frames whose subtree changed, with their new revision.
    pub frames: Vec<(String, u64)>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.put.is_empty() && self.del.is_empty()
    }
}

#[derive(Debug, Clone)]
struct Info {
    kind: Kind,
    tag: String,
    parent: Option<String>,
    order: String,
}

/// The origin's author: `agent:s/turn:t/comment:c` → `agent:s`.
pub fn author_of(origin: &str) -> &str {
    origin.split('/').next().unwrap_or(origin)
}

/// Whether an origin string is one Beryl writes (as opposed to an UndoManager's own origin).
pub fn is_beryl_origin(o: &str) -> bool {
    ["user:", "agent:", "system:", "remote:"].iter().any(|p| o.starts_with(p))
}

/// A one-line-per-node outline, as `get_tree_summary` returns it (BUILD §7 rule 2).
#[derive(Debug, Clone, Serialize, Deserialize, Type, PartialEq)]
pub struct TreeLine {
    pub depth: u32,
    pub line: String,
}

pub struct Page {
    pub id: String,
    doc: Doc,
    nodes: MapRef,
    meta: MapRef,
    touched: Arc<Mutex<BTreeSet<String>>>,
    pending: Arc<Mutex<Vec<Pending>>>,
    info: HashMap<String, Info>,
    /// Parent id ("" for the page's top level) → sorted `(order, id)`.
    children: HashMap<String, BTreeSet<(String, String)>>,
    revs: HashMap<String, u64>,
    node_rev: HashMap<String, u64>,
    undo: HashMap<String, UndoManager<()>>,
    /// The author of each undo step, oldest first, across authors; and of each undone step.
    /// `true` belongs to the step before it: one action in several writes (D-262).
    steps: Vec<(String, bool)>,
    redos: Vec<(String, bool)>,
    /// How many writes each of an author's own undos took back.
    undone: HashMap<String, Vec<usize>>,
}

impl Page {
    pub fn new(id: impl Into<String>) -> Page {
        Page::with_client(id, None)
    }

    fn attach_observers(
        doc: &Doc,
        nodes: &MapRef,
        touched: &Arc<Mutex<BTreeSet<String>>>,
        pending: &Arc<Mutex<Vec<Pending>>>,
    ) {
        {
            let t = touched.clone();
            nodes.observe_deep("beryl-index", move |txn, events| {
                let mut t = t.lock().expect("touched lock");
                for e in events.iter() {
                    let path = e.path();
                    match path.front() {
                        Some(PathSegment::Key(k)) => {
                            t.insert(k.to_string());
                        }
                        Some(PathSegment::Index(_)) => {}
                        None => {
                            if let Event::Map(m) = e {
                                for k in m.keys(txn).keys() {
                                    t.insert(k.to_string());
                                }
                            }
                        }
                    }
                }
            });
        }
        {
            let p = pending.clone();
            doc.observe_update_v1("beryl-store", move |txn, e| {
                let origin = txn.origin().and_then(|o| std::str::from_utf8(o.as_ref()).ok().map(str::to_owned));
                p.lock().expect("pending lock").push(Pending { origin, update: e.update.clone() });
            })
            .expect("no transaction is open while observers are attached");
        }
    }

    /// A page with a fixed client id (tests use this to make replicas reproducible).
    pub fn with_client(id: impl Into<String>, client_id: Option<u64>) -> Page {
        let mut opts = Options { offset_kind: OffsetKind::Utf16, ..Options::default() };
        if let Some(c) = client_id {
            opts.client_id = yrs::block::ClientID::new(c);
        }
        let doc = Doc::with_options(opts);
        let nodes = doc.get_or_insert_map(NODES);
        let meta = doc.get_or_insert_map(META);
        let touched: Arc<Mutex<BTreeSet<String>>> = Arc::default();
        let pending: Arc<Mutex<Vec<Pending>>> = Arc::default();
        Page::attach_observers(&doc, &nodes, &touched, &pending);
        Page {
            id: id.into(),
            doc,
            nodes,
            meta,
            touched,
            pending,
            info: HashMap::new(),
            children: HashMap::new(),
            revs: HashMap::new(),
            node_rev: HashMap::new(),
            undo: HashMap::new(),
            steps: Vec::new(),
            redos: Vec::new(),
            undone: HashMap::new(),
        }
    }

    /// Loads stored updates into a page in one transaction before attaching observers, then builds
    /// the structural index in a single pass. Uses `skip_gc: true` when replaying non-empty stored
    /// state so yrs does not hit its O(n^2) GC squash loop on legacy uncompacted snapshots; newly
    /// written snapshots are compacted separately with `compact_state`.
    pub fn load_updates(
        id: impl Into<String>,
        client_id: Option<u64>,
        snapshot: Option<&[u8]>,
        updates: &[&[u8]],
    ) -> Result<Page, String> {
        let has_data = snapshot.is_some() || !updates.is_empty();
        let snap_u = snapshot.map(Update::decode_v1).transpose().map_err(|e| e.to_string())?;
        let mut tail_u = Vec::with_capacity(updates.len());
        for u in updates {
            tail_u.push(Update::decode_v1(u).map_err(|e| e.to_string())?);
        }
        let mut opts = Options {
            offset_kind: OffsetKind::Utf16,
            skip_gc: has_data,
            ..Options::default()
        };
        if let Some(c) = client_id {
            opts.client_id = yrs::block::ClientID::new(c);
        }
        let doc = Doc::with_options(opts);
        let nodes = doc.get_or_insert_map(NODES);
        let meta = doc.get_or_insert_map(META);
        if has_data {
            let mut txn = doc.transact_mut_with("system:load");
            if let Some(u) = snap_u {
                txn.apply_update(u).map_err(|e| e.to_string())?;
            }
            for u in tail_u {
                txn.apply_update(u).map_err(|e| e.to_string())?;
            }
        }
        let touched: Arc<Mutex<BTreeSet<String>>> = Arc::default();
        let pending: Arc<Mutex<Vec<Pending>>> = Arc::default();
        let mut page = Page {
            id: id.into(),
            doc,
            nodes,
            meta,
            touched,
            pending,
            info: HashMap::new(),
            children: HashMap::new(),
            revs: HashMap::new(),
            node_rev: HashMap::new(),
            undo: HashMap::new(),
            steps: Vec::new(),
            redos: Vec::new(),
            undone: HashMap::new(),
        };
        if has_data {
            page.rebuild_index();
        }
        Page::attach_observers(&page.doc, &page.nodes, &page.touched, &page.pending);
        Ok(page)
    }

    /// Re-encodes an encoded page state through a clean GC-enabled Doc (with no UndoManagers
    /// pinning deleted blocks), shrinking stored snapshots while preserving the exact live state
    /// and StateVector.
    pub fn compact_state(raw: &[u8]) -> Result<Vec<u8>, String> {
        let u = Update::decode_v1(raw).map_err(|e| e.to_string())?;
        let doc = Doc::with_options(Options {
            offset_kind: OffsetKind::Utf16,
            skip_gc: false,
            ..Options::default()
        });
        let _ = doc.get_or_insert_map(NODES);
        let _ = doc.get_or_insert_map(META);
        {
            let mut txn = doc.transact_mut_with("system:compact");
            txn.apply_update(u).map_err(|e| e.to_string())?;
        }
        Ok(doc.transact().encode_state_as_update_v1(&StateVector::default()))
    }

    /// Builds `info`, `children`, `revs` and `node_rev` in one pass over the CRDT map.
    fn rebuild_index(&mut self) {
        self.info.clear();
        self.children.clear();
        self.revs.clear();
        self.node_rev.clear();
        {
            let txn = self.doc.transact();
            self.info.reserve(self.nodes.len(&txn) as usize);
            for (id, v) in self.nodes.iter(&txn) {
                if let Out::YMap(m) = v
                    && let Some((kind, tag, parent, order)) = model::read_struct_map(&txn, &m)
                {
                    let key = parent.clone().unwrap_or_default();
                    let id_owned = id.to_owned();
                    self.children.entry(key).or_default().insert((order.clone(), id_owned.clone()));
                    if kind == Kind::Frame && parent.is_none() {
                        self.revs.insert(id_owned.clone(), 1);
                    }
                    self.info.insert(id_owned, Info { kind, tag, parent, order });
                }
            }
        }
        for id in self.info.keys() {
            if let Some(f) = self.frame_via(&self.info, id) {
                let r = self.revs.get(&f).copied().unwrap_or(0);
                self.node_rev.insert(id.clone(), r);
            }
        }
    }

    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    pub fn nodes(&self) -> &MapRef {
        &self.nodes
    }

    pub fn meta(&self) -> &MapRef {
        &self.meta
    }

    pub fn read(&self) -> Transaction<'_> {
        self.doc.transact()
    }

    /// Runs `f` in one transaction with `origin`, then updates the index and revisions.
    pub fn write<R>(&mut self, origin: &str, f: impl FnOnce(&mut TransactionMut, &MapRef) -> R) -> (R, Changes) {
        self.track_undo(origin);
        let author = author_of(origin).to_owned();
        let before = self.undo.get(&author).map_or(0, |m| m.undo_stack().len());
        let r = {
            let mut txn = self.doc.transact_mut_with(origin);
            f(&mut txn, &self.nodes)
        };
        if self.undo.get(&author).map_or(0, |m| m.undo_stack().len()) > before {
            self.undone.remove(&author);
            self.steps.push((author, false));
        }
        (r, self.refresh())
    }

    /// Applies an encoded update (from the store or a peer).
    pub fn apply_update(&mut self, update: &[u8], origin: &str) -> Result<Changes, String> {
        let u = Update::decode_v1(update).map_err(|e| e.to_string())?;
        {
            let mut txn = self.doc.transact_mut_with(origin);
            txn.apply_update(u).map_err(|e| e.to_string())?;
        }
        Ok(self.refresh())
    }

    /// Takes the updates written since the last call.
    pub fn take_pending(&self) -> Vec<Pending> {
        std::mem::take(&mut *self.pending.lock().expect("pending lock"))
    }

    pub fn state_vector(&self) -> StateVector {
        self.read().state_vector()
    }

    /// The whole state as one update.
    pub fn encode_state(&self) -> Vec<u8> {
        self.read().encode_state_as_update_v1(&StateVector::default())
    }

    /// What `sv` is missing.
    pub fn encode_diff(&self, sv: &StateVector) -> Vec<u8> {
        self.read().encode_state_as_update_v1(sv)
    }

    // ---------- undo ----------

    fn track_undo(&mut self, origin: &str) {
        let author = author_of(origin);
        if !(author.starts_with("user:") || author.starts_with("agent:")) {
            return;
        }
        let mgr = self.undo.entry(author.to_owned()).or_insert_with(|| {
            let opts = UndoOptions {
                // Typing groups within half a second; an agent's op batch is one step (D-006).
                capture_timeout_millis: if author.starts_with("user:") { 500 } else { 0 },
                ..UndoOptions::default()
            };
            let mut m = UndoManager::<()>::with_options(opts);
            m.expand_scope(&self.doc, &self.nodes);
            m.expand_scope(&self.doc, &self.meta);
            m
        });
        mgr.include_origin(origin);
    }

    /// Ends the current undo step for `author`, so the next edit starts a new one.
    pub fn stop_capturing(&mut self, author: &str) {
        if let Some(m) = self.undo.get_mut(author) {
            m.reset();
        }
    }

    pub fn can_undo(&self, author: &str) -> bool {
        self.undo.get(author).is_some_and(UndoManager::can_undo)
    }

    pub fn can_redo(&self, author: &str) -> bool {
        self.undo.get(author).is_some_and(|m| !m.redo_stack().is_empty())
    }

    /// Undoes `author`'s last change, leaving everyone else's alone.
    pub fn undo(&mut self, author: &str) -> Option<Changes> {
        let mut n = 0;
        loop {
            // Taken off the shared list too, so Ctrl+Z does not count it again.
            let joined = self.steps.iter().rposition(|s| s.0 == author).is_some_and(|i| self.steps.remove(i).1);
            if !self.undo.get_mut(author).is_some_and(UndoManager::undo_blocking) {
                break;
            }
            n += 1;
            if !joined {
                break;
            }
        }
        if n == 0 {
            return None;
        }
        self.undone.entry(author.to_owned()).or_default().push(n);
        Some(self.refresh())
    }

    pub fn redo(&mut self, author: &str) -> Option<Changes> {
        let n = self.undone.get_mut(author).and_then(Vec::pop).unwrap_or(1);
        let mut done = 0;
        while done < n && self.undo.get_mut(author).is_some_and(UndoManager::redo_blocking) {
            self.steps.push((author.to_owned(), done > 0));
            done += 1;
        }
        (done > 0).then(|| self.refresh())
    }

    /// Undoes the most recent step by any author `mine` accepts (the person here and the agents
    /// working for them), whoever made it. Returns the author and the changes.
    pub fn undo_latest(&mut self, mine: impl Fn(&str) -> bool) -> Option<(String, Changes)> {
        // Steps whose author has nothing left to undo (after a restore, say) are dropped.
        self.steps.retain(|s| self.undo.get(&s.0).is_some_and(UndoManager::can_undo));
        let author = self.steps.iter().rfind(|s| mine(&s.0))?.0.clone();
        let mut done = false;
        while let Some(i) = self.steps.iter().rposition(|s| s.0 == author) {
            let (a, joined) = self.steps.remove(i);
            if !self.undo.get_mut(&a).is_some_and(UndoManager::undo_blocking) {
                break;
            }
            done = true;
            self.redos.push((a, joined));
            if !joined {
                break;
            }
        }
        done.then(|| (author, self.refresh()))
    }

    /// Redoes the most recently undone step (see `undo_latest`).
    pub fn redo_latest(&mut self) -> Option<(String, Changes)> {
        while let Some((a, _)) = self.redos.pop() {
            if !self.can_redo(&a) || !self.undo.get_mut(&a).is_some_and(UndoManager::redo_blocking) {
                continue;
            }
            self.steps.push((a.clone(), false));
            while self.redos.last().is_some_and(|r| r.0 == a && r.1) && self.undo.get_mut(&a).is_some_and(UndoManager::redo_blocking) {
                self.redos.pop();
                self.steps.push((a.clone(), true));
            }
            return Some((a, self.refresh()));
        }
        None
    }

    /// How many steps there are; `join_steps` with it makes everything `author` did since one.
    pub fn step_mark(&self) -> usize {
        self.steps.len()
    }

    pub fn join_steps(&mut self, author: &str, mark: usize) {
        for s in self.steps.iter_mut().skip(mark).filter(|s| s.0 == author).skip(1) {
            s.1 = true;
        }
    }

    // ---------- index ----------

    fn frame_via(&self, info: &HashMap<String, Info>, id: &str) -> Option<String> {
        let mut cur = id.to_owned();
        for _ in 0..512 {
            let i = info.get(&cur)?;
            match &i.parent {
                None => return (i.kind == Kind::Frame).then_some(cur),
                Some(p) => cur = p.clone(),
            }
        }
        None
    }

    /// Brings the index up to date with every transaction since the last call.
    pub fn refresh(&mut self) -> Changes {
        let touched: Vec<String> = std::mem::take(&mut *self.touched.lock().expect("touched lock")).into_iter().collect();
        if touched.is_empty() {
            return Changes::default();
        }
        let mut frames: BTreeSet<String> = touched.iter().filter_map(|id| self.frame_via(&self.info, id)).collect();
        let mut changes = Changes::default();
        {
            let txn = self.doc.transact();
            for id in &touched {
                if let Some(old) = self.info.remove(id) {
                    let key = old.parent.clone().unwrap_or_default();
                    if let Some(set) = self.children.get_mut(&key) {
                        set.remove(&(old.order.clone(), id.clone()));
                    }
                }
                match model::read_struct(&txn, &self.nodes, id) {
                    Some((kind, tag, parent, order)) => {
                        let key = parent.clone().unwrap_or_default();
                        self.children.entry(key).or_default().insert((order.clone(), id.clone()));
                        self.info.insert(id.clone(), Info { kind, tag, parent, order });
                        changes.put.push(id.clone());
                    }
                    None => {
                        changes.del.push(id.clone());
                        self.node_rev.remove(id);
                    }
                }
            }
        }
        frames.extend(touched.iter().filter_map(|id| self.frame_via(&self.info, id)));
        for f in frames {
            if !self.info.contains_key(&f) {
                self.revs.remove(&f);
                continue;
            }
            let r = self.revs.entry(f.clone()).or_insert(0);
            *r += 1;
            changes.frames.push((f, *r));
        }
        for id in &changes.put {
            if let Some(f) = self.frame_via(&self.info, id) {
                let r = self.revs.get(&f).copied().unwrap_or(0);
                self.node_rev.insert(id.clone(), r);
            }
        }
        changes
    }

    /// What to say when a layer is missing. Agents copy ids by eye and swap the case of a letter:
    /// the one layer whose id differs only by case is named, and never changed in its place.
    pub fn missing(&self, id: &str) -> String {
        let mut near = self.all_ids().into_iter().filter(|x| x.eq_ignore_ascii_case(id));
        match (near.next(), near.next()) {
            (Some(x), None) => format!("no layer {id}; ids are case sensitive, did you mean {x}?"),
            _ => format!("no layer {id}"),
        }
    }

    pub fn exists(&self, id: &str) -> bool {
        self.info.contains_key(id)
    }

    pub fn kind(&self, id: &str) -> Option<Kind> {
        self.info.get(id).map(|i| i.kind)
    }

    pub fn tag(&self, id: &str) -> Option<&str> {
        self.info.get(id).map(|i| i.tag.as_str())
    }

    pub fn parent(&self, id: &str) -> Option<Option<String>> {
        self.info.get(id).map(|i| i.parent.clone())
    }

    pub fn order(&self, id: &str) -> Option<&str> {
        self.info.get(id).map(|i| i.order.as_str())
    }

    /// Child ids in order. `None` lists the page's frames.
    pub fn child_ids(&self, parent: Option<&str>) -> Vec<String> {
        self.children
            .get(parent.unwrap_or(""))
            .map(|s| s.iter().map(|(_, id)| id.clone()).collect())
            .unwrap_or_default()
    }

    /// Child `(order, id)` pairs in order.
    pub fn child_orders(&self, parent: Option<&str>) -> Vec<(String, String)> {
        self.children.get(parent.unwrap_or("")).map(|s| s.iter().cloned().collect()).unwrap_or_default()
    }

    pub fn frame_of(&self, id: &str) -> Option<String> {
        self.frame_via(&self.info, id)
    }

    pub fn frames(&self) -> Vec<String> {
        self.child_ids(None).into_iter().filter(|id| self.kind(id) == Some(Kind::Frame)).collect()
    }

    /// The node and all of its descendants, depth first.
    pub fn subtree(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![id.to_owned()];
        while let Some(n) = stack.pop() {
            for c in self.child_ids(Some(&n)).into_iter().rev() {
                stack.push(c);
            }
            out.push(n);
        }
        out
    }

    pub fn all_ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.info.keys().cloned().collect();
        v.sort();
        v
    }

    pub fn len(&self) -> usize {
        self.info.len()
    }

    pub fn is_empty(&self) -> bool {
        self.info.is_empty()
    }

    pub fn rev(&self, frame: &str) -> u64 {
        self.revs.get(frame).copied().unwrap_or(0)
    }

    /// The frame revision at which `id` last changed.
    pub fn node_rev(&self, id: &str) -> u64 {
        self.node_rev.get(id).copied().unwrap_or(0)
    }

    // ---------- reading ----------

    pub fn node(&self, id: &str) -> Option<NodeData> {
        model::read_node(&self.read(), &self.nodes, id)
    }

    /// Every node's content, for diffs (restore, revert, change review).
    pub fn snapshot(&self) -> HashMap<String, NodeData> {
        let txn = self.read();
        model::read_all_nodes(&txn, &self.nodes)
            .into_iter()
            .map(|n| (n.id.clone(), n))
            .collect()
    }

    pub fn view(&self) -> View<'_> {
        View { page: self, txn: self.read() }
    }

    pub fn html(&self, id: &str, opts: SerializeOpts) -> String {
        crate::html::to_html(&self.view(), id, opts)
    }

    /// One line per node: `tag name #id "text…"`, capped at `limit` lines.
    pub fn tree_summary(&self, id: &str, depth: u32, limit: usize) -> Vec<TreeLine> {
        let view = self.view();
        let mut out = Vec::new();
        self.summary_rec(&view, id, 0, depth, limit, &mut out);
        out
    }

    fn summary_rec(&self, view: &View, id: &str, d: u32, max: u32, limit: usize, out: &mut Vec<TreeLine>) {
        if out.len() >= limit {
            return;
        }
        let Some(n) = view.node(id) else { return };
        let mut line = if n.kind == Kind::Frame { "frame".to_owned() } else { n.tag.clone() };
        if let Some(name) = &n.name {
            line.push_str(&format!(" {name}"));
        }
        if let Some(role) = &n.role {
            line.push_str(&format!(" [{role}]"));
        }
        line.push_str(&format!(" #{id}"));
        if let Some(b) = n.frame {
            line.push_str(&format!(" {}×{}", b.w, b.h));
        }
        let text = model::runs_text(&n.text);
        if !text.is_empty() {
            let t: String = text.chars().take(40).collect();
            line.push_str(&format!(" \"{}{}\"", t.replace('\n', " "), if text.chars().count() > 40 { "…" } else { "" }));
        }
        if n.hidden {
            line.push_str(" hidden");
        }
        let kids = self.child_ids(Some(id));
        if d >= max && !kids.is_empty() {
            line.push_str(&format!(" +{} children", kids.len()));
        }
        out.push(TreeLine { depth: d, line });
        if d < max {
            for c in kids {
                self.summary_rec(view, &c, d + 1, max, limit, out);
            }
        }
    }

    // ---------- frames ----------

    /// Creates a frame at the end of the page.
    pub fn create_frame(&mut self, origin: &str, name: Option<&str>, b: FrameBox) -> (String, Changes) {
        self.create_frame_as(origin, None, name, b)
    }

    /// `want` is the id a frame had in its file; one in use, or not an id, gets a new one.
    pub fn create_frame_as(&mut self, origin: &str, want: Option<&str>, name: Option<&str>, b: FrameBox) -> (String, Changes) {
        let id = want.filter(|w| crate::id::is_id(w) && self.kind(w).is_none()).map_or_else(|| self.fresh_id(), str::to_owned);
        let last = self.child_orders(None).last().map(|(o, _)| o.clone());
        let order = crate::order::between_jittered(last.as_deref(), None);
        let mut n = NodeData::new(id.clone(), Kind::Frame, "frame");
        n.root = Some(id.clone());
        n.order = order;
        n.name = name.map(str::to_owned);
        n.frame = Some(b);
        n.style = vec![("background-color".into(), "#ffffff".into())];
        let ((), ch) = self.write(origin, |txn, nodes| model::write_node(txn, nodes, &n));
        (id, ch)
    }

    pub fn update_frame(&mut self, origin: &str, id: &str, b: FrameBox, name: Option<Option<&str>>) -> Option<Changes> {
        if self.kind(id) != Some(Kind::Frame) {
            return None;
        }
        let ((), ch) = self.write(origin, |txn, nodes| {
            if let Some(m) = model::node_map(txn, nodes, id) {
                model::set_frame_box(txn, &m, b);
                if let Some(name) = name {
                    model::set_str(txn, &m, model::f::NAME, name);
                }
            }
        });
        Some(ch)
    }

    pub fn delete_frames(&mut self, origin: &str, ids: &[String]) -> Changes {
        let all: Vec<String> = ids
            .iter()
            .filter(|id| self.kind(id) == Some(Kind::Frame))
            .flat_map(|id| self.subtree(id))
            .collect();
        let ((), ch) = self.write(origin, |txn, nodes| {
            for id in &all {
                nodes.remove(txn, id);
            }
        });
        ch
    }

    /// A new id unused on this page.
    pub fn fresh_id(&self) -> String {
        loop {
            let id = crate::id::new_id();
            if !self.info.contains_key(&id) {
                return id;
            }
        }
    }
}

/// A read view: one transaction plus the index, implementing the serializer's `Source`.
pub struct View<'a> {
    page: &'a Page,
    txn: Transaction<'a>,
}

impl Source for View<'_> {
    fn node(&self, id: &str) -> Option<NodeData> {
        model::read_node(&self.txn, &self.page.nodes, id)
    }

    fn children(&self, id: &str) -> Vec<String> {
        self.page.child_ids(Some(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_and_revisions_follow_writes() {
        let mut p = Page::new("p1");
        let (f, ch) = p.create_frame("user:local", Some("Home"), FrameBox { x: 0.0, y: 0.0, w: 390.0, h: 844.0 });
        assert_eq!(ch.put, vec![f.clone()]);
        assert_eq!(p.rev(&f), 1);
        let a = p.fresh_id();
        let mut n = NodeData::new(a.clone(), Kind::El, "div");
        n.parent = Some(f.clone());
        n.root = Some(f.clone());
        n.order = "V".into();
        let ((), ch) = p.write("agent:s1/turn:t1", |txn, nodes| model::write_node(txn, nodes, &n));
        assert_eq!(ch.put, vec![a.clone()]);
        assert_eq!(ch.frames, vec![(f.clone(), 2)]);
        assert_eq!(p.child_ids(Some(&f)), vec![a.clone()]);
        assert_eq!(p.frame_of(&a), Some(f.clone()));
        assert_eq!(p.node_rev(&a), 2);
        let pend = p.take_pending();
        assert_eq!(pend.len(), 2);
        assert_eq!(pend[1].origin.as_deref(), Some("agent:s1/turn:t1"));
    }

    #[test]
    fn undo_is_per_author() {
        let mut p = Page::new("p1");
        let (f, _) = p.create_frame("system:setup", None, FrameBox::default());
        let set = |p: &mut Page, origin: &str, k: &str, v: &str| {
            let f = f.clone();
            p.write(origin, |txn, nodes| {
                let m = model::node_map(txn, nodes, &f).unwrap();
                model::set_style(txn, &m, k, Some(v));
            });
        };
        set(&mut p, "user:local", "color", "red");
        p.stop_capturing("user:local");
        set(&mut p, "agent:s1/turn:t1", "padding", "4px");
        set(&mut p, "user:local", "color", "blue");
        assert!(p.undo("user:local").is_some());
        let n = p.node(&f).unwrap();
        assert!(n.style.contains(&("color".into(), "red".into())), "{:?}", n.style);
        assert!(n.style.contains(&("padding".into(), "4px".into())));
        assert!(p.undo("agent:s1").is_some());
        assert!(!p.node(&f).unwrap().style.iter().any(|(k, _)| k == "padding"));
        assert!(p.redo("agent:s1").is_some());
        assert!(p.node(&f).unwrap().style.iter().any(|(k, _)| k == "padding"));
    }
}
