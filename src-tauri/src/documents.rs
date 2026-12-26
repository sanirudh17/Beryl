// SPDX-License-Identifier: AGPL-3.0-only
//! Typed commands over the document engine (beryl-core). The webview never mutates a document:
//! it sends ops here and receives `DocPatch`es over a Channel per open view (ARCHITECTURE §1).

use beryl_core::appdb::{AppDb, RecentProject};
use beryl_core::history::NodeChange;
use beryl_core::model::{FrameBox, NodeData};
use beryl_core::ops::{OpsRequest, OpsResult};
use beryl_core::page::{Page, TreeLine};
use beryl_core::project::{DocPatch, PageInfo, Project, ProjectInfo};
use beryl_core::store::{Checkpoint, ThreadSummary};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::ipc::Channel;

/// The person at this machine. Agents write with their own `agent:<session>` origins.
pub const LOCAL_USER: &str = "user:local";

struct OpenProject {
    path: PathBuf,
    project: Arc<Mutex<Project>>,
}

pub struct Workspace {
    projects: Mutex<HashMap<String, OpenProject>>,
    recent: Mutex<AppDb>,
    default_dir: PathBuf,
    /// Open views per webview, so a reloaded webview's dead views can be dropped.
    views: Mutex<HashMap<String, Vec<(String, u64)>>>,
    /// `(project_id, page_id)` pairs with a one-shot background compaction in flight.
    compacting: Mutex<HashSet<(String, String)>>,
    /// Days between automatic backups of an opened project; 0 for never (D-204).
    auto_backup_days: AtomicU8,
}

impl Workspace {
    /// How often an opened project is backed up on its own (Settings › Projects); 0 for never.
    pub fn set_auto_backup(&self, days: u8) {
        self.auto_backup_days.store(days, Ordering::Relaxed);
    }

    pub fn new(app_db: &Path, default_dir: PathBuf) -> Result<Workspace, String> {
        Ok(Workspace {
            projects: Mutex::new(HashMap::new()),
            recent: Mutex::new(AppDb::open(app_db).map_err(|e| e.to_string())?),
            default_dir,
            views: Mutex::new(HashMap::new()),
            compacting: Mutex::new(HashSet::new()),
            auto_backup_days: AtomicU8::new(0),
        })
    }

    fn projects(&self) -> MutexGuard<'_, HashMap<String, OpenProject>> {
        self.projects.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn project_lock(&self, project: &str) -> Result<Arc<Mutex<Project>>, String> {
        self.projects()
            .get(project)
            .map(|e| Arc::clone(&e.project))
            .ok_or_else(|| format!("project {project} is not open"))
    }

    fn insert_project(&self, id: String, p: Project) {
        let path = p.dir.clone();
        self.projects().insert(
            id,
            OpenProject {
                path,
                project: Arc::new(Mutex::new(p)),
            },
        );
    }

    pub(crate) fn close_project(&self, id: &str) {
        self.projects().remove(id);
    }

