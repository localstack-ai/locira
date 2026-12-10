use crate::jsonl::{
    append_record_atomic, file_sha256, read_records_dedup, str_sha256, write_records_atomic,
    JsonlLesson, JsonlRecord,
};
use crate::pack::{PackImportResult};
use crate::pool::SqliteDb;
use anyhow::{Context, Result};
use async_trait::async_trait;
use chrono::Utc;
use locira_core::config::LociraConfig;
use locira_core::mastery::{compute_salience, evaluate_mastery_stage, update_trust};
use locira_core::region::{assign_brain_region, classify_content_kind_and_region};
use locira_core::scrubber::scrub_secrets;
use locira_core::sleep_llm::{consolidate_batch, SleepItemInput};
use locira_core::traits::StorageBackend;
use locira_core::types::{
    BrainRegion, CandidateHit, CompressionLevel, EdgeRel, EvidenceRequest, FileAnchor, Freshness,
    GraphHit, HydratedItem, InternId, ItemKind, LessonRecord, LessonScope, LessonStage,
    MasteryTransition, MediaAsset, Modality, Origin, Outcome, ProjectEntry, QuantizedVec384,
    QuantizedVec512, RecordLessonRequest, RememberRequest, Sensitivity, SleepReport, StoreKind,
    StoreTarget,
};
use locira_core::vector::{
    bytes_to_i8_vec, cosine_i8, hamming_similarity_bits, i8_slice_to_bytes, quantize_i8_to_bits,
};
use parking_lot::RwLock;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerTopicDto {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub agent_id: String,
    pub children: Vec<ViewerTopicDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerRegionDto {
    pub region: String,
    pub count: usize,
    pub avg_trust: f64,
    pub candidate_count: usize,
    pub quarantined_count: usize,
    pub active_alerts: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerMediaDto {
    pub id: i64,
    pub kind: String,
    pub mime: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerItemDto {
    pub id: i64,
    pub uid: String,
    pub kind: String,
    pub brain_region: String,
    pub title: String,
    pub snippet: Option<String>,
    pub text: Option<String>,
    pub topic_id: Option<i64>,
    pub path: Option<String>,
    pub topic_path: Option<String>,
    pub agent_id: String,
    pub ts: i64,
    pub last_accessed: i64,
    pub tier: String,
    pub compression: String,
    pub pinned: i64,
    pub ephemeral: i64,
    pub event_time: Option<i64>,
    pub expires_at: Option<i64>,
    pub decay: f64,
    pub trust_score: f64,
    pub lesson_stage: Option<String>,
    pub success_count: Option<i64>,
    pub failure_count: Option<i64>,
    pub sensitivity: String,
    pub media: Option<ViewerMediaDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerEdgeDto {
    pub src: i64,
    pub dst: i64,
    pub strength: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerStatsDto {
    pub items: usize,
    pub chunks: usize,
    pub links: usize,
    pub topics: usize,
    pub by_tier: HashMap<String, usize>,
    pub by_region: HashMap<String, usize>,
}

pub struct DualBrainStore {
    pub locira_home: PathBuf,
    pub permanent_dir: PathBuf,
    pub permanent_db: Arc<SqliteDb>,
    pub project_dir: Option<PathBuf>,
    pub project_db: Option<Arc<SqliteDb>>,
    pub project_uid: Option<String>,
    pub config: RwLock<LociraConfig>,
    cross_dbs: RwLock<Vec<(String, Arc<SqliteDb>)>>,
}

impl DualBrainStore {
    /// Resolve `~/.locira` (or `LOCIRA_HOME` override for isolated testing).
    pub fn default_locira_home() -> PathBuf {
        if let Ok(custom) = std::env::var("LOCIRA_HOME") {
            return PathBuf::from(custom);
        }
        let base = std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        base.join(".locira")
    }

    pub fn open(locira_home: &Path, project_root: Option<&Path>) -> Result<Self> {
        let perm_dir = locira_home.join("permanent");
        std::fs::create_dir_all(perm_dir.join("thumbs"))?;
        std::fs::create_dir_all(perm_dir.join("assets"))?;
        let perm_db = Arc::new(SqliteDb::open(
            &perm_dir.join("brain.db"),
            "permanent",
            None,
        )?);

        let global_cfg = LociraConfig::load_or_default(&locira_home.join("config.toml"))?;
        let mut cfg = global_cfg.clone();
        let mut proj_dir_opt = None;
        let mut proj_db_opt = None;
        let mut proj_uid_opt = None;

        if let Some(root) = project_root {
            let dot = root.join(".locira");
            if dot.exists() {
                let p_cfg = LociraConfig::load_or_default(&dot.join("config.toml"))?;
                let uid = if p_cfg.project.uid.is_empty() {
                    Uuid::now_v7().to_string()
                } else {
                    p_cfg.project.uid.clone()
                };
                cfg = p_cfg;
                cfg.project.uid = uid.clone();
                if cfg.sleep.provider == "cpu_default"
                    && cfg.sleep.model == "cpu_default"
                    && global_cfg.sleep.is_llm_enabled()
                {
                    cfg.sleep = global_cfg.sleep.clone();
                }

                let p_db = Arc::new(SqliteDb::open(
                    &dot.join("memory.db"),
                    "project",
                    Some(&uid),
                )?);
                proj_dir_opt = Some(dot);
                proj_db_opt = Some(p_db);
                proj_uid_opt = Some(uid);
            }
        }

        let store = Self {
            locira_home: locira_home.to_path_buf(),
            permanent_dir: perm_dir,
            permanent_db: perm_db,
            project_dir: proj_dir_opt,
            project_db: proj_db_opt,
            project_uid: proj_uid_opt,
            config: RwLock::new(cfg),
            cross_dbs: RwLock::new(Vec::new()),
        };

        // Ensure JSONL changes from git pull / external edits are synced cleanly
        let _ = store.sync_from_jsonl_if_needed(StoreTarget::Permanent);
        if store.project_db.is_some() {
            let _ = store.sync_from_jsonl_if_needed(StoreTarget::Project);
        }

        Ok(store)
    }

    pub fn init_project(
        locira_home: &Path,
        project_root: &Path,
        name: &str,
        summary: Option<&str>,
    ) -> Result<Self> {
        let dot = project_root.join(".locira");
        std::fs::create_dir_all(dot.join("thumbs"))?;
        std::fs::create_dir_all(dot.join("assets"))?;

        let gitignore_path = dot.join(".gitignore");
        if !gitignore_path.exists() {
            std::fs::write(
                &gitignore_path,
                "memory.db\nmemory.db-wal\nmemory.db-shm\nthumbs/\n*.lock\n*.tmp\n",
            )?;
        }

        let cfg_path = dot.join("config.toml");
        let mut cfg = LociraConfig::load_or_default(&cfg_path)?;
        if cfg.project.uid.is_empty() {
            cfg.project.uid = Uuid::now_v7().to_string();
        }
        cfg.project.name = name.to_string();
        cfg.save_atomic(&cfg_path)?;

        let mem_jsonl = dot.join("memories.jsonl");
        if !mem_jsonl.exists() {
            std::fs::write(&mem_jsonl, "")?;
        }

        let store = Self::open(locira_home, Some(project_root))?;
        let now = Utc::now().timestamp();
        let entry = ProjectEntry {
            uid: cfg.project.uid.clone(),
            name: name.to_string(),
            root_path: project_root
                .canonicalize()
                .unwrap_or_else(|_| project_root.to_path_buf())
                .display()
                .to_string(),
            summary: summary.map(|s| s.to_string()),
            tags: vec![],
            created_at: now,
            last_active: now,
        };
        store.register_project(&entry)?;
        Ok(store)
    }

    fn db_for(&self, store: StoreKind) -> Option<Arc<SqliteDb>> {
        match store {
            StoreKind::Permanent => Some(self.permanent_db.clone()),
            StoreKind::Project => self.project_db.clone(),
            StoreKind::CrossProject(slot) => {
                let guard = self.cross_dbs.read();
                guard.get(slot as usize).map(|(_, db)| db.clone())
            }
        }
    }

    fn target_db(&self, target: StoreTarget) -> Result<Arc<SqliteDb>> {
        match target {
            StoreTarget::Permanent => Ok(self.permanent_db.clone()),
            StoreTarget::Project => self
                .project_db
                .clone()
                .context("No active .locira/ project found in current directory"),
        }
    }

    fn jsonl_path(&self, target: StoreTarget) -> Result<PathBuf> {
        match target {
            StoreTarget::Permanent => Ok(self.permanent_dir.join("permanent.jsonl")),
            StoreTarget::Project => self
                .project_dir
                .as_ref()
                .map(|d| d.join("memories.jsonl"))
                .context("No active .locira/ project"),
        }
    }

    pub fn register_project(&self, project: &ProjectEntry) -> Result<()> {
        let tags_json = serde_json::to_string(&project.tags)?;
        self.permanent_db.write(|conn| {
            conn.execute(
                "INSERT INTO projects(uid, name, root_path, summary, tags_json, created_at, last_active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(root_path) DO UPDATE SET
                    name = excluded.name,
                    summary = COALESCE(excluded.summary, projects.summary),
                    tags_json = excluded.tags_json,
                    last_active = excluded.last_active",
                params![
                    project.uid,
                    project.name,
                    project.root_path,
                    project.summary,
                    tags_json,
                    project.created_at,
                    project.last_active,
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectEntry>> {
        self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT uid, name, root_path, summary, tags_json, created_at, last_active
                 FROM projects ORDER BY last_active DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                let tags_raw: String = row.get(4)?;
                let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
                Ok(ProjectEntry {
                    uid: row.get(0)?,
                    name: row.get(1)?,
                    root_path: row.get(2)?,
                    summary: row.get(3)?,
                    tags,
                    created_at: row.get(5)?,
                    last_active: row.get(6)?,
                })
            })?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })
    }

    pub fn remember(
        &self,
        req: &RememberRequest,
        vec_text: Option<&QuantizedVec384>,
        vec_visual: Option<&QuantizedVec512>,
    ) -> Result<(StoreTarget, i64, String, BrainRegion)> {
        let target = if req.permanent || self.project_db.is_none() {
            StoreTarget::Permanent
        } else {
            StoreTarget::Project
        };
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        let uid = Uuid::now_v7().to_string();

        let clean_title = scrub_secrets(&req.title);
        let clean_content = scrub_secrets(&req.content);
        let l0 = make_summary_l0(&clean_title, &clean_content);
        let l1 = make_summary_l1(&clean_content);
        let content_hash = str_sha256(&format!("{clean_title}\n{clean_content}"));

        let region = assign_brain_region(
            req.kind,
            req.modality,
            target,
            None,
            false,
            1.0,
            req.ephemeral,
            req.pinned,
            req.region_override,
        );

        let project_uid = req
            .project_uid
            .clone()
            .or_else(|| self.project_uid.clone());
        let agent_id = req
            .agent_id
            .clone()
            .unwrap_or_else(|| "shared".to_string());
        let tier = if req.pinned { "core" } else { "active" };
        let meta = req
            .metadata_json
            .clone()
            .unwrap_or_else(|| "{}".to_string());

        let item_id = db.write(|conn| {
            let tx = conn.transaction()?;
            let topic_id = if let Some(ref tp) = req.topic_path {
                Some(ensure_topic_tx(&tx, tp, &agent_id, now)?)
            } else {
                None
            };

            tx.execute(
                "INSERT INTO items(
                    uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                    content_hash, topic_id, brain_region, project_uid, agent_id, branch,
                    tier, compression, pinned, ephemeral, event_time, expires_at,
                    sensitivity, freshness, valid_from, trust_score, quarantined,
                    access_count, salience_score, decay_score, created_at, updated_at, last_accessed, metadata_json
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11, ?12, ?13, ?14,
                    ?15, 'L2', ?16, ?17, ?18, ?19,
                    ?20, 'fresh', ?21, 1.0, 0,
                    0, ?22, 0.0, ?23, ?24, ?25, ?26
                 )",
                params![
                    uid,
                    req.kind.as_str(),
                    req.modality.as_str(),
                    req.origin.as_str(),
                    clean_title,
                    clean_content,
                    l0,
                    l1,
                    content_hash,
                    topic_id,
                    region.as_str(),
                    project_uid,
                    agent_id,
                    req.branch,
                    tier,
                    req.pinned as i64,
                    req.ephemeral as i64,
                    req.event_time,
                    req.expires_at,
                    req.sensitivity.as_str(),
                    now,
                    if req.pinned { 0.85 } else { 0.5 },
                    now,
                    now,
                    now,
                    meta
                ],
            )?;
            let id = tx.last_insert_rowid();

            tx.execute(
                "INSERT INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text)
                 VALUES (?1, ?2, ?3, ?4, '', '')",
                params![id, clean_title, clean_content, l1],
            )?;

            if let Some(vt) = vec_text {
                let b_i8 = i8_slice_to_bytes(&vt.0);
                let b_bin = quantize_i8_to_bits(&vt.0);
                tx.execute(
                    "INSERT OR REPLACE INTO vec_text(item_id, embedding) VALUES (?1, ?2)",
                    params![id, b_i8],
                )?;
                tx.execute(
                    "INSERT OR REPLACE INTO vec_text_bin(item_id, embedding) VALUES (?1, ?2)",
                    params![id, b_bin],
                )?;
            }

            if let Some(vv) = vec_visual {
                let b_vis = i8_slice_to_bytes(&vv.0);
                tx.execute(
                    "INSERT OR REPLACE INTO vec_visual(item_id, embedding) VALUES (?1, ?2)",
                    params![id, b_vis],
                )?;
            }

            for anchor_path in &req.file_anchors {
                let sha = file_sha256(Path::new(anchor_path)).unwrap_or_else(|_| "missing".into());
                let status = if sha == "missing" { "missing" } else { "fresh" };
                tx.execute(
                    "INSERT INTO file_anchors(item_id, file_path, sha256, last_checked_at, status)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, anchor_path, sha, now, status],
                )?;
            }

            tx.commit()?;
            Ok(id)
        })?;

        let rec = JsonlRecord {
            uid: uid.clone(),
            kind: req.kind.as_str().to_string(),
            modality: req.modality.as_str().to_string(),
            origin: req.origin.as_str().to_string(),
            title: clean_title,
            content: clean_content,
            summary_l0: l0,
            summary_l1: l1,
            content_hash,
            topic_path: req.topic_path.clone(),
            brain_region: region.as_str().to_string(),
            project_uid,
            agent_id,
            branch: req.branch.clone(),
            pinned: req.pinned,
            ephemeral: req.ephemeral,
            event_time: req.event_time,
            expires_at: req.expires_at,
            sensitivity: req.sensitivity.as_str().to_string(),
            freshness: "fresh".into(),
            valid_from: now,
            valid_until: None,
            trust_score: 1.0,
            quarantined: false,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            lesson: None,
            anchors: req.file_anchors.clone(),
        };
        let _ = append_record_atomic(&self.jsonl_path(target)?, &rec);

        Ok((target, item_id, uid, region))
    }

    /// Idempotently import an item by deterministic `uid` (e.g., `"ferro:101"`),
    /// preserving original timestamps, decay, trust, tier, lesson stage, and region.
    /// Returns `(target, item_id, was_inserted, brain_region)`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_imported_item(
        &self,
        uid: &str,
        req: &RememberRequest,
        created_at: i64,
        last_accessed: i64,
        tier: &str,
        decay_score: f64,
        trust_score: f64,
        quarantined: bool,
        lesson_stage: Option<LessonStage>,
        vec_text: Option<&QuantizedVec384>,
        vec_visual: Option<&QuantizedVec512>,
    ) -> Result<(StoreTarget, i64, bool, BrainRegion)> {
        let target = if req.permanent || self.project_db.is_none() {
            StoreTarget::Permanent
        } else {
            StoreTarget::Project
        };
        let db = self.target_db(target)?;

        if let Some((existing_id, existing_reg)) = db.read(|conn| {
            conn.query_row(
                "SELECT id, brain_region FROM items WHERE uid = ?1 AND deleted_at IS NULL",
                params![uid],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(Into::into)
        })? {
            let reg = BrainRegion::from_str(&existing_reg).unwrap_or(BrainRegion::Hippocampus);
            return Ok((target, existing_id, false, reg));
        }

        let now = Utc::now().timestamp();
        let clean_title = scrub_secrets(&req.title);
        let clean_content = scrub_secrets(&req.content);
        let l0 = make_summary_l0(&clean_title, &clean_content);
        let l1 = make_summary_l1(&clean_content);
        let content_hash = str_sha256(&format!("{clean_title}\n{clean_content}"));

        let region = assign_brain_region(
            req.kind,
            req.modality,
            target,
            lesson_stage,
            quarantined,
            trust_score,
            req.ephemeral,
            req.pinned,
            req.region_override,
        );

        let project_uid = req
            .project_uid
            .clone()
            .or_else(|| self.project_uid.clone());
        let agent_id = req
            .agent_id
            .clone()
            .unwrap_or_else(|| "ferro".to_string());
        let meta = req
            .metadata_json
            .clone()
            .unwrap_or_else(|| "{}".to_string());
        let ts_created = if created_at > 0 { created_at } else { now };
        let ts_access = if last_accessed > 0 { last_accessed } else { ts_created };

        let item_id = db.write(|conn| {
            let tx = conn.transaction()?;
            let topic_id = if let Some(ref tp) = req.topic_path {
                Some(ensure_topic_tx(&tx, tp, &agent_id, ts_created)?)
            } else {
                None
            };

            tx.execute(
                "INSERT INTO items(
                    uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                    content_hash, topic_id, brain_region, project_uid, agent_id, branch,
                    tier, compression, pinned, ephemeral, event_time, expires_at,
                    sensitivity, freshness, valid_from, trust_score, quarantined,
                    access_count, salience_score, decay_score, created_at, updated_at, last_accessed, metadata_json
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11, ?12, ?13, ?14,
                    ?15, 'L2', ?16, ?17, ?18, ?19,
                    ?20, 'fresh', ?21, ?22, ?23,
                    0, ?24, ?25, ?26, ?27, ?28, ?29
                 )",
                params![
                    uid,
                    req.kind.as_str(),
                    req.modality.as_str(),
                    req.origin.as_str(),
                    clean_title,
                    clean_content,
                    l0,
                    l1,
                    content_hash,
                    topic_id,
                    region.as_str(),
                    project_uid,
                    agent_id,
                    req.branch,
                    tier,
                    req.pinned as i64,
                    req.ephemeral as i64,
                    req.event_time,
                    req.expires_at,
                    req.sensitivity.as_str(),
                    ts_created,
                    trust_score,
                    quarantined as i64,
                    if req.pinned { 0.85 } else { 0.5 },
                    decay_score.clamp(0.0, 1.0),
                    ts_created,
                    now,
                    ts_access,
                    meta
                ],
            )?;
            let id = tx.last_insert_rowid();

            if let Some(stage) = lesson_stage {
                let succ = if stage == LessonStage::Graduated { 3 } else { 1 };
                let sess = if stage == LessonStage::Graduated { 2 } else { 1 };
                let scope = if target == StoreTarget::Permanent {
                    "universal"
                } else {
                    "project"
                };
                tx.execute(
                    "INSERT INTO lessons(
                        item_id, scope, stage, trigger_pattern, procedure_text,
                        success_count, failure_count, distinct_sessions, distinct_projects, graduated_at, last_verified_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, 1, ?8, ?8)",
                    params![
                        id,
                        scope,
                        stage.as_str(),
                        clean_title,
                        clean_content,
                        succ,
                        sess,
                        if stage == LessonStage::Graduated { Some(now) } else { None },
                    ],
                )?;
            }

            tx.execute(
                "INSERT INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text)
                 VALUES (?1, ?2, ?3, ?4, '', '')",
                params![id, clean_title, clean_content, l1],
            )?;

            if let Some(vt) = vec_text {
                tx.execute(
                    "INSERT OR REPLACE INTO vec_text(item_id, embedding) VALUES (?1, ?2)",
                    params![id, i8_slice_to_bytes(&vt.0)],
                )?;
                tx.execute(
                    "INSERT OR REPLACE INTO vec_text_bin(item_id, embedding) VALUES (?1, ?2)",
                    params![id, quantize_i8_to_bits(&vt.0)],
                )?;
            }

            if let Some(vv) = vec_visual {
                tx.execute(
                    "INSERT OR REPLACE INTO vec_visual(item_id, embedding) VALUES (?1, ?2)",
                    params![id, i8_slice_to_bytes(&vv.0)],
                )?;
            }

            tx.commit()?;
            Ok(id)
        })?;

        let lesson_rec = lesson_stage.map(|st| JsonlLesson {
            scope: if target == StoreTarget::Permanent {
                "universal".into()
            } else {
                "project".into()
            },
            stage: st.as_str().into(),
            trigger_pattern: clean_title.clone(),
            procedure_text: clean_content.clone(),
            anti_pattern: None,
            verification_check: None,
            success_count: if st == LessonStage::Graduated { 3 } else { 1 },
            failure_count: 0,
            distinct_sessions: if st == LessonStage::Graduated { 2 } else { 1 },
            distinct_projects: 1,
        });

        let rec = JsonlRecord {
            uid: uid.to_string(),
            kind: req.kind.as_str().to_string(),
            modality: req.modality.as_str().to_string(),
            origin: req.origin.as_str().to_string(),
            title: clean_title,
            content: clean_content,
            summary_l0: l0,
            summary_l1: l1,
            content_hash,
            topic_path: req.topic_path.clone(),
            brain_region: region.as_str().to_string(),
            project_uid,
            agent_id,
            branch: req.branch.clone(),
            pinned: req.pinned,
            ephemeral: req.ephemeral,
            event_time: req.event_time,
            expires_at: req.expires_at,
            sensitivity: req.sensitivity.as_str().to_string(),
            freshness: "fresh".into(),
            valid_from: ts_created,
            valid_until: None,
            trust_score,
            quarantined,
            deleted_at: None,
            created_at: ts_created,
            updated_at: now,
            lesson: lesson_rec,
            anchors: vec![],
        };
        let _ = append_record_atomic(&self.jsonl_path(target)?, &rec);

        Ok((target, item_id, true, region))
    }

    pub fn record_lesson(
        &self,
        req: &RecordLessonRequest,
        vec_text: Option<&QuantizedVec384>,
    ) -> Result<(StoreTarget, i64, String, LessonStage)> {
        // AI-learned lessons NEVER enter Permanent Memory immediately; they start local & prove themselves.
        let target = if self.project_db.is_some() {
            StoreTarget::Project
        } else {
            StoreTarget::Permanent
        };
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        let uid = Uuid::now_v7().to_string();

        let title = scrub_secrets(&req.title);
        let trigger = scrub_secrets(&req.trigger_pattern);
        let proc_text = scrub_secrets(&req.procedure_text);
        let anti = req.anti_pattern.as_deref().map(scrub_secrets);
        let check = req.verification_check.as_deref().map(scrub_secrets);

        let full_content = format!(
            "Trigger: {trigger}\nProcedure: {proc_text}{}{}",
            anti.as_ref()
                .map(|a| format!("\nAvoid: {a}"))
                .unwrap_or_default(),
            check
                .as_ref()
                .map(|c| format!("\nVerify: {c}"))
                .unwrap_or_default()
        );
        let l0 = make_summary_l0(&title, &proc_text);
        let l1 = make_summary_l1(&full_content);
        let content_hash = str_sha256(&full_content);
        let initial_trust = update_trust(0.65, req.initial_outcome);
        let succ = if req.initial_outcome == Outcome::Success { 1 } else { 0 };
        let fail = if req.initial_outcome == Outcome::Failure { 1 } else { 0 };
        let stage = if fail > 0 && initial_trust < self.config.read().mastery.quarantine_threshold {
            LessonStage::Demoted
        } else {
            LessonStage::Candidate
        };
        let quarantined = stage == LessonStage::Demoted;
        let region = assign_brain_region(
            ItemKind::Playbook,
            Modality::Text,
            target,
            Some(stage),
            quarantined,
            initial_trust,
            false,
            false,
            None,
        );

        let proj_uid = self.project_uid.clone();
        let item_id = db.write(|conn| {
            let tx = conn.transaction()?;
            let topic_id = if let Some(ref tp) = req.topic_path {
                Some(ensure_topic_tx(&tx, tp, "shared", now)?)
            } else {
                None
            };

            tx.execute(
                "INSERT INTO items(
                    uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                    content_hash, topic_id, brain_region, project_uid, agent_id, tier, compression,
                    pinned, ephemeral, sensitivity, freshness, valid_from, trust_score, quarantined,
                    access_count, salience_score, decay_score, created_at, updated_at, last_accessed, metadata_json
                 ) VALUES (
                    ?1, 'playbook', 'text', 'agent_inferred', ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9, 'shared', 'active', 'L2',
                    0, 0, 'normal', 'fresh', ?10, ?11, ?12,
                    0, 0.5, 0.0, ?13, ?14, ?15, '{}'
                 )",
                params![
                    uid,
                    title,
                    full_content,
                    l0,
                    l1,
                    content_hash,
                    topic_id,
                    region.as_str(),
                    proj_uid,
                    now,
                    initial_trust,
                    quarantined as i64,
                    now,
                    now,
                    now,
                ],
            )?;
            let id = tx.last_insert_rowid();

            tx.execute(
                "INSERT INTO lessons(
                    item_id, scope, stage, trigger_pattern, procedure_text, anti_pattern, verification_check,
                    success_count, failure_count, distinct_sessions, distinct_projects, last_verified_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, 1, ?10)",
                params![
                    id,
                    req.scope.as_str(),
                    stage.as_str(),
                    trigger,
                    proc_text,
                    anti,
                    check,
                    succ,
                    fail,
                    now,
                ],
            )?;

            tx.execute(
                "INSERT INTO evidence_log(lesson_id, project_uid, session_id, outcome, note, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'initial observation', ?5)",
                params![id, proj_uid, req.session_id, req.initial_outcome.as_str(), now],
            )?;

            tx.execute(
                "INSERT INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text)
                 VALUES (?1, ?2, ?3, ?4, '', '')",
                params![id, title, full_content, l1],
            )?;

            if let Some(vt) = vec_text {
                tx.execute(
                    "INSERT OR REPLACE INTO vec_text(item_id, embedding) VALUES (?1, ?2)",
                    params![id, i8_slice_to_bytes(&vt.0)],
                )?;
                tx.execute(
                    "INSERT OR REPLACE INTO vec_text_bin(item_id, embedding) VALUES (?1, ?2)",
                    params![id, quantize_i8_to_bits(&vt.0)],
                )?;
            }

            tx.commit()?;
            Ok(id)
        })?;

        let rec = JsonlRecord {
            uid: uid.clone(),
            kind: "playbook".into(),
            modality: "text".into(),
            origin: "agent_inferred".into(),
            title,
            content: full_content,
            summary_l0: l0,
            summary_l1: l1,
            content_hash,
            topic_path: req.topic_path.clone(),
            brain_region: region.as_str().into(),
            project_uid: self.project_uid.clone(),
            agent_id: "shared".into(),
            branch: None,
            pinned: false,
            ephemeral: false,
            event_time: None,
            expires_at: None,
            sensitivity: "normal".into(),
            freshness: "fresh".into(),
            valid_from: now,
            valid_until: None,
            trust_score: initial_trust,
            quarantined,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            lesson: Some(JsonlLesson {
                scope: req.scope.as_str().into(),
                stage: stage.as_str().into(),
                trigger_pattern: trigger,
                procedure_text: proc_text,
                anti_pattern: anti,
                verification_check: check,
                success_count: succ,
                failure_count: fail,
                distinct_sessions: 1,
                distinct_projects: 1,
            }),
            anchors: vec![],
        };
        let _ = append_record_atomic(&self.jsonl_path(target)?, &rec);

        Ok((target, item_id, uid, stage))
    }

    pub fn link_items(
        &self,
        target: StoreTarget,
        src_id: i64,
        dst_id: i64,
        rel: EdgeRel,
        weight: f64,
        origin: &str,
    ) -> Result<i64> {
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        db.write(|conn| {
            conn.execute(
                "INSERT INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(src_id, dst_id, rel) DO UPDATE SET weight = excluded.weight",
                params![src_id, dst_id, rel.as_str(), weight, origin, now],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn supersede(
        &self,
        target: StoreTarget,
        old_item_id: i64,
        new_title: &str,
        new_content: &str,
        vec_text: Option<&QuantizedVec384>,
    ) -> Result<i64> {
        let req = RememberRequest {
            kind: ItemKind::Decision,
            modality: Modality::Text,
            origin: Origin::AgentInferred,
            title: new_title.into(),
            content: new_content.into(),
            permanent: target == StoreTarget::Permanent,
            topic_path: None,
            project_uid: self.project_uid.clone(),
            agent_id: None,
            branch: None,
            pinned: false,
            ephemeral: false,
            event_time: None,
            expires_at: None,
            sensitivity: Sensitivity::Normal,
            file_anchors: vec![],
            region_override: None,
            metadata_json: None,
        };
        let (_, new_id, _, _) = self.remember(&req, vec_text, None)?;
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        db.write(|conn| {
            conn.execute(
                "UPDATE items SET freshness = 'superseded', superseded_by = ?1, valid_until = ?2, updated_at = ?2 WHERE id = ?3",
                params![new_id, now, old_item_id],
            )?;
            Ok(())
        })?;
        self.link_items(target, new_id, old_item_id, EdgeRel::Supersedes, 1.0, "curated")?;
        Ok(new_id)
    }

    pub fn set_quarantine(
        &self,
        target: StoreTarget,
        item_id: i64,
        quarantined: bool,
    ) -> Result<BrainRegion> {
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        let region = if quarantined {
            BrainRegion::Amygdala
        } else {
            BrainRegion::Hippocampus
        };
        db.write(|conn| {
            conn.execute(
                "UPDATE items SET quarantined = ?1, brain_region = ?2, updated_at = ?3 WHERE id = ?4",
                params![quarantined as i64, region.as_str(), now, item_id],
            )?;
            conn.execute(
                "UPDATE lessons SET stage = ?1 WHERE item_id = ?2",
                params![
                    if quarantined { "demoted" } else { "candidate" },
                    item_id
                ],
            )?;
            Ok(())
        })?;
        Ok(region)
    }

    pub fn upsert_visual_embedding(
        &self,
        target: StoreTarget,
        item_id: i64,
        vec: &QuantizedVec512,
    ) -> Result<()> {
        let db = self.target_db(target)?;
        let blob = i8_slice_to_bytes(&vec.0);
        db.write(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO vec_visual(item_id, embedding) VALUES (?1, ?2)",
                params![item_id, blob],
            )?;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_media_asset(
        &self,
        target: StoreTarget,
        item_id: i64,
        kind: &str,
        mime: &str,
        file_path: &str,
        sha256: &str,
        phash: Option<&str>,
        width: Option<i64>,
        height: Option<i64>,
        duration_ms: Option<i64>,
        thumb_path: Option<&str>,
        ocr_text: Option<&str>,
        transcript_text: Option<&str>,
    ) -> Result<i64> {
        let db = self.target_db(target)?;
        db.write(|conn| {
            conn.execute(
                "INSERT INTO media_assets(
                    item_id, kind, mime, file_path, sha256, phash, width, height, duration_ms,
                    thumb_path, ocr_text, transcript_text, exif_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, '{}')
                 ON CONFLICT(item_id) DO UPDATE SET
                    phash = COALESCE(excluded.phash, media_assets.phash),
                    thumb_path = COALESCE(excluded.thumb_path, media_assets.thumb_path),
                    ocr_text = COALESCE(excluded.ocr_text, media_assets.ocr_text),
                    transcript_text = COALESCE(excluded.transcript_text, media_assets.transcript_text)",
                params![
                    item_id,
                    kind,
                    mime,
                    file_path,
                    sha256,
                    phash,
                    width,
                    height,
                    duration_ms,
                    thumb_path,
                    ocr_text,
                    transcript_text
                ],
            )?;
            if ocr_text.is_some() || transcript_text.is_some() {
                conn.execute(
                    "UPDATE items_fts SET ocr_text = ?1, transcript_text = ?2 WHERE rowid = ?3",
                    params![
                        ocr_text.unwrap_or(""),
                        transcript_text.unwrap_or(""),
                        item_id
                    ],
                )?;
            }
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn list_lessons(&self, target: StoreTarget) -> Result<Vec<(HydratedItem, LessonRecord)>> {
        let db = self.target_db(target)?;
        let ids: Vec<i64> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT l.item_id FROM lessons l JOIN items i ON i.id = l.item_id
                 WHERE i.deleted_at IS NULL ORDER BY l.success_count DESC, i.updated_at DESC",
            )?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })?;
        let mut out = Vec::new();
        for item in hydrate_from_db(&db, target, &ids, true)? {
            if let Some(l) = item.lesson.clone() {
                out.push((item, l));
            }
        }
        Ok(out)
    }

    pub fn run_sleep_consolidation(&self) -> Result<SleepReport> {
        let (rep, _, _) = self.run_sleep_consolidation_with_trace()?;
        Ok(rep)
    }

    pub fn run_sleep_consolidation_with_trace(
        &self,
    ) -> Result<(SleepReport, Vec<i64>, Vec<(i64, i64)>)> {
        let cfg = self.config.read().clone();
        let now = Utc::now().timestamp();
        let mut report = SleepReport {
            duplicates_merged: 0,
            links_created: 0,
            lessons_graduated: 0,
            items_reclassified: 0,
            anchors_checked: 0,
            anchors_changed: 0,
            items_pruned: 0,
            proposed_weights: None,
            llm_items_processed: 0,
            llm_lessons_extracted: 0,
            sleep_provider: cfg.sleep.provider.clone(),
            sleep_model: cfg.sleep.model.clone(),
            sleep_warning: None,
        };
        let mut replay_nodes: Vec<i64> = Vec::new();
        let mut replay_edges: Vec<(i64, i64)> = Vec::new();

        let targets: Vec<StoreTarget> = if self.project_db.is_some() {
            vec![StoreTarget::Project, StoreTarget::Permanent]
        } else {
            vec![StoreTarget::Permanent]
        };

        for target in targets {
            let db = self.target_db(target)?;

            // 1. Near-duplicate detection + Auto-linking on vector items
            let vecs: Vec<(i64, Vec<i8>, f64, i64)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT v.item_id, v.embedding, i.trust_score, i.created_at
                     FROM vec_text v
                     JOIN items i ON i.id = v.item_id
                     WHERE i.deleted_at IS NULL AND i.quarantined = 0
                     ORDER BY i.pinned DESC, i.last_accessed DESC
                     LIMIT 500",
                )?;
                let rows = stmt.query_map([], |r| {
                    let id: i64 = r.get(0)?;
                    let blob: Vec<u8> = r.get(1)?;
                    let trust: f64 = r.get(2)?;
                    let created: i64 = r.get(3)?;
                    Ok((id, bytes_to_i8_vec(&blob), trust, created))
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;

            for &(id, _, _, _) in vecs.iter().take(40) {
                replay_nodes.push(id);
            }

            let mut new_edges = Vec::new();
            let mut dup_losers: HashSet<i64> = HashSet::new();
            for i in 0..vecs.len() {
                for j in (i + 1)..vecs.len() {
                    let sim = cosine_i8(&vecs[i].1, &vecs[j].1) as f64;
                    if sim >= cfg.media.near_dup {
                        let loser = if vecs[i].2 >= vecs[j].2 { vecs[j].0 } else { vecs[i].0 };
                        dup_losers.insert(loser);
                        new_edges.push((vecs[i].0, vecs[j].0, sim));
                    } else if sim >= cfg.media.link_threshold {
                        new_edges.push((vecs[i].0, vecs[j].0, sim));
                    }
                }
            }
            if !new_edges.is_empty() || !dup_losers.is_empty() {
                db.write(|conn| {
                    let tx = conn.transaction()?;
                    for (a, b, sim) in &new_edges {
                        let inserted = tx.execute(
                            "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                             VALUES (?1, ?2, 'similar_to', ?3, 'similarity', ?4)",
                            params![a, b, sim, now],
                        )?;
                        report.links_created += inserted;
                        if replay_edges.len() < 48 {
                            replay_edges.push((*a, *b));
                        }
                    }
                    for loser_id in &dup_losers {
                        let changed = tx.execute(
                            "UPDATE items SET decay_score = MAX(decay_score, 0.55), tier = 'decaying', updated_at = ?1
                             WHERE id = ?2 AND pinned = 0 AND tier != 'decaying'",
                            params![now, loser_id],
                        )?;
                        report.duplicates_merged += changed;
                    }
                    tx.commit()?;
                    Ok(())
                })?;
            }

            // 1b. Refresh cognitive salience across active items
            let active_rows: Vec<(i64, i64, i64, bool, bool, Option<i64>)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, access_count, last_accessed, pinned, ephemeral, event_time
                     FROM items WHERE deleted_at IS NULL LIMIT 1000",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get::<_, i64>(3)? != 0,
                        r.get::<_, i64>(4)? != 0,
                        r.get(5)?,
                    ))
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;
            if !active_rows.is_empty() {
                db.write(|conn| {
                    let tx = conn.transaction()?;
                    for (id, acc, la, pin, eph, ev) in &active_rows {
                        let sal = compute_salience(*acc, *la, now, *pin, *eph, *ev);
                        tx.execute(
                            "UPDATE items SET salience_score = ?1 WHERE id = ?2",
                            params![sal, id],
                        )?;
                    }
                    tx.commit()?;
                    Ok(())
                })?;
            }

            // 2. Check file anchors
            let anchors: Vec<(i64, i64, String, String)> = db.read(|conn| {
                let mut stmt = conn
                    .prepare("SELECT id, item_id, file_path, sha256 FROM file_anchors")?;
                let rows = stmt.query_map([], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;
            for (aid, item_id, fp, old_sha) in anchors {
                report.anchors_checked += 1;
                let (status, changed) = match file_sha256(Path::new(&fp)) {
                    Ok(cur) if cur == old_sha => ("fresh", false),
                    Ok(_) => ("changed", true),
                    Err(_) => ("missing", true),
                };
                if changed {
                    report.anchors_changed += 1;
                }
                db.write(|conn| {
                    conn.execute(
                        "UPDATE file_anchors SET status = ?1, last_checked_at = ?2 WHERE id = ?3",
                        params![status, now, aid],
                    )?;
                    if changed {
                        conn.execute(
                            "UPDATE items SET freshness = 'anchor_changed', updated_at = ?1 WHERE id = ?2 AND freshness = 'fresh'",
                            params![now, item_id],
                        )?;
                    }
                    Ok(())
                })?;
            }

            // 3. Microglia decay update & pruning
            let grace_cutoff = now - cfg.retention.ephemeral_grace_hours * 3600;
            let raw_cutoff = now - cfg.retention.raw_days * 86400;
            db.write(|conn| {
                let expired = conn.execute(
                    "UPDATE items SET decay_score = 1.0, tier = 'archived'
                     WHERE ephemeral = 1 AND expires_at IS NOT NULL AND expires_at < ?1 AND pinned = 0",
                    params![grace_cutoff],
                )?;
                let stale_decay = conn.execute(
                    "UPDATE items SET decay_score = MIN(1.0, decay_score + 0.15), tier = 'decaying'
                     WHERE pinned = 0 AND last_accessed < ?1 AND salience_score < ?2 AND decay_score < 1.0",
                    params![raw_cutoff, cfg.value.min_score],
                )?;
                report.items_pruned += expired + stale_decay;
                Ok(())
            })?;
            // 3b. Cognitive Lobe Reclassification Sweep (sorts generic memories into anatomical lobes)
            let class_rows: Vec<(
                i64,
                String,
                String,
                String,
                bool,
                bool,
                f64,
                bool,
                f64,
                String,
                String,
                Option<String>,
            )> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.kind, i.modality, i.brain_region, i.quarantined, i.pinned,
                            i.trust_score, i.ephemeral, i.decay_score, i.tier, i.title,
                            COALESCE(i.content, ''), l.stage
                     FROM items i
                     LEFT JOIN lessons l ON l.item_id = i.id
                     WHERE i.deleted_at IS NULL",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)? != 0,
                        r.get::<_, i64>(5)? != 0,
                        r.get::<_, f64>(6)?,
                        r.get::<_, i64>(7)? != 0,
                        r.get::<_, f64>(8)?,
                        r.get::<_, String>(9)?,
                        format!("{}|||{}", r.get::<_, String>(10)?, r.get::<_, String>(11)?),
                        r.get::<_, Option<String>>(12)?,
                    ))
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;

            let mut updates: Vec<(i64, ItemKind, BrainRegion)> = Vec::new();
            for (id, kind_s, mod_s, cur_reg_s, quar, pin, trust, eph, decay, tier, title_body, stage_s) in
                class_rows
            {
                let cur_kind = ItemKind::from_str(&kind_s).unwrap_or(ItemKind::Fact);
                let modality = Modality::from_str(&mod_s).unwrap_or(Modality::Text);
                let stage = stage_s.as_deref().and_then(LessonStage::from_str);
                let (title, body) = title_body.split_once("|||").unwrap_or((&title_body, ""));
                let (new_kind, new_reg) = classify_content_kind_and_region(
                    cur_kind,
                    modality,
                    target,
                    stage,
                    quar,
                    trust,
                    eph,
                    pin,
                    &tier,
                    decay,
                    title,
                    body,
                );
                if new_reg.as_str() != cur_reg_s || new_kind != cur_kind {
                    updates.push((id, new_kind, new_reg));
                }
            }
            if !updates.is_empty() {
                db.write(|conn| {
                    let tx = conn.transaction()?;
                    for (id, new_kind, new_reg) in &updates {
                        tx.execute(
                            "UPDATE items SET kind = ?1, brain_region = ?2, updated_at = ?3 WHERE id = ?4",
                            params![new_kind.as_str(), new_reg.as_str(), now, id],
                        )?;
                        report.items_reclassified += 1;
                        if replay_nodes.len() < 80 {
                            replay_nodes.push(*id);
                        }
                    }
                    tx.commit()?;
                    Ok(())
                })?;
            }
        }

        // 4. Mastery Gate graduation sweep on active project
        if self.project_db.is_some() {
            let candidates = self.list_lessons(StoreTarget::Project)?;
            for (it, l) in candidates {
                if l.stage != LessonStage::Graduated && l.stage != LessonStage::Demoted {
                    let (next_stage, quar) = evaluate_mastery_stage(
                        l.stage,
                        l.success_count,
                        l.failure_count,
                        l.distinct_sessions,
                        it.trust_score,
                        &cfg.mastery,
                    );
                    if next_stage == LessonStage::Graduated && !quar {
                        self.promote_project_lesson_to_permanent(it.id)?;
                        report.lessons_graduated += 1;
                    }
                }
            }
        }

        Ok((report, replay_nodes, replay_edges))
    }

    pub async fn run_sleep_consolidation_async(
        &self,
    ) -> Result<(SleepReport, Vec<i64>, Vec<(i64, i64)>)> {
        let (mut report, mut replay_nodes, mut replay_edges) =
            self.run_sleep_consolidation_with_trace()?;
        let cfg = self.config.read().clone();
        report.sleep_provider = cfg.sleep.provider.clone();
        report.sleep_model = cfg.sleep.model.clone();

        if !cfg.sleep.is_llm_enabled() {
            return Ok((report, replay_nodes, replay_edges));
        }

        let mut remaining_budget = cfg.sleep.max_items_per_run.clamp(1, 200);
        let targets: Vec<StoreTarget> = if self.project_db.is_some() {
            vec![StoreTarget::Project, StoreTarget::Permanent]
        } else {
            vec![StoreTarget::Permanent]
        };

        #[derive(Clone)]
        struct CandidateRow {
            target: StoreTarget,
            id: i64,
            kind: String,
            modality: String,
            region: String,
            title: String,
            content: String,
            metadata_json: String,
            quarantined: bool,
            lesson_stage: Option<String>,
        }

        let mut known_lesson_titles: HashSet<String> = HashSet::new();
        let mut target_batches: Vec<Vec<CandidateRow>> = Vec::new();

        for target in &targets {
            if remaining_budget == 0 {
                break;
            }
            let db = self.target_db(*target)?;
            let model_name = cfg.sleep.model.clone();
            let (mut rows_for_target, lesson_titles) = db.read(|conn| {
                let mut l_stmt = conn.prepare(
                    "SELECT LOWER(i.title) FROM lessons l JOIN items i ON i.id = l.item_id WHERE i.deleted_at IS NULL",
                )?;
                let l_titles: Vec<String> = l_stmt
                    .query_map([], |r| r.get::<_, String>(0))?
                    .filter_map(|r| r.ok())
                    .collect();

                let mut stmt = conn.prepare(
                    "SELECT i.id, i.kind, i.modality, i.brain_region, i.title, i.content,
                            COALESCE(i.metadata_json, '{}'), i.quarantined, l.stage
                     FROM items i
                     LEFT JOIN lessons l ON l.item_id = i.id
                     WHERE i.deleted_at IS NULL
                       AND i.sensitivity != 'secret'
                     ORDER BY i.pinned DESC, i.updated_at DESC
                     LIMIT 200",
                )?;
                let all_rows: Vec<CandidateRow> = stmt
                    .query_map([], |r| {
                        Ok(CandidateRow {
                            target: *target,
                            id: r.get(0)?,
                            kind: r.get(1)?,
                            modality: r.get(2)?,
                            region: r.get(3)?,
                            title: r.get(4)?,
                            content: r.get(5)?,
                            metadata_json: r.get(6)?,
                            quarantined: r.get::<_, i64>(7)? != 0,
                            lesson_stage: r.get(8)?,
                        })
                    })?
                    .filter_map(|r| r.ok())
                    .collect();
                Ok((all_rows, l_titles))
            })?;
            known_lesson_titles.extend(lesson_titles);

            // Prioritize memories not yet consolidated by the currently configured sleep model.
            let mut chosen: Vec<CandidateRow> = rows_for_target
                .iter()
                .filter(|row| {
                    let meta: Value =
                        serde_json::from_str(&row.metadata_json).unwrap_or_else(|_| Value::Null);
                    meta.get("sleep_llm_model").and_then(|v| v.as_str()) != Some(model_name.as_str())
                })
                .cloned()
                .collect();

            if chosen.is_empty() {
                rows_for_target.truncate(8.min(remaining_budget));
                chosen = rows_for_target;
            } else {
                chosen.truncate(remaining_budget);
            }
            remaining_budget = remaining_budget.saturating_sub(chosen.len());
            for chunk in chosen.chunks(8) {
                target_batches.push(chunk.to_vec());
            }
        }

        if target_batches.is_empty() {
            return Ok((report, replay_nodes, replay_edges));
        }

        let now = Utc::now().timestamp();
        for chunk in &target_batches {
            let inputs: Vec<SleepItemInput> = chunk
                .iter()
                .map(|r| SleepItemInput {
                    id: r.id,
                    store: match r.target {
                        StoreTarget::Permanent => "permanent".into(),
                        StoreTarget::Project => "project".into(),
                    },
                    kind: r.kind.clone(),
                    brain_region: r.region.clone(),
                    title: r.title.clone(),
                    content: r.content.chars().take(1200).collect(),
                })
                .collect();

            let batch_out = match consolidate_batch(&cfg.sleep, &inputs).await {
                Ok(out) => out,
                Err(e) => {
                    report.sleep_warning = Some(format!(
                        "Sleep LLM ({}/{}) fallback to CPU: {e}",
                        cfg.sleep.provider, cfg.sleep.model
                    ));
                    break;
                }
            };

            let mut by_id: HashMap<i64, &CandidateRow> = HashMap::new();
            for row in chunk {
                by_id.insert(row.id, row);
            }

            report.llm_items_processed += chunk.len();

            // Apply per-item refinements
            for dec in &batch_out.items {
                let Some(orig) = by_id.get(&dec.id).copied() else {
                    continue;
                };
                let db = self.target_db(orig.target)?;
                let modality = Modality::from_str(&orig.modality).unwrap_or(Modality::Text);
                let orig_kind = ItemKind::from_str(&orig.kind).unwrap_or(ItemKind::Fact);
                let next_kind = dec
                    .kind
                    .as_deref()
                    .and_then(ItemKind::from_str)
                    .unwrap_or(orig_kind);

                let stage = orig
                    .lesson_stage
                    .as_deref()
                    .and_then(LessonStage::from_str);
                let mut next_region = dec
                    .brain_region
                    .as_deref()
                    .and_then(BrainRegion::from_str)
                    .unwrap_or_else(|| {
                        BrainRegion::from_str(&orig.region).unwrap_or(BrainRegion::Hippocampus)
                    });

                // Preserve neuroanatomical invariants
                if orig.quarantined {
                    next_region = BrainRegion::Amygdala;
                } else if matches!(modality, Modality::Image | Modality::Video) {
                    next_region = BrainRegion::Occipital;
                } else if stage == Some(LessonStage::Graduated) {
                    next_region = BrainRegion::BasalGanglia;
                }

                let changed_region_or_kind =
                    next_region.as_str() != orig.region || next_kind != orig_kind;

                let mut meta_val: Value = serde_json::from_str(&orig.metadata_json)
                    .unwrap_or_else(|_| serde_json::json!({}));
                if let Some(obj) = meta_val.as_object_mut() {
                    obj.insert("sleep_llm_model".into(), serde_json::json!(cfg.sleep.model));
                    obj.insert("sleep_llm_ts".into(), serde_json::json!(now));
                }
                let next_meta = meta_val.to_string();

                let clean_l0 = dec
                    .summary_l0
                    .as_deref()
                    .map(|s| scrub_secrets(s.trim()))
                    .filter(|s| !s.is_empty());
                let clean_l1 = dec
                    .summary_l1
                    .as_deref()
                    .map(|s| scrub_secrets(s.trim()))
                    .filter(|s| !s.is_empty());
                let clean_topic = dec
                    .topic_path
                    .as_deref()
                    .map(|s| s.trim().trim_matches('/').to_string())
                    .filter(|s| !s.is_empty());

                db.write(|conn| {
                    let tx = conn.transaction()?;
                    let topic_id = if let Some(ref tp) = clean_topic {
                        Some(ensure_topic_tx(&tx, tp, "sleep_llm", now)?)
                    } else {
                        None
                    };
                    tx.execute(
                        "UPDATE items
                         SET kind = ?1,
                             brain_region = ?2,
                             summary_l0 = COALESCE(?3, summary_l0),
                             summary_l1 = COALESCE(?4, summary_l1),
                             topic_id = COALESCE(?5, topic_id),
                             metadata_json = ?6,
                             updated_at = ?7
                         WHERE id = ?8",
                        params![
                            next_kind.as_str(),
                            next_region.as_str(),
                            clean_l0,
                            clean_l1,
                            topic_id,
                            next_meta,
                            now,
                            orig.id
                        ],
                    )?;
                    if let Some(ref l1) = clean_l1 {
                        tx.execute(
                            "UPDATE items_fts SET summary_l1 = ?1 WHERE rowid = ?2",
                            params![l1, orig.id],
                        )?;
                    }
                    tx.commit()?;
                    Ok(())
                })?;

                if changed_region_or_kind {
                    report.items_reclassified += 1;
                }
                if replay_nodes.len() < 80 && !replay_nodes.contains(&orig.id) {
                    replay_nodes.push(orig.id);
                }
            }

            // Stamp metadata on items in the chunk even if the model returned partial item list
            for row in chunk {
                if !batch_out.items.iter().any(|d| d.id == row.id) {
                    let db = self.target_db(row.target)?;
                    let mut meta_val: Value = serde_json::from_str(&row.metadata_json)
                        .unwrap_or_else(|_| serde_json::json!({}));
                    if let Some(obj) = meta_val.as_object_mut() {
                        obj.insert("sleep_llm_model".into(), serde_json::json!(cfg.sleep.model));
                        obj.insert("sleep_llm_ts".into(), serde_json::json!(now));
                    }
                    let next_meta = meta_val.to_string();
                    db.write(|conn| {
                        conn.execute(
                            "UPDATE items SET metadata_json = ?1 WHERE id = ?2",
                            params![next_meta, row.id],
                        )?;
                        Ok(())
                    })?;
                }
            }

            // Apply intra-batch associative edges (within same store)
            for edge in &batch_out.edges {
                if edge.src_id == edge.dst_id {
                    continue;
                }
                let (Some(src_row), Some(dst_row)) =
                    (by_id.get(&edge.src_id), by_id.get(&edge.dst_id))
                else {
                    continue;
                };
                if src_row.target != dst_row.target {
                    continue;
                }
                let Some(rel) = EdgeRel::from_str(&edge.rel) else {
                    continue;
                };
                let db = self.target_db(src_row.target)?;
                let w = edge.weight.unwrap_or(0.8).clamp(0.1, 1.0);
                let inserted = db.write(|conn| {
                    conn.execute(
                        "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                         VALUES (?1, ?2, ?3, ?4, 'sleep_llm', ?5)",
                        params![edge.src_id, edge.dst_id, rel.as_str(), w, now],
                    )
                    .map_err(Into::into)
                })?;
                report.links_created += inserted;
                if inserted > 0 && replay_edges.len() < 48 {
                    replay_edges.push((edge.src_id, edge.dst_id));
                }
            }

            // Extract candidate lessons strictly through the Mastery Gate (1/3 candidate)
            for lesson in &batch_out.lessons {
                let title = lesson.title.trim();
                let trigger = lesson.trigger_pattern.trim();
                let proc_text = lesson.procedure_text.trim();
                if title.is_empty() || trigger.is_empty() || proc_text.is_empty() {
                    continue;
                }
                let key = title.to_ascii_lowercase();
                if !known_lesson_titles.insert(key) {
                    continue;
                }
                let scope = match lesson.scope.as_deref() {
                    Some("project") => LessonScope::Project,
                    _ => LessonScope::Universal,
                };
                if let Ok((_, new_id, _, _)) = self.record_lesson(
                    &RecordLessonRequest {
                        title: title.to_string(),
                        trigger_pattern: trigger.to_string(),
                        procedure_text: proc_text.to_string(),
                        anti_pattern: lesson
                            .anti_pattern
                            .as_deref()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty()),
                        verification_check: None,
                        scope,
                        topic_path: lesson
                            .topic_path
                            .as_deref()
                            .map(|s| s.trim().trim_matches('/').to_string())
                            .filter(|s| !s.is_empty()),
                        session_id: format!("sleep_{}", cfg.sleep.model),
                        initial_outcome: Outcome::Success,
                    },
                    None,
                ) {
                    report.llm_lessons_extracted += 1;
                    if replay_nodes.len() < 80 {
                        replay_nodes.push(new_id);
                    }
                }
            }
        }

        Ok((report, replay_nodes, replay_edges))
    }

    fn promote_project_lesson_to_permanent(&self, proj_item_id: i64) -> Result<()> {
        let Some(ref proj_db) = self.project_db else {
            return Ok(());
        };
        let items = hydrate_from_db(proj_db, StoreTarget::Project, &[proj_item_id], true)?;
        let Some(it) = items.into_iter().next() else {
            return Ok(());
        };
        let Some(ref lesson) = it.lesson else {
            return Ok(());
        };
        let now = Utc::now().timestamp();

        let vt: Option<Vec<u8>> = proj_db.read(|conn| {
            conn.query_row(
                "SELECT embedding FROM vec_text WHERE item_id = ?1",
                params![proj_item_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(Into::into)
        })?;

        let new_region = assign_brain_region(
            it.kind,
            it.modality,
            StoreTarget::Permanent,
            Some(LessonStage::Graduated),
            false,
            it.trust_score,
            false,
            true,
            None,
        );

        proj_db.write(|conn| {
            conn.execute(
                "UPDATE lessons SET stage = 'graduated', graduated_at = ?1 WHERE item_id = ?2",
                params![now, proj_item_id],
            )?;
            conn.execute(
                "UPDATE items SET brain_region = ?1, pinned = 1, tier = 'core', updated_at = ?2 WHERE id = ?3",
                params![new_region.as_str(), now, proj_item_id],
            )?;
            Ok(())
        })?;

        if lesson.scope == LessonScope::Universal {
            self.permanent_db.write(|conn| {
                let tx = conn.transaction()?;
                tx.execute(
                    "INSERT INTO items(
                        uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                        content_hash, brain_region, project_uid, agent_id, tier, compression,
                        pinned, ephemeral, sensitivity, freshness, valid_from, trust_score, quarantined,
                        access_count, salience_score, decay_score, created_at, updated_at, last_accessed, metadata_json
                     ) VALUES (
                        ?1, 'playbook', 'text', 'consolidation', ?2, ?3, ?4, ?5,
                        ?6, ?7, ?8, 'shared', 'core', 'L2',
                        1, 0, 'normal', 'fresh', ?9, ?10, 0,
                        ?11, 1.0, 0.0, ?12, ?13, ?13, '{}'
                     )
                     ON CONFLICT(uid) DO UPDATE SET
                        trust_score = excluded.trust_score,
                        brain_region = excluded.brain_region,
                        updated_at = excluded.updated_at",
                    params![
                        it.uid,
                        it.title,
                        it.content,
                        it.summary_l0,
                        it.summary_l1,
                        it.content_hash,
                        new_region.as_str(),
                        it.project_uid,
                        it.valid_from,
                        it.trust_score,
                        it.access_count,
                        it.created_at,
                        now,
                    ],
                )?;
                let perm_id: i64 = tx.query_row(
                    "SELECT id FROM items WHERE uid = ?1",
                    params![it.uid],
                    |r| r.get(0),
                )?;

                tx.execute(
                    "INSERT INTO lessons(
                        item_id, scope, stage, trigger_pattern, procedure_text, anti_pattern, verification_check,
                        success_count, failure_count, distinct_sessions, distinct_projects, graduated_at, last_verified_at
                     ) VALUES (?1, 'universal', 'graduated', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
                     ON CONFLICT(item_id) DO UPDATE SET
                        stage = 'graduated',
                        success_count = excluded.success_count,
                        failure_count = excluded.failure_count,
                        distinct_sessions = excluded.distinct_sessions,
                        graduated_at = excluded.graduated_at",
                    params![
                        perm_id,
                        lesson.trigger_pattern,
                        lesson.procedure_text,
                        lesson.anti_pattern,
                        lesson.verification_check,
                        lesson.success_count,
                        lesson.failure_count,
                        lesson.distinct_sessions,
                        lesson.distinct_projects,
                        now,
                    ],
                )?;

                tx.execute(
                    "INSERT OR REPLACE INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text)
                     VALUES (?1, ?2, ?3, ?4, '', '')",
                    params![perm_id, it.title, it.content, it.summary_l1],
                )?;

                if let Some(ref blob) = vt {
                    tx.execute(
                        "INSERT OR REPLACE INTO vec_text(item_id, embedding) VALUES (?1, ?2)",
                        params![perm_id, blob],
                    )?;
                    let bits = quantize_i8_to_bits(&bytes_to_i8_vec(blob));
                    tx.execute(
                        "INSERT OR REPLACE INTO vec_text_bin(item_id, embedding) VALUES (?1, ?2)",
                        params![perm_id, bits],
                    )?;
                }
                tx.commit()?;
                Ok(())
            })?;

            let rec = JsonlRecord {
                uid: it.uid.clone(),
                kind: "playbook".into(),
                modality: "text".into(),
                origin: "consolidation".into(),
                title: it.title,
                content: it.content,
                summary_l0: it.summary_l0,
                summary_l1: it.summary_l1,
                content_hash: it.content_hash,
                topic_path: it.topic_path,
                brain_region: new_region.as_str().into(),
                project_uid: it.project_uid,
                agent_id: it.agent_id,
                branch: it.branch,
                pinned: true,
                ephemeral: false,
                event_time: None,
                expires_at: None,
                sensitivity: "normal".into(),
                freshness: "fresh".into(),
                valid_from: it.valid_from,
                valid_until: None,
                trust_score: it.trust_score,
                quarantined: false,
                deleted_at: None,
                created_at: it.created_at,
                updated_at: now,
                lesson: Some(JsonlLesson {
                    scope: "universal".into(),
                    stage: "graduated".into(),
                    trigger_pattern: lesson.trigger_pattern.clone(),
                    procedure_text: lesson.procedure_text.clone(),
                    anti_pattern: lesson.anti_pattern.clone(),
                    verification_check: lesson.verification_check.clone(),
                    success_count: lesson.success_count,
                    failure_count: lesson.failure_count,
                    distinct_sessions: lesson.distinct_sessions,
                    distinct_projects: lesson.distinct_projects,
                }),
                anchors: vec![],
            };
            let _ = append_record_atomic(&self.jsonl_path(StoreTarget::Permanent)?, &rec);
        }

        Ok(())
    }

    pub fn sync_from_jsonl_if_needed(&self, target: StoreTarget) -> Result<usize> {
        let path = self.jsonl_path(target)?;
        if !path.exists() {
            return Ok(0);
        }
        let records = read_records_dedup(&path)?;
        if records.is_empty() {
            return Ok(0);
        }
        let db = self.target_db(target)?;
        let mut synced = 0usize;
        db.write(|conn| {
            let tx = conn.transaction()?;
            for rec in records.values() {
                let existing_updated: Option<i64> = tx
                    .query_row(
                        "SELECT updated_at FROM items WHERE uid = ?1",
                        params![rec.uid],
                        |r| r.get(0),
                    )
                    .optional()?;
                if existing_updated.is_some_and(|u| u >= rec.updated_at) {
                    continue;
                }
                let topic_id = if let Some(ref tp) = rec.topic_path {
                    Some(ensure_topic_tx(&tx, tp, &rec.agent_id, rec.created_at)?)
                } else {
                    None
                };

                tx.execute(
                    "INSERT INTO items(
                        uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                        content_hash, topic_id, brain_region, project_uid, agent_id, branch,
                        tier, compression, pinned, ephemeral, event_time, expires_at,
                        sensitivity, freshness, valid_from, valid_until, trust_score, quarantined,
                        deleted_at, created_at, updated_at, last_accessed, metadata_json
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                        ?9, ?10, ?11, ?12, ?13, ?14,
                        ?15, 'L2', ?16, ?17, ?18, ?19,
                        ?20, ?21, ?22, ?23, ?24, ?25,
                        ?26, ?27, ?28, ?28, '{}'
                     )
                     ON CONFLICT(uid) DO UPDATE SET
                        title = excluded.title,
                        content = excluded.content,
                        summary_l0 = excluded.summary_l0,
                        summary_l1 = excluded.summary_l1,
                        brain_region = excluded.brain_region,
                        trust_score = excluded.trust_score,
                        quarantined = excluded.quarantined,
                        deleted_at = excluded.deleted_at,
                        updated_at = excluded.updated_at",
                    params![
                        rec.uid,
                        rec.kind,
                        rec.modality,
                        rec.origin,
                        rec.title,
                        rec.content,
                        rec.summary_l0,
                        rec.summary_l1,
                        rec.content_hash,
                        topic_id,
                        rec.brain_region,
                        rec.project_uid,
                        rec.agent_id,
                        rec.branch,
                        if rec.pinned { "core" } else { "active" },
                        rec.pinned as i64,
                        rec.ephemeral as i64,
                        rec.event_time,
                        rec.expires_at,
                        rec.sensitivity,
                        rec.freshness,
                        rec.valid_from,
                        rec.valid_until,
                        rec.trust_score,
                        rec.quarantined as i64,
                        rec.deleted_at,
                        rec.created_at,
                        rec.updated_at,
                    ],
                )?;

                let id: i64 = tx.query_row(
                    "SELECT id FROM items WHERE uid = ?1",
                    params![rec.uid],
                    |r| r.get(0),
                )?;

                tx.execute(
                    "INSERT OR REPLACE INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text)
                     VALUES (?1, ?2, ?3, ?4, '', '')",
                    params![id, rec.title, rec.content, rec.summary_l1],
                )?;

                if let Some(ref l) = rec.lesson {
                    tx.execute(
                        "INSERT INTO lessons(
                            item_id, scope, stage, trigger_pattern, procedure_text, anti_pattern, verification_check,
                            success_count, failure_count, distinct_sessions, distinct_projects
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                         ON CONFLICT(item_id) DO UPDATE SET
                            stage = excluded.stage,
                            success_count = MAX(lessons.success_count, excluded.success_count),
                            failure_count = MAX(lessons.failure_count, excluded.failure_count)",
                        params![
                            id,
                            l.scope,
                            l.stage,
                            l.trigger_pattern,
                            l.procedure_text,
                            l.anti_pattern,
                            l.verification_check,
                            l.success_count,
                            l.failure_count,
                            l.distinct_sessions,
                            l.distinct_projects,
                        ],
                    )?;
                }

                synced += 1;
            }
            tx.commit()?;
            Ok(())
        })?;
        Ok(synced)
    }

    pub fn export_items_jsonl(
        &self,
        topic_filter: Option<&str>,
        graduated_only: bool,
    ) -> Result<String> {
        let mut all = HashMap::new();
        for target in [StoreTarget::Permanent, StoreTarget::Project] {
            if let Ok(path) = self.jsonl_path(target) {
                for (k, v) in read_records_dedup(&path)? {
                    if v.sensitivity == "secret" || v.deleted_at.is_some() {
                        continue;
                    }
                    if let Some(tf) = topic_filter {
                        if !v
                            .topic_path
                            .as_deref()
                            .unwrap_or("")
                            .starts_with(tf)
                        {
                            continue;
                        }
                    }
                    if graduated_only {
                        let is_grad = v
                            .lesson
                            .as_ref()
                            .is_some_and(|l| l.stage == "graduated");
                        if !is_grad {
                            continue;
                        }
                    }
                    all.insert(k, v);
                }
            }
        }
        let mut lines = String::new();
        for r in all.values() {
            lines.push_str(&serde_json::to_string(r)?);
            lines.push('\n');
        }
        Ok(lines)
    }

    pub fn import_items_jsonl(&self, content: &str) -> Result<PackImportResult> {
        let target = if self.project_db.is_some() {
            StoreTarget::Project
        } else {
            StoreTarget::Permanent
        };
        let path = self.jsonl_path(target)?;
        let mut existing = read_records_dedup(&path)?;
        let mut imported = 0usize;
        let mut skipped = 0usize;

        for line in content.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            let mut rec: JsonlRecord = serde_json::from_str(t)?;
            rec.title = scrub_secrets(&rec.title);
            rec.content = scrub_secrets(&rec.content);
            rec.origin = "consolidation".into();
            if existing.contains_key(&rec.uid) {
                skipped += 1;
            } else {
                existing.insert(rec.uid.clone(), rec);
                imported += 1;
            }
        }
        write_records_atomic(&path, &existing)?;
        self.sync_from_jsonl_if_needed(target)?;
        Ok(PackImportResult { imported, skipped })
    }

    pub fn rebuild_project_from_jsonl(&self) -> Result<usize> {
        let target = if self.project_db.is_some() {
            StoreTarget::Project
        } else {
            StoreTarget::Permanent
        };
        let db = self.target_db(target)?;
        db.write(|conn| {
            conn.execute("DELETE FROM items", [])?;
            conn.execute("DELETE FROM items_fts", [])?;
            Ok(())
        })?;
        self.sync_from_jsonl_if_needed(target)
    }

    // ==================== Viewer & Settings Queries ====================

    pub fn viewer_topics(&self) -> Result<Vec<ViewerTopicDto>> {
        let db = self
            .project_db
            .clone()
            .unwrap_or_else(|| self.permanent_db.clone());
        db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, parent_id, name, path, agent_id FROM topics ORDER BY id ASC",
            )?;
            let rows: Vec<(i64, Option<i64>, String, String, String)> = stmt
                .query_map([], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .filter_map(|r| r.ok())
                .collect();

            let mut by_parent: HashMap<Option<i64>, Vec<ViewerTopicDto>> = HashMap::new();
            for (id, pid, name, path, agent_id) in rows {
                by_parent.entry(pid).or_default().push(ViewerTopicDto {
                    id,
                    name,
                    path,
                    agent_id,
                    children: vec![],
                });
            }

            fn build_tree(
                pid: Option<i64>,
                map: &mut HashMap<Option<i64>, Vec<ViewerTopicDto>>,
            ) -> Vec<ViewerTopicDto> {
                let mut nodes = map.remove(&pid).unwrap_or_default();
                for n in &mut nodes {
                    n.children = build_tree(Some(n.id), map);
                }
                nodes
            }

            Ok(build_tree(None, &mut by_parent))
        })
    }

    pub fn viewer_regions(&self) -> Result<Vec<ViewerRegionDto>> {
        let mut counts: HashMap<BrainRegion, (usize, f64, usize, usize, usize)> = HashMap::new();
        for r in BrainRegion::ALL {
            counts.insert(r, (0, 0.0, 0, 0, 0));
        }

        let mut dbs = vec![self.permanent_db.clone()];
        if let Some(ref p) = self.project_db {
            dbs.push(p.clone());
        }

        for db in dbs {
            db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.brain_region, i.trust_score, i.quarantined, i.kind, l.stage
                     FROM items i
                     LEFT JOIN lessons l ON l.item_id = i.id
                     WHERE i.deleted_at IS NULL",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                })?;
                for row in rows.flatten() {
                    let reg = BrainRegion::from_str(&row.0).unwrap_or(BrainRegion::Hippocampus);
                    let entry = counts.get_mut(&reg).unwrap();
                    entry.0 += 1;
                    entry.1 += row.1;
                    if row.2 != 0 {
                        entry.3 += 1;
                    }
                    if row.3 == "warning" || row.2 != 0 {
                        entry.4 += 1;
                    }
                    if matches!(row.4.as_deref(), Some("candidate" | "probationary")) {
                        entry.2 += 1;
                    }
                }
                Ok(())
            })?;
        }

        Ok(BrainRegion::ALL
            .iter()
            .map(|r| {
                let (cnt, sum_t, cand, quar, alerts) = counts[r];
                ViewerRegionDto {
                    region: r.as_str().to_string(),
                    count: cnt,
                    avg_trust: if cnt > 0 { sum_t / cnt as f64 } else { 1.0 },
                    candidate_count: cand,
                    quarantined_count: quar,
                    active_alerts: alerts,
                }
            })
            .collect())
    }

    pub fn viewer_items(
        &self,
        limit: usize,
        offset: usize,
        include_private: bool,
        region_filter: Option<&str>,
    ) -> Result<(usize, Vec<ViewerItemDto>)> {
        let mut all_items = Vec::new();
        let mut seen_uids: HashSet<String> = HashSet::new();
        let mut dbs = vec![(StoreTarget::Permanent, self.permanent_db.clone())];
        if let Some(ref p) = self.project_db {
            dbs.push((StoreTarget::Project, p.clone()));
        }

        for (_target, db) in dbs {
            let chunk: Vec<ViewerItemDto> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.uid, i.kind, i.brain_region, i.title, i.summary_l1, i.content,
                            i.topic_id, t.path, i.agent_id, i.created_at, i.last_accessed,
                            i.tier, i.compression, i.pinned, i.ephemeral, i.event_time, i.expires_at,
                            i.decay_score, i.trust_score, l.stage, l.success_count, l.failure_count,
                            i.sensitivity, m.id, m.kind, m.mime
                     FROM items i
                     LEFT JOIN topics t ON t.id = i.topic_id
                     LEFT JOIN lessons l ON l.item_id = i.id
                     LEFT JOIN media_assets m ON m.item_id = i.id
                     WHERE i.deleted_at IS NULL
                     ORDER BY i.pinned DESC, i.last_accessed DESC",
                )?;
                let rows = stmt.query_map([], |r| {
                    let sens: String = r.get(23)?;
                    let is_secret = sens == "secret";
                    let media_id: Option<i64> = r.get(24)?;
                    let media = if !is_secret {
                        media_id.map(|mid| ViewerMediaDto {
                            id: mid,
                            kind: r.get::<_, Option<String>>(25).unwrap_or_default().unwrap_or_else(|| "image".into()),
                            mime: r.get::<_, Option<String>>(26).unwrap_or_default().unwrap_or_else(|| "application/octet-stream".into()),
                            url: format!("/v1/viewer/media/{mid}"),
                        })
                    } else {
                        None
                    };
                    let title: String = r.get(4)?;
                    let snip: Option<String> = r.get(5)?;
                    let full_text: Option<String> = r.get(6)?;
                    Ok(ViewerItemDto {
                        id: r.get(0)?,
                        uid: r.get(1)?,
                        kind: r.get(2)?,
                        brain_region: r.get(3)?,
                        title: if is_secret { "[secret]".into() } else { title },
                        snippet: if is_secret { None } else { snip },
                        text: if is_secret { None } else { full_text },
                        topic_id: r.get(7)?,
                        path: r.get(8)?,
                        topic_path: r.get(8)?,
                        agent_id: r.get(9)?,
                        ts: r.get(10)?,
                        last_accessed: r.get(11)?,
                        tier: r.get(12)?,
                        compression: r.get(13)?,
                        pinned: r.get(14)?,
                        ephemeral: r.get(15)?,
                        event_time: r.get(16)?,
                        expires_at: r.get(17)?,
                        decay: r.get(18)?,
                        trust_score: r.get(19)?,
                        lesson_stage: r.get(20)?,
                        success_count: r.get(21)?,
                        failure_count: r.get(22)?,
                        sensitivity: sens,
                        media,
                    })
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;

            for it in chunk {
                if !seen_uids.insert(it.uid.clone()) {
                    continue;
                }
                if !include_private && it.sensitivity == "private" {
                    continue;
                }
                if let Some(rf) = region_filter {
                    if rf != "all" && it.brain_region != rf {
                        continue;
                    }
                }
                all_items.push(it);
            }
        }

        let total = all_items.len();
        let sliced = all_items
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect();
        Ok((total, sliced))
    }

    pub fn viewer_edges(&self, min_strength: f64, limit: usize) -> Result<Vec<ViewerEdgeDto>> {
        let db = self
            .project_db
            .clone()
            .unwrap_or_else(|| self.permanent_db.clone());
        db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT src_id, dst_id, weight, rel FROM edges
                 WHERE weight >= ?1 AND valid_until IS NULL
                 ORDER BY weight DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![min_strength, limit as i64], |r| {
                Ok(ViewerEdgeDto {
                    src: r.get(0)?,
                    dst: r.get(1)?,
                    strength: r.get(2)?,
                    rel: Some(r.get(3)?),
                })
            })?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })
    }

    pub fn viewer_stats(&self) -> Result<ViewerStatsDto> {
        let (_, items) = self.viewer_items(50000, 0, true, None)?;
        let links = self.viewer_edges(0.0, 10000)?.len();
        let topics = self.viewer_topics()?.len();
        let mut by_tier: HashMap<String, usize> = HashMap::new();
        let mut by_region: HashMap<String, usize> = HashMap::new();
        for it in &items {
            let bucket = match it.tier.as_str() {
                "core" | "hot" => "hot",
                "active" | "warm" => "warm",
                _ => "cold",
            };
            *by_tier.entry(bucket.into()).or_default() += 1;
            *by_region.entry(it.brain_region.clone()).or_default() += 1;
        }
        Ok(ViewerStatsDto {
            items: items.len(),
            chunks: items.len(),
            links,
            topics,
            by_tier,
            by_region,
        })
    }

    pub fn get_media_path(&self, media_id: i64, thumb: bool) -> Result<Option<(PathBuf, String)>> {
        let mut dbs = Vec::new();
        if let Some(ref p) = self.project_db {
            dbs.push(p.clone());
        }
        dbs.push(self.permanent_db.clone());
        for db in dbs {
            let found: Option<(String, Option<String>, String)> = db.read(|conn| {
                conn.query_row(
                    "SELECT file_path, thumb_path, mime FROM media_assets WHERE id = ?1",
                    params![media_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(Into::into)
            })?;
            if let Some((fp, tp, mime)) = found {
                if thumb {
                    if let Some(t) = tp {
                        let p = PathBuf::from(&t);
                        if p.exists() {
                            return Ok(Some((p, "image/png".into())));
                        }
                    }
                }
                return Ok(Some((PathBuf::from(fp), mime)));
            }
        }
        Ok(None)
    }

    pub fn get_settings_map(&self) -> HashMap<String, Value> {
        self.config.read().to_settings_map()
    }

    pub fn patch_settings(&self, patch: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
        let touches_sleep = patch.keys().any(|k| k.starts_with("sleep."));
        let map = {
            let mut cfg = self.config.write();
            cfg.apply_settings_patch(patch);
            if let Some(ref pd) = self.project_dir {
                cfg.save_atomic(&pd.join("config.toml"))?;
                if touches_sleep {
                    let global_path = self.locira_home.join("config.toml");
                    let mut g_cfg = LociraConfig::load_or_default(&global_path)?;
                    g_cfg.sleep = cfg.sleep.clone();
                    g_cfg.save_atomic(&global_path)?;
                }
            } else {
                cfg.save_atomic(&self.locira_home.join("config.toml"))?;
            }
            cfg.to_settings_map()
        };
        Ok(map)
    }
}

#[async_trait]
impl StorageBackend for DualBrainStore {
    fn has_project(&self) -> bool {
        self.project_db.is_some()
    }

    fn project_uid(&self) -> Option<String> {
        self.project_uid.clone()
    }

    fn known_projects(&self) -> Result<Vec<ProjectEntry>> {
        self.list_projects()
    }

    async fn query_fts(
        &self,
        store: StoreKind,
        query: &str,
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>> {
        let Some(db) = self.db_for(store) else {
            return Ok(Vec::new());
        };
        let fts_query = sanitize_fts_query(query);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }
        let intern_bit = match store {
            StoreKind::Permanent => InternId::Permanent.bit(),
            _ => InternId::Archivist.bit(),
        };
        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let mut stmt = conn.prepare_cached(
                    "SELECT i.id, bm25(items_fts, 3.0, 1.0, 2.0, 1.5, 1.2) AS rank
                     FROM items_fts
                     JOIN items i ON i.id = items_fts.rowid
                     WHERE items_fts MATCH ?1
                       AND i.deleted_at IS NULL
                       AND i.quarantined = 0
                       AND (?2 = 1 OR i.sensitivity = 'normal')
                     ORDER BY rank ASC
                     LIMIT ?3",
                )?;
                let rows = stmt.query_map(
                    params![fts_query, include_private as i64, limit as i64],
                    |r| {
                        let id: i64 = r.get(0)?;
                        let bm25_neg: f64 = r.get(1)?;
                        let score = (1.0 / (1.0 + bm25_neg.abs())).clamp(0.01, 1.0) as f32;
                        Ok(CandidateHit {
                            item_id: id,
                            store,
                            intern_mask: intern_bit,
                            hop_depth: 0,
                            score,
                        })
                    },
                )?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })
        })
        .await?
    }

    async fn query_vec_text(
        &self,
        store: StoreKind,
        vec_i8: &[i8],
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>> {
        let Some(db) = self.db_for(store) else {
            return Ok(Vec::new());
        };
        let q_vec = vec_i8.to_vec();
        let q_bits = quantize_i8_to_bits(&q_vec);
        let intern_bit = match store {
            StoreKind::Permanent => InternId::Permanent.bit(),
            _ => InternId::Associator.bit(),
        };

        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let count: i64 = conn
                    .query_row("SELECT COUNT(*) FROM vec_text", [], |r| r.get(0))
                    .unwrap_or(0);
                if count == 0 {
                    return Ok(Vec::new());
                }

                // Two-level search: 1-bit Hamming shortlist when > 50,000 vectors
                let mut hits: Vec<CandidateHit> = if count > 50_000 {
                    let mut stmt = conn.prepare_cached(
                        "SELECT b.item_id, b.embedding
                         FROM vec_text_bin b
                         JOIN items i ON i.id = b.item_id
                         WHERE i.deleted_at IS NULL AND i.quarantined = 0
                           AND (?1 = 1 OR i.sensitivity = 'normal')",
                    )?;
                    let mut shortlist: Vec<(i64, f32)> = stmt
                        .query_map(params![include_private as i64], |r| {
                            let id: i64 = r.get(0)?;
                            let blob: Vec<u8> = r.get(1)?;
                            Ok((id, hamming_similarity_bits(&q_bits, &blob)))
                        })?
                        .filter_map(|r| r.ok())
                        .collect();
                    shortlist.sort_by(|a, b| {
                        b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    shortlist.truncate(200);

                    let mut out = Vec::with_capacity(shortlist.len());
                    let mut fetch = conn.prepare_cached(
                        "SELECT embedding FROM vec_text WHERE item_id = ?1",
                    )?;
                    for (id, _) in shortlist {
                        if let Ok(blob) = fetch.query_row(params![id], |r| r.get::<_, Vec<u8>>(0)) {
                            let sim = cosine_i8(&q_vec, &bytes_to_i8_vec(&blob));
                            if sim > 0.05 {
                                out.push(CandidateHit {
                                    item_id: id,
                                    store,
                                    intern_mask: intern_bit,
                                    hop_depth: 0,
                                    score: sim,
                                });
                            }
                        }
                    }
                    out
                } else {
                    let mut stmt = conn.prepare_cached(
                        "SELECT v.item_id, v.embedding
                         FROM vec_text v
                         JOIN items i ON i.id = v.item_id
                         WHERE i.deleted_at IS NULL AND i.quarantined = 0
                           AND (?1 = 1 OR i.sensitivity = 'normal')",
                    )?;
                    stmt.query_map(params![include_private as i64], |r| {
                        let id: i64 = r.get(0)?;
                        let blob: Vec<u8> = r.get(1)?;
                        let sim = cosine_i8(&q_vec, &bytes_to_i8_vec(&blob));
                        Ok(CandidateHit {
                            item_id: id,
                            store,
                            intern_mask: intern_bit,
                            hop_depth: 0,
                            score: sim,
                        })
                    })?
                    .filter_map(|r| r.ok())
                    .filter(|h| h.score > 0.05)
                    .collect()
                };

                hits.sort_by(|a, b| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                hits.truncate(limit);
                Ok(hits)
            })
        })
        .await?
    }

    async fn query_vec_visual(
        &self,
        store: StoreKind,
        vec_i8: &[i8],
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>> {
        let Some(db) = self.db_for(store) else {
            return Ok(Vec::new());
        };
        let q_vec = vec_i8.to_vec();
        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let mut stmt = conn.prepare_cached(
                    "SELECT v.item_id, v.embedding
                     FROM vec_visual v
                     JOIN items i ON i.id = v.item_id
                     WHERE i.deleted_at IS NULL AND i.quarantined = 0
                       AND (?1 = 1 OR i.sensitivity = 'normal')",
                )?;
                let mut hits: Vec<CandidateHit> = stmt
                    .query_map(params![include_private as i64], |r| {
                        let id: i64 = r.get(0)?;
                        let blob: Vec<u8> = r.get(1)?;
                        let sim = cosine_i8(&q_vec, &bytes_to_i8_vec(&blob));
                        Ok(CandidateHit {
                            item_id: id,
                            store,
                            intern_mask: InternId::Visual.bit(),
                            hop_depth: 0,
                            score: sim,
                        })
                    })?
                    .filter_map(|r| r.ok())
                    .filter(|h| h.score > 0.05)
                    .collect();
                hits.sort_by(|a, b| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                hits.truncate(limit);
                Ok(hits)
            })
        })
        .await?
    }

    async fn traverse_edges(
        &self,
        store: StoreKind,
        seeds: &[i64],
        hops: u8,
        limit: usize,
    ) -> Result<Vec<GraphHit>> {
        let Some(db) = self.db_for(store) else {
            return Ok(Vec::new());
        };
        if seeds.is_empty() || hops == 0 {
            return Ok(Vec::new());
        }
        let seeds_owned = seeds.to_vec();
        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let mut frontier = seeds_owned;
                let mut seen: HashSet<i64> = frontier.iter().copied().collect();
                let mut out = Vec::new();
                let mut stmt = conn.prepare_cached(
                    "SELECT src_id, dst_id, rel, weight FROM edges
                     WHERE (src_id = ?1 OR dst_id = ?1) AND valid_until IS NULL",
                )?;

                for hop in 1..=hops {
                    let mut next_frontier = Vec::new();
                    for &node in &frontier {
                        let rows = stmt.query_map(params![node], |r| {
                            let s: i64 = r.get(0)?;
                            let d: i64 = r.get(1)?;
                            let rel_str: String = r.get(2)?;
                            let w: f64 = r.get(3)?;
                            let nb = if s == node { d } else { s };
                            Ok((node, nb, rel_str, w as f32))
                        })?;
                        for row in rows.flatten() {
                            if let Some(rel) = EdgeRel::from_str(&row.2) {
                                out.push(GraphHit {
                                    item_id: row.0,
                                    neighbor_id: row.1,
                                    rel,
                                    weight: row.3,
                                    hop_depth: hop,
                                });
                                if seen.insert(row.1) {
                                    next_frontier.push(row.1);
                                }
                                if out.len() >= limit {
                                    return Ok(out);
                                }
                            }
                        }
                    }
                    if next_frontier.is_empty() {
                        break;
                    }
                    frontier = next_frontier;
                }
                Ok(out)
            })
        })
        .await?
    }

    async fn query_historian(
        &self,
        store: StoreKind,
        query: &str,
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>> {
        let Some(db) = self.db_for(store) else {
            return Ok(Vec::new());
        };
        let now = Utc::now().timestamp();
        let terms: Vec<String> = query
            .split_whitespace()
            .filter(|t| t.len() >= 3)
            .map(|t| t.to_ascii_lowercase())
            .take(5)
            .collect();

        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let mut stmt = conn.prepare_cached(
                    "SELECT i.id, i.ephemeral, i.event_time, i.created_at, i.title, l.stage
                     FROM items i
                     LEFT JOIN lessons l ON l.item_id = i.id
                     WHERE i.deleted_at IS NULL
                       AND i.quarantined = 0
                       AND (?1 = 1 OR i.sensitivity = 'normal')
                       AND (i.ephemeral = 1 OR i.kind IN ('episode','decision','playbook','lesson'))
                     ORDER BY i.last_accessed DESC
                     LIMIT 60",
                )?;
                let mut hits: Vec<CandidateHit> = stmt
                    .query_map(params![include_private as i64], |r| {
                        let id: i64 = r.get(0)?;
                        let eph: i64 = r.get(1)?;
                        let ev: Option<i64> = r.get(2)?;
                        let created: i64 = r.get(3)?;
                        let title: String = r.get(4)?;
                        let stage: Option<String> = r.get(5)?;
                        Ok((id, eph, ev, created, title, stage))
                    })?
                    .filter_map(|r| r.ok())
                    .map(|(id, eph, ev, created, title, stage)| {
                        let t_low = title.to_ascii_lowercase();
                        let term_boost = if terms.iter().any(|t| t_low.contains(t)) {
                            0.35_f32
                        } else {
                            0.0_f32
                        };
                        let comet_boost = if eph == 1 {
                            ev.map(|e| {
                                let dt = (now - e).abs() as f32 / 86400.0;
                                if dt <= 7.0 {
                                    0.45 * (1.0 - dt / 8.0)
                                } else {
                                    0.05
                                }
                            })
                            .unwrap_or(0.1)
                        } else {
                            0.0
                        };
                        let age_days = ((now - created).max(0) as f32) / 86400.0;
                        let recency = (-age_days / 30.0).exp() * 0.35;
                        let stage_boost = match stage.as_deref() {
                            Some("graduated") => 0.25,
                            Some("probationary") => 0.15,
                            _ => 0.05,
                        };
                        CandidateHit {
                            item_id: id,
                            store,
                            intern_mask: InternId::Historian.bit(),
                            hop_depth: 0,
                            score: (term_boost + comet_boost + recency + stage_boost).clamp(0.05, 1.0),
                        }
                    })
                    .collect();

                hits.sort_by(|a, b| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                hits.truncate(limit);
                Ok(hits)
            })
        })
        .await?
    }

    async fn query_auditor(
        &self,
        store: StoreKind,
        candidate_ids: &[i64],
    ) -> Result<Vec<CandidateHit>> {
        let Some(db) = self.db_for(store) else {
            return Ok(Vec::new());
        };
        let cands = candidate_ids.to_vec();
        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let mut out = Vec::new();
                // Surface active warnings or core rules
                let mut wstmt = conn.prepare_cached(
                    "SELECT id, trust_score FROM items
                     WHERE deleted_at IS NULL AND quarantined = 0
                       AND kind IN ('warning','rule')
                     ORDER BY pinned DESC, trust_score DESC LIMIT 8",
                )?;
                let rows = wstmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))?;
                for (id, trust) in rows.flatten() {
                    out.push(CandidateHit {
                        item_id: id,
                        store,
                        intern_mask: InternId::Auditor.bit(),
                        hop_depth: 0,
                        score: (trust as f32) * 0.75,
                    });
                }

                // Surface graduated playbooks linked to candidate items
                if !cands.is_empty() {
                    let mut estmt = conn.prepare_cached(
                        "SELECT e.src_id, e.dst_id FROM edges e
                         WHERE (e.src_id = ?1 OR e.dst_id = ?1) AND e.rel IN ('fixes','caused_by')",
                    )?;
                    for cid in cands.iter().take(8) {
                        let erows = estmt.query_map(params![cid], |r| {
                            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
                        })?;
                        for (s, d) in erows.flatten() {
                            let target_id = if s == *cid { d } else { s };
                            out.push(CandidateHit {
                                item_id: target_id,
                                store,
                                intern_mask: InternId::Auditor.bit(),
                                hop_depth: 1,
                                score: 0.70,
                            });
                        }
                    }
                }
                Ok(out)
            })
        })
        .await?
    }

    async fn hydrate_items(
        &self,
        keys: &[(StoreKind, i64)],
        include_history: bool,
    ) -> Result<Vec<HydratedItem>> {
        let mut by_store: HashMap<StoreKind, Vec<i64>> = HashMap::new();
        for &(sk, id) in keys {
            by_store.entry(sk).or_default().push(id);
        }
        let mut results = Vec::new();
        for (sk, ids) in by_store {
            if let Some(db) = self.db_for(sk) {
                let target = match sk {
                    StoreKind::Permanent => StoreTarget::Permanent,
                    StoreKind::Project | StoreKind::CrossProject(_) => StoreTarget::Project,
                };
                let mut part = tokio::task::spawn_blocking(move || {
                    hydrate_from_db(&db, target, &ids, include_history)
                })
                .await??;
                results.append(&mut part);
            }
        }
        Ok(results)
    }

    async fn check_file_anchors_for_items(&self, keys: &[(StoreKind, i64)]) -> Result<()> {
        let now = Utc::now().timestamp();
        for &(sk, item_id) in keys {
            if let Some(db) = self.db_for(sk) {
                let anchors: Vec<(i64, String, String)> = db.read(|conn| {
                    let mut stmt = conn.prepare_cached(
                        "SELECT id, file_path, sha256 FROM file_anchors WHERE item_id = ?1",
                    )?;
                    let rows = stmt.query_map(params![item_id], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?;
                    Ok(rows.filter_map(|r| r.ok()).collect())
                })?;

                for (aid, fp, old_sha) in anchors {
                    let (status, changed) = match file_sha256(Path::new(&fp)) {
                        Ok(cur) if cur == old_sha => ("fresh", false),
                        Ok(_) => ("changed", true),
                        Err(_) => ("missing", true),
                    };
                    db.write(|conn| {
                        conn.execute(
                            "UPDATE file_anchors SET status = ?1, last_checked_at = ?2 WHERE id = ?3",
                            params![status, now, aid],
                        )?;
                        if changed {
                            conn.execute(
                                "UPDATE items SET freshness = 'anchor_changed' WHERE id = ?1 AND freshness = 'fresh'",
                                params![item_id],
                            )?;
                        }
                        Ok(())
                    })?;
                }
            }
        }
        Ok(())
    }

    async fn filter_session_delta(
        &self,
        session_id: &str,
        items: &[(i64, String, u8)],
    ) -> Result<Vec<i64>> {
        let Some(db) = self.project_db.clone() else {
            return Ok(Vec::new());
        };
        let sid = session_id.to_string();
        let items_owned = items.to_vec();
        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let mut stmt = conn.prepare_cached(
                    "SELECT content_hash, compression_level FROM session_deliveries
                     WHERE session_id = ?1 AND item_id = ?2",
                )?;
                let mut omitted = Vec::new();
                for (id, hash, lvl) in items_owned {
                    if let Ok((prev_hash, prev_lvl)) = stmt.query_row(params![sid, id], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    }) {
                        let prev_rank = CompressionLevel::from_str(&prev_lvl)
                            .map(|c| c.rank())
                            .unwrap_or(0);
                        if prev_hash == hash && prev_rank >= lvl {
                            omitted.push(id);
                        }
                    }
                }
                Ok(omitted)
            })
        })
        .await?
    }

    async fn record_session_deliveries(
        &self,
        session_id: &str,
        deliveries: &[(i64, String, String)],
    ) -> Result<()> {
        let Some(db) = self.project_db.clone() else {
            return Ok(());
        };
        let now = Utc::now().timestamp();
        let sid = session_id.to_string();
        let puid = self.project_uid.clone();
        let del = deliveries.to_vec();
        tokio::task::spawn_blocking(move || {
            db.write(|conn| {
                let tx = conn.transaction()?;
                tx.execute(
                    "INSERT INTO sessions(session_id, agent_id, project_uid, created_at, last_seen)
                     VALUES (?1, 'agent', ?2, ?3, ?3)
                     ON CONFLICT(session_id) DO UPDATE SET last_seen = excluded.last_seen",
                    params![sid, puid, now],
                )?;
                for (item_id, hash, lvl) in del {
                    tx.execute(
                        "INSERT INTO session_deliveries(session_id, item_id, content_hash, compression_level, delivered_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(session_id, item_id) DO UPDATE SET
                            content_hash = excluded.content_hash,
                            compression_level = excluded.compression_level,
                            delivered_at = excluded.delivered_at",
                        params![sid, item_id, hash, lvl, now],
                    )?;
                }
                tx.commit()?;
                Ok(())
            })
        })
        .await?
    }

    async fn record_evidence(&self, req: EvidenceRequest) -> Result<MasteryTransition> {
        let db = self.target_db(req.store)?;
        let cfg = self.config.read().clone();
        let now = Utc::now().timestamp();
        let puid = self.project_uid.clone();

        let (uid, old_stage, new_stage, trust, succ, fail, dist_s, dist_p, quar, new_region, should_promote) =
            db.write(|conn| {
                let tx = conn.transaction()?;
                let (uid, old_trust, kind_str, mod_str, pinned, eph): (String, f64, String, String, i64, i64) = tx.query_row(
                    "SELECT uid, trust_score, kind, modality, pinned, ephemeral FROM items WHERE id = ?1",
                    params![req.item_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                )?;

                let (old_stage_s, scope_s): (String, String) = tx.query_row(
                    "SELECT stage, scope FROM lessons WHERE item_id = ?1",
                    params![req.item_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let old_stage = LessonStage::from_str(&old_stage_s).unwrap_or(LessonStage::Candidate);

                tx.execute(
                    "INSERT INTO evidence_log(lesson_id, project_uid, session_id, outcome, note, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![req.item_id, puid, req.session_id, req.outcome.as_str(), req.note, now],
                )?;

                let succ: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM evidence_log WHERE lesson_id = ?1 AND outcome = 'success'",
                    params![req.item_id],
                    |r| r.get(0),
                )?;
                let fail: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM evidence_log WHERE lesson_id = ?1 AND outcome = 'failure'",
                    params![req.item_id],
                    |r| r.get(0),
                )?;
                let dist_s: i64 = tx.query_row(
                    "SELECT COUNT(DISTINCT session_id) FROM evidence_log WHERE lesson_id = ?1 AND outcome = 'success'",
                    params![req.item_id],
                    |r| r.get(0),
                )?;
                let dist_p: i64 = tx
                    .query_row(
                        "SELECT COUNT(DISTINCT COALESCE(project_uid, 'local')) FROM evidence_log WHERE lesson_id = ?1 AND outcome = 'success'",
                        params![req.item_id],
                        |r| r.get(0),
                    )
                    .unwrap_or(1);

                let new_trust = update_trust(old_trust, req.outcome);
                let (new_stage, quar) = evaluate_mastery_stage(
                    old_stage,
                    succ,
                    fail,
                    dist_s,
                    new_trust,
                    &cfg.mastery,
                );

                let kind = ItemKind::from_str(&kind_str).unwrap_or(ItemKind::Playbook);
                let modality = Modality::from_str(&mod_str).unwrap_or(Modality::Text);
                let effective_store = if new_stage == LessonStage::Graduated && scope_s == "universal" {
                    StoreTarget::Permanent
                } else {
                    req.store
                };
                let region = assign_brain_region(
                    kind,
                    modality,
                    effective_store,
                    Some(new_stage),
                    quar,
                    new_trust,
                    eph != 0,
                    pinned != 0,
                    None,
                );

                tx.execute(
                    "UPDATE lessons SET
                        stage = ?1,
                        success_count = ?2,
                        failure_count = ?3,
                        distinct_sessions = ?4,
                        distinct_projects = ?5,
                        last_verified_at = ?6
                     WHERE item_id = ?7",
                    params![
                        new_stage.as_str(),
                        succ,
                        fail,
                        dist_s,
                        dist_p,
                        now,
                        req.item_id
                    ],
                )?;

                tx.execute(
                    "UPDATE items SET
                        trust_score = ?1,
                        quarantined = ?2,
                        brain_region = ?3,
                        updated_at = ?4
                     WHERE id = ?5",
                    params![new_trust, quar as i64, region.as_str(), now, req.item_id],
                )?;

                let promote = req.store == StoreTarget::Project
                    && new_stage == LessonStage::Graduated
                    && old_stage != LessonStage::Graduated
                    && !quar;

                tx.commit()?;
                Ok((
                    uid,
                    old_stage,
                    new_stage,
                    new_trust,
                    succ,
                    fail,
                    dist_s,
                    dist_p,
                    quar,
                    region,
                    promote,
                ))
            })?;

        if should_promote {
            self.promote_project_lesson_to_permanent(req.item_id)?;
        }

        Ok(MasteryTransition {
            item_id: req.item_id,
            uid,
            old_stage,
            new_stage,
            trust_score: trust,
            success_count: succ,
            failure_count: fail,
            distinct_sessions: dist_s,
            distinct_projects: dist_p,
            graduated_to_permanent: should_promote,
            quarantined: quar,
            brain_region: new_region,
        })
    }

    async fn register_cross_project_store(&self, project: &ProjectEntry) -> Result<Option<u16>> {
        {
            let guard = self.cross_dbs.read();
            if let Some((idx, _)) = guard
                .iter()
                .enumerate()
                .find(|(_, (u, _))| u == &project.uid)
            {
                return Ok(Some(idx as u16));
            }
        }

        let mem_path = PathBuf::from(&project.root_path)
            .join(".locira")
            .join("memory.db");
        if !mem_path.exists() {
            return Ok(None);
        }
        let db = Arc::new(SqliteDb::open(&mem_path, "project", Some(&project.uid))?);
        let mut guard = self.cross_dbs.write();
        let slot = guard.len() as u16;
        guard.push((project.uid.clone(), db));
        Ok(Some(slot))
    }

    async fn bump_access_counts(&self, keys: &[(StoreTarget, i64)]) -> Result<()> {
        let now = Utc::now().timestamp();
        for &(target, id) in keys {
            if let Ok(db) = self.target_db(target) {
                let _ = db.write(|conn| {
                    conn.execute(
                        "UPDATE items SET access_count = access_count + 1, last_accessed = ?1 WHERE id = ?2",
                        params![now, id],
                    )?;
                    Ok(())
                });
            }
        }
        Ok(())
    }
}

