// SPDX-License-Identifier: AGPL-3.0-only
//! The linked repo (step 12, D-167): linking a project to a local code repo, scanning it (cached),
//! and bringing its tokens into the design system. The link lives in app.db, per machine.

use crate::documents::Workspace;
use beryl_core::design::Token;
use beryl_core::repo::{self, RepoLink, RepoScan};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

/// Scans kept for a short while: agents ask several questions in a row.
type Scans = Mutex<HashMap<PathBuf, (Instant, Arc<RepoScan>)>>;

fn cache() -> &'static Scans {
    static C: OnceLock<Scans> = OnceLock::new();
    C.get_or_init(Default::default)
}

const FRESH: Duration = Duration::from_secs(20);

/// The repo's scan, from the cache when it is fresh (or `refresh` is false and it exists).
pub fn scan(root: &Path, refresh: bool) -> Result<Arc<RepoScan>, String> {
    let key = root.to_path_buf();
    if !refresh
        && let Some((at, s)) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key)
        && at.elapsed() < FRESH
    {
        return Ok(s.clone());
    }
    let s = Arc::new(repo::scan(root)?);
    cache().lock().unwrap_or_else(|e| e.into_inner()).insert(key, (Instant::now(), s.clone()));
    Ok(s)
}

/// The project's link, or an error that says how to make one.
pub fn linked(ws: &Workspace, project: &str) -> Result<RepoLink, String> {
    ws.repo_link(project).ok_or_else(|| {
        "this project has no linked repo. Link one with link_repo(path), or ask the user to (Linked repo in the Code tab)".to_owned()
    })
}

/// What the dev command should be, from the scan: the package manager running the `dev` script.
pub fn default_dev_command(s: &RepoScan) -> Option<String> {
    let (name, _) = s.dev_scripts.first()?;
    let pm = s.package_manager.as_deref().unwrap_or("npm");
    Some(if pm == "npm" { format!("npm run {name}") } else { format!("{pm} {name}") })
}

/// Links (or re-links) a project to a repo folder.
pub fn link(ws: &Workspace, project: &str, path: &str, dev_command: Option<String>) -> Result<RepoLink, String> {
    let root = Path::new(path.trim());
    if !root.is_dir() {
        return Err(format!("{path} is not a folder on this machine"));
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let shown = root.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    let s = scan(Path::new(&shown), true)?;
    let was = ws.repo_link(project);
    let same = was.as_ref().is_some_and(|w| Path::new(&w.path) == Path::new(&shown));
    let link = RepoLink {
        path: shown,
        dev_command: dev_command.or_else(|| was.as_ref().filter(|_| same).and_then(|w| w.dev_command.clone())).or_else(|| default_dev_command(&s)),
        dev_url: was.as_ref().filter(|_| same).and_then(|w| w.dev_url.clone()),
        // Consent belongs to the folder: a new folder asks again.
        allow_dev: same && was.as_ref().is_some_and(|w| w.allow_dev),
        allow_write: same && was.as_ref().is_some_and(|w| w.allow_write),
        live_files: same && was.as_ref().is_some_and(|w| w.live_files),
        linked: beryl_core::store::now_ms(),
    };
    ws.set_repo_link(project, Some(&link))?;
    Ok(link)
}

/// A short account of the repo for agents and the panel.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoSummary {
    pub link: RepoLink,
    pub name: Option<String>,
    pub frameworks: Vec<String>,
    pub styling: Vec<String>,
    pub dev_scripts: Vec<(String, String)>,
    pub package_manager: Option<String>,
    #[specta(type = f64)]
    pub tokens: u32,
    #[specta(type = f64)]
    pub components: u32,
    #[specta(type = f64)]
    pub files: u32,
    pub truncated: bool,
}