    /// Runs a single off-lock snapshot compaction for `page` if it has a legacy uncompacted
    /// snapshot or a long update tail. Returns `Ok(true)` when a new compacted snapshot was saved.
    fn compact_page_now(&self, project: &str, page: &str) -> Result<bool, String> {
        let Ok(lock) = self.project_lock(project) else {
            return Ok(false);
        };
        let work = {
            let p = lock.lock().unwrap_or_else(|e| e.into_inner());
            p.snapshot_for_compaction(page).map_err(|e| e.to_string())?
        };
        let Some((seq, raw)) = work else {
            return Ok(false);
        };
        let compacted = Page::compact_state(&raw)?;
        let Ok(lock) = self.project_lock(project) else {
            return Ok(false);
        };
        let p = lock.lock().unwrap_or_else(|e| e.into_inner());
        p.finish_compaction(page, seq, &compacted)
            .map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Schedules a one-shot delayed background compaction so legacy snapshots and long update
    /// tails shrink once the page has settled without competing with page open or idle polling.
    fn schedule_compaction(self: &Arc<Self>, project: String, page: String) {
        let key = (project.clone(), page.clone());
        {
            let mut set = self.compacting.lock().unwrap_or_else(|e| e.into_inner());
            if !set.insert(key.clone()) {
                return;
            }
        }
        let ws = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            let ws_run = Arc::clone(&ws);
            let p_id = project.clone();
            let pg_id = page.clone();
            let res = tauri::async_runtime::spawn_blocking(move || ws_run.compact_page_now(&p_id, &pg_id)).await;
            if let Ok(Err(err)) = res {
                tracing::warn!(%err, project = %project, page = %page, "background snapshot compaction failed");
            }
            ws.compacting.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        });
    }

    /// Where new projects go by default (Documents\Beryl); backups live in its `Backups`.
    pub(crate) fn projects_dir(&self) -> &Path {
        &self.default_dir
    }

    /// Drops a project from the recent list.
    pub(crate) fn forget_recent(&self, path: &str) {
        if let Err(err) = self.recent.lock().unwrap_or_else(|e| e.into_inner()).forget(path) {
            tracing::warn!(?err, "could not forget the project");
        }
    }

    /// Renames an open project and its entry in the recent list.
    pub(crate) fn rename_project(&self, project: &str, name: &str) -> Result<ProjectInfo, String> {
        let info = self.with(project, |p| {
            p.rename(name)?;
            Ok(p.info())
        })?;
        if let Err(err) = self.recent.lock().unwrap_or_else(|e| e.into_inner()).touch(&info.path, &info.name) {
            tracing::warn!(?err, "could not rename the recent project");
        }
        Ok(info)
    }

    fn remember(&self, p: &Project) {
        let info = p.info();
        if let Err(err) = self
            .recent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .touch(&info.path, &info.name)
        {
            tracing::warn!(?err, "could not record the recent project");
        }
    }

    /// The project's linked repo on this machine (D-167).
    pub(crate) fn repo_link(&self, project: &str) -> Option<beryl_core::repo::RepoLink> {
        let db = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        db.repo_link(project).ok().flatten().and_then(|j| serde_json::from_str(&j).ok())
    }

    pub(crate) fn set_repo_link(&self, project: &str, link: Option<&beryl_core::repo::RepoLink>) -> Result<(), String> {
        let json = link.map(|l| serde_json::to_string(l).unwrap_or_default());
        let db = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        db.set_repo_link(project, json.as_deref()).map_err(|e| e.to_string())
    }

    pub(crate) fn add_repo_change(&self, project: &str, change: &str) -> Result<i64, String> {
        let db = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        db.add_repo_change(project, change).map_err(|e| e.to_string())
    }

    pub(crate) fn set_repo_change(&self, id: i64, change: &str) -> Result<(), String> {
        let db = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        db.set_repo_change(id, change).map_err(|e| e.to_string())
    }

    pub(crate) fn repo_changes(&self, project: &str, limit: u32) -> Vec<(i64, String)> {
        let db = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        db.repo_changes(project, limit).unwrap_or_default()
    }

    /// Runs `f` on an open project. Only that project's lock is held while `f` runs.
    pub(crate) fn with<T>(
        &self,
        project: &str,
        f: impl FnOnce(&mut Project) -> beryl_core::project::Result<T>,
    ) -> Result<T, String> {
        let lock = self.project_lock(project)?;
        let mut p = lock.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut p).map_err(|e| e.to_string())
    }

    /// Runs a fallible closure returning `Result<T, String>` on an open project (used by `collab`).
    pub(crate) fn with_raw<T>(
        &self,
        project: &str,
        f: impl FnOnce(&mut Project) -> Result<T, String>,
    ) -> Result<T, String> {
        let lock = self.project_lock(project)?;
        let mut p = lock.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut p)
    }
}

impl Workspace {
    /// Creates a project folder in `parent` (default: the projects folder) and opens it. A name
    /// in use gets a number ("Untitled project 2"), never an error.
    pub(crate) fn create_project(&self, parent: Option<PathBuf>, name: &str) -> Result<ProjectInfo, String> {
        let parent = parent.unwrap_or_else(|| self.default_dir.clone());
        std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
        let base = name.trim().to_owned();
        let mut name = base.clone();
        let mut n = 2;
        while parent.join(beryl_core::project::folder_name(&name)).exists() {
            name = format!("{base} {n}");
            n += 1;
        }
        let p = Project::create(&parent, &name).map_err(|e| e.to_string())?;
        let info = p.info();
        self.remember(&p);
        self.insert_project(info.id.clone(), p);
        Ok(info)
    }

