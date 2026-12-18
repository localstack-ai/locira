use crate::schema::SCHEMA_SQL;
use crate::slab::VectorSlab;
use anyhow::Result;
use parking_lot::{Mutex, RwLock};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const CURRENT_SCHEMA_VERSION: i64 = 2;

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

        let mut writer = Connection::open(path)?;
        apply_pragmas(&writer, false)?;
        let pre_ver: i64 = writer
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap_or(0);
        if pre_ver > CURRENT_SCHEMA_VERSION {
            anyhow::bail!(
                "Database {} uses schema version v{pre_ver}, which is newer than supported v{CURRENT_SCHEMA_VERSION}; please upgrade Locira.",
                path.display()
            );
        }
        if pre_ver > 0 && pre_ver < CURRENT_SCHEMA_VERSION {
            let _ = create_pre_migration_snapshot(&writer, path, pre_ver);
        }
        writer.execute_batch(SCHEMA_SQL)?;
        run_migrations(&mut writer, pre_ver)?;
        writer.execute(
            "INSERT INTO meta(key, value) VALUES ('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![CURRENT_SCHEMA_VERSION.to_string()],
        )?;
        writer.execute(
            "INSERT OR IGNORE INTO meta(key, value) VALUES ('role', ?1)",
            rusqlite::params![role],
        )?;
        if let Some(uid) = project_uid {
            writer.execute(
                "INSERT OR IGNORE INTO meta(key, value) VALUES ('project_uid', ?1)",
                rusqlite::params![uid],
            )?;
        }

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

        let mut new_writer = Connection::open(&self.path)?;
        apply_pragmas(&new_writer, false)?;
        let snap_ver: i64 = new_writer
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap_or(0);
        if snap_ver > CURRENT_SCHEMA_VERSION {
            anyhow::bail!(
                "Restored snapshot schema v{snap_ver} is newer than supported v{CURRENT_SCHEMA_VERSION}"
            );
        }
        new_writer.execute_batch(SCHEMA_SQL)?;
        run_migrations(&mut new_writer, snap_ver)?;
        new_writer.execute(
            "INSERT INTO meta(key, value) VALUES ('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![CURRENT_SCHEMA_VERSION.to_string()],
        )?;
        new_writer.execute(
            "INSERT OR IGNORE INTO meta(key, value) VALUES ('role', ?1)",
            rusqlite::params![role],
        )?;
        if let Some(uid) = project_uid {
            new_writer.execute(
                "INSERT OR IGNORE INTO meta(key, value) VALUES ('project_uid', ?1)",
                rusqlite::params![uid],
            )?;
        }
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

fn create_pre_migration_snapshot(conn: &Connection, db_path: &Path, from_ver: i64) -> Result<()> {
    let Some(parent) = db_path.parent() else {
        return Ok(());
    };
    let backups_dir = parent.join("backups");
    std::fs::create_dir_all(&backups_dir)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = db_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("brain");
    let snap = backups_dir.join(format!("pre-migrate-{stem}-v{from_ver}-{ts}.db"));
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    let dest_str = snap.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{dest_str}';"))?;
    Ok(())
}

fn table_has_col(conn: &Connection, table: &str, col: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(cols.iter().any(|c| c == col))
}

