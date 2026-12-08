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

// --- Commands --------------------------------------------------------------------------------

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
