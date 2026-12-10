use crate::schema::SCHEMA_SQL;
use anyhow::Result;
use parking_lot::Mutex;
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Single-writer + N read-only connection pool implementing SPEC Section 2.3 PRAGMAs.
pub struct SqliteDb {
    pub path: PathBuf,
    writer: Mutex<Connection>,
    readers: Vec<Mutex<Connection>>,
    rr: AtomicUsize,
}

impl SqliteDb {
    pub fn open(path: &Path, role: &str, project_uid: Option<&str>) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let writer = Connection::open(path)?;
        apply_pragmas(&writer, false)?;
        writer.execute_batch(SCHEMA_SQL)?;
        ensure_v4_migrations(&writer)?;
        writer.execute(
            "INSERT OR IGNORE INTO meta(key, value) VALUES ('schema_version', '1'), ('role', ?1)",
            rusqlite::params![role],
        )?;
        if let Some(uid) = project_uid {
            writer.execute(
                "INSERT OR IGNORE INTO meta(key, value) VALUES ('project_uid', ?1)",
                rusqlite::params![uid],
            )?;
        }
        writer.pragma_update(None, "user_version", 1_i64)?;

        let pool_size = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 8))
            .unwrap_or(4);

        let mut readers = Vec::with_capacity(pool_size);
        for _ in 0..pool_size {
            let ro = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            apply_pragmas(&ro, true)?;
            readers.push(Mutex::new(ro));
        }

        Ok(Self {
            path: path.to_path_buf(),
            writer: Mutex::new(writer),
            readers,
            rr: AtomicUsize::new(0),
        })
    }

    pub fn read<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&Connection) -> Result<R>,
    {
        let idx = self.rr.fetch_add(1, Ordering::Relaxed) % self.readers.len();
        let conn = self.readers[idx].lock();
        f(&conn)
    }

    pub fn write<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Connection) -> Result<R>,
    {
        let mut conn = self.writer.lock();
        f(&mut conn)
    }
}

fn apply_pragmas(conn: &Connection, read_only: bool) -> Result<()> {
    if !read_only {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
    }
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.pragma_update(None, "mmap_size", 268_435_456_i64)?;
    conn.pragma_update(None, "cache_size", -32_000_i64)?;
    conn.pragma_update(None, "busy_timeout", 3_000_i64)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(())
}

fn ensure_v4_migrations(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(sim_problems)")?;
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !cols.iter().any(|c| c == "failure_class") {
        conn.execute(
            "ALTER TABLE sim_problems ADD COLUMN failure_class TEXT NOT NULL DEFAULT 'unknown'",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "capability_tier") {
        conn.execute(
            "ALTER TABLE sim_problems ADD COLUMN capability_tier TEXT",
            [],
        )?;
    }
    Ok(())
}
