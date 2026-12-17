// SPDX-License-Identifier: AGPL-3.0-only
//! The app database (`app.db` in the app data folder): recent and pinned projects, and the
//! folders the home screen groups them in (D-195). Per-machine, never synced (ARCHITECTURE §2.1).
//! A folder here is Beryl's own grouping; a project's folder on disk is never moved.

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub path: String,
    pub name: String,
    pub opened_at: f64,
    pub pinned: bool,
    /// The home-screen folder it is filed in, if any.
    pub folder: Option<String>,
    /// Put away in the home screen's Archive (D-221): out of the views, never off the disk.
    #[serde(default)]
    pub archived: bool,
}

/// A home-screen folder of projects (D-195).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFolder {
    pub id: String,
    pub name: String,
    pub created_at: f64,
    pub position: i32,
}

pub struct AppDb {
    conn: Connection,
}

/// The one spelling a recent folder is stored under: on Windows `/` becomes `\`; a trailing
/// separator goes (but never a drive root's).
pub fn recent_key(path: &str) -> String {
    let p = if cfg!(windows) { path.replace('/', "\\") } else { path.to_owned() };
    let trimmed = p.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() || trimmed.ends_with(':') { p } else { trimmed.to_owned() }
}

impl AppDb {
    pub fn open(path: &Path) -> rusqlite::Result<AppDb> {
        AppDb::init(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<AppDb> {
        AppDb::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<AppDb> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS recent_projects (
               path      TEXT PRIMARY KEY,
               name      TEXT NOT NULL,
               opened_at INTEGER NOT NULL,
               pinned    INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS repo_links (
               project TEXT PRIMARY KEY,
               link    TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS repo_changes (
               id      INTEGER PRIMARY KEY AUTOINCREMENT,
               project TEXT NOT NULL,
               change  TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS repo_changes_project ON repo_changes (project, id);
             CREATE TABLE IF NOT EXISTS project_folders (
               id         TEXT PRIMARY KEY,
               name       TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               position   INTEGER NOT NULL DEFAULT 0
             );",
        )?;
        // Databases from before folders (D-195) gain the column once.
        let has_folder: bool = conn
            .prepare("SELECT 1 FROM pragma_table_info('recent_projects') WHERE name = 'folder_id'")?
            .exists([])?;
        if !has_folder {
            conn.execute_batch("ALTER TABLE recent_projects ADD COLUMN folder_id TEXT")?;
        }
        // And the Archive (D-221).
        let has_archived: bool = conn
            .prepare("SELECT 1 FROM pragma_table_info('recent_projects') WHERE name = 'archived'")?
            .exists([])?;
        if !has_archived {
            conn.execute_batch("ALTER TABLE recent_projects ADD COLUMN archived INTEGER NOT NULL DEFAULT 0")?;
        }
        let db = AppDb { conn };
        db.merge_spellings()?;
        Ok(db)
    }

    /// One recent row per folder: rows written as `C:/a/b` or with a trailing separator become the plain
    /// spelling, keeping the newest open time and a pin from either.
    fn merge_spellings(&self) -> rusqlite::Result<()> {
        let rows: Vec<(String, String, i64, bool)> = {
            let mut stmt = self.conn.prepare("SELECT path, name, opened_at, pinned FROM recent_projects")?;
            let r = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            r.collect::<rusqlite::Result<_>>()?
        };
        for (path, name, opened, pinned) in rows {
            let key = recent_key(&path);
            if key == path {
                continue;
            }
            self.conn.execute(
                "INSERT INTO recent_projects (path, name, opened_at, pinned) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(path) DO UPDATE SET
                   name = CASE WHEN excluded.opened_at > opened_at THEN excluded.name ELSE name END,
                   opened_at = MAX(opened_at, excluded.opened_at),
                   pinned = MAX(pinned, excluded.pinned)",
                params![key, name, opened, pinned],
            )?;
            self.conn.execute("DELETE FROM recent_projects WHERE path = ?1", [&path])?;
        }
        Ok(())
    }

    /// Records that a project was opened now.
    pub fn touch(&self, path: &str, name: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO recent_projects (path, name, opened_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET name = excluded.name, opened_at = excluded.opened_at",
            params![recent_key(path), name, crate::store::now_ms()],
        )?;
        Ok(())
    }

    pub fn pin(&self, path: &str, pinned: bool) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE recent_projects SET pinned = ?2 WHERE path = ?1", params![recent_key(path), pinned])?;
        Ok(())
    }

    /// Puts a project in the Archive or takes it out; archiving also takes its pin off.
    pub fn archive(&self, path: &str, archived: bool) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE recent_projects SET archived = ?2, pinned = CASE WHEN ?2 THEN 0 ELSE pinned END WHERE path = ?1",
            params![recent_key(path), archived],
        )?;
        Ok(())
    }

    pub fn forget(&self, path: &str) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM recent_projects WHERE path IN (?1, ?2)", [path, &recent_key(path)])?;
        Ok(())
    }

