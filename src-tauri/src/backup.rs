// SPDX-License-Identifier: AGPL-3.0-only
//! Project backups (D-202). A backup is one `.berylbackup` file (a zip): `backup.json` says
//! which project it is, and `project/` holds the project folder, its database copied whole with
//! `VACUUM INTO` so a backup taken while the project is open is still consistent.
//!
//! They live in `<projects folder>/Backups`, next to the projects, so they sync and copy with
//! them. Three kinds:
//! - `auto`: taken when a project opens, only if Settings › Projects asks for them (never by
//!   default, D-204), at most once a day or a week; the newest three per project kept.
//! - `manual`: "Back up now".
//! - `deleted`: Delete project makes one (exports included) before the folder goes, so a deleted
//!   project is always one Restore away. Restoring it puts it back where it was.
//!
//! Restoring a backup of a project that still exists makes a copy beside it ("Name (restored)")
//! with a fresh id, so the two never collide.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::documents::Workspace;
use beryl_core::project::ProjectInfo;

pub const EXT: &str = "berylbackup";
/// Automatic backups kept per project.
pub const KEEP_AUTO: usize = 3;
/// An automatic backup is taken when the newest one is older than this.
/// Slack under a whole day, so opening a project at the same hour each day still makes one.
const DAY_SLACK_MS: f64 = 4.0 * 3600.0 * 1000.0;
const DAY_MS: f64 = 24.0 * 3600.0 * 1000.0;
const META: &str = "backup.json";
const ROOT: &str = "project/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum BackupKind {
    Auto,
    Manual,
    Deleted,
}

/// What a backup holds, as written in its `backup.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BackupMeta {
    pub version: u32,
    pub project_id: String,
    pub name: String,
    /// The project folder it was taken from.
    pub path: String,
    pub kind: BackupKind,
    /// Milliseconds since 1970.
    pub created_at: f64,
}

/// A backup file as the Backups list shows it.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file: String,
    #[serde(flatten)]
    pub meta: BackupMeta,
    /// Bytes on disk.
    pub size: f64,
    /// The folder it was taken from still holds a project.
    pub original_exists: bool,
}

/// The backups folder for a projects folder.
pub fn dir_for(projects_dir: &Path) -> PathBuf {
    projects_dir.join("Backups")
}

fn now_ms() -> f64 {
    beryl_core::store::now_ms() as f64
}

/// `2026-12-11` (UTC) for file names; the list shows the exact local time from the metadata.
fn day(ms: f64) -> String {
    let days = (ms / 86_400_000.0).floor() as i64;
    // Civil from days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The project's id and name from its `project.json`.
fn identity(folder: &Path) -> Result<(String, String), String> {
    let text = std::fs::read_to_string(folder.join("project.json"))
        .map_err(|_| format!("{} is not a Beryl project (it has no project.json)", folder.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("project.json: {e}"))?;
    let id = v["id"].as_str().unwrap_or_default().to_owned();
    let name = v["name"].as_str().map(str::to_owned).unwrap_or_else(|| {
        folder.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    });
    if id.is_empty() {
        return Err("project.json has no id".into());
    }
    Ok((id, name))
}

/// A file name not in use in `dir`: `stem.berylbackup`, then `stem 2.berylbackup`, …
fn unique(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{EXT}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem} {n}.{EXT}"));
        n += 1;
    }
    p
}

fn skip(rel: &str, kind: BackupKind) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.ends_with("-wal")
        || lower.ends_with("-shm")
        || lower.ends_with("-journal")
        || lower == "beryl.db"
        // Exports can be made again; only the last copy of a deleted project keeps them.
        || (kind != BackupKind::Deleted && (lower == "exports" || lower.starts_with("exports/")))
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let rel = path.strip_prefix(base).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            out.push((format!("{rel}/"), path.clone()));
            walk(base, &path, out)?;
        } else {
            out.push((rel, path));
        }
    }
    Ok(())
}