fn hydrate_from_db(
    db: &SqliteDb,
    store: StoreTarget,
    ids: &[i64],
    include_history: bool,
) -> Result<Vec<HydratedItem>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    db.read(|conn| {
        let mut out = Vec::with_capacity(ids.len());
        let mut stmt = conn.prepare_cached(
            "SELECT i.id, i.uid, i.project_uid, i.kind, i.modality, i.origin,
                    i.title, i.content, i.summary_l0, i.summary_l1, i.content_hash,
                    i.topic_id, t.path, i.brain_region, i.agent_id, i.branch,
                    i.tier, i.compression, i.pinned, i.ephemeral, i.event_time, i.expires_at,
                    i.sensitivity, i.freshness, i.superseded_by, i.valid_from, i.valid_until,
                    i.trust_score, i.quarantined, i.access_count, i.salience_score, i.decay_score,
                    i.created_at, i.updated_at, i.last_accessed
             FROM items i
             LEFT JOIN topics t ON t.id = i.topic_id
             WHERE i.id = ?1 AND i.deleted_at IS NULL",
        )?;

        let mut l_stmt = conn.prepare_cached(
            "SELECT scope, stage, trigger_pattern, procedure_text, anti_pattern, verification_check,
                    success_count, failure_count, distinct_sessions, distinct_projects,
                    graduated_at, last_verified_at
             FROM lessons WHERE item_id = ?1",
        )?;

        let mut m_stmt = conn.prepare_cached(
            "SELECT id, item_id, kind, mime, file_path, sha256, phash, width, height, duration_ms,
                    thumb_path, ocr_text, transcript_text, exif_json, parent_asset_id, timestamp_ms
             FROM media_assets WHERE item_id = ?1",
        )?;

        let mut a_stmt = conn.prepare_cached(
            "SELECT id, item_id, file_path, sha256, last_checked_at, status
             FROM file_anchors WHERE item_id = ?1",
        )?;

        for &id in ids {
            let item_opt = stmt
                .query_row(params![id], |r| {
                    let kind_s: String = r.get(3)?;
                    let mod_s: String = r.get(4)?;
                    let orig_s: String = r.get(5)?;
                    let reg_s: String = r.get(13)?;
                    let comp_s: String = r.get(17)?;
                    let sens_s: String = r.get(22)?;
                    let fresh_s: String = r.get(23)?;
                    Ok(HydratedItem {
                        id: r.get(0)?,
                        uid: r.get(1)?,
                        store,
                        project_uid: r.get(2)?,
                        kind: ItemKind::from_str(&kind_s).unwrap_or(ItemKind::Fact),
                        modality: Modality::from_str(&mod_s).unwrap_or(Modality::Text),
                        origin: Origin::from_str(&orig_s).unwrap_or(Origin::AgentInferred),
                        title: r.get(6)?,
                        content: r.get::<_, Option<String>>(7)?.unwrap_or_default(),
                        summary_l0: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                        summary_l1: r.get::<_, Option<String>>(9)?.unwrap_or_default(),
                        content_hash: r.get(10)?,
                        topic_id: r.get(11)?,
                        topic_path: r.get(12)?,
                        brain_region: BrainRegion::from_str(&reg_s).unwrap_or(BrainRegion::Hippocampus),
                        agent_id: r.get(14)?,
                        branch: r.get(15)?,
                        tier: r.get(16)?,
                        compression: CompressionLevel::from_str(&comp_s).unwrap_or(CompressionLevel::L2),
                        pinned: r.get::<_, i64>(18)? != 0,
                        ephemeral: r.get::<_, i64>(19)? != 0,
                        event_time: r.get(20)?,
                        expires_at: r.get(21)?,
                        sensitivity: Sensitivity::from_str(&sens_s).unwrap_or(Sensitivity::Normal),
                        freshness: Freshness::from_str(&fresh_s).unwrap_or(Freshness::Fresh),
                        superseded_by: r.get(24)?,
                        valid_from: r.get(25)?,
                        valid_until: r.get(26)?,
                        trust_score: r.get(27)?,
                        quarantined: r.get::<_, i64>(28)? != 0,
                        access_count: r.get(29)?,
                        salience_score: r.get(30)?,
                        decay_score: r.get(31)?,
                        created_at: r.get(32)?,
                        updated_at: r.get(33)?,
                        last_accessed: r.get(34)?,
                        lesson: None,
                        media: None,
                        anchors: vec![],
                    })
                })
                .optional()?;

            if let Some(mut it) = item_opt {
                if !include_history && it.freshness == Freshness::Superseded {
                    continue;
                }
                it.lesson = l_stmt
                    .query_row(params![id], |r| {
                        let sc: String = r.get(0)?;
                        let st: String = r.get(1)?;
                        Ok(LessonRecord {
                            scope: LessonScope::from_str(&sc).unwrap_or(LessonScope::Project),
                            stage: LessonStage::from_str(&st).unwrap_or(LessonStage::Candidate),
                            trigger_pattern: r.get(2)?,
                            procedure_text: r.get(3)?,
                            anti_pattern: r.get(4)?,
                            verification_check: r.get(5)?,
                            success_count: r.get(6)?,
                            failure_count: r.get(7)?,
                            distinct_sessions: r.get(8)?,
                            distinct_projects: r.get(9)?,
                            graduated_at: r.get(10)?,
                            last_verified_at: r.get(11)?,
                        })
                    })
                    .optional()?;

                it.media = m_stmt
                    .query_row(params![id], |r| {
                        Ok(MediaAsset {
                            id: r.get(0)?,
                            item_id: r.get(1)?,
                            kind: r.get(2)?,
                            mime: r.get(3)?,
                            file_path: r.get(4)?,
                            sha256: r.get(5)?,
                            phash: r.get(6)?,
                            width: r.get(7)?,
                            height: r.get(8)?,
                            duration_ms: r.get(9)?,
                            thumb_path: r.get(10)?,
                            ocr_text: r.get(11)?,
                            transcript_text: r.get(12)?,
                            exif_json: r.get(13)?,
                            parent_asset_id: r.get(14)?,
                            timestamp_ms: r.get(15)?,
                        })
                    })
                    .optional()?;

                it.anchors = a_stmt
                    .query_map(params![id], |r| {
                        Ok(FileAnchor {
                            id: r.get(0)?,
                            item_id: r.get(1)?,
                            file_path: r.get(2)?,
                            sha256: r.get(3)?,
                            last_checked_at: r.get(4)?,
                            status: r.get(5)?,
                        })
                    })?
                    .filter_map(|r| r.ok())
                    .collect();

                out.push(it);
            }
        }
        Ok(out)
    })
}

