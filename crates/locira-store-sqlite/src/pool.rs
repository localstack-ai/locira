use crate::schema::SCHEMA_SQL;
use crate::slab::VectorSlab;
use anyhow::Result;
use parking_lot::{Mutex, RwLock};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Single-writer + N read-only connection pool implementing SPEC Section 2.3 PRAGMAs.
pub struct SqliteDb {
    pub path: PathBuf,
    writer: Mutex<Connection>,
    readers: Vec<Mutex<Connection>>,
    rr: AtomicUsize,
    text_slab: RwLock<Option<VectorSlab>>,
    visual_slab: RwLock<Option<VectorSlab>>,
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
            text_slab: RwLock::new(None),
            visual_slab: RwLock::new(None),
        })
    }

    pub fn invalidate_slabs(&self) {
        *self.text_slab.write() = None;
        *self.visual_slab.write() = None;
    }

    fn reader0_data_version(&self) -> i64 {
        let conn = self.readers[0].lock();
        conn.query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn slab_upsert_text(&self, item_id: i64, vec_i8: &[i8], is_private: bool, model_id: &str) {
        let dv = self.reader0_data_version();
        let mut guard = self.text_slab.write();
        if let Some(ref mut slab) = *guard {
            if (model_id.is_empty() || slab.model_id.is_empty() || slab.model_id == model_id)
                && slab.dims == vec_i8.len()
            {
                slab.upsert(item_id, vec_i8, is_private);
                slab.data_version = dv;
            } else {
                *guard = None;
            }
        }
    }

    pub fn slab_remove_text(&self, item_id: i64) {
        let dv = self.reader0_data_version();
        let mut guard = self.text_slab.write();
        if let Some(ref mut slab) = *guard {
            slab.remove(item_id);
            slab.data_version = dv;
        }
    }

    pub fn slab_upsert_visual(&self, item_id: i64, vec_i8: &[i8], is_private: bool, model_id: &str) {
        let dv = self.reader0_data_version();
        let mut guard = self.visual_slab.write();
        if let Some(ref mut slab) = *guard {
            if (model_id.is_empty() || slab.model_id.is_empty() || slab.model_id == model_id)
                && slab.dims == vec_i8.len()
            {
                slab.upsert(item_id, vec_i8, is_private);
                slab.data_version = dv;
            } else {
                *guard = None;
            }
        }
    }

    pub fn slab_remove_visual(&self, item_id: i64) {
        let dv = self.reader0_data_version();
        let mut guard = self.visual_slab.write();
        if let Some(ref mut slab) = *guard {
            slab.remove(item_id);
            slab.data_version = dv;
        }
    }

    pub fn search_text_slab(
        &self,
        query_i8: &[i8],
        limit: usize,
        include_private: bool,
        model_filter: Option<&str>,
    ) -> Result<Vec<(i64, f32)>> {
        self.search_slab_inner(&self.text_slab, "vec_text", query_i8, limit, include_private, model_filter)
    }

    pub fn search_visual_slab(
        &self,
        query_i8: &[i8],
        limit: usize,
        include_private: bool,
        model_filter: Option<&str>,
    ) -> Result<Vec<(i64, f32)>> {
        self.search_slab_inner(&self.visual_slab, "vec_visual", query_i8, limit, include_private, model_filter)
    }

    fn search_slab_inner(
        &self,
        slot: &RwLock<Option<VectorSlab>>,
        table: &str,
        query_i8: &[i8],
        limit: usize,
        include_private: bool,
        model_filter: Option<&str>,
    ) -> Result<Vec<(i64, f32)>> {
        let cur_dv = self.reader0_data_version();
        {
            let guard = slot.read();
            if let Some(ref slab) = *guard {
                let model_ok = match model_filter {
                    Some(mf) => slab.model_id == mf,
                    None => true,
                };
                if slab.data_version == cur_dv && model_ok {
                    return Ok(slab.search(query_i8, limit, include_private, 0.05));
                }
            }
        }

        let hydrated = {
            let conn = self.readers[0].lock();
            VectorSlab::hydrate(&conn, table, model_filter)?
        };
        let hits = hydrated.search(query_i8, limit, include_private, 0.05);
        *slot.write() = Some(hydrated);
        Ok(hits)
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

    /// Create a consistent single-file SQLite snapshot by truncating WAL and running `VACUUM INTO`.
    pub fn snapshot_to(&self, dest_path: &Path) -> Result<()> {
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if dest_path.exists() {
            let _ = std::fs::remove_file(dest_path);
        }
        let conn = self.writer.lock();
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        let dest_str = dest_path.to_string_lossy();
        match conn.execute("VACUUM INTO ?1", rusqlite::params![dest_str.as_ref()]) {
            Ok(_) => Ok(()),
            Err(first_err) => {
                // Some SQLite builds require a quoted string literal for VACUUM INTO.
                let escaped = dest_str.replace('\'', "''");
                conn.execute_batch(&format!("VACUUM INTO '{escaped}';"))
                    .map_err(|_| first_err)?;
                Ok(())
            }
        }
    }

    /// Atomically hot-swap the live SQLite database from a verified snapshot while holding all pool locks.
    pub fn replace_from_snapshot(
        &self,
        src_db_path: &Path,
        role: &str,
        project_uid: Option<&str>,
    ) -> Result<()> {
        {
            let check = Connection::open_with_flags(
                src_db_path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            let status: String =
                check.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            if !status.eq_ignore_ascii_case("ok") {
                anyhow::bail!("snapshot SQLite integrity_check failed: {status}");
            }
        }

        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp_path = self
            .path
            .with_extension(format!("db.restore.{}.tmp", std::process::id()));
        std::fs::copy(src_db_path, &tmp_path)?;

        let mut writer_guard = self.writer.lock();
        let mut reader_guards: Vec<_> = self.readers.iter().map(|r| r.lock()).collect();
        let _ = writer_guard.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");

        // Release OS file descriptors on the existing database file right before rename.
        *writer_guard = Connection::open_in_memory()?;
        for rg in &mut reader_guards {
            **rg = Connection::open_in_memory()?;
        }

        std::fs::rename(&tmp_path, &self.path)?;
        let wal_path = PathBuf::from(format!("{}-wal", self.path.display()));
        let shm_path = PathBuf::from(format!("{}-shm", self.path.display()));
        for sidecar in [&wal_path, &shm_path] {
            if let Err(e) = std::fs::remove_file(sidecar) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(e.into());
                }
            }
        }

        let new_writer = Connection::open(&self.path)?;
        apply_pragmas(&new_writer, false)?;
        new_writer.execute_batch(SCHEMA_SQL)?;
        ensure_v4_migrations(&new_writer)?;
        new_writer.execute(
            "INSERT OR IGNORE INTO meta(key, value) VALUES ('schema_version', '1'), ('role', ?1)",
            rusqlite::params![role],
        )?;
        if let Some(uid) = project_uid {
            new_writer.execute(
                "INSERT OR IGNORE INTO meta(key, value) VALUES ('project_uid', ?1)",
                rusqlite::params![uid],
            )?;
        }
        new_writer.pragma_update(None, "user_version", 1_i64)?;
        *writer_guard = new_writer;

        for rg in &mut reader_guards {
            let ro = Connection::open_with_flags(
                &self.path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            apply_pragmas(&ro, true)?;
            **rg = ro;
        }
        drop(reader_guards);
        drop(writer_guard);
        self.invalidate_slabs();

        Ok(())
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
    let mut l_stmt = conn.prepare("PRAGMA table_info(lessons)")?;
    let l_cols: Vec<String> = l_stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !l_cols.iter().any(|c| c == "partial_count") {
        conn.execute(
            "ALTER TABLE lessons ADD COLUMN partial_count INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !l_cols.iter().any(|c| c == "last_decay_at") {
        conn.execute(
            "ALTER TABLE lessons ADD COLUMN last_decay_at INTEGER",
            [],
        )?;
    }

    let mut e_stmt = conn.prepare("PRAGMA table_info(edges)")?;
    let e_cols: Vec<String> = e_stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !e_cols.iter().any(|c| c == "reason") {
        conn.execute(
            "ALTER TABLE edges ADD COLUMN reason TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !e_cols.iter().any(|c| c == "dream_run_id") {
        conn.execute(
            "ALTER TABLE edges ADD COLUMN dream_run_id INTEGER",
            [],
        )?;
    }

    let mut i_stmt = conn.prepare("PRAGMA table_info(items)")?;
    let i_cols: Vec<String> = i_stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !i_cols.iter().any(|c| c == "dream_run_id") {
        conn.execute(
            "ALTER TABLE items ADD COLUMN dream_run_id INTEGER",
            [],
        )?;
    }
    Ok(())
}