/// Backs up a project folder into `out_dir`.
pub fn create(folder: &Path, out_dir: &Path, kind: BackupKind) -> Result<BackupInfo, String> {
    let (project_id, name) = identity(folder)?;
    std::fs::create_dir_all(out_dir).map_err(|e| format!("could not make {}: {e}", out_dir.display()))?;
    let created_at = now_ms();
    let stem = match kind {
        BackupKind::Deleted => format!("{} (deleted {})", beryl_core::project::folder_name(&name).trim_end_matches(".beryl"), day(created_at)),
        _ => format!("{} {}", beryl_core::project::folder_name(&name).trim_end_matches(".beryl"), day(created_at)),
    };
    let file = unique(out_dir, &stem);
    let partial = file.with_extension("partial");
    let db_copy = file.with_extension("db.partial");
    let meta = BackupMeta { version: 1, project_id, name, path: folder.display().to_string(), kind, created_at };

    let write = || -> Result<(), String> {
        let mut entries = Vec::new();
        walk(folder, folder, &mut entries)?;
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&partial).map_err(|e| e.to_string())?);
        z.start_file(META, opts).map_err(|e| e.to_string())?;
        z.write_all(serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
        for (rel, path) in entries {
            if skip(rel.trim_end_matches('/'), kind) {
                continue;
            }
            if rel.ends_with('/') {
                z.add_directory(format!("{ROOT}{rel}"), opts).map_err(|e| e.to_string())?;
                continue;
            }
            z.start_file(format!("{ROOT}{rel}"), opts).map_err(|e| e.to_string())?;
            let mut f = std::fs::File::open(&path).map_err(|e| format!("{rel}: {e}"))?;
            std::io::copy(&mut f, &mut z).map_err(|e| format!("{rel}: {e}"))?;
        }
        let db = folder.join("beryl.db");
        if db.is_file() {
            let _ = std::fs::remove_file(&db_copy);
            let conn = rusqlite::Connection::open(&db).map_err(|e| format!("the project database: {e}"))?;
            conn.execute("VACUUM INTO ?1", [db_copy.to_string_lossy().as_ref()])
                .map_err(|e| format!("could not copy the project database: {e}"))?;
            drop(conn);
            z.start_file(format!("{ROOT}beryl.db"), opts).map_err(|e| e.to_string())?;
            let mut f = std::fs::File::open(&db_copy).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, &mut z).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
        Ok(())
    };
    let res = write();
    let _ = std::fs::remove_file(&db_copy);
    if let Err(e) = res {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    std::fs::rename(&partial, &file).map_err(|e| e.to_string())?;
    info(&file)
}

/// The metadata of a backup file.
pub fn read_meta(file: &Path) -> Result<BackupMeta, String> {
    let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut z = zip::ZipArchive::new(f).map_err(|_| format!("{} is not a Beryl backup", file.display()))?;
    let mut text = String::new();
    z.by_name(META)
        .map_err(|_| format!("{} is not a Beryl backup (no backup.json)", file.display()))?
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("backup.json: {e}"))
}

fn info(file: &Path) -> Result<BackupInfo, String> {
    let meta = read_meta(file)?;
    let size = std::fs::metadata(file).map(|m| m.len() as f64).unwrap_or(0.0);
    let original_exists = Path::new(&meta.path).join("project.json").is_file();
    Ok(BackupInfo { file: file.display().to_string(), meta, size, original_exists })
}

/// Every backup in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<BackupInfo> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<BackupInfo> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(EXT)))
        .filter_map(|p| info(&p).ok())
        .collect();
    out.sort_by(|a, b| b.meta.created_at.total_cmp(&a.meta.created_at));
    out
}

/// Takes an automatic backup when the project has none from the last day, then keeps only the
/// newest [`KEEP_AUTO`].
pub fn auto(folder: &Path, dir: &Path, days: u8) -> Result<Option<BackupInfo>, String> {
    let (id, _) = identity(folder)?;
    let every = f64::from(days.max(1)) * DAY_MS - DAY_SLACK_MS;
    let autos: Vec<BackupInfo> = list(dir).into_iter().filter(|b| b.meta.project_id == id && b.meta.kind == BackupKind::Auto).collect();
    if autos.first().is_some_and(|b| now_ms() - b.meta.created_at < every) {
        return Ok(None);
    }
    let made = create(folder, dir, BackupKind::Auto)?;
    let autos: Vec<BackupInfo> = list(dir).into_iter().filter(|b| b.meta.project_id == id && b.meta.kind == BackupKind::Auto).collect();
    for old in autos.iter().skip(KEEP_AUTO) {
        let _ = std::fs::remove_file(&old.file);
    }
    Ok(Some(made))
}

/// A folder for `name` in `parent` that is not in use.
fn free_folder(parent: &Path, name: &str) -> (PathBuf, String) {
    let mut n = name.to_owned();
    let mut i = 2;
    while parent.join(beryl_core::project::folder_name(&n)).exists() {
        n = format!("{name} {i}");
        i += 1;
    }
    (parent.join(beryl_core::project::folder_name(&n)), n)
}