    /// A project's linked repo on this machine (D-167), as JSON.
    pub fn repo_link(&self, project: &str) -> rusqlite::Result<Option<String>> {
        let mut stmt = self.conn.prepare("SELECT link FROM repo_links WHERE project = ?1")?;
        let mut rows = stmt.query([project])?;
        Ok(match rows.next()? {
            Some(r) => Some(r.get(0)?),
            None => None,
        })
    }

    pub fn set_repo_link(&self, project: &str, link: Option<&str>) -> rusqlite::Result<()> {
        match link {
            Some(l) => self.conn.execute(
                "INSERT INTO repo_links (project, link) VALUES (?1, ?2) ON CONFLICT(project) DO UPDATE SET link = excluded.link",
                params![project, l],
            )?,
            None => self.conn.execute("DELETE FROM repo_links WHERE project = ?1", [project])?,
        };
        Ok(())
    }

    /// Records a file Beryl wrote in a linked repo (D-171); returns its id.
    pub fn add_repo_change(&self, project: &str, change: &str) -> rusqlite::Result<i64> {
        self.conn.execute("INSERT INTO repo_changes (project, change) VALUES (?1, ?2)", params![project, change])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_repo_change(&self, id: i64, change: &str) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE repo_changes SET change = ?2 WHERE id = ?1", params![id, change])?;
        Ok(())
    }

    /// The project's changes, newest first.
    pub fn repo_changes(&self, project: &str, limit: u32) -> rusqlite::Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare("SELECT id, change FROM repo_changes WHERE project = ?1 ORDER BY id DESC LIMIT ?2")?;
        let rows = stmt.query_map(params![project, limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    /// Pinned first, then most recent.
    pub fn recent(&self, limit: u32) -> rusqlite::Result<Vec<RecentProject>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, name, opened_at, pinned, folder_id, archived FROM recent_projects
             ORDER BY pinned DESC, opened_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| {
            Ok(RecentProject {
                path: r.get(0)?,
                name: r.get(1)?,
                opened_at: r.get::<_, i64>(2)? as f64,
                pinned: r.get(3)?,
                folder: r.get(4)?,
                archived: r.get(5)?,
            })
        })?;
        rows.collect()
    }

    /// Folders in their order on the home screen, then oldest first.
    pub fn folders(&self) -> rusqlite::Result<Vec<ProjectFolder>> {
        let mut stmt =
            self.conn.prepare("SELECT id, name, created_at, position FROM project_folders ORDER BY position, created_at")?;
        let rows = stmt.query_map([], |r| {
            Ok(ProjectFolder {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get::<_, i64>(2)? as f64,
                position: r.get(3)?,
            })
        })?;
        rows.collect()
    }

    /// A new folder after the others. An empty name is refused.
    pub fn create_folder(&self, name: &str) -> rusqlite::Result<ProjectFolder> {
        let name = folder_name(name)?;
        let position: i32 =
            self.conn.query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM project_folders", [], |r| r.get(0))?;
        let f = ProjectFolder {
            id: crate::id::new_id(),
            name,
            created_at: crate::store::now_ms() as f64,
            position,
        };
        self.conn.execute(
            "INSERT INTO project_folders (id, name, created_at, position) VALUES (?1, ?2, ?3, ?4)",
            params![f.id, f.name, f.created_at as i64, f.position],
        )?;
        Ok(f)
    }