    /// Opens a project folder (or returns it if it is open already).
    pub(crate) fn open_path(&self, path: &str) -> Result<ProjectInfo, String> {
        let existing = self
            .projects()
            .values()
            .find(|e| e.path == Path::new(path))
            .map(|e| Arc::clone(&e.project));
        if let Some(lock) = existing {
            return Ok(lock.lock().unwrap_or_else(|e| e.into_inner()).info());
        }
        let p = Project::open(Path::new(path)).map_err(|e| e.to_string())?;
        let info = p.info();
        self.remember(&p);
        self.insert_project(info.id.clone(), p);
        // An automatic copy in Backups, in the background, only if the person chose them (D-204).
        let days = self.auto_backup_days.load(Ordering::Relaxed);
        if days > 0 {
            self.auto_backup(&info.path, days);
        }
        Ok(info)
    }

    /// The projects open right now.
    pub(crate) fn open_projects(&self) -> Vec<ProjectInfo> {
        let locks: Vec<Arc<Mutex<Project>>> = self
            .projects()
            .values()
            .map(|e| Arc::clone(&e.project))
            .collect();
        locks
            .into_iter()
            .map(|l| l.lock().unwrap_or_else(|e| e.into_inner()).info())
            .collect()
    }

    /// Recent projects, most recent first.
    pub(crate) fn recent_projects(&self) -> Result<Vec<RecentProject>, String> {
        self.recent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .recent(50)
            .map_err(|e| e.to_string())
    }

    /// The home screen's folders (D-195).
    pub(crate) fn project_folders(&self) -> Result<Vec<beryl_core::appdb::ProjectFolder>, String> {
        self.recent.lock().unwrap_or_else(|e| e.into_inner()).folders().map_err(folder_error)
    }

    /// Files a project in the folder with this name, making it if missing, or takes it out with
    /// `None`. Returns the folder's name as stored.
    pub(crate) fn file_project(&self, path: &str, folder: Option<&str>) -> Result<Option<String>, String> {
        let db = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        let target = match folder {
            None => None,
            Some(name) => Some(match db.folder_by_name(name).map_err(folder_error)? {
                Some(f) => f,
                None => db.create_folder(name).map_err(folder_error)?,
            }),
        };
        db.set_project_folder(path, target.as_ref().map(|f| f.id.as_str())).map_err(folder_error)?;
        Ok(target.map(|f| f.name))
    }

    /// Creates an empty guest project folder for joining a multiplayer room (sync receives the
    /// host's pages without creating a duplicate local Page 1).
    /// The folder lives under `base` (the app's rooms folder) and is deleted when it closes.
    pub(crate) fn create_guest_project(&self, base: &Path, name: &str, id: &str) -> Result<ProjectInfo, String> {
        std::fs::create_dir_all(base).map_err(|e| e.to_string())?;
        let folder = format!("{}-{}", name.trim(), beryl_core::id::token(6));
        let p = Project::create_blank(base, &folder, id).map_err(|e| e.to_string())?;
        let info = p.info();
        self.insert_project(info.id.clone(), p);
        Ok(info)
    }