/// Unpacks a backup into a project folder and returns it. A deleted project goes back where it
/// was; a backup of a project that still exists becomes a copy beside it with a fresh id.
pub fn restore(file: &Path, projects_dir: &Path) -> Result<PathBuf, String> {
    let meta = read_meta(file)?;
    let original = PathBuf::from(&meta.path);
    let parent = original.parent().filter(|p| p.is_dir()).map(Path::to_path_buf).unwrap_or_else(|| projects_dir.to_path_buf());
    let (target, rename) = if !original.exists() && original.parent().is_some_and(Path::is_dir) {
        (original.clone(), None)
    } else {
        let (path, name) = free_folder(&parent, &format!("{} (restored)", meta.name));
        (path, Some(name))
    };
    let staging = target.with_extension("restoring");
    let _ = std::fs::remove_dir_all(&staging);
    let unpack = || -> Result<(), String> {
        let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut entry = z.by_index(i).map_err(|e| e.to_string())?;
            // Only paths inside the archive's project folder, never `..` or absolute ones.
            let Some(rel) = entry.enclosed_name().and_then(|p| p.strip_prefix(ROOT.trim_end_matches('/')).ok().map(Path::to_path_buf)) else { continue };
            if rel.as_os_str().is_empty() {
                continue;
            }
            let out = staging.join(&rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut w).map_err(|e| e.to_string())?;
        }
        if !staging.join("project.json").is_file() {
            return Err("the backup holds no project.json".into());
        }
        if let Some(name) = &rename {
            let pj = staging.join("project.json");
            let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&pj).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            v["id"] = serde_json::json!(beryl_core::id::token(12));
            v["name"] = serde_json::json!(name);
            std::fs::write(&pj, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n").map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    if let Err(e) = unpack() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    std::fs::rename(&staging, &target).map_err(|e| {
        let _ = std::fs::remove_dir_all(&staging);
        format!("could not put the project at {}: {e}", target.display())
    })?;
    Ok(target)
}

/// Deletes a project folder after taking a `deleted` backup of it, and checking the backup
/// reads back. The project must not be open.
pub fn delete(folder: &Path, dir: &Path) -> Result<BackupInfo, String> {
    if !folder.join("project.json").is_file() {
        return Err(format!("{} is not a Beryl project (it has no project.json)", folder.display()));
    }
    let made = create(folder, dir, BackupKind::Deleted)?;
    // The backup must read back with the project inside before anything is removed.
    let f = std::fs::File::open(&made.file).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("the backup did not read back, so nothing was deleted: {e}"))?;
    if z.by_name(&format!("{ROOT}project.json")).is_err() {
        return Err("the backup did not read back, so nothing was deleted".into());
    }
    std::fs::remove_dir_all(folder).map_err(|e| format!("the backup is saved, but the folder could not be removed: {e}"))?;
    // The deleted copy is newer and complete: the project's automatic copies would only repeat it.
    // Ones saved with Back up now stay.
    for old in list(dir).into_iter().filter(|b| b.meta.project_id == made.meta.project_id && b.meta.kind == BackupKind::Auto) {
        let _ = std::fs::remove_file(&old.file);
    }
    Ok(BackupInfo { original_exists: false, ..made })
}

/// A path handed in by the webview or an agent must be a backup inside the backups folder.
fn own_backup(dir: &Path, file: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(file);
    let inside = p.parent().and_then(|d| d.canonicalize().ok()) == dir.canonicalize().ok();
    if !inside || !p.extension().is_some_and(|x| x.eq_ignore_ascii_case(EXT)) {
        return Err(format!("{file} is not one of Beryl's backups"));
    }
    Ok(p)
}

// ---------- the workspace's side ----------

impl Workspace {
    pub(crate) fn backups_dir(&self) -> PathBuf {
        dir_for(self.projects_dir())
    }


    /// Backs up a project (open or not) now.
    pub(crate) fn backup_now(&self, path: &str) -> Result<BackupInfo, String> {
        create(Path::new(path), &self.backups_dir(), BackupKind::Manual)
    }

    /// Deletes a project, keeping a backup to restore it from. The person confirmed it, so a
    /// project still open in the engine (an agent's, with no tab) is closed first.
    pub(crate) fn delete_project(&self, path: &str) -> Result<BackupInfo, String> {
        let key = beryl_core::appdb::recent_key(path);
        for open in self.open_projects().into_iter().filter(|i| beryl_core::appdb::recent_key(&i.path) == key) {
            self.close_project(&open.id);
        }
        let made = delete(Path::new(path), &self.backups_dir())?;
        self.forget_recent(path);
        Ok(made)
    }