    pub fn rename_folder(&self, id: &str, name: &str) -> rusqlite::Result<()> {
        let name = folder_name(name)?;
        if self.conn.execute("UPDATE project_folders SET name = ?2 WHERE id = ?1", params![id, name])? == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    /// Removes a folder; its projects go back to the top level and are never deleted.
    pub fn delete_folder(&self, id: &str) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE recent_projects SET folder_id = NULL WHERE folder_id = ?1", [id])?;
        self.conn.execute("DELETE FROM project_folders WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Files a project in a folder, or takes it out with `None`. An unknown folder is refused.
    pub fn set_project_folder(&self, path: &str, folder: Option<&str>) -> rusqlite::Result<()> {
        if let Some(id) = folder {
            let known = self.conn.prepare("SELECT 1 FROM project_folders WHERE id = ?1")?.exists([id])?;
            if !known {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
        }
        self.conn.execute(
            "UPDATE recent_projects SET folder_id = ?2 WHERE path IN (?1, ?3)",
            params![recent_key(path), folder, path],
        )?;
        Ok(())
    }

    /// The folder with this name, ignoring case and surrounding spaces.
    pub fn folder_by_name(&self, name: &str) -> rusqlite::Result<Option<ProjectFolder>> {
        let want = name.trim().to_lowercase();
        Ok(self.folders()?.into_iter().find(|f| f.name.to_lowercase() == want))
    }
}

/// A folder's name, trimmed; empty names are refused.
fn folder_name(name: &str) -> rusqlite::Result<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(rusqlite::Error::InvalidParameterName("a folder needs a name".into()));
    }
    Ok(n.chars().take(80).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_recent_row_per_folder_whatever_the_slashes() {
        let db = super::AppDb::in_memory().unwrap();
        db.touch("C:/Users/a/Docs/P.beryl", "P").unwrap();
        db.touch("C:\\Users\\a\\Docs\\P.beryl\\", "P").unwrap();
        let r = db.recent(10).unwrap();
        assert_eq!(r.len(), if cfg!(windows) { 1 } else { 2 });
        assert_eq!(super::recent_key("C:\\"), "C:\\");
        db.forget("C:/Users/a/Docs/P.beryl").unwrap();
        if cfg!(windows) {
            assert!(db.recent(10).unwrap().is_empty());
        }
    }

    use super::*;

    #[test]
    fn recent_pinned_first() {
        let db = AppDb::in_memory().unwrap();
        db.touch("C:/a.beryl", "A").unwrap();
        db.touch("C:/b.beryl", "B").unwrap();
        db.pin("C:/a.beryl", true).unwrap();
        let r = db.recent(10).unwrap();
        assert_eq!(r[0].name, "A");
        assert!(r[0].pinned);
        db.forget("C:/a.beryl").unwrap();
        assert_eq!(db.recent(10).unwrap().len(), 1);
    }

    #[test]
    fn folders_group_projects_and_deleting_one_keeps_its_projects() {
        let db = AppDb::in_memory().unwrap();
        db.touch("C:/p/a.beryl", "A").unwrap();
        db.touch("C:/p/b.beryl", "B").unwrap();
        let f = db.create_folder("Marketing").unwrap();
        assert_eq!(f.name, "Marketing");
        db.set_project_folder("C:/p/a.beryl", Some(&f.id)).unwrap();
        let r = db.recent(10).unwrap();
        assert_eq!(r.iter().find(|p| p.name == "A").unwrap().folder.as_deref(), Some(f.id.as_str()));
        assert!(r.iter().find(|p| p.name == "B").unwrap().folder.is_none());
        db.rename_folder(&f.id, "Launch").unwrap();
        assert_eq!(db.folders().unwrap()[0].name, "Launch");
        assert_eq!(db.folder_by_name("launch").unwrap().map(|x| x.id), Some(f.id.clone()));
        db.delete_folder(&f.id).unwrap();
        assert!(db.folders().unwrap().is_empty());
        let r = db.recent(10).unwrap();
        assert_eq!(r.len(), 2);
        assert!(r.iter().all(|p| p.folder.is_none()));
    }

    #[test]
    fn a_folder_needs_a_name_and_an_unknown_folder_is_refused() {
        let db = AppDb::in_memory().unwrap();
        db.touch("C:/p/a.beryl", "A").unwrap();
        assert!(db.create_folder("   ").is_err());
        assert!(db.set_project_folder("C:/p/a.beryl", Some("nope")).is_err());
        // Taking a project out of every folder is always fine.
        db.set_project_folder("C:/p/a.beryl", None).unwrap();
    }

    #[test]
    fn databases_from_before_folders_gain_the_column() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE recent_projects (path TEXT PRIMARY KEY, name TEXT NOT NULL, opened_at INTEGER NOT NULL, pinned INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO recent_projects VALUES ('C:/old.beryl', 'Old', 1, 0);",
            )
            .unwrap();
        }
        let db = AppDb::open(&path).unwrap();
        assert!(db.recent(5).unwrap()[0].folder.is_none());
        assert!(!db.recent(5).unwrap()[0].archived);
        // Opening again does not try to add the column twice.
        drop(db);
        AppDb::open(&path).unwrap();
    }

    #[test]
    fn archiving_puts_a_project_away_and_takes_its_pin_off() {
        let db = AppDb::in_memory().unwrap();
        db.touch("C:/p/a.beryl", "A").unwrap();
        db.pin("C:/p/a.beryl", true).unwrap();
        db.archive("C:/p/a.beryl", true).unwrap();
        let r = &db.recent(5).unwrap()[0];
        assert!(r.archived && !r.pinned);
        // Opening it again keeps it archived until it is taken out.
        db.touch("C:/p/a.beryl", "A").unwrap();
        assert!(db.recent(5).unwrap()[0].archived);
        db.archive("C:/p/a.beryl", false).unwrap();
        assert!(!db.recent(5).unwrap()[0].archived);
    }
}
