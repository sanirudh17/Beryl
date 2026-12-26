// SPDX-License-Identifier: AGPL-3.0-only
//! `beryl.db`, one per project (ARCHITECTURE §2.6): the author-tagged update log, compacted
//! snapshots, the human-readable ops log and checkpoints. SQLite in WAL mode with
//! `synchronous=NORMAL`; every batch of updates is appended in one transaction.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS doc_updates (
  page_id    TEXT    NOT NULL,
  seq        INTEGER NOT NULL,
  data       BLOB    NOT NULL,
  origin     TEXT    NOT NULL,
  author     TEXT    NOT NULL,
  turn_id    TEXT,
  comment_id TEXT,
  ts         INTEGER NOT NULL,
  PRIMARY KEY (page_id, seq)
);
CREATE TABLE IF NOT EXISTS doc_snapshots (
  page_id  TEXT    NOT NULL,
  upto_seq INTEGER NOT NULL,
  state    BLOB    NOT NULL,
  ts       INTEGER NOT NULL,
  PRIMARY KEY (page_id, upto_seq)
);
CREATE TABLE IF NOT EXISTS ops_log (
  seq     INTEGER PRIMARY KEY AUTOINCREMENT,
  page_id TEXT    NOT NULL,
  author  TEXT    NOT NULL,
  turn_id TEXT,
  kind    TEXT    NOT NULL,
  summary TEXT    NOT NULL,
  ts      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ops_log_page ON ops_log (page_id, seq);
CREATE TABLE IF NOT EXISTS checkpoints (
  id           TEXT PRIMARY KEY,
  kind         TEXT    NOT NULL,
  page_id      TEXT    NOT NULL,
  state_vector BLOB    NOT NULL,
  upto_seq     INTEGER NOT NULL,
  ts           INTEGER NOT NULL,
  label        TEXT,
  turn_id      TEXT,
  comment_id   TEXT
);
CREATE INDEX IF NOT EXISTS checkpoints_page ON checkpoints (page_id, upto_seq);
CREATE TABLE IF NOT EXISTS threads (
  id      TEXT PRIMARY KEY,
  title   TEXT    NOT NULL,
  updated INTEGER NOT NULL,
  data    TEXT    NOT NULL
);
"#;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("this project was saved by a newer Beryl (schema {0})")]
    Newer(i64),
}

pub type Result<T> = std::result::Result<T, StoreError>;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The parts of an origin the log indexes by.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OriginParts {
    pub author: String,
    pub turn: Option<String>,
    pub comment: Option<String>,
}

/// `agent:s/turn:t/comment:c` → author `agent:s`, turn `t`, comment `c`.
pub fn parse_origin(origin: &str) -> OriginParts {
    let mut parts = origin.split('/');
    let author = parts.next().unwrap_or_default().to_owned();
    let mut o = OriginParts {
        author,
        ..OriginParts::default()
    };
    for p in parts {
        if let Some(t) = p.strip_prefix("turn:") {
            o.turn = Some(t.to_owned());
        } else if let Some(c) = p.strip_prefix("comment:") {
            o.comment = Some(c.to_owned());
        }
    }
    o
}