    /// Restores a backup (from the backups folder, or a file the user picked) and opens it. A
    /// deleted project's backup is used up once the project is back.
    pub(crate) fn restore_backup(&self, file: &str) -> Result<ProjectInfo, String> {
        let meta = read_meta(Path::new(file))?;
        let folder = restore(Path::new(file), self.projects_dir())?;
        let info = self.open_path(&folder.display().to_string())?;
        if meta.kind == BackupKind::Deleted && own_backup(&self.backups_dir(), file).is_ok() {
            let _ = std::fs::remove_file(file);
        }
        Ok(info)
    }

    /// Starts an automatic backup in the background (at most once per `days` per project).
    pub(crate) fn auto_backup(&self, path: &str, days: u8) {
        let (folder, dir) = (PathBuf::from(path), self.backups_dir());
        std::thread::spawn(move || {
            if let Err(err) = auto(&folder, &dir, days) {
                tracing::warn!(%err, "automatic backup failed");
            }
        });
    }
}

type Ws<'a> = tauri::State<'a, Arc<Workspace>>;

/// Every backup, newest first.
#[tauri::command]
#[specta::specta]
pub async fn backup_list(ws: Ws<'_>) -> Result<Vec<BackupInfo>, String> {
    let dir = ws.backups_dir();
    tauri::async_runtime::spawn_blocking(move || list(&dir)).await.map_err(|e| e.to_string())
}

/// "Back up now".
#[tauri::command]
#[specta::specta]
pub async fn backup_create(ws: Ws<'_>, path: String) -> Result<BackupInfo, String> {
    let ws = ws.inner().clone();
    tauri::async_runtime::spawn_blocking(move || ws.backup_now(&path)).await.map_err(|e| e.to_string())?
}

/// Restores a backup and opens the project.
#[tauri::command]
#[specta::specta]
pub async fn backup_restore(ws: Ws<'_>, file: String) -> Result<ProjectInfo, String> {
    let ws = ws.inner().clone();
    tauri::async_runtime::spawn_blocking(move || ws.restore_backup(&file)).await.map_err(|e| e.to_string())?
}

/// Deletes a backup for good (the person asked, after a confirmation).
#[tauri::command]
#[specta::specta]
pub fn backup_remove(ws: Ws<'_>, file: String) -> Result<(), String> {
    let p = own_backup(&ws.backups_dir(), &file)?;
    std::fs::remove_file(p).map_err(|e| e.to_string())
}

/// Deletes every automatic backup (Settings › Projects, after a confirmation); returns how many.
/// Saved copies and deleted projects' last copies stay (D-204).
#[tauri::command]
#[specta::specta]
pub async fn backup_clear_auto(ws: Ws<'_>) -> Result<u32, String> {
    let dir = ws.backups_dir();
    tauri::async_runtime::spawn_blocking(move || {
        let mut n = 0;
        for b in list(&dir).into_iter().filter(|b| b.meta.kind == BackupKind::Auto) {
            if std::fs::remove_file(&b.file).is_ok() {
                n += 1;
            }
        }
        n
    })
    .await
    .map_err(|e| e.to_string())
}

/// Deletes a project, keeping a backup of it.
#[tauri::command]
#[specta::specta]
pub async fn project_delete(ws: Ws<'_>, path: String) -> Result<BackupInfo, String> {
    let ws = ws.inner().clone();
    tauri::async_runtime::spawn_blocking(move || ws.delete_project(&path)).await.map_err(|e| e.to_string())?
}