    /// Saves a copy of an open project (used by guests when the host enables Save a copy).
    pub(crate) fn save_copy(&self, project: &str, new_name: Option<String>) -> Result<ProjectInfo, String> {
        let (src_dir, orig_name) = self.with(project, |p| {
            let info = p.info();
            Ok((PathBuf::from(info.path), info.name))
        })?;
        std::fs::create_dir_all(&self.default_dir).map_err(|e| e.to_string())?;
        let base = new_name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{orig_name} copy"));
        let mut name = base.clone();
        let mut n = 2;
        while self
            .default_dir
            .join(beryl_core::project::folder_name(&name))
            .exists()
        {
            name = format!("{base} {n}");
            n += 1;
        }
        let dst_dir = self.default_dir.join(beryl_core::project::folder_name(&name));
        copy_dir_recursive(&src_dir, &dst_dir)?;
        // Stamp a fresh project id and name so the saved copy is an independent project.
        let mut pf: beryl_core::project::ProjectFile = serde_json::from_str(
            &std::fs::read_to_string(dst_dir.join("project.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        pf.id = beryl_core::id::token(12);
        pf.name = name;
        std::fs::write(
            dst_dir.join("project.json"),
            serde_json::to_string_pretty(&pf).map_err(|e| e.to_string())? + "\n",
        )
        .map_err(|e| e.to_string())?;
        self.open_path(&dst_dir.display().to_string())
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let name = entry.file_name();
        // Skip SQLite WAL/SHM transient lock files while copying; main db is flushed.
        if let Some(s) = name.to_str()
            && (s.ends_with("-wal") || s.ends_with("-shm"))
        {
            continue;
        }
        let target = dst.join(name);
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;
type Cm<'a> = tauri::State<'a, Arc<crate::collab::CollabManager>>;

/// Where new projects go unless the user picks a folder: Documents\Beryl.
#[tauri::command]
#[specta::specta]
pub fn project_default_dir(ws: Ws<'_>) -> String {
    ws.default_dir.display().to_string()
}

#[tauri::command]
#[specta::specta]
pub fn project_create(
    ws: Ws<'_>,
    parent: Option<String>,
    name: String,
) -> Result<ProjectInfo, String> {
    ws.create_project(parent.map(PathBuf::from), &name)
}

#[tauri::command]
#[specta::specta]
pub fn project_open(ws: Ws<'_>, path: String) -> Result<ProjectInfo, String> {
    let info = ws.open_path(&path)?;
    crate::design::adopt_brief_file(&ws, &info.id);
    Ok(info)
}

#[tauri::command]
#[specta::specta]
pub fn project_close(ws: Ws<'_>, cm: crate::collab::Cm<'_>, project: String) {
    cm.leave(&project);
    ws.projects().remove(&project);
    // A joined room's project is temporary: once closed, its folder goes (D-155).
    if let Some(dir) = cm.take_guest_dir(&project) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A recent project as the home screen and switcher show it.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RecentEntry {
    #[serde(flatten)]
    pub project: RecentProject,
    /// False when the folder was moved or deleted since.
    pub exists: bool,
    /// The project's thumbnail as a `data:image/png` URL, when one was saved.
    pub thumb: Option<String>,
    /// When its document last changed on disk (ms since the epoch): the home screen's "Edited"
    /// time and sort (0.4.0). None when the folder is gone.
    pub edited_at: Option<f64>,
}

/// The latest write to a project's document: SQLite writes the WAL first and the main file on a
/// checkpoint, so the newer of the two.
fn edited_at(dir: &Path) -> Option<f64> {
    ["beryl.db", "beryl.db-wal"]
        .iter()
        .filter_map(|f| std::fs::metadata(dir.join(f)).and_then(|m| m.modified()).ok())
        .max()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as f64)
}

const THUMB: &str = "thumbnail.png";
/// Thumbnails stay small: the home screen shows them at card size.
const THUMB_MAX_BYTES: usize = 2 * 1024 * 1024;

#[tauri::command]
#[specta::specta]
pub fn project_recent(ws: Ws<'_>) -> Result<Vec<RecentEntry>, String> {
    use base64::Engine;
    let list = ws
        .recent
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        // Filed projects live in folders, so the list holds more than the latest few (D-195).
        .recent(400)
        .map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|project| {
            let dir = Path::new(&project.path);
            let exists = dir.join("project.json").is_file();
            let thumb = std::fs::read(dir.join(THUMB))
                .ok()
                .filter(|b| b.len() <= THUMB_MAX_BYTES)
                .map(|b| {
                    format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(b)
                    )
                });
            let edited_at = if exists { edited_at(dir) } else { None };
            RecentEntry {
                project,
                exists,
                thumb,
                edited_at,
            }
        })
        .collect())
}

#[tauri::command]
#[specta::specta]
pub fn project_pin(ws: Ws<'_>, path: String, pinned: bool) -> Result<(), String> {
    ws.recent
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pin(&path, pinned)
        .map_err(|e| e.to_string())
}

/// Puts a project in the home screen's Archive, or takes it out (D-221).
#[tauri::command]
#[specta::specta]
pub fn project_archive(ws: Ws<'_>, path: String, archived: bool) -> Result<(), String> {
    ws.recent
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .archive(&path, archived)
        .map_err(|e| e.to_string())
}

/// What a folder call's database error means to a person or an agent.
fn folder_error(e: rusqlite::Error) -> String {
    match e {
        rusqlite::Error::QueryReturnedNoRows => "No such folder; project_folders lists them".into(),
        rusqlite::Error::InvalidParameterName(m) => m,
        e => e.to_string(),
    }
}

/// The home screen's folders (D-195): Beryl's own grouping of projects.
#[tauri::command]
#[specta::specta]
pub fn project_folders(ws: Ws<'_>) -> Result<Vec<beryl_core::appdb::ProjectFolder>, String> {
    ws.recent.lock().unwrap_or_else(|e| e.into_inner()).folders().map_err(folder_error)
}

#[tauri::command]
#[specta::specta]
pub fn folder_create(ws: Ws<'_>, name: String) -> Result<beryl_core::appdb::ProjectFolder, String> {
    ws.recent.lock().unwrap_or_else(|e| e.into_inner()).create_folder(&name).map_err(folder_error)
}

#[tauri::command]
#[specta::specta]
pub fn folder_rename(ws: Ws<'_>, id: String, name: String) -> Result<(), String> {
    ws.recent.lock().unwrap_or_else(|e| e.into_inner()).rename_folder(&id, &name).map_err(folder_error)
}

/// Deletes a folder. Its projects go back to the top level; nothing on disk changes.
#[tauri::command]
#[specta::specta]
pub fn folder_delete(ws: Ws<'_>, id: String) -> Result<(), String> {
    ws.recent.lock().unwrap_or_else(|e| e.into_inner()).delete_folder(&id).map_err(folder_error)
}

/// Files a project in a folder, or takes it out with no folder.
#[tauri::command]
#[specta::specta]
pub fn project_set_folder(ws: Ws<'_>, path: String, folder: Option<String>) -> Result<(), String> {
    ws.recent
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_project_folder(&path, folder.as_deref())
        .map_err(folder_error)
}

/// Removes a project from the recent list. The folder on disk is left alone.
#[tauri::command]
#[specta::specta]
pub fn project_forget(ws: Ws<'_>, path: String) -> Result<(), String> {
    ws.recent
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .forget(&path)
        .map_err(|e| e.to_string())
}

/// Saves the project's thumbnail (a PNG the canvas rendered) into its folder.
#[tauri::command]
#[specta::specta]
pub fn project_set_thumbnail(ws: Ws<'_>, project: String, png: Vec<u8>) -> Result<(), String> {
    if png.len() > THUMB_MAX_BYTES || !png.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Err("not a thumbnail".into());
    }
    let path = self_path(&ws, &project)?;
    std::fs::write(path.join(THUMB), png).map_err(|e| e.to_string())
}

fn self_path(ws: &Workspace, project: &str) -> Result<PathBuf, String> {
    ws.projects()
        .get(project)
        .map(|e| e.path.clone())
        .ok_or_else(|| format!("project {project} is not open"))
}

/// Asks for a project folder with the system picker. The webview has no dialog permission; only
/// this command opens one.
#[tauri::command]
#[specta::specta]
pub async fn project_pick_folder(
    app: tauri::AppHandle,
    ws: Ws<'_>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let start = ws.default_dir.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Open a Beryl project")
            .set_directory(start)
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    if !path.join("project.json").is_file() {
        return Err(format!(
            "{} is not a Beryl project (it has no project.json)",
            path.display()
        ));
    }
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
#[specta::specta]
pub fn project_pages(ws: Ws<'_>, project: String) -> Result<Vec<PageInfo>, String> {
    ws.with(&project, |p| Ok(p.pages()))
}

#[tauri::command]
#[specta::specta]
pub fn page_create(ws: Ws<'_>, cm: Cm<'_>, project: String, name: String) -> Result<PageInfo, String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.create_page(&name))
}