/// An agent chat as the dock lists it (BUILD §6, threads).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSummary {
    pub id: String,
    pub title: String,
    #[specta(type = f64)]
    pub updated: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub id: String,
    pub kind: String,
    pub page_id: String,
    #[specta(type = f64)]
    pub upto_seq: i64,
    #[specta(type = f64)]
    pub ts: i64,
    pub label: Option<String>,
    pub turn_id: Option<String>,
    pub comment_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    #[specta(type = f64)]
    pub seq: i64,
    pub page_id: String,
    pub author: String,
    pub turn_id: Option<String>,
    pub kind: String,
    pub summary: String,
    #[specta(type = f64)]
    pub ts: i64,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let conn = Connection::open(path)?;
        Store::init(conn)
    }

    pub fn in_memory() -> Result<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::Newer(version));
        }
        conn.execute_batch(SCHEMA)?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Store { conn })
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Agent chats in this project, newest first, without their messages.
    pub fn threads(&self) -> Result<Vec<ThreadSummary>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, title, updated FROM threads ORDER BY updated DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(ThreadSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                updated: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// One chat's saved state, as the dock wrote it (JSON).
    pub fn thread(&self, id: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT data FROM threads WHERE id = ?1", [id], |r| r.get(0))
            .optional()?)
    }

    pub fn put_thread(&self, id: &str, title: &str, data: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO threads (id, title, updated, data) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET title = excluded.title, updated = excluded.updated, data = excluded.data",
            params![id, title, now_ms(), data],
        )?;
        Ok(())
    }

    pub fn delete_thread(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM threads WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn max_seq(&self, page: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM doc_updates WHERE page_id = ?1",
            [page],
            |r| r.get(0),
        )?)
    }

    /// Appends updates `(origin, data)` in one transaction; returns the last sequence number.
    pub fn append_updates(&mut self, page: &str, updates: &[(String, Vec<u8>)]) -> Result<i64> {
        let tx = self.conn.transaction()?;
        let mut seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM doc_updates WHERE page_id = ?1",
            [page],
            |r| r.get(0),
        )?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO doc_updates (page_id, seq, data, origin, author, turn_id, comment_id, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            let ts = now_ms();
            for (origin, data) in updates {
                seq += 1;
                let o = parse_origin(origin);
                stmt.execute(params![
                    page, seq, data, origin, o.author, o.turn, o.comment, ts
                ])?;
            }
        }
        tx.commit()?;
        Ok(seq)
    }

    /// Updates after `seq`, up to `upto` (inclusive) when given.
    pub fn updates(
        &self,
        page: &str,
        after: i64,
        upto: Option<i64>,
    ) -> Result<Vec<(i64, Vec<u8>)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT seq, data FROM doc_updates WHERE page_id = ?1 AND seq > ?2 AND seq <= ?3 ORDER BY seq",
        )?;
        let rows = stmt.query_map(params![page, after, upto.unwrap_or(i64::MAX)], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The latest snapshot at or before `upto`.
    pub fn snapshot(&self, page: &str, upto: Option<i64>) -> Result<Option<(i64, Vec<u8>)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT upto_seq, state FROM doc_snapshots WHERE page_id = ?1 AND upto_seq <= ?2 ORDER BY upto_seq DESC LIMIT 1",
                params![page, upto.unwrap_or(i64::MAX)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    pub fn put_snapshot(&self, page: &str, upto: i64, state: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO doc_snapshots (page_id, upto_seq, state, ts) VALUES (?1, ?2, ?3, ?4)",
            params![page, upto, state, now_ms()],
        )?;
        Ok(())
    }

    /// `(upto_seq, byte_len)` of the latest snapshot for `page`, without reading the blob itself.
    pub fn snapshot_info(&self, page: &str) -> Result<Option<(i64, usize)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT upto_seq, length(state) FROM doc_snapshots WHERE page_id = ?1 ORDER BY upto_seq DESC LIMIT 1",
                [page],
                |r| {
                    let seq: i64 = r.get(0)?;
                    let len: i64 = r.get(1)?;
                    Ok((seq, len.max(0) as usize))
                },
            )
            .optional()?)
    }

    /// Number of updates recorded for `page` after `after`.
    pub fn tail_count(&self, page: &str, after: i64) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM doc_updates WHERE page_id = ?1 AND seq > ?2",
            params![page, after],
            |r| r.get(0),
        )?)
    }

    pub fn log(&self, page: &str, origin: &str, kind: &str, summary: &str) -> Result<()> {
        let o = parse_origin(origin);
        self.conn.execute(
            "INSERT INTO ops_log (page_id, author, turn_id, kind, summary, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![page, o.author, o.turn, kind, summary, now_ms()],
        )?;
        Ok(())
    }

    pub fn log_entries(&self, page: &str, limit: u32) -> Result<Vec<LogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, page_id, author, turn_id, kind, summary, ts FROM ops_log WHERE page_id = ?1 ORDER BY seq DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![page, limit], |r| {
            Ok(LogEntry {
                seq: r.get(0)?,
                page_id: r.get(1)?,
                author: r.get(2)?,
                turn_id: r.get(3)?,
                kind: r.get(4)?,
                summary: r.get(5)?,
                ts: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn put_checkpoint(&self, cp: &Checkpoint, state_vector: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT INTO checkpoints (id, kind, page_id, state_vector, upto_seq, ts, label, turn_id, comment_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![cp.id, cp.kind, cp.page_id, state_vector, cp.upto_seq, cp.ts, cp.label, cp.turn_id, cp.comment_id],
        )?;
        Ok(())
    }

    fn row_checkpoint(r: &rusqlite::Row) -> rusqlite::Result<Checkpoint> {
        Ok(Checkpoint {
            id: r.get(0)?,
            kind: r.get(1)?,
            page_id: r.get(2)?,
            upto_seq: r.get(3)?,
            ts: r.get(4)?,
            label: r.get(5)?,
            turn_id: r.get(6)?,
            comment_id: r.get(7)?,
        })
    }

    pub fn checkpoint(&self, id: &str) -> Result<Option<Checkpoint>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, kind, page_id, upto_seq, ts, label, turn_id, comment_id FROM checkpoints WHERE id = ?1",
                [id],
                Store::row_checkpoint,
            )
            .optional()?)
    }

    pub fn checkpoints(&self, page: &str) -> Result<Vec<Checkpoint>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, page_id, upto_seq, ts, label, turn_id, comment_id FROM checkpoints WHERE page_id = ?1 ORDER BY upto_seq, ts",
        )?;
        let rows = stmt.query_map([page], Store::row_checkpoint)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Pages that have anything stored.
    pub fn page_ids(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT page_id FROM doc_updates ORDER BY page_id")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_split_into_author_turn_comment() {
        assert_eq!(
            parse_origin("agent:s1/turn:t9/comment:c2"),
            OriginParts {
                author: "agent:s1".into(),
                turn: Some("t9".into()),
                comment: Some("c2".into())
            }
        );
        assert_eq!(parse_origin("user:local").author, "user:local");
    }

    #[test]
    fn appends_reads_and_snapshots() {
        let mut s = Store::in_memory().unwrap();
        let last = s
            .append_updates(
                "p",
                &[
                    ("user:local".into(), vec![1]),
                    ("agent:a/turn:1".into(), vec![2]),
                ],
            )
            .unwrap();
        assert_eq!(last, 2);
        assert_eq!(s.max_seq("p").unwrap(), 2);
        s.put_snapshot("p", 1, &[9]).unwrap();
        assert_eq!(s.snapshot("p", None).unwrap(), Some((1, vec![9])));
        assert_eq!(s.snapshot("p", Some(0)).unwrap(), None);
        assert_eq!(s.updates("p", 1, None).unwrap(), vec![(2, vec![2])]);
        assert_eq!(s.updates("p", 0, Some(1)).unwrap(), vec![(1, vec![1])]);
        s.set_meta("k", "v").unwrap();
        assert_eq!(s.meta("k").unwrap().as_deref(), Some("v"));
    }

    #[test]
    fn threads_save_update_list_and_delete() {
        let s = Store::in_memory().unwrap();
        s.put_thread("t1", "First", "{\"v\":1}").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        s.put_thread("t2", "Second", "{}").unwrap();
        assert_eq!(
            s.threads()
                .unwrap()
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            ["t2", "t1"]
        );
        // Saving again replaces the chat in place and moves it to the top.
        std::thread::sleep(std::time::Duration::from_millis(3));
        s.put_thread("t1", "First, renamed", "{\"v\":2}").unwrap();
        let list = s.threads().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(
            (list[0].id.as_str(), list[0].title.as_str()),
            ("t1", "First, renamed")
        );
        assert_eq!(s.thread("t1").unwrap().as_deref(), Some("{\"v\":2}"));
        s.delete_thread("t1").unwrap();
        assert_eq!(s.thread("t1").unwrap(), None);
        assert_eq!(s.threads().unwrap().len(), 1);
    }
}
