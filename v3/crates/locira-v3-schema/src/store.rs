use crate::archetype::{Archetype, FunctionNode, MechanismEdge, MechanismEdgeRel};
use crate::library::{core_archetypes, core_edges, core_functions};
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Additive SQLite schema safe to run inside Locira v2's `memory.db` with zero collisions.
pub const V3_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS v3_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS v3_functions (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL,
    domain      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS v3_archetypes (
    id             TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    category       TEXT NOT NULL,
    primary_domain TEXT NOT NULL,
    bond_class     TEXT NOT NULL,
    summary        TEXT NOT NULL,
    tags_json      TEXT NOT NULL,
    payload_json   TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS v3_archetypes_fts USING fts5(
    id,
    name,
    category,
    summary,
    tags
);

CREATE TABLE IF NOT EXISTS v3_archetype_edges (
    from_id   TEXT NOT NULL,
    to_id     TEXT NOT NULL,
    rel       TEXT NOT NULL,
    weight    REAL NOT NULL DEFAULT 1.0,
    rationale TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (from_id, to_id, rel)
);
CREATE INDEX IF NOT EXISTS idx_v3_edges_from ON v3_archetype_edges(from_id, rel);
CREATE INDEX IF NOT EXISTS idx_v3_edges_to   ON v3_archetype_edges(to_id, rel);

CREATE TABLE IF NOT EXISTS v3_mental_models (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS v3_analogies (
    id             TEXT PRIMARY KEY,
    archetype_a    TEXT NOT NULL,
    archetype_b    TEXT NOT NULL,
    domain_a       TEXT NOT NULL,
    domain_b       TEXT NOT NULL,
    score          REAL NOT NULL,
    bond_class     TEXT NOT NULL,
    summary        TEXT NOT NULL,
    mappings_json  TEXT NOT NULL,
    discovered_at  TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_v3_analogies_pair ON v3_analogies(archetype_a, archetype_b);

CREATE TABLE IF NOT EXISTS v3_hypotheses (
    id                 TEXT PRIMARY KEY,
    title              TEXT NOT NULL,
    problem            TEXT NOT NULL,
    domain             TEXT NOT NULL,
    source_analogy     TEXT,
    graph_json         TEXT NOT NULL,
    novelty_score      REAL NOT NULL,
    simplicity_score   REAL NOT NULL,
    performance_score  REAL NOT NULL,
    combined_score     REAL NOT NULL,
    falsification_test TEXT NOT NULL,
    status             TEXT NOT NULL DEFAULT 'quarantined',
    created_at         TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_v3_hypotheses_status ON v3_hypotheses(status, combined_score DESC);
"#;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredHypothesis {
    pub id: String,
    pub title: String,
    pub problem: String,
    pub domain: String,
    pub source_analogy: Option<String>,
    pub graph_json: String,
    pub novelty_score: f64,
    pub simplicity_score: f64,
    pub performance_score: f64,
    pub combined_score: f64,
    pub falsification_test: String,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredAnalogy {
    pub id: String,
    pub archetype_a: String,
    pub archetype_b: String,
    pub domain_a: String,
    pub domain_b: String,
    pub score: f64,
    pub bond_class: String,
    pub summary: String,
    pub mappings: Vec<(String, String, String)>,
    pub discovered_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeStats {
    pub total: usize,
    pub by_category: Vec<(String, usize)>,
    pub by_domain: Vec<(String, usize)>,
    pub by_bond_class: Vec<(String, usize)>,
}

pub struct V3Store {
    conn: Connection,
}

impl V3Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path.as_ref())
            .with_context(|| format!("failed to open v3 sqlite db {:?}", path.as_ref()))?;
        let _ = conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;");
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("failed to open in-memory sqlite")?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(V3_SCHEMA_SQL)?;
        Ok(())
    }

    fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM v3_meta WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn count_functions(&self) -> Result<usize> {
        let c: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM v3_functions", [], |r| r.get(0))?;
        Ok(c as usize)
    }

    pub fn count_archetypes(&self) -> Result<usize> {
        let c: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM v3_archetypes", [], |r| r.get(0))?;
        Ok(c as usize)
    }

    pub fn count_analogies(&self) -> Result<usize> {
        let c: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM v3_analogies", [], |r| r.get(0))?;
        Ok(c as usize)
    }

    pub fn count_hypotheses(&self) -> Result<usize> {
        let c: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM v3_hypotheses", [], |r| r.get(0))?;
        Ok(c as usize)
    }

    pub fn archetype_stats(&self) -> Result<ArchetypeStats> {
        let total = self.count_archetypes()?;
        let group_count = |col: &str| -> Result<Vec<(String, usize)>> {
            let sql = format!(
                "SELECT {col}, COUNT(*) AS cnt FROM v3_archetypes GROUP BY {col} ORDER BY cnt DESC, {col} ASC"
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let rows = stmt.query_map([], |row| {
                let k: String = row.get(0)?;
                let c: i64 = row.get(1)?;
                Ok((k, c as usize))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
        };
        Ok(ArchetypeStats {
            total,
            by_category: group_count("category")?,
            by_domain: group_count("primary_domain")?,
            by_bond_class: group_count("bond_class")?,
        })
    }

    pub fn upsert_archetypes_batch(&self, items: &[Archetype]) -> Result<usize> {
        if items.is_empty() {
            return Ok(0);
        }
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> Result<usize> {
            let mut ins_arch = self.conn.prepare(
                "INSERT INTO v3_archetypes (id, name, category, primary_domain, bond_class, summary, tags_json, payload_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name,
                   category=excluded.category,
                   primary_domain=excluded.primary_domain,
                   bond_class=excluded.bond_class,
                   summary=excluded.summary,
                   tags_json=excluded.tags_json,
                   payload_json=excluded.payload_json,
                   updated_at=excluded.updated_at",
            )?;
            let mut del_fts = self
                .conn
                .prepare("DELETE FROM v3_archetypes_fts WHERE id = ?1")?;
            let mut ins_fts = self.conn.prepare(
                "INSERT INTO v3_archetypes_fts (id, name, category, summary, tags)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for a in items {
                let tags_json = serde_json::to_string(&a.tags)?;
                let payload_json = serde_json::to_string(a)?;
                ins_arch.execute(params![
                    a.id,
                    a.name,
                    a.category,
                    a.primary_domain.as_str(),
                    a.bond_class.as_str(),
                    a.summary,
                    tags_json,
                    payload_json,
                    now
                ])?;
                del_fts.execute(params![a.id])?;
                let tags_str = a.tags.join(" ");
                ins_fts.execute(params![a.id, a.name, a.category, a.summary, tags_str])?;
            }
            Ok(items.len())
        })();
        match res {
            Ok(n) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(n)
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(e)
            }
        }
    }

    pub fn load_pack_dir(&self, dir: &Path) -> Result<usize> {
        let items = crate::packs::load_external_packs_from_dir(dir)?;
        self.upsert_archetypes_batch(&items)
    }

    pub fn seed_core_library(&self) -> Result<(usize, usize, usize)> {
        let (nf, na, ne, _) = self.seed_core_library_with_status()?;
        Ok((nf, na, ne))
    }

    pub fn seed_core_library_with_status(&self) -> Result<(usize, usize, usize, bool)> {
        let fp = crate::packs::catalog_fingerprint();
        if self.get_meta("catalog_fingerprint")?.as_deref() == Some(fp.as_str()) {
            let na = self.count_archetypes()?;
            if na >= 2000 {
                return Ok((self.count_functions()?, na, self.count_edges()?, false));
            }
        }
        let funcs = core_functions();
        let archs = core_archetypes();
        let edges = core_edges();
        let now = chrono::Utc::now().to_rfc3339();

        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> Result<()> {
            {
                let mut ins_fn = self.conn.prepare(
                    "INSERT INTO v3_functions (id, name, description, domain)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, description=excluded.description, domain=excluded.domain",
                )?;
                for f in &funcs {
                    ins_fn.execute(params![f.id, f.name, f.description, f.domain.as_str()])?;
                }
            }
            {
                let mut ins_arch = self.conn.prepare(
                    "INSERT INTO v3_archetypes (id, name, category, primary_domain, bond_class, summary, tags_json, payload_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                     ON CONFLICT(id) DO UPDATE SET
                       name=excluded.name,
                       category=excluded.category,
                       primary_domain=excluded.primary_domain,
                       bond_class=excluded.bond_class,
                       summary=excluded.summary,
                       tags_json=excluded.tags_json,
                       payload_json=excluded.payload_json,
                       updated_at=excluded.updated_at",
                )?;
                let mut del_fts = self
                    .conn
                    .prepare("DELETE FROM v3_archetypes_fts WHERE id = ?1")?;
                let mut ins_fts = self.conn.prepare(
                    "INSERT INTO v3_archetypes_fts (id, name, category, summary, tags)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for a in &archs {
                    let tags_json = serde_json::to_string(&a.tags)?;
                    let payload_json = serde_json::to_string(a)?;
                    ins_arch.execute(params![
                        a.id,
                        a.name,
                        a.category,
                        a.primary_domain.as_str(),
                        a.bond_class.as_str(),
                        a.summary,
                        tags_json,
                        payload_json,
                        now
                    ])?;
                    del_fts.execute(params![a.id])?;
                    let tags_str = a.tags.join(" ");
                    ins_fts.execute(params![a.id, a.name, a.category, a.summary, tags_str])?;
                }
            }
            {
                let mut ins_edge = self.conn.prepare(
                    "INSERT INTO v3_archetype_edges (from_id, to_id, rel, weight, rationale)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(from_id, to_id, rel) DO UPDATE SET
                       weight=excluded.weight,
                       rationale=excluded.rationale",
                )?;
                for e in &edges {
                    ins_edge.execute(params![e.from_id, e.to_id, e.rel.as_str(), e.weight, e.rationale])?;
                }
            }
            self.conn.execute(
                "INSERT INTO v3_meta (key, value) VALUES ('catalog_fingerprint', ?1)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![fp],
            )?;
            Ok(())
        })();
        match res {
            Ok(()) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok((funcs.len(), archs.len(), edges.len(), true))
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(e)
            }
        }
    }

    pub fn upsert_function(&self, f: &FunctionNode) -> Result<()> {
        self.conn.execute(
            "INSERT INTO v3_functions (id, name, description, domain)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, description=excluded.description, domain=excluded.domain",
            params![f.id, f.name, f.description, f.domain.as_str()],
        )?;
        Ok(())
    }

    pub fn get_function(&self, id: &str) -> Result<Option<FunctionNode>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, description, domain FROM v3_functions WHERE id = ?1")?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            let domain_str: String = row.get(3)?;
            let domain = serde_json::from_str(&format!("\"{domain_str}\""))
                .unwrap_or(crate::bond_graph::PhysicalDomain::MechanicalRotation);
            Ok(Some(FunctionNode {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                domain,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_functions(&self) -> Result<Vec<FunctionNode>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, description, domain FROM v3_functions ORDER BY id")?;
        let rows = stmt.query_map([], |row| {
            let domain_str: String = row.get(3)?;
            let domain = serde_json::from_str(&format!("\"{domain_str}\""))
                .unwrap_or(crate::bond_graph::PhysicalDomain::MechanicalRotation);
            Ok(FunctionNode {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                domain,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
    }

    pub fn upsert_archetype(&self, a: &Archetype) -> Result<()> {
        let tags_json = serde_json::to_string(&a.tags)?;
        let payload_json = serde_json::to_string(a)?;
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO v3_archetypes (id, name, category, primary_domain, bond_class, summary, tags_json, payload_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name,
               category=excluded.category,
               primary_domain=excluded.primary_domain,
               bond_class=excluded.bond_class,
               summary=excluded.summary,
               tags_json=excluded.tags_json,
               payload_json=excluded.payload_json,
               updated_at=excluded.updated_at",
            params![
                a.id,
                a.name,
                a.category,
                a.primary_domain.as_str(),
                a.bond_class.as_str(),
                a.summary,
                tags_json,
                payload_json,
                now
            ],
        )?;
        // Rebuild FTS row cleanly (idempotent)
        self.conn
            .execute("DELETE FROM v3_archetypes_fts WHERE id = ?1", params![a.id])?;
        let tags_str = a.tags.join(" ");
        self.conn.execute(
            "INSERT INTO v3_archetypes_fts (id, name, category, summary, tags)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![a.id, a.name, a.category, a.summary, tags_str],
        )?;
        Ok(())
    }

    pub fn get_archetype(&self, id: &str) -> Result<Option<Archetype>> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM v3_archetypes WHERE id = ?1")?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            let payload: String = row.get(0)?;
            Ok(Some(serde_json::from_str(&payload)?))
        } else {
            Ok(None)
        }
    }

    pub fn list_archetypes(&self) -> Result<Vec<Archetype>> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM v3_archetypes ORDER BY category, id")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    pub fn search_archetypes(&self, query: &str, limit: usize) -> Result<Vec<Archetype>> {
        self.list_archetypes_filtered(Some(query), None, None, None, limit, 0)
    }

    pub fn list_archetypes_filtered(
        &self,
        query: Option<&str>,
        category: Option<&str>,
        domain: Option<&str>,
        bond_class: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Archetype>> {
        let terms: Vec<String> = query
            .unwrap_or("")
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '_' { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .filter(|t| {
                t.len() >= 2
                    && !matches!(
                        t.to_ascii_lowercase().as_str(),
                        "and" | "or" | "not" | "near"
                    )
            })
            .map(|t| format!("\"{t}\"*"))
            .collect();

        let mut conds: Vec<String> = Vec::new();
        let mut bind_vals: Vec<rusqlite::types::Value> = Vec::new();

        let use_fts = !terms.is_empty();
        if use_fts {
            conds.push("v3_archetypes_fts MATCH ?".into());
            bind_vals.push(rusqlite::types::Value::Text(terms.join(" OR ")));
        }
        if let Some(cat) = category.map(str::trim).filter(|s| !s.is_empty()) {
            conds.push("a.category = ?".into());
            bind_vals.push(rusqlite::types::Value::Text(cat.to_string()));
        }
        if let Some(dom) = domain.map(str::trim).filter(|s| !s.is_empty()) {
            conds.push("a.primary_domain = ?".into());
            bind_vals.push(rusqlite::types::Value::Text(dom.to_string()));
        }
        if let Some(bc) = bond_class.map(str::trim).filter(|s| !s.is_empty()) {
            conds.push("a.bond_class = ?".into());
            bind_vals.push(rusqlite::types::Value::Text(bc.to_string()));
        }

        let where_clause = if conds.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conds.join(" AND "))
        };
        let lim = limit.clamp(1, 5000) as i64;
        let off = offset as i64;
        bind_vals.push(rusqlite::types::Value::Integer(lim));
        bind_vals.push(rusqlite::types::Value::Integer(off));

        let sql = if use_fts {
            format!(
                "SELECT a.payload_json
                 FROM v3_archetypes_fts f
                 JOIN v3_archetypes a ON a.id = f.id
                 {where_clause}
                 ORDER BY bm25(v3_archetypes_fts), a.id
                 LIMIT ? OFFSET ?"
            )
        } else {
            format!(
                "SELECT a.payload_json
                 FROM v3_archetypes a
                 {where_clause}
                 ORDER BY a.category, a.id
                 LIMIT ? OFFSET ?"
            )
        };

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_vals), |row| {
            row.get::<_, String>(0)
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    pub fn save_analogies_batch(
        &self,
        analogies: &[StoredAnalogy],
        edges: &[MechanismEdge],
    ) -> Result<()> {
        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> Result<()> {
            {
                let mut ins_an = self.conn.prepare(
                    "INSERT INTO v3_analogies
                     (id, archetype_a, archetype_b, domain_a, domain_b, score, bond_class, summary, mappings_json, discovered_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(archetype_a, archetype_b) DO UPDATE SET
                       score=excluded.score,
                       summary=excluded.summary,
                       mappings_json=excluded.mappings_json,
                       discovered_at=excluded.discovered_at",
                )?;
                for a in analogies {
                    let mappings_json = serde_json::to_string(&a.mappings)?;
                    ins_an.execute(params![
                        a.id,
                        a.archetype_a,
                        a.archetype_b,
                        a.domain_a,
                        a.domain_b,
                        a.score,
                        a.bond_class,
                        a.summary,
                        mappings_json,
                        a.discovered_at
                    ])?;
                }
            }
            {
                let mut ins_edge = self.conn.prepare(
                    "INSERT INTO v3_archetype_edges (from_id, to_id, rel, weight, rationale)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(from_id, to_id, rel) DO UPDATE SET
                       weight=excluded.weight,
                       rationale=excluded.rationale",
                )?;
                for e in edges {
                    ins_edge.execute(params![e.from_id, e.to_id, e.rel.as_str(), e.weight, e.rationale])?;
                }
            }
            Ok(())
        })();
        match res {
            Ok(()) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(())
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(e)
            }
        }
    }

    pub fn add_edge(&self, e: &MechanismEdge) -> Result<()> {
        self.conn.execute(
            "INSERT INTO v3_archetype_edges (from_id, to_id, rel, weight, rationale)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(from_id, to_id, rel) DO UPDATE SET
               weight=excluded.weight,
               rationale=excluded.rationale",
            params![e.from_id, e.to_id, e.rel.as_str(), e.weight, e.rationale],
        )?;
        Ok(())
    }

    pub fn outgoing_edges(&self, from_id: &str) -> Result<Vec<MechanismEdge>> {
        let mut stmt = self.conn.prepare(
            "SELECT from_id, to_id, rel, weight, rationale
             FROM v3_archetype_edges WHERE from_id = ?1 ORDER BY weight DESC, to_id",
        )?;
        let rows = stmt.query_map(params![from_id], |row| {
            let rel_s: String = row.get(2)?;
            Ok(MechanismEdge {
                from_id: row.get(0)?,
                to_id: row.get(1)?,
                rel: MechanismEdgeRel::from_str(&rel_s).unwrap_or(MechanismEdgeRel::RequiresFunction),
                weight: row.get(3)?,
                rationale: row.get(4)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
    }

    pub fn incoming_edges(&self, to_id: &str) -> Result<Vec<MechanismEdge>> {
        let mut stmt = self.conn.prepare(
            "SELECT from_id, to_id, rel, weight, rationale
             FROM v3_archetype_edges WHERE to_id = ?1 ORDER BY weight DESC, from_id",
        )?;
        let rows = stmt.query_map(params![to_id], |row| {
            let rel_s: String = row.get(2)?;
            Ok(MechanismEdge {
                from_id: row.get(0)?,
                to_id: row.get(1)?,
                rel: MechanismEdgeRel::from_str(&rel_s).unwrap_or(MechanismEdgeRel::RequiresFunction),
                weight: row.get(3)?,
                rationale: row.get(4)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
    }

    pub fn count_edges(&self) -> Result<usize> {
        let c: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM v3_archetype_edges", [], |r| r.get(0))?;
        Ok(c as usize)
    }

    pub fn save_analogy(&self, a: &StoredAnalogy) -> Result<()> {
        let mappings_json = serde_json::to_string(&a.mappings)?;
        self.conn.execute(
            "INSERT INTO v3_analogies
             (id, archetype_a, archetype_b, domain_a, domain_b, score, bond_class, summary, mappings_json, discovered_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(archetype_a, archetype_b) DO UPDATE SET
               score=excluded.score,
               summary=excluded.summary,
               mappings_json=excluded.mappings_json,
               discovered_at=excluded.discovered_at",
            params![
                a.id,
                a.archetype_a,
                a.archetype_b,
                a.domain_a,
                a.domain_b,
                a.score,
                a.bond_class,
                a.summary,
                mappings_json,
                a.discovered_at
            ],
        )?;
        Ok(())
    }

    pub fn list_analogies(&self, archetype_filter: Option<&str>) -> Result<Vec<StoredAnalogy>> {
        let sql = if archetype_filter.is_some() {
            "SELECT id, archetype_a, archetype_b, domain_a, domain_b, score, bond_class, summary, mappings_json, discovered_at
             FROM v3_analogies
             WHERE archetype_a = ?1 OR archetype_b = ?1
             ORDER BY score DESC, archetype_a, archetype_b"
        } else {
            "SELECT id, archetype_a, archetype_b, domain_a, domain_b, score, bond_class, summary, mappings_json, discovered_at
             FROM v3_analogies
             ORDER BY score DESC, archetype_a, archetype_b"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<StoredAnalogy> {
            let mappings_json: String = row.get(8)?;
            let mappings: Vec<(String, String, String)> =
                serde_json::from_str(&mappings_json).unwrap_or_default();
            Ok(StoredAnalogy {
                id: row.get(0)?,
                archetype_a: row.get(1)?,
                archetype_b: row.get(2)?,
                domain_a: row.get(3)?,
                domain_b: row.get(4)?,
                score: row.get(5)?,
                bond_class: row.get(6)?,
                summary: row.get(7)?,
                mappings,
                discovered_at: row.get(9)?,
            })
        };
        let rows = if let Some(f) = archetype_filter {
            stmt.query_map(params![f], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map([], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(rows)
    }

    pub fn save_mental_model_json(&self, id: &str, name: &str, payload_json: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO v3_mental_models (id, name, payload_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, payload_json=excluded.payload_json, updated_at=excluded.updated_at",
            params![id, name, payload_json, now],
        )?;
        Ok(())
    }

    pub fn load_mental_model_json(&self, id: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM v3_mental_models WHERE id = ?1")?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn save_hypothesis(&self, h: &StoredHypothesis) -> Result<()> {
        self.conn.execute(
            "INSERT INTO v3_hypotheses
             (id, title, problem, domain, source_analogy, graph_json, novelty_score, simplicity_score, performance_score, combined_score, falsification_test, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
               title=excluded.title,
               combined_score=excluded.combined_score,
               falsification_test=excluded.falsification_test,
               graph_json=excluded.graph_json,
               status=excluded.status",
            params![
                h.id,
                h.title,
                h.problem,
                h.domain,
                h.source_analogy,
                h.graph_json,
                h.novelty_score,
                h.simplicity_score,
                h.performance_score,
                h.combined_score,
                h.falsification_test,
                h.status,
                h.created_at
            ],
        )?;
        Ok(())
    }

    pub fn list_hypotheses(&self, status_filter: Option<&str>) -> Result<Vec<StoredHypothesis>> {
        let sql = if status_filter.is_some() {
            "SELECT id, title, problem, domain, source_analogy, graph_json, novelty_score, simplicity_score, performance_score, combined_score, falsification_test, status, created_at
             FROM v3_hypotheses WHERE status = ?1 ORDER BY combined_score DESC, id"
        } else {
            "SELECT id, title, problem, domain, source_analogy, graph_json, novelty_score, simplicity_score, performance_score, combined_score, falsification_test, status, created_at
             FROM v3_hypotheses ORDER BY combined_score DESC, id"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<StoredHypothesis> {
            Ok(StoredHypothesis {
                id: row.get(0)?,
                title: row.get(1)?,
                problem: row.get(2)?,
                domain: row.get(3)?,
                source_analogy: row.get(4)?,
                graph_json: row.get(5)?,
                novelty_score: row.get(6)?,
                simplicity_score: row.get(7)?,
                performance_score: row.get(8)?,
                combined_score: row.get(9)?,
                falsification_test: row.get(10)?,
                status: row.get(11)?,
                created_at: row.get(12)?,
            })
        };
        let rows = if let Some(s) = status_filter {
            stmt.query_map(params![s], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map([], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(rows)
    }
}