#[tauri::command]
#[specta::specta]
pub fn page_rename(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String, name: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.rename_page(&page, &name))
}

/// Deletes a page and its frames (the person confirmed in the Pages panel). A project keeps at
/// least one page.
#[tauri::command]
#[specta::specta]
pub fn page_delete(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.delete_page(&page))
}

#[tauri::command]
#[specta::specta]
pub fn frame_create(
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    name: Option<String>,
    frame: FrameBox,
) -> Result<String, String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| {
        p.create_frame(&page, LOCAL_USER, name.as_deref(), frame)
    })
}

#[tauri::command]
#[specta::specta]
pub fn frame_update(
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    id: String,
    frame: FrameBox,
    name: Option<String>,
) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| {
        p.update_frame(
            &page,
            LOCAL_USER,
            &id,
            frame,
            name.as_ref().map(|n| Some(n.as_str())),
        )
    })
}

#[tauri::command]
#[specta::specta]
pub fn frames_delete(
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    ids: Vec<String>,
) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.delete_frames(&page, LOCAL_USER, &ids))
}

/// Moves frames to another page (D-279).
#[tauri::command]
#[specta::specta]
pub fn frames_move(
    app: tauri::AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    to: String,
    ids: Vec<String>,
) -> Result<beryl_core::moves::MovedFrames, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let r = ws.with(&project, |p| p.move_frames(&page, &to, &ids, LOCAL_USER))?;
    crate::design::changed(&app, &project, "components");
    crate::design::changed(&app, &project, "comments");
    Ok(r)
}