pub fn summary(link: RepoLink, s: &RepoScan) -> RepoSummary {
    RepoSummary {
        link,
        name: s.name.clone(),
        frameworks: s.frameworks.clone(),
        styling: s.styling.clone(),
        dev_scripts: s.dev_scripts.clone(),
        package_manager: s.package_manager.clone(),
        tokens: s.tokens.len() as u32,
        components: s.components.len() as u32,
        files: s.files,
        truncated: s.truncated,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TokenImport {
    pub imported: Vec<String>,
    /// [name, why]
    pub skipped: Vec<(String, String)>,
}

/// Brings repo tokens (all, or the named ones) into the project's design system, in the `repo`
/// group, under the names the code uses, so `var(--name)` in a frame matches the app.
pub fn import_tokens(ws: &Workspace, project: &str, names: Option<&[String]>, origin: &str) -> Result<TokenImport, String> {
    let link = linked(ws, project)?;
    let s = scan(Path::new(&link.path), false)?;
    let mut out = TokenImport { imported: vec![], skipped: vec![] };
    let chosen: Vec<_> = s.tokens.iter().filter(|t| names.is_none_or(|n| n.iter().any(|x| x.trim_start_matches("--") == t.name))).collect();
    if let Some(n) = names {
        for want in n {
            if !s.tokens.iter().any(|t| t.name == want.trim_start_matches("--")) {
                out.skipped.push((want.clone(), "not in the repo".into()));
            }
        }
    }
    ws.with_raw(project, |p| {
        for t in chosen {
            if t.value.is_empty() && t.dark.is_none() {
                continue;
            }
            if t.value.contains("var(") {
                out.skipped.push((t.name.clone(), format!("refers to a value the scan could not resolve: {}", t.value)));
                continue;
            }
            let light = if t.value.is_empty() { repo::css_value(t.dark.as_deref().unwrap_or_default()) } else { repo::css_value(&t.value) };
            let token = Token {
                name: t.name.clone(),
                kind: t.kind,
                light,
                dark: t.dark.as_deref().map(repo::css_value),
                // The project's own modes are not in the code: a re-read keeps them.
                modes: p.tokens().into_iter().find(|x| x.name == t.name && x.kind == t.kind).map(|x| x.modes).unwrap_or_default(),
                typography: None,
                group: Some("repo".into()),
                description: Some(format!("From {}", t.source)),
                updated: 0,
                by: None,
            };
            match p.put_token(token, None, origin) {
                Ok(_) => out.imported.push(t.name.clone()),
                Err(e) => out.skipped.push((t.name.clone(), e.to_string())),
            }
        }
        Ok(())
    })?;
    Ok(out)
}

// --- Writing to the repo (D-171) ---------------------------------------------------------------

/// One file Beryl wrote. `before` is what was there (None: the file was new), `after` the hash
/// of what Beryl wrote, so an undo only restores a file nobody has changed since.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoChange {
    #[serde(default)]
    #[specta(type = f64)]
    pub id: i64,
    /// Who wrote it: an agent client, or the user.
    pub by: String,
    #[specta(type = f64)]
    pub at: i64,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(skip)]
    pub before: Option<String>,
    pub created: bool,
    pub after: String,
    #[specta(type = f64)]
    pub added: u32,
    #[specta(type = f64)]
    pub removed: u32,
    pub undone: bool,
    /// An undo left it as it was (changed since): later "undo latest" runs pass it by.
    #[serde(default)]
    pub kept: bool,
}

const MAX_WRITE: usize = 1024 * 1024;

