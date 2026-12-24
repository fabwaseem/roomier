// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Settings, snapshots and the removal log, in one SQLite file.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

const MIGRATIONS: &[&str] = &[
    "
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE snapshots (
  id INTEGER PRIMARY KEY, root TEXT NOT NULL, taken_ms INTEGER NOT NULL,
  bytes INTEGER NOT NULL, files INTEGER NOT NULL);
CREATE INDEX snapshots_root ON snapshots(root, taken_ms);
CREATE TABLE snapshot_folders (
  snapshot INTEGER NOT NULL REFERENCES snapshots(id) ON DELETE CASCADE,
  path TEXT NOT NULL, bytes INTEGER NOT NULL, files INTEGER NOT NULL,
  PRIMARY KEY (snapshot, path)) WITHOUT ROWID;
CREATE TABLE removals (
  id INTEGER PRIMARY KEY, batch INTEGER NOT NULL, at_ms INTEGER NOT NULL,
  original TEXT NOT NULL, bin_path TEXT, file_id INTEGER NOT NULL,
  bytes INTEGER NOT NULL, files INTEGER NOT NULL, is_folder INTEGER NOT NULL,
  method TEXT NOT NULL, state TEXT NOT NULL, note TEXT);
CREATE INDEX removals_batch ON removals(batch);
",
    "
ALTER TABLE snapshots ADD COLUMN free_bytes INTEGER;
CREATE TABLE readings (
  root TEXT NOT NULL, at_ms INTEGER NOT NULL, total INTEGER NOT NULL, free INTEGER NOT NULL,
  PRIMARY KEY (root, at_ms)) WITHOUT ROWID;
",
];

pub struct Db {
    conn: Connection,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: i64,
    pub root: String,
    pub taken: i64,
    pub bytes: i64,
    pub files: i64,
    /// Free space on the drive that day; only for surveys of a whole drive.
    pub free: Option<i64>,
}

/// Free space of a drive at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub at: i64,
    pub free: u64,
}

/// Something removed before, by its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleared {
    pub original: String,
    pub times: u32,
    pub last: i64,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct FolderSize {
    pub path: String,
    pub bytes: u64,
    pub files: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum RemovalState {
    /// Written before the attempt; still there only if Roomier was cut off.
    Started,
    Recycled,
    Deleted,
    Partly,
    Kept,
    Restored,
}

impl RemovalState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Recycled => "recycled",
            Self::Deleted => "deleted",
            Self::Partly => "partly",
            Self::Kept => "kept",
            Self::Restored => "restored",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "recycled" => Self::Recycled,
            "deleted" => Self::Deleted,
            "partly" => Self::Partly,
            "kept" => Self::Kept,
            "restored" => Self::Restored,
            _ => Self::Started,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Removal {
    pub id: i64,
    pub batch: i64,
    pub at: i64,
    pub original: String,
    #[serde(skip)]
    #[specta(skip)]
    pub bin_path: Option<String>,
    #[serde(skip)]
    #[specta(skip)]
    pub file_id: u64,
    pub bytes: i64,
    pub files: i64,
    pub is_folder: bool,
    pub permanent: bool,
    pub state: RemovalState,
    pub note: Option<String>,
}

pub struct NewRemoval<'a> {
    pub batch: i64,
    pub at: i64,
    pub original: &'a str,
    pub file_id: u64,
    pub bytes: u64,
    pub files: u64,
    pub is_folder: bool,
    pub permanent: bool,
}