/// The user's edits, as ops (a drag commits once on release; previews never reach here).
#[tauri::command]
#[specta::specta]
pub fn doc_apply_ops(
    app: tauri::AppHandle,
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    page: String,
    request: OpsRequest,
) -> Result<OpsResult, String> {
    cm.ensure_can_edit_nodes(&project)?;
    let (result, learned) = ws.with(&project, |p| {
        let learned = p.learn(&page, &request.ops, LOCAL_USER);
        Ok((p.apply_ops(&page, &request, LOCAL_USER)?, learned))
    })?;
    if learned {
        crate::design::changed(&app, &project, "rules");
    }
    Ok(result)
}

#[tauri::command]
#[specta::specta]
pub fn doc_html(
    ws: Ws<'_>,
    project: String,
    page: String,
    id: String,
    meta: bool,
) -> Result<String, String> {
    ws.with(&project, |p| p.html(&page, &id, meta))
}

#[tauri::command]
#[specta::specta]
pub fn doc_tree(
    ws: Ws<'_>,
    project: String,
    page: String,
    id: String,
    depth: u32,
) -> Result<Vec<TreeLine>, String> {
    ws.with(&project, |p| p.tree(&page, &id, depth))
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: u32,
    /// Every node on the page when the view subscribed; patches follow on the channel.
    pub nodes: Vec<NodeData>,
}

