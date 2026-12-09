// SPDX-License-Identifier: AGPL-3.0-only
//! The app database (`app.db` in the app data folder): recent and pinned projects. Per-machine,
//! never synced (ARCHITECTURE §2.1).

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
             CREATE INDEX IF NOT EXISTS repo_changes_project ON repo_changes (project, id);",
        )?;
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
            "SELECT path, name, opened_at, pinned FROM recent_projects ORDER BY pinned DESC, opened_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| {
            Ok(RecentProject {
                path: r.get(0)?,
                name: r.get(1)?,
                opened_at: r.get::<_, i64>(2)? as f64,
                pinned: r.get(3)?,
            })
        })?;
        rows.collect()
    }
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
}