type Result<T> = rusqlite::Result<T>;
const KEEP_SNAPSHOTS: i64 = 24;

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    fn prepare(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let have: usize =
            conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(have) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(Self { conn })
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            [key, value],
        )?;
        Ok(())
    }

    pub fn save_snapshot(
        &mut self,
        root: &str,
        at: i64,
        bytes: u64,
        files: u32,
        free: Option<u64>,
        folders: &[FolderSize],
    ) -> Result<i64> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO snapshots (root, taken_ms, bytes, files, free_bytes) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![root, at, bytes as i64, files, free.map(|f| f as i64)],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut s =
                tx.prepare("INSERT OR IGNORE INTO snapshot_folders VALUES (?1, ?2, ?3, ?4)")?;
            for f in folders {
                s.execute(params![id, f.path, f.bytes as i64, f.files])?;
            }
        }
        tx.execute(
            "DELETE FROM snapshots WHERE root = ?1 AND id NOT IN
             (SELECT id FROM snapshots WHERE root = ?1 ORDER BY taken_ms DESC, id DESC LIMIT ?2)",
            params![root, KEEP_SNAPSHOTS],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn snapshots(&self) -> Result<Vec<Snapshot>> {
        let mut s = self
            .conn
            .prepare("SELECT id, root, taken_ms, bytes, files, free_bytes FROM snapshots ORDER BY taken_ms DESC, id DESC")?;
        s.query_map([], |r| {
            Ok(Snapshot {
                id: r.get(0)?,
                root: r.get(1)?,
                taken: r.get(2)?,
                bytes: r.get(3)?,
                files: r.get(4)?,
                free: r.get(5)?,
            })
        })?
        .collect()
    }

    pub fn snapshot_folders(&self, id: i64) -> Result<Vec<FolderSize>> {
        let mut s = self
            .conn
            .prepare("SELECT path, bytes, files FROM snapshot_folders WHERE snapshot = ?1")?;
        s.query_map([id], |r| {
            Ok(FolderSize {
                path: r.get(0)?,
                bytes: r.get::<_, i64>(1)? as u64,
                files: r.get(2)?,
            })
        })?
        .collect()
    }

    pub fn delete_snapshot(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM snapshots WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Note the free space of a drive, at most once an hour, for about a year.
    pub fn add_reading(&self, root: &str, at: i64, total: u64, free: u64) -> Result<()> {
        const HOUR: i64 = 3_600_000;
        self.conn.execute(
            "INSERT OR IGNORE INTO readings SELECT ?1, ?2, ?3, ?4
             WHERE NOT EXISTS (SELECT 1 FROM readings WHERE root = ?1 AND at_ms > ?2 - ?5)",
            params![root, at, total as i64, free as i64, HOUR],
        )?;
        self.conn.execute(
            "DELETE FROM readings WHERE at_ms < ?1",
            [at - 400 * 24 * HOUR],
        )?;
        Ok(())
    }

    /// Readings of a drive since a moment, oldest first.
    pub fn readings(&self, root: &str, since: i64) -> Result<Vec<Reading>> {
        let mut s = self.conn.prepare(
            "SELECT at_ms, free FROM readings WHERE root = ?1 AND at_ms >= ?2 ORDER BY at_ms",
        )?;
        s.query_map(params![root, since], |r| {
            Ok(Reading {
                at: r.get(0)?,
                free: r.get::<_, i64>(1)? as u64,
            })
        })?
        .collect()
    }

    /// Folders that were removed and not put back, one line per path.
    pub fn cleared_folders(&self) -> Result<Vec<Cleared>> {
        let mut s = self.conn.prepare(
            "SELECT original, COUNT(*), MAX(at_ms), SUM(bytes) FROM removals
             WHERE is_folder AND state IN ('recycled', 'deleted') GROUP BY original",
        )?;
        s.query_map([], |r| {
            Ok(Cleared {
                original: r.get(0)?,
                times: r.get(1)?,
                last: r.get(2)?,
                bytes: r.get::<_, i64>(3)? as u64,
            })
        })?
        .collect()
    }

    pub fn next_batch(&self) -> Result<i64> {
        self.conn.query_row(
            "SELECT COALESCE(MAX(batch), 0) + 1 FROM removals",
            [],
            |r| r.get(0),
        )
    }

    pub fn begin_removal(&self, r: &NewRemoval<'_>) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO removals (batch, at_ms, original, file_id, bytes, files, is_folder, method, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'started')",
            params![
                r.batch, r.at, r.original, r.file_id as i64, r.bytes as i64, r.files as i64, r.is_folder,
                if r.permanent { "permanent" } else { "bin" }
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn finish_removal(
        &self,
        id: i64,
        state: RemovalState,
        bin_path: Option<&str>,
        note: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE removals SET state = ?2, bin_path = COALESCE(?3, bin_path), note = ?4 WHERE id = ?1",
            params![id, state.as_str(), bin_path, note],
        )?;
        Ok(())
    }

    pub fn removals(&self, limit: u32) -> Result<Vec<Removal>> {
        let mut s = self.conn.prepare(
            "SELECT id, batch, at_ms, original, bin_path, file_id, bytes, files, is_folder, method, state, note
             FROM removals ORDER BY id DESC LIMIT ?1",
        )?;
        s.query_map([limit], |r| {
            Ok(Removal {
                id: r.get(0)?,
                batch: r.get(1)?,
                at: r.get(2)?,
                original: r.get(3)?,
                bin_path: r.get(4)?,
                file_id: r.get::<_, i64>(5)? as u64,
                bytes: r.get(6)?,
                files: r.get(7)?,
                is_folder: r.get(8)?,
                permanent: r.get::<_, String>(9)? == "permanent",
                state: RemovalState::parse(&r.get::<_, String>(10)?),
                note: r.get(11)?,
            })
        })?
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Db {
        Db::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn migrations_run_once_and_settings_persist() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.db");
        Db::open(&p).unwrap().set_setting("a", "1").unwrap();
        let again = Db::open(&p).unwrap();
        again.set_setting("a", "2").unwrap();
        assert_eq!(again.setting("a").unwrap().as_deref(), Some("2"));
        assert_eq!(again.setting("b").unwrap(), None);
    }

    #[test]
    fn old_snapshots_are_pruned_per_root() {
        let mut d = db();
        let f = [FolderSize {
            path: "a".into(),
            bytes: 5,
            files: 1,
        }];
        for i in 0..30 {
            d.save_snapshot("D:\\", i, 5, 1, Some(7), &f).unwrap();
        }
        d.save_snapshot("E:\\", 0, 5, 1, None, &f).unwrap();
        let all = d.snapshots().unwrap();
        assert_eq!(all.len(), 25);
        assert_eq!(d.snapshot_folders(all[0].id).unwrap().len(), 1);
        d.delete_snapshot(all[0].id).unwrap();
        assert!(d.snapshot_folders(all[0].id).unwrap().is_empty());
    }

    #[test]
    fn an_older_database_gains_the_new_columns() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.db");
        {
            let c = Connection::open(&p).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
            c.execute("INSERT INTO snapshots VALUES (1, 'D:\\', 5, 6, 7)", [])
                .unwrap();
        }
        let d = Db::open(&p).unwrap();
        let s = d.snapshots().unwrap();
        assert_eq!((s[0].bytes, s[0].free), (6, None));
        assert!(d.readings("D:\\", 0).unwrap().is_empty());
    }

    #[test]
    fn readings_are_spaced_and_old_ones_go() {
        let d = db();
        let h = 3_600_000;
        for (at, free) in [(0, 9), (h / 2, 8), (h, 7), (500 * 24 * h, 6)] {
            d.add_reading("C:\\", at, 100, free).unwrap();
        }
        let got = d.readings("C:\\", 0).unwrap();
        assert_eq!(got.iter().map(|r| r.free).collect::<Vec<_>>(), [6]);
        d.add_reading("C:\\", 500 * 24 * h + 1, 100, 5).unwrap();
        assert_eq!(d.readings("C:\\", 0).unwrap().len(), 1);
    }

    #[test]
    fn only_folders_that_stayed_away_count_as_cleared() {
        let d = db();
        let new = |at, folder| NewRemoval {
            batch: at,
            at,
            original: if folder { "D:\\a\\target" } else { "D:\\b.iso" },
            file_id: 1,
            bytes: 10,
            files: 1,
            is_folder: folder,
            permanent: false,
        };
        for (at, folder, state) in [
            (1, true, RemovalState::Recycled),
            (2, true, RemovalState::Deleted),
            (3, true, RemovalState::Restored),
            (4, true, RemovalState::Kept),
            (5, false, RemovalState::Recycled),
        ] {
            let id = d.begin_removal(&new(at, folder)).unwrap();
            d.finish_removal(id, state, None, None).unwrap();
        }
        let got = d.cleared_folders().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].times, got[0].last, got[0].bytes), (2, 2, 20));
    }

    #[test]
    fn the_log_shows_an_interrupted_removal() {
        let d = db();
        let new = NewRemoval {
            batch: 1,
            at: 1,
            original: "D:\\x",
            file_id: u64::MAX - 3,
            bytes: 9,
            files: 1,
            is_folder: false,
            permanent: false,
        };
        let a = d.begin_removal(&new).unwrap();
        d.begin_removal(&new).unwrap();
        d.finish_removal(
            a,
            RemovalState::Recycled,
            Some("D:\\$Recycle.Bin\\$R1"),
            None,
        )
        .unwrap();
        let log = d.removals(10).unwrap();
        assert_eq!(log[0].state, RemovalState::Started);
        assert_eq!(log[1].state, RemovalState::Recycled);
        assert_eq!(log[1].file_id, u64::MAX - 3);
    }
}