fn hash(s: &str) -> String {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(s.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

/// Lines in one text and not the other, counted with multiplicity (a cheap, honest diff size).
fn line_delta(before: &str, after: &str) -> (u32, u32) {
    let mut count: HashMap<&str, i64> = HashMap::new();
    for l in before.lines() {
        *count.entry(l).or_default() += 1;
    }
    let mut added = 0u32;
    for l in after.lines() {
        let c = count.entry(l).or_default();
        if *c > 0 {
            *c -= 1;
        } else {
            added += 1;
        }
    }
    let removed = count.values().filter(|c| **c > 0).sum::<i64>() as u32;
    (added, removed)
}

fn changes(ws: &Workspace, project: &str, limit: u32) -> Vec<RepoChange> {
    ws.repo_changes(project, limit)
        .into_iter()
        .filter_map(|(id, json)| serde_json::from_str::<RepoChange>(&json).ok().map(|mut c| {
            c.id = id;
            c
        }))
        .collect()
}

/// Writes a text file in the linked repo, with the user's consent ("Let agents change code", or
/// an agent with full access, D-232), and records it for undo.
pub fn write_file(ws: &Workspace, project: &str, by: &str, rel: &str, content: &str, full: bool) -> Result<RepoChange, String> {
    let link = linked(ws, project)?;
    if !link.allow_write && !full {
        return Err("the user has not allowed agents to change this repo's code. Ask them to tick \"Let agents change code\" under Linked repo in the Code tab, or to give agents full access.".into());
    }
    if content.len() > MAX_WRITE {
        return Err("files Beryl writes are at most 1 MB".into());
    }
    let root = Path::new(&link.path);
    let target = repo::writable(root, rel)?;
    let before = match std::fs::read(&target) {
        Ok(b) => Some(String::from_utf8(b).map_err(|_| format!("{rel} is not a text file"))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if before.as_deref() == Some(content) {
        return Err(format!("{rel} already has this content"));
    }
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&target, content).map_err(|e| format!("could not write {rel}: {e}"))?;
    let (added, removed) = line_delta(before.as_deref().unwrap_or_default(), content);
    let shown = repo::rel(&root.canonicalize().map_err(|e| e.to_string())?, &target);
    let mut c = RepoChange { id: 0, by: by.to_owned(), at: beryl_core::store::now_ms(), path: shown, created: before.is_none(), before, after: hash(content), added, removed, undone: false, kept: false };
    c.id = ws.add_repo_change(project, &serde_json::to_string(&c).map_err(|e| e.to_string())?)?;
    Ok(c)
}

/// The changes an undo without ids takes back: `by`'s latest run of writes (none undone, at most
/// 30 minutes apart), or the latest run by anyone.
fn last_run(all: &[RepoChange], by: Option<&str>) -> Vec<i64> {
    let mut out = Vec::new();
    let mut who: Option<&str> = by;
    let mut prev: Option<i64> = None;
    for c in all.iter().filter(|c| !c.undone && !c.kept) {
        let w = *who.get_or_insert(c.by.as_str());
        if c.by != w {
            if out.is_empty() {
                continue;
            }
            break;
        }
        if prev.is_some_and(|p| p - c.at > 30 * 60 * 1000) {
            break;
        }
        prev = Some(c.at);
        out.push(c.id);
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub restored: Vec<String>,
    pub deleted: Vec<String>,
    /// [path, why]: files changed since Beryl wrote them, left as they are.
    pub kept: Vec<(String, String)>,
}

/// Undoes changes (newest first). A file goes back only if it still holds what Beryl wrote.
pub fn undo(ws: &Workspace, project: &str, ids: Option<&[i64]>, by: Option<&str>) -> Result<UndoResult, String> {
    let link = linked(ws, project)?;
    let root = Path::new(&link.path);
    let all = changes(ws, project, 500);
    let want: Vec<i64> = match ids {
        Some(i) if !i.is_empty() => i.to_vec(),
        _ => last_run(&all, by),
    };
    if want.is_empty() {
        return Err("there is nothing to undo".into());
    }
    let mut out = UndoResult { restored: vec![], deleted: vec![], kept: vec![] };
    for c in all.iter().filter(|c| want.contains(&c.id) && !c.undone) {
        let target = match repo::writable(root, &c.path) {
            Ok(t) => t,
            Err(e) => {
                out.kept.push((c.path.clone(), e));
                let mut k = c.clone();
                k.kept = true;
                ws.set_repo_change(c.id, &serde_json::to_string(&k).map_err(|e| e.to_string())?)?;
                continue;
            }
        };
        let now = std::fs::read_to_string(&target).ok();
        if now.as_deref().map(hash).as_deref() != Some(c.after.as_str()) {
            out.kept.push((c.path.clone(), if now.is_none() { "it was deleted since".into() } else { "it was changed since Beryl wrote it".into() }));
            let mut k = c.clone();
            k.kept = true;
            ws.set_repo_change(c.id, &serde_json::to_string(&k).map_err(|e| e.to_string())?)?;
            continue;
        }
        match &c.before {
            Some(b) => {
                std::fs::write(&target, b).map_err(|e| e.to_string())?;
                out.restored.push(c.path.clone());
            }
            None => {
                std::fs::remove_file(&target).map_err(|e| e.to_string())?;
                out.deleted.push(c.path.clone());
            }
        }
        let mut done = c.clone();
        done.undone = true;
        ws.set_repo_change(c.id, &serde_json::to_string(&done).map_err(|e| e.to_string())?)?;
    }
    Ok(out)
}

// --- Commands --------------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub fn repo_changes(ws: Ws<'_>, project: String) -> Vec<RepoChange> {
    changes(&ws, &project, 50).into_iter().map(|mut c| {
        c.before = None;
        c
    }).collect()
}

#[tauri::command]
#[specta::specta]
pub fn repo_undo(ws: Ws<'_>, project: String, ids: Option<Vec<f64>>) -> Result<UndoResult, String> {
    let ids: Option<Vec<i64>> = ids.map(|v| v.into_iter().map(|x| x as i64).collect());
    undo(&ws, &project, ids.as_deref(), None)
}

/// A layer as code, for the Code tab's copy buttons (D-168).
#[tauri::command]
#[specta::specta]
pub fn code_of(ws: Ws<'_>, project: String, page: String, id: String, format: String) -> Result<String, String> {
    let format = beryl_core::codegen::Format::parse(&format).ok_or("format is html, jsx or tailwind")?;
    ws.with(&project, |p| p.code(&page, &id, format))
}

#[tauri::command]
#[specta::specta]
pub fn repo_get(ws: Ws<'_>, project: String) -> Result<Option<RepoSummary>, String> {
    let Some(link) = ws.repo_link(&project) else { return Ok(None) };
    let s = scan(Path::new(&link.path), false)?;
    Ok(Some(summary(link, &s)))
}

#[tauri::command]
#[specta::specta]
pub fn repo_link(ws: Ws<'_>, project: String, path: String) -> Result<RepoSummary, String> {
    let link = link(&ws, &project, &path, None)?;
    let s = scan(Path::new(&link.path), false)?;
    Ok(summary(link, &s))
}

#[tauri::command]
#[specta::specta]
pub fn repo_unlink(ws: Ws<'_>, project: String) -> Result<(), String> {
    ws.set_repo_link(&project, None)
}

/// Saves the editable parts of the link: the dev command and URL, and the two consents.
#[tauri::command]
#[specta::specta]
pub fn repo_update(ws: Ws<'_>, project: String, dev_command: Option<String>, dev_url: Option<String>, allow_dev: bool, allow_write: bool) -> Result<RepoLink, String> {
    let mut link = linked(&ws, &project)?;
    link.dev_command = dev_command.map(|c| c.trim().to_owned()).filter(|c| !c.is_empty());
    link.dev_url = dev_url.map(|c| c.trim().to_owned()).filter(|c| !c.is_empty());
    link.allow_dev = allow_dev;
    link.allow_write = allow_write;
    ws.set_repo_link(&project, Some(&link))?;
    Ok(link)
}

#[tauri::command]
#[specta::specta]
pub fn repo_scan(ws: Ws<'_>, project: String, refresh: bool) -> Result<RepoScan, String> {
    let link = linked(&ws, &project)?;
    Ok((*scan(Path::new(&link.path), refresh)?).clone())
}

#[tauri::command]
#[specta::specta]
pub fn repo_import_tokens(app: AppHandle, ws: Ws<'_>, project: String, names: Option<Vec<String>>) -> Result<TokenImport, String> {
    let out = import_tokens(&ws, &project, names.as_deref(), crate::documents::LOCAL_USER)?;
    crate::design::changed(&app, &project, "tokens");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(id: i64, by: &str, at: i64, undone: bool) -> RepoChange {
        RepoChange { id, by: by.into(), at, path: format!("f{id}"), before: None, created: true, after: String::new(), added: 1, removed: 0, undone, kept: false }
    }

    #[test]
    fn undo_takes_the_latest_run() {
        assert_eq!(line_delta("a\nb\nc", "a\nc\nd\ne"), (2, 1));
        let min = 60 * 1000;
        // Newest first: claude wrote 5, 4 (and 3 an hour earlier); codex wrote 2.
        let all = vec![ch(5, "claude", 100 * min, false), ch(4, "claude", 99 * min, false), ch(3, "claude", 30 * min, false), ch(2, "codex", 29 * min, false)];
        assert_eq!(last_run(&all, Some("claude")), vec![5, 4]);
        assert_eq!(last_run(&all, Some("codex")), vec![2]);
        assert_eq!(last_run(&all, None), vec![5, 4]);
        let undone = vec![ch(5, "claude", 100 * min, true), ch(4, "claude", 99 * min, false)];
        assert_eq!(last_run(&undone, Some("claude")), vec![4]);
    }
}