fn ensure_topic_tx(tx: &Connection, path: &str, agent_id: &str, now: i64) -> Result<i64> {
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        anyhow::bail!("empty topic path");
    }
    let mut parent_id: Option<i64> = None;
    let mut accum = String::new();
    for seg in trimmed.split('/') {
        if !accum.is_empty() {
            accum.push('/');
        }
        accum.push_str(seg);
        if let Some(id) = tx
            .query_row(
                "SELECT id FROM topics WHERE path = ?1",
                params![accum],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
        {
            parent_id = Some(id);
        } else {
            tx.execute(
                "INSERT INTO topics(parent_id, name, path, agent_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![parent_id, seg, accum, agent_id, now],
            )?;
            parent_id = Some(tx.last_insert_rowid());
        }
    }
    Ok(parent_id.unwrap())
}

fn sanitize_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|t| t.len() >= 2)
        .map(|t| format!("\"{t}\""))
        .take(10)
        .collect();
    tokens.join(" OR ")
}

fn make_summary_l0(title: &str, body: &str) -> String {
    let first_line = body.lines().next().unwrap_or("").trim();
    let combined = format!("{title}: {first_line}");
    combined.chars().take(100).collect()
}

fn make_summary_l1(body: &str) -> String {
    body.chars().take(360).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dual_brain_mastery_gate_and_permanent_promotion() {
        let base = std::env::temp_dir().join(format!("locira_test_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "demo-proj", Some("test")).unwrap();

        // Record lesson (1st success -> candidate in hippocampus)
        let (target, id, _uid, stage1) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Check API keys first".into(),
                    trigger_pattern: "editing frontend".into(),
                    procedure_text: "read backend route".into(),
                    anti_pattern: Some("guessing keys".into()),
                    verification_check: Some("200 OK".into()),
                    scope: LessonScope::Universal,
                    topic_path: Some("workflows/api".into()),
                    session_id: "sess_1".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();
        assert_eq!(target, StoreTarget::Project);
        assert_eq!(stage1, LessonStage::Candidate);

        // 2nd success in new session -> probationary (still NOT in permanent brain)
        let tr2 = store
            .record_evidence(EvidenceRequest {
                item_id: id,
                store: StoreTarget::Project,
                session_id: "sess_2".into(),
                outcome: Outcome::Success,
                note: None,
            })
            .await
            .unwrap();
        assert_eq!(tr2.new_stage, LessonStage::Probationary);
        assert!(!tr2.graduated_to_permanent);

        // 3rd success -> graduated & promoted into Permanent Brain Basal Ganglia!
        let tr3 = store
            .record_evidence(EvidenceRequest {
                item_id: id,
                store: StoreTarget::Project,
                session_id: "sess_3".into(),
                outcome: Outcome::Success,
                note: None,
            })
            .await
            .unwrap();
        assert_eq!(tr3.new_stage, LessonStage::Graduated);
        assert!(tr3.graduated_to_permanent);
        assert_eq!(tr3.brain_region, BrainRegion::BasalGanglia);

        // Verify Permanent Brain now holds the graduated lesson
        let perm_hits = store
            .query_fts(StoreKind::Permanent, "Check API keys", 5, false)
            .await
            .unwrap();
        assert!(!perm_hits.is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn sleep_llm_consolidation_and_offline_fallback() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let base = std::env::temp_dir().join(format!("locira_sleep_llm_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "sleep-proj", None).unwrap();
        let (_, id1, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Database config".into(),
                    content: "Always open SQLite with WAL mode.".into(),
                    permanent: false,
                    topic_path: None,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: None,
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();
        let (_, id2, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Concurrent readers".into(),
                    content: "Multiple reader pools avoid write locks.".into(),
                    permanent: false,
                    topic_path: None,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: None,
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();

        // Spin up isolated mock OpenAI-compatible Switchyard server
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload = serde_json::json!({
            "items": [
                {
                    "id": id1,
                    "kind": "rule",
                    "brain_region": "pfc",
                    "summary_l0": "Enable WAL mode",
                    "summary_l1": "Open SQLite with WAL journal mode.",
                    "topic_path": "storage/sqlite"
                },
                {
                    "id": id2,
                    "kind": "fact",
                    "brain_region": "neocortex",
                    "summary_l0": "Use read pools",
                    "summary_l1": "Multiple reader connections prevent contention.",
                    "topic_path": "storage/sqlite"
                }
            ],
            "edges": [
                { "src_id": id1, "dst_id": id2, "rel": "supports", "weight": 0.9 }
            ],
            "lessons": [
                {
                    "title": "Use WAL with read-only pool",
                    "trigger_pattern": "configuring concurrent sqlite",
                    "procedure_text": "Enable WAL mode and use separate RO connections",
                    "anti_pattern": "Single shared connection",
                    "topic_path": "storage/sqlite",
                    "scope": "universal"
                }
            ]
        });
        let resp_body = serde_json::json!({
            "choices": [{ "message": { "content": payload.to_string() } }]
        })
        .to_string();

        let srv = tokio::spawn(async move {
            if let Ok((mut s, _)) = listener.accept().await {
                let mut buf = vec![0u8; 8192];
                let _ = s.read(&mut buf).await;
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = s.write_all(http.as_bytes()).await;
            }
        });

        let mut patch = HashMap::new();
        patch.insert("sleep.provider".into(), serde_json::json!("switchyard"));
        patch.insert("sleep.model".into(), serde_json::json!("qwen4"));
        patch.insert(
            "sleep.api_base".into(),
            serde_json::json!(format!("http://{addr}/v1")),
        );
        store.patch_settings(&patch).unwrap();
        // Verify global config persistence when project patch touches sleep.*
        let global_cfg = LociraConfig::load_or_default(&home.join("config.toml")).unwrap();
        assert_eq!(global_cfg.sleep.provider, "switchyard");
        assert_eq!(global_cfg.sleep.model, "qwen4");

        let (rep, _nodes, edges) = store.run_sleep_consolidation_async().await.unwrap();
        srv.await.unwrap();
        assert!(rep.sleep_warning.is_none());
        assert_eq!(rep.llm_items_processed, 2);
        assert_eq!(rep.llm_lessons_extracted, 1);
        assert!(rep.links_created >= 1);
        assert!(!edges.is_empty());

        // Extracted lesson MUST enter as Candidate (Mastery Gate preserved)
        let lessons = store.list_lessons(StoreTarget::Project).unwrap();
        assert_eq!(lessons.len(), 1);
        assert_eq!(lessons[0].1.stage, LessonStage::Candidate);

        // Verify graceful fallback if endpoint is closed
        let mut bad_patch = HashMap::new();
        bad_patch.insert("sleep.model".into(), serde_json::json!("qwen4-next"));
        store.patch_settings(&bad_patch).unwrap();
        let (fallback_rep, _, _) = store.run_sleep_consolidation_async().await.unwrap();
        assert!(fallback_rep.sleep_warning.is_some());

        let _ = std::fs::remove_dir_all(&base);
    }
}