fn run_migrations(conn: &mut Connection, from_ver: i64) -> Result<()> {
    if from_ver < 1 {
        let tx = conn.transaction()?;
        if !table_has_col(&tx, "sim_problems", "failure_class")? {
            tx.execute(
                "ALTER TABLE sim_problems ADD COLUMN failure_class TEXT NOT NULL DEFAULT 'unknown'",
                [],
            )?;
        }
        if !table_has_col(&tx, "sim_problems", "capability_tier")? {
            tx.execute(
                "ALTER TABLE sim_problems ADD COLUMN capability_tier TEXT",
                [],
            )?;
        }
        if !table_has_col(&tx, "lessons", "partial_count")? {
            tx.execute(
                "ALTER TABLE lessons ADD COLUMN partial_count INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !table_has_col(&tx, "lessons", "last_decay_at")? {
            tx.execute(
                "ALTER TABLE lessons ADD COLUMN last_decay_at INTEGER",
                [],
            )?;
        }
        if !table_has_col(&tx, "edges", "reason")? {
            tx.execute(
                "ALTER TABLE edges ADD COLUMN reason TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }
        if !table_has_col(&tx, "edges", "dream_run_id")? {
            tx.execute("ALTER TABLE edges ADD COLUMN dream_run_id INTEGER", [])?;
        }
        if !table_has_col(&tx, "items", "dream_run_id")? {
            tx.execute("ALTER TABLE items ADD COLUMN dream_run_id INTEGER", [])?;
        }
        tx.pragma_update(None, "user_version", 1_i64)?;
        tx.commit()?;
    }

    if from_ver < 2 {
        let tx = conn.transaction()?;
        if !table_has_col(&tx, "vec_text", "model_id")? {
            tx.execute(
                "ALTER TABLE vec_text ADD COLUMN model_id TEXT NOT NULL DEFAULT 'legacy-384'",
                [],
            )?;
        }
        if !table_has_col(&tx, "vec_text", "dims")? {
            tx.execute(
                "ALTER TABLE vec_text ADD COLUMN dims INTEGER NOT NULL DEFAULT 384",
                [],
            )?;
        }
        if !table_has_col(&tx, "vec_visual", "model_id")? {
            tx.execute(
                "ALTER TABLE vec_visual ADD COLUMN model_id TEXT NOT NULL DEFAULT 'color-layout-512-v1'",
                [],
            )?;
        }
        if !table_has_col(&tx, "vec_visual", "dims")? {
            tx.execute(
                "ALTER TABLE vec_visual ADD COLUMN dims INTEGER NOT NULL DEFAULT 512",
                [],
            )?;
        }
        tx.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_vec_text_model ON vec_text(model_id);
             CREATE INDEX IF NOT EXISTS idx_vec_visual_model ON vec_visual(model_id);",
        )?;
        tx.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)?;
        tx.commit()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_upgrade_v1_with_snapshot_and_reject_newer_schema() {
        let root = std::env::temp_dir().join(format!("locira_mig_{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&root).unwrap();
        let db_path = root.join("memory.db");

        // Create a v1-era database without vec_text.model_id
        {
            let c = Connection::open(&db_path).unwrap();
            c.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE items (id INTEGER PRIMARY KEY AUTOINCREMENT, uid TEXT NOT NULL UNIQUE, kind TEXT NOT NULL, modality TEXT NOT NULL, origin TEXT NOT NULL, title TEXT NOT NULL, content TEXT, summary_l0 TEXT, summary_l1 TEXT, content_hash TEXT NOT NULL, topic_id INTEGER, brain_region TEXT NOT NULL, project_uid TEXT, agent_id TEXT, branch TEXT, tier TEXT NOT NULL, compression TEXT NOT NULL, pinned INTEGER NOT NULL, ephemeral INTEGER NOT NULL, event_time INTEGER, expires_at INTEGER, sensitivity TEXT NOT NULL, freshness TEXT NOT NULL, superseded_by INTEGER, valid_from INTEGER NOT NULL, valid_until INTEGER, trust_score REAL NOT NULL, quarantined INTEGER NOT NULL, access_count INTEGER NOT NULL, salience_score REAL NOT NULL, decay_score REAL NOT NULL, deleted_at INTEGER, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, last_accessed INTEGER NOT NULL, metadata_json TEXT NOT NULL);
                 CREATE TABLE sim_problems (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL UNIQUE, root_cause TEXT NOT NULL, normalized_cause TEXT NOT NULL, status TEXT NOT NULL, opened_session TEXT, opened_project TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE lessons (item_id INTEGER PRIMARY KEY, scope TEXT NOT NULL, stage TEXT NOT NULL, trigger_pattern TEXT NOT NULL, procedure_text TEXT NOT NULL, anti_pattern TEXT, verification_check TEXT, success_count INTEGER NOT NULL, failure_count INTEGER NOT NULL, distinct_sessions INTEGER NOT NULL, distinct_projects INTEGER NOT NULL, graduated_at INTEGER, last_verified_at INTEGER);
                 CREATE TABLE edges (id INTEGER PRIMARY KEY AUTOINCREMENT, src_id INTEGER NOT NULL, dst_id INTEGER NOT NULL, rel TEXT NOT NULL, weight REAL NOT NULL, origin TEXT NOT NULL, created_at INTEGER NOT NULL, valid_until INTEGER);
                 CREATE TABLE vec_text (item_id INTEGER PRIMARY KEY, embedding BLOB NOT NULL);
                 CREATE TABLE vec_visual (item_id INTEGER PRIMARY KEY, embedding BLOB NOT NULL);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        let db = SqliteDb::open(&db_path, "project", None).unwrap();
        db.read(|conn| {
            let ver: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
            assert_eq!(ver, CURRENT_SCHEMA_VERSION);
            assert!(table_has_col(conn, "vec_text", "model_id")?);
            assert!(table_has_col(conn, "vec_text", "dims")?);
            assert!(table_has_col(conn, "vec_visual", "model_id")?);
            Ok(())
        })
        .unwrap();

        // Pre-migration snapshot created
        let snaps: Vec<_> = std::fs::read_dir(root.join("backups"))
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(!snaps.is_empty());

        // Bump user_version to 99 and confirm newer-schema rejection
        db.write(|conn| {
            conn.pragma_update(None, "user_version", 99_i64)?;
            Ok(())
        })
        .unwrap();
        drop(db);

        let err = SqliteDb::open(&db_path, "project", None)
            .err()
            .expect("expected newer schema rejection");
        assert!(err.to_string().contains("newer than supported"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