/// Opens a view on a page: its nodes now, and every change after on `on_patch`.
/// Runs off the main thread and decodes stored updates without holding any project lock.
#[tauri::command]
#[specta::specta]
pub async fn doc_subscribe(
    ws: Ws<'_>,
    webview: tauri::Webview,
    project: String,
    page: String,
    on_patch: Channel<DocPatch>,
) -> Result<Subscription, String> {
    let ws_arc = Arc::clone(&*ws);
    let label = webview.label().to_owned();
    let proj_id = project.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = ws_arc.project_lock(&proj_id)?;
        let raw = {
            let mut p = lock.lock().unwrap_or_else(|e| e.into_inner());
            if p.has_page_loaded(&page) {
                let (id, nodes) = p
                    .subscribe(
                        &page,
                        // A view that reloaded or closed stops receiving; it is dropped on the first failure.
                        Box::new(move |patch| on_patch.send(patch.clone()).is_ok()),
                    )
                    .map_err(|e| e.to_string())?;
                ws_arc
                    .views
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .entry(label)
                    .or_default()
                    .push((proj_id, id));
                return Ok(Subscription {
                    id: id as u32,
                    nodes,
                });
            }
            p.read_page_raw(&page).map_err(|e| e.to_string())?
        };
        // Decode and build the page index without holding the project or workspace lock.
        let slices: Vec<&[u8]> = raw.1.iter().map(Vec::as_slice).collect();
        let loaded = Page::load_updates(&page, None, raw.0.as_deref(), &slices)?;
        // Ensure the project is still open before installing the page and registering the view.
        let lock = ws_arc.project_lock(&proj_id)?;
        let (sub, needs_compact) = {
            let mut p = lock.lock().unwrap_or_else(|e| e.into_inner());
            p.insert_loaded_page_if_absent(&page, loaded)
                .map_err(|e| e.to_string())?;
            let (id, nodes) = p
                .subscribe(
                    &page,
                    Box::new(move |patch| on_patch.send(patch.clone()).is_ok()),
                )
                .map_err(|e| e.to_string())?;
            let needs_compact = p.page_needs_compaction(&page).unwrap_or(false);
            (
                Subscription {
                    id: id as u32,
                    nodes,
                },
                needs_compact,
            )
        };
        ws_arc
            .views
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(label)
            .or_default()
            .push((proj_id.clone(), u64::from(sub.id)));
        if needs_compact {
            ws_arc.schedule_compaction(proj_id, page);
        }
        Ok(sub)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Drops every view this webview opened before; called when the editor (re)loads.
#[tauri::command]
#[specta::specta]
pub fn doc_views_reset(ws: Ws<'_>, webview: tauri::Webview) {
    let old = ws
        .views
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(webview.label())
        .unwrap_or_default();
    let targets: Vec<(Arc<Mutex<Project>>, u64)> = {
        let projects = ws.projects();
        old.into_iter()
            .filter_map(|(project, id)| {
                projects
                    .get(&project)
                    .map(|e| (Arc::clone(&e.project), id))
            })
            .collect()
    };
    for (lock, id) in targets {
        lock.lock().unwrap_or_else(|e| e.into_inner()).unsubscribe(id);
    }
}

#[tauri::command]
#[specta::specta]
pub fn doc_unsubscribe(ws: Ws<'_>, project: String, id: u32) -> Result<(), String> {
    ws.with(&project, |p| {
        p.unsubscribe(u64::from(id));
        Ok(())
    })
}

/// Ctrl+Z: undoes the page's most recent change by the person here or an agent working for
/// them, in the order they were made (D-102).
#[tauri::command]
#[specta::specta]
pub fn doc_undo(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String) -> Result<bool, String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.undo_latest(&page, LOCAL_USER))
}

#[tauri::command]
#[specta::specta]
pub fn doc_redo(ws: Ws<'_>, cm: Cm<'_>, project: String, page: String) -> Result<bool, String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.redo_latest(&page))
}

#[tauri::command]
#[specta::specta]
pub fn checkpoint_create(
    ws: Ws<'_>,
    project: String,
    page: String,
    label: Option<String>,
    auto: bool,
) -> Result<Checkpoint, String> {
    // "manual" versions are named by the user; "auto" ones are taken while they work.
    let kind = if auto { "auto" } else { "manual" };
    ws.with(&project, |p| {
        p.checkpoint(&page, kind, label.as_deref(), Some(LOCAL_USER))
    })
}

/// A turn card's bookmark (BUILD §6): taken before and after an agent turn, kind `turn`, so
/// "Undo turn" and "Restore to here" have both ends. Version history leaves these out.
#[tauri::command]
#[specta::specta]
pub fn checkpoint_turn(
    ws: Ws<'_>,
    project: String,
    page: String,
    turn_id: String,
) -> Result<Checkpoint, String> {
    let turn: String = turn_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect();
    let origin = format!("{LOCAL_USER}/turn:{turn}");
    ws.with(&project, |p| {
        p.checkpoint(&page, "turn", None, Some(&origin))
    })
}

#[tauri::command]
#[specta::specta]
pub fn checkpoint_list(
    ws: Ws<'_>,
    project: String,
    page: String,
) -> Result<Vec<Checkpoint>, String> {
    ws.with(&project, |p| p.checkpoints(&page))
}