/// Opens the backups folder in Explorer.
#[tauri::command]
#[specta::specta]
pub fn backup_reveal(ws: Ws<'_>) -> Result<(), String> {
    let dir = ws.backups_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// The system file picker for a `.berylbackup` file; None when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn backup_pick_file(app: tauri::AppHandle, ws: Ws<'_>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let start = ws.backups_dir();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Restore a Beryl backup").set_directory(start).add_filter("Beryl backup", &[EXT]).blocking_pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(dir: &Path, name: &str) -> PathBuf {
        let p = beryl_core::project::Project::create(dir, name).unwrap();
        PathBuf::from(p.info().path)
    }

    #[test]
    fn days_are_civil_dates() {
        assert_eq!(day(0.0), "1970-01-01");
        assert_eq!(day(1_765_411_200_000.0), "2025-12-11");
        assert_eq!(day(951_782_400_000.0), "2000-02-29");
    }

    #[test]
    fn a_deleted_project_comes_back_where_it_was() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = project(tmp.path(), "Brand site");
        std::fs::create_dir_all(folder.join("assets")).unwrap();
        std::fs::write(folder.join("assets/logo.svg"), "<svg/>").unwrap();
        std::fs::create_dir_all(folder.join("exports")).unwrap();
        std::fs::write(folder.join("exports/hero.png"), "png").unwrap();
        let (id, _) = identity(&folder).unwrap();
        let backups = dir_for(tmp.path());

        auto(&folder, &backups, 1).unwrap();
        create(&folder, &backups, BackupKind::Manual).unwrap();
        let made = delete(&folder, &backups).unwrap();
        assert!(!folder.exists());
        let kinds: Vec<BackupKind> = list(&backups).iter().map(|b| b.meta.kind).collect();
        assert_eq!(kinds.len(), 2, "the daily copy goes, the saved one stays: {kinds:?}");
        assert!(!kinds.contains(&BackupKind::Auto));
        assert_eq!(made.meta.kind, BackupKind::Deleted);
        assert!(!made.original_exists);
        assert!(made.file.ends_with(".berylbackup") && made.file.contains("(deleted "));

        let back = restore(Path::new(&made.file), tmp.path()).unwrap();
        assert_eq!(back, folder);
        assert_eq!(identity(&back).unwrap().0, id, "a deleted project keeps its id");
        assert_eq!(std::fs::read_to_string(back.join("assets/logo.svg")).unwrap(), "<svg/>");
        assert!(back.join("exports/hero.png").is_file(), "the last copy keeps exports");
        let p = beryl_core::project::Project::open(&back).unwrap();
        assert!(!p.pages().is_empty(), "the database came back whole");
    }

    #[test]
    fn restoring_a_live_project_makes_a_copy_beside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = project(tmp.path(), "App");
        std::fs::create_dir_all(folder.join("exports")).unwrap();
        std::fs::write(folder.join("exports/a.png"), "png").unwrap();
        let backups = dir_for(tmp.path());
        let made = create(&folder, &backups, BackupKind::Manual).unwrap();
        let copy = restore(Path::new(&made.file), tmp.path()).unwrap();
        assert_ne!(copy, folder);
        let (id_a, _) = identity(&folder).unwrap();
        let (id_b, name_b) = identity(&copy).unwrap();
        assert_ne!(id_a, id_b);
        assert_eq!(name_b, "App (restored)");
        assert!(!copy.join("exports").exists(), "exports are left out of ordinary backups");
        assert!(made.original_exists);
    }

    #[test]
    fn automatic_backups_are_daily_and_capped() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = project(tmp.path(), "Daily");
        let backups = dir_for(tmp.path());
        assert!(auto(&folder, &backups, 1).unwrap().is_some());
        assert!(auto(&folder, &backups, 1).unwrap().is_none(), "one a day");
        // Age the backups so each run makes another, and check only three stay.
        for _ in 0..4 {
            for b in list(&backups) {
                let mut meta = b.meta.clone();
                meta.created_at -= DAY_MS + 1.0;
                rewrite_meta(Path::new(&b.file), &meta);
            }
            auto(&folder, &backups, 1).unwrap();
        }
        assert_eq!(list(&backups).len(), KEEP_AUTO);
    }

    fn rewrite_meta(file: &Path, meta: &BackupMeta) {
        let bytes = std::fs::read(file).unwrap();
        let mut src = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(file).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for i in 0..src.len() {
            let mut e = src.by_index(i).unwrap();
            let name = e.name().unwrap().to_string();
            if name == META {
                z.start_file(META, opts).unwrap();
                z.write_all(serde_json::to_string(meta).unwrap().as_bytes()).unwrap();
            } else if e.is_dir() {
                z.add_directory(name, opts).unwrap();
            } else {
                z.start_file(name, opts).unwrap();
                std::io::copy(&mut e, &mut z).unwrap();
            }
        }
        z.finish().unwrap();
    }

    #[test]
    fn only_backups_in_the_folder_can_be_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let backups = dir_for(tmp.path());
        std::fs::create_dir_all(&backups).unwrap();
        let outside = tmp.path().join("x.berylbackup");
        std::fs::write(&outside, "x").unwrap();
        assert!(own_backup(&backups, &outside.display().to_string()).is_err());
        let inside = backups.join("y.berylbackup");
        std::fs::write(&inside, "y").unwrap();
        assert!(own_backup(&backups, &inside.display().to_string()).is_ok());
        assert!(own_backup(&backups, &backups.join("z.txt").display().to_string()).is_err());
    }

    #[test]
    fn a_folder_that_is_not_a_project_is_never_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let other = tmp.path().join("Photos");
        std::fs::create_dir_all(&other).unwrap();
        assert!(delete(&other, &dir_for(tmp.path())).is_err());
        assert!(other.exists());
    }
}