/// "Restore to here": a new forward transaction, itself undoable by restoring again.
#[tauri::command]
#[specta::specta]
pub fn checkpoint_restore(ws: Ws<'_>, cm: Cm<'_>, project: String, id: String) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.restore(&id))
}

/// Undo a turn or revert a comment: reverts what changed between two checkpoints.
#[tauri::command]
#[specta::specta]
pub fn checkpoint_revert(
    ws: Ws<'_>,
    cm: Cm<'_>,
    project: String,
    before: String,
    after: String,
) -> Result<(), String> {
    cm.ensure_can_edit_nodes(&project)?;
    ws.with(&project, |p| p.revert(&before, &after))
}

/// Change review: field-level changes between two checkpoints, grouped.
#[tauri::command]
#[specta::specta]
pub fn checkpoint_diff(
    ws: Ws<'_>,
    project: String,
    before: String,
    after: String,
) -> Result<Vec<NodeChange>, String> {
    ws.with(&project, |p| p.diff(&before, &after))
}

/// The project's agent chats, newest first (BUILD §6: threads live with the project).
#[tauri::command]
#[specta::specta]
pub fn thread_list(ws: Ws<'_>, project: String) -> Result<Vec<ThreadSummary>, String> {
    ws.with(&project, |p| p.threads())
}

/// One chat's saved state (the dock's own JSON), or nothing if it was deleted.
#[tauri::command]
#[specta::specta]
pub fn thread_load(ws: Ws<'_>, project: String, id: String) -> Result<Option<String>, String> {
    ws.with(&project, |p| p.thread(&id))
}

#[tauri::command]
#[specta::specta]
pub fn thread_save(
    ws: Ws<'_>,
    project: String,
    id: String,
    title: String,
    data: String,
) -> Result<(), String> {
    // A chat is text and small images; anything far larger is a bug, not a chat.
    if data.len() > 32 * 1024 * 1024 {
        return Err("this chat is too large to save".into());
    }
    ws.with(&project, |p| p.put_thread(&id, &title, &data))
}

#[tauri::command]
#[specta::specta]
pub fn thread_delete(ws: Ws<'_>, project: String, id: String) -> Result<(), String> {
    ws.with(&project, |p| p.delete_thread(&id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    #[test]
    fn two_open_projects_do_not_block_each_other() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = Arc::new(Workspace::new(&tmp.path().join("app.db"), tmp.path().to_path_buf()).unwrap());
        let a = ws.create_project(None, "Alpha").unwrap();
        let b = ws.create_project(None, "Beta").unwrap();

        let entered = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));

        let ws1 = Arc::clone(&ws);
        let a_id = a.id.clone();
        let e1 = Arc::clone(&entered);
        let r1 = Arc::clone(&release);
        let t = std::thread::spawn(move || {
            ws1.with(&a_id, |p| {
                e1.wait();
                r1.wait();
                Ok(p.pages().len())
            })
        });

        // Wait until thread 1 holds Alpha's lock, then access Beta — must not deadlock.
        entered.wait();
        let beta_pages = ws.with(&b.id, |p| Ok(p.pages().len())).unwrap();
        assert_eq!(beta_pages, 1);
        release.wait();
        assert_eq!(t.join().unwrap().unwrap(), 1);
    }

    #[test]
    fn compact_page_now_shrinks_legacy_snapshot_once() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = Arc::new(Workspace::new(&tmp.path().join("app.db"), tmp.path().to_path_buf()).unwrap());
        let info = ws.create_project(None, "CompactWs").unwrap();
        let page = ws.with(&info.id, |p| Ok(p.pages()[0].id.clone())).unwrap();
        ws.with(&info.id, |p| {
            let f = p.create_frame(&page, LOCAL_USER, Some("F"), FrameBox::default())?;
            let raw = p.page(&page)?.encode_state();
            let store = beryl_core::store::Store::open(&p.dir.join("beryl.db"))?;
            let seq = store.max_seq(&page)?;
            store.put_snapshot(&page, seq, &raw)?;
            let _ = f;
            Ok(())
        })
        .unwrap();
        assert!(ws.compact_page_now(&info.id, &page).unwrap());
        // Second call is a no-op once marked compacted.
        assert!(!ws.compact_page_now(&info.id, &page).unwrap());
    }
}
