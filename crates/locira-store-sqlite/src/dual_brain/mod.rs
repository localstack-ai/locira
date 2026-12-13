mod attention_store;
mod curiosity_self;

use crate::jsonl::{
    append_record_atomic, file_sha256, read_records_dedup, str_sha256, write_records_atomic,
    JsonlLesson, JsonlRecord,
};
use crate::pack::{PackImportResult};
use crate::pool::SqliteDb;
use anyhow::{Context, Result};
use async_trait::async_trait;
use chrono::Utc;
use locira_core::attention;
use locira_core::belief::{extract_belief_triples, values_conflict};
use locira_core::config::LociraConfig;
use locira_core::mastery::{compute_salience, evaluate_mastery_stage, update_trust};
use locira_core::region::{assign_brain_region, classify_content_kind_and_region};
use locira_core::rsi::{
    default_template_for_tier, evaluate_promotion_gate, optimize_intern_weights_cpu,
    InternFeedbackSignal,
};
use locira_core::scrubber::scrub_secrets;
use locira_core::sleep_llm::{consolidate_batch_with_options, SleepItemInput};
use locira_core::traits::{InferenceProvider, StorageBackend};
use locira_core::types::{
    AttentionDispatchResult, AttentionItem, AttentionKind, AttentionStatus, AutonomyLevel,
    BeliefTriple, BrainRegion, CandidateHit, CapabilityTier, CompressionLevel, CuriosityStatus,
    DiscoveryItem, EdgeRel, EvidenceRequest, FailureClass, FileAnchor, Freshness, GraphHit,
    HarnessProfile, HydratedItem, InternId, ItemKind, LessonRecord, LessonScope, LessonStage,
    MasteryTransition, MediaAsset, Modality, OpenSimProblemRequest, Origin, Outcome, ProjectEntry,
    QuantizedVec384, QuantizedVec512, RecallTraceRecord, RecordLessonRequest,
    RecordSimAttemptRequest, RememberRequest, RsiGateDecision, RsiGateInput,
    RsiPruneRecommendation, RsiRunRecord, SelfProfile, SelfTrait, Sensitivity, SimAttempt,
    SimMergeReport, SimProblem, SimProblemRecord, SimProblemStatus, SleepReport, StoreKind,
    StoreTarget, VerifySimAttemptRequest,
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
    pub freshness: String,
    pub valid_from: i64,
    pub valid_until: Option<i64>,
    pub superseded_by: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    pub media: Option<ViewerMediaDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReindexReport {
    pub permanent_reindexed: usize,
    pub project_reindexed: usize,
    pub elapsed_ms: f64,
    pub embed_model_id: String,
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
                if cfg.attention.executor == "none"
                    && (global_cfg.attention.executor != "none"
                        || global_cfg.attention.default_autonomy != "notify")
                {
                    cfg.attention = global_cfg.attention.clone();
                }
                if cfg.inference.provider == "cpu_builtin" && global_cfg.inference.provider != "cpu_builtin" {
                    cfg.inference = global_cfg.inference.clone();
                }
                if cfg.rsi.auto_apply_cpu_weights != global_cfg.rsi.auto_apply_cpu_weights {
                    cfg.rsi = global_cfg.rsi.clone();
                }
                if !cfg.ambient.enabled && global_cfg.ambient.enabled {
                    cfg.ambient = global_cfg.ambient.clone();
                }
                if !cfg.curiosity.enabled && global_cfg.curiosity.enabled {
                    cfg.curiosity = global_cfg.curiosity.clone();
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

        let _ = store.ensure_default_harness_profiles();
        let _ = store.ensure_self_temperament();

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
        let mut cfg = if cfg_path.exists() {
            LociraConfig::load_or_default(&cfg_path)?
        } else {
            let mut inherited = LociraConfig::load_or_default(&locira_home.join("config.toml"))?;
            inherited.project.uid.clear();
            inherited
        };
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

    pub fn unregister_project(&self, uid: &str) -> Result<bool> {
        self.permanent_db.write(|conn| {
            let changed = conn.execute("DELETE FROM projects WHERE uid = ?1", params![uid])?;
            Ok(changed > 0)
        })
    }

    pub fn project_store_counts(&self) -> (usize, usize) {
        let Some(ref db) = self.project_db else {
            return (0, 0);
        };
        db.read(|conn| {
            let items: usize = conn
                .query_row(
                    "SELECT COUNT(*) FROM items WHERE deleted_at IS NULL",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            let links: usize = conn
                .query_row(
                    "SELECT COUNT(*) FROM edges WHERE valid_until IS NULL",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            Ok((items, links))
        })
        .unwrap_or((0, 0))
    }

    pub fn permanent_store_counts(&self) -> (usize, usize) {
        self.permanent_db
            .read(|conn| {
                let items: usize = conn
                    .query_row(
                        "SELECT COUNT(*) FROM items WHERE deleted_at IS NULL",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                    .max(0) as usize;
                let links: usize = conn
                    .query_row(
                        "SELECT COUNT(*) FROM edges WHERE valid_until IS NULL",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                    .max(0) as usize;
                Ok((items, links))
            })
            .unwrap_or((0, 0))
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

        let init_trust = if req.origin == Origin::SelfResearched {
            self.config
                .read()
                .curiosity
                .initial_research_trust
                .clamp(0.1, 1.0)
        } else {
            1.0
        };

        let region = assign_brain_region(
            req.kind,
            req.modality,
            target,
            None,
            false,
            init_trust,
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

        let (item_id, superseded_uids) = db.write(|conn| {
            let tx = conn.transaction()?;
            let mut superseded_uids: Vec<String> = Vec::new();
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
                    ?20, 'fresh', ?21, ?22, 0,
                    0, ?23, 0.0, ?24, ?25, ?26, ?27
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
                    init_trust,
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

            // Pillar 4: Bi-Temporal belief extraction & contradiction supersession
            if matches!(
                req.kind,
                ItemKind::Fact | ItemKind::Decision | ItemKind::Preference | ItemKind::Rule | ItemKind::ProjectRef
            ) {
                let triples = extract_belief_triples(&clean_title, &clean_content);
                for tr in triples {
                    let mut existing_stmt = tx.prepare(
                        "SELECT id, item_id, object_val FROM belief_triples
                         WHERE valid_until IS NULL
                           AND (normalized_key = ?1 OR (lower(subject) = lower(?2) AND predicate IN ('value','uses') AND ?3 IN ('value','uses')))",
                    )?;
                    let active_rows: Vec<(i64, i64, String)> = existing_stmt
                        .query_map(params![tr.normalized_key, tr.subject, tr.predicate], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                        .filter_map(|r| r.ok())
                        .collect();
                    drop(existing_stmt);

                    for (bt_id, old_item_id, old_val) in active_rows {
                        if old_item_id != id && values_conflict(&old_val, &tr.object_val) {
                            tx.execute(
                                "UPDATE belief_triples SET valid_until = ?1, superseded_by_item_id = ?2 WHERE id = ?3",
                                params![now, id, bt_id],
                            )?;
                            tx.execute(
                                "UPDATE items SET valid_until = ?1, superseded_by = ?2, freshness = 'superseded', updated_at = ?1
                                 WHERE id = ?3 AND valid_until IS NULL",
                                params![now, id, old_item_id],
                            )?;
                            if let Ok(old_uid) = tx.query_row(
                                "SELECT uid FROM items WHERE id = ?1",
                                params![old_item_id],
                                |r| r.get::<_, String>(0),
                            ) {
                                superseded_uids.push(old_uid);
                            }
                            tx.execute(
                                "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                                 VALUES (?1, ?2, 'supersedes', 1.0, 'belief_revision', ?3)",
                                params![id, old_item_id, now],
                            )?;
                        }
                    }

                    tx.execute(
                        "INSERT INTO belief_triples(item_id, subject, predicate, object_val, normalized_key, confidence, valid_from, valid_until, superseded_by_item_id, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, NULL, ?7)",
                        params![id, tr.subject, tr.predicate, tr.object_val, tr.normalized_key, tr.confidence, now],
                    )?;
                }
            }

            tx.commit()?;
            Ok((id, superseded_uids))
        })?;

        let title_for_disc = clean_title.clone();
        let content_for_disc = clean_content.clone();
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
            trust_score: init_trust,
            quarantined: false,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            lesson: None,
            anchors: req.file_anchors.clone(),
        };
        let jpath = self.jsonl_path(target)?;
        if superseded_uids.is_empty() {
            let _ = append_record_atomic(&jpath, &rec);
        } else if let Ok(mut records) = read_records_dedup(&jpath) {
            for suid in &superseded_uids {
                if let Some(old_rec) = records.get_mut(suid) {
                    old_rec.freshness = "superseded".into();
                    old_rec.valid_until = Some(now);
                    old_rec.updated_at = now;
                }
            }
            records.insert(rec.uid.clone(), rec);
            let _ = write_records_atomic(&jpath, &records);
        }

        if req.origin == Origin::SelfResearched {
            let _ = self.evaluate_discovery_share(
                target,
                item_id,
                req.kind,
                &title_for_disc,
                &content_for_disc,
                &meta,
            );
        }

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
        let title_opt: Option<String> = db.write(|conn| {
            let t: Option<String> = conn
                .query_row(
                    "SELECT title FROM items WHERE id = ?1",
                    params![item_id],
                    |r| r.get(0),
                )
                .optional()?;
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
            Ok(t)
        })?;
        if quarantined && self.config.read().curiosity.self_model_enabled {
            if let Some(title) = title_opt.filter(|s| !s.trim().is_empty()) {
                let ev_ids: Vec<i64> = if target == StoreTarget::Permanent {
                    vec![item_id]
                } else {
                    Vec::new()
                };
                let _ = self.record_self_trait(
                    "dislikes",
                    &title,
                    -0.75,
                    "Quarantined in Amygdala after negative outcome.",
                    &ev_ids,
                );
            }
        }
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

    fn sync_similarity_edges_in_db(
        db: &SqliteDb,
        link_threshold: f64,
        near_dup: Option<f64>,
        now: i64,
    ) -> Result<(usize, usize, usize, Vec<i64>, Vec<(i64, i64)>)> {
        let mut links_created = 0usize;
        let mut links_pruned = 0usize;
        let mut duplicates_merged = 0usize;
        let mut top_nodes = Vec::new();
        let mut sample_edges = Vec::new();

        // 1. Re-evaluate ALL existing similarity edges: prune deleted/quarantined/below-threshold, refresh live weights.
        let existing_rows: Vec<(i64, f64, Option<Vec<u8>>, Option<Vec<u8>>, i64)> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT e.id, e.weight, v1.embedding, v2.embedding,
                        CASE
                          WHEN i1.id IS NULL OR i1.deleted_at IS NOT NULL OR i1.quarantined != 0
                            OR i2.id IS NULL OR i2.deleted_at IS NOT NULL OR i2.quarantined != 0
                          THEN 1 ELSE 0
                        END AS invalid_pair
                 FROM edges e
                 LEFT JOIN vec_text v1 ON v1.item_id = e.src_id
                 LEFT JOIN vec_text v2 ON v2.item_id = e.dst_id
                 LEFT JOIN items i1 ON i1.id = e.src_id
                 LEFT JOIN items i2 ON i2.id = e.dst_id
                 WHERE e.rel = 'similar_to'",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                ))
            })?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })?;

        let mut delete_edge_ids: Vec<i64> = Vec::new();
        let mut update_weights: Vec<(i64, f64)> = Vec::new();
        for (edge_id, old_weight, b1_opt, b2_opt, invalid_pair) in existing_rows {
            if invalid_pair != 0 {
                delete_edge_ids.push(edge_id);
                continue;
            }
            if let (Some(b1), Some(b2)) = (b1_opt, b2_opt) {
                let live_sim = cosine_i8(&bytes_to_i8_vec(&b1), &bytes_to_i8_vec(&b2)) as f64;
                if live_sim < link_threshold {
                    delete_edge_ids.push(edge_id);
                } else if (live_sim - old_weight).abs() > 1e-4 {
                    update_weights.push((edge_id, live_sim));
                }
            } else if old_weight < link_threshold {
                delete_edge_ids.push(edge_id);
            }
        }

        // 2. Scan active embedded vectors to discover new similarity links (& near-duplicates during Sleep).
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
            top_nodes.push(id);
        }

        let mut new_edges = Vec::new();
        let mut dup_losers: HashSet<i64> = HashSet::new();
        for i in 0..vecs.len() {
            for j in (i + 1)..vecs.len() {
                let sim = cosine_i8(&vecs[i].1, &vecs[j].1) as f64;
                if near_dup.is_some_and(|nd| sim >= nd) {
                    let loser = if vecs[i].2 >= vecs[j].2 { vecs[j].0 } else { vecs[i].0 };
                    dup_losers.insert(loser);
                }
                if sim >= link_threshold {
                    new_edges.push((vecs[i].0, vecs[j].0, sim));
                }
            }
        }

        if !delete_edge_ids.is_empty()
            || !update_weights.is_empty()
            || !new_edges.is_empty()
            || !dup_losers.is_empty()
        {
            db.write(|conn| {
                let tx = conn.transaction()?;
                for eid in &delete_edge_ids {
                    links_pruned += tx.execute("DELETE FROM edges WHERE id = ?1", params![eid])?;
                }
                for (eid, w) in &update_weights {
                    tx.execute(
                        "UPDATE edges SET weight = ?1 WHERE id = ?2",
                        params![w, eid],
                    )?;
                }
                for (a, b, sim) in &new_edges {
                    let inserted = tx.execute(
                        "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                         VALUES (?1, ?2, 'similar_to', ?3, 'similarity', ?4)",
                        params![a, b, sim, now],
                    )?;
                    links_created += inserted;
                    if sample_edges.len() < 48 {
                        sample_edges.push((*a, *b));
                    }
                }
                for loser_id in &dup_losers {
                    let changed = tx.execute(
                        "UPDATE items SET decay_score = MAX(decay_score, 0.55), tier = 'decaying', updated_at = ?1
                         WHERE id = ?2 AND pinned = 0 AND tier != 'decaying'",
                        params![now, loser_id],
                    )?;
                    duplicates_merged += changed;
                }
                tx.commit()?;
                Ok(())
            })?;
        }

        Ok((links_created, links_pruned, duplicates_merged, top_nodes, sample_edges))
    }

    pub fn sync_similarity_edges(&self) -> Result<(usize, usize)> {
        let cfg = self.config.read().clone();
        let now = Utc::now().timestamp();
        let targets: Vec<StoreTarget> = if self.project_db.is_some() {
            vec![StoreTarget::Project, StoreTarget::Permanent]
        } else {
            vec![StoreTarget::Permanent]
        };
        let mut total_created = 0usize;
        let mut total_pruned = 0usize;
        for target in targets {
            let db = self.target_db(target)?;
            let (created, pruned, _, _, _) =
                Self::sync_similarity_edges_in_db(&db, cfg.media.link_threshold, None, now)?;
            total_created += created;
            total_pruned += pruned;
        }
        Ok((total_created, total_pruned))
    }

    pub fn run_sleep_consolidation(&self) -> Result<SleepReport> {
        let (rep, _, _) = self.run_sleep_consolidation_with_trace()?;
        Ok(rep)
    }

    pub fn run_sleep_consolidation_with_trace(
        &self,
    ) -> Result<(SleepReport, Vec<i64>, Vec<(i64, i64)>)> {
        let targets = if self.project_db.is_some() {
            vec![StoreTarget::Project, StoreTarget::Permanent]
        } else {
            vec![StoreTarget::Permanent]
        };
        self.run_sleep_consolidation_with_trace_targets(&targets)
    }

    pub fn run_sleep_consolidation_with_trace_targets(
        &self,
        requested_targets: &[StoreTarget],
    ) -> Result<(SleepReport, Vec<i64>, Vec<(i64, i64)>)> {
        let cfg = self.config.read().clone();
        let now = Utc::now().timestamp();
        let mut report = SleepReport {
            duplicates_merged: 0,
            links_created: 0,
            links_pruned: 0,
            lessons_graduated: 0,
            items_reclassified: 0,
            anchors_checked: 0,
            anchors_changed: 0,
            items_pruned: 0,
            proposed_weights: None,
            llm_items_processed: 0,
            llm_lessons_extracted: 0,
            llm_facts_extracted: 0,
            llm_curiosity_seeds: 0,
            llm_self_reflections: 0,
            sleep_provider: cfg.sleep.provider.clone(),
            sleep_model: cfg.sleep.model.clone(),
            sleep_warning: None,
        };
        let mut replay_nodes: Vec<i64> = Vec::new();
        let mut replay_edges: Vec<(i64, i64)> = Vec::new();

        let mut targets: Vec<StoreTarget> = Vec::new();
        for t in requested_targets {
            if matches!(t, StoreTarget::Project) && self.project_db.is_none() {
                continue;
            }
            if !targets.contains(t) {
                targets.push(*t);
            }
        }
        if targets.is_empty() {
            return Ok((report, replay_nodes, replay_edges));
        }

        for &target in &targets {
            let db = self.target_db(target)?;

            // 1. Re-evaluate & prune existing similarity links + add new links + detect near-duplicates
            let (created, pruned, merged, mut top_nodes, mut sample_edges) =
                Self::sync_similarity_edges_in_db(
                    &db,
                    cfg.media.link_threshold,
                    Some(cfg.media.near_dup),
                    now,
                )?;
            report.links_created += created;
            report.links_pruned += pruned;
            report.duplicates_merged += merged;
            replay_nodes.append(&mut top_nodes);
            for pair in sample_edges.drain(..) {
                if replay_edges.len() < 48 {
                    replay_edges.push(pair);
                }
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
        if self.project_db.is_some() && targets.contains(&StoreTarget::Project) {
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

        for &t in &targets {
            let _ = self.merge_duplicate_sim_problems(t);
            let _ = self.auto_validate_discoveries(t);
        }
        let _ = self.cap_unresolved_curiosity_seeds(24);
        let _ = self.scan_attention_pokes();

        if report.proposed_weights.is_none() && cfg.rsi.enabled && cfg.rsi.auto_tune_recall_in_sleep {
            if let Ok((_run, proposed_map)) = self.tune_recall_weights_cpu(cfg.rsi.auto_apply_cpu_weights) {
                report.proposed_weights = Some(proposed_map);
            }
        }

        Ok((report, replay_nodes, replay_edges))
    }

    pub async fn run_sleep_consolidation_async(
        &self,
    ) -> Result<(SleepReport, Vec<i64>, Vec<(i64, i64)>)> {
        self.run_sleep_consolidation_with_infer(None).await
    }

    pub async fn run_sleep_consolidation_with_infer(
        &self,
        infer: Option<&dyn InferenceProvider>,
    ) -> Result<(SleepReport, Vec<i64>, Vec<(i64, i64)>)> {
        let targets = if self.project_db.is_some() {
            vec![StoreTarget::Project, StoreTarget::Permanent]
        } else {
            vec![StoreTarget::Permanent]
        };
        self.run_sleep_consolidation_with_infer_targets(infer, &targets)
            .await
    }

    pub async fn run_sleep_consolidation_with_infer_targets(
        &self,
        infer: Option<&dyn InferenceProvider>,
        requested_targets: &[StoreTarget],
    ) -> Result<(SleepReport, Vec<i64>, Vec<(i64, i64)>)> {
        let mut targets: Vec<StoreTarget> = Vec::new();
        for t in requested_targets {
            if matches!(t, StoreTarget::Project) && self.project_db.is_none() {
                continue;
            }
            if !targets.contains(t) {
                targets.push(*t);
            }
        }
        let (mut report, mut replay_nodes, mut replay_edges) =
            self.run_sleep_consolidation_with_trace_targets(&targets)?;
        let cfg = self.config.read().clone();
        report.sleep_provider = cfg.sleep.provider.clone();
        report.sleep_model = cfg.sleep.model.clone();

        if targets.is_empty() || !cfg.sleep.is_llm_enabled() {
            return Ok((report, replay_nodes, replay_edges));
        }

        let mut remaining_budget = cfg.sleep.max_items_per_run.clamp(1, 500);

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
        let mut known_fact_keys: HashSet<String> = HashSet::new();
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
                     LEFT JOIN topics t ON t.id = i.topic_id
                     WHERE i.deleted_at IS NULL
                       AND i.sensitivity != 'secret'
                       AND COALESCE(t.path, '') NOT LIKE 'self/%'
                       AND COALESCE(i.agent_id, '') != 'locira_self'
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
            for chunk in chosen.chunks(4) {
                target_batches.push(chunk.to_vec());
            }
        }

        if target_batches.is_empty() {
            return Ok((report, replay_nodes, replay_edges));
        }

        let now = Utc::now().timestamp();
        let batch_inputs: Vec<Vec<SleepItemInput>> = target_batches
            .iter()
            .map(|chunk| {
                chunk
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
                    .collect()
            })
            .collect();

        let dream_curiosity = cfg.curiosity.enabled && cfg.curiosity.dream_in_sleep;
        let reflect_self = cfg.curiosity.self_model_enabled;
        let mut batch_results: Vec<Option<locira_core::sleep_llm::SleepLlmBatchOutput>> =
            vec![None; target_batches.len()];
        match consolidate_batch_with_options(
            &cfg.sleep,
            &batch_inputs[0],
            dream_curiosity,
            reflect_self,
        )
        .await
        {
            Ok(out) => {
                batch_results[0] = Some(out);
                if batch_inputs.len() > 1 {
                    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(6));
                    let mut join_set = tokio::task::JoinSet::new();
                    for (idx, inputs) in batch_inputs.into_iter().enumerate().skip(1) {
                        let permit_sem = std::sync::Arc::clone(&sem);
                        let sleep_cfg = cfg.sleep.clone();
                        join_set.spawn(async move {
                            let _permit = permit_sem.acquire_owned().await;
                            (
                                idx,
                                consolidate_batch_with_options(
                                    &sleep_cfg,
                                    &inputs,
                                    dream_curiosity,
                                    reflect_self,
                                )
                                .await,
                            )
                        });
                    }
                    while let Some(res) = join_set.join_next().await {
                        match res {
                            Ok((idx, Ok(out))) => {
                                batch_results[idx] = Some(out);
                            }
                            Ok((_idx, Err(e))) => {
                                if report.sleep_warning.is_none() {
                                    report.sleep_warning = Some(format!(
                                        "Sleep LLM ({}/{}) fallback to CPU: {e}",
                                        cfg.sleep.provider, cfg.sleep.model
                                    ));
                                }
                            }
                            Err(join_err) => {
                                if report.sleep_warning.is_none() {
                                    report.sleep_warning = Some(format!(
                                        "Sleep LLM ({}/{}) task error: {join_err}",
                                        cfg.sleep.provider, cfg.sleep.model
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                report.sleep_warning = Some(format!(
                    "Sleep LLM ({}/{}) fallback to CPU: {e}",
                    cfg.sleep.provider, cfg.sleep.model
                ));
            }
        }

        for (chunk, batch_opt) in target_batches.iter().zip(batch_results.into_iter()) {
            let Some(batch_out) = batch_opt else {
                continue;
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

            // Extract concise atomic facts from raw dialogues/episodes and embed them for sharp recall
            if !batch_out.facts.is_empty() {
                let mut pending_facts: Vec<(String, String, Option<String>, Option<i64>, StoreTarget)> =
                    Vec::new();
                for f in &batch_out.facts {
                    let clean_title = scrub_secrets(f.title.trim());
                    let clean_content = scrub_secrets(f.content.trim());
                    if clean_title.is_empty() || clean_content.is_empty() {
                        continue;
                    }
                    let dedup_key = format!(
                        "{}\n{}",
                        clean_title.to_ascii_lowercase(),
                        clean_content.to_ascii_lowercase()
                    );
                    if !known_fact_keys.insert(dedup_key) {
                        continue;
                    }
                    let full_body = match f.event_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        Some(dt) if !clean_content.contains(dt) => format!("[{dt}] {clean_content}"),
                        _ => clean_content,
                    };
                    let src_row = f
                        .source_item_id
                        .and_then(|sid| by_id.get(&sid).copied())
                        .or_else(|| chunk.first());
                    let (src_target, src_id_opt) = match src_row {
                        Some(sr) => (sr.target, Some(sr.id)),
                        None => (
                            targets.first().copied().unwrap_or(StoreTarget::Permanent),
                            None,
                        ),
                    };
                    let topic = f
                        .topic_path
                        .as_deref()
                        .map(|s| s.trim().trim_matches('/').to_string())
                        .filter(|s| !s.is_empty());
                    pending_facts.push((clean_title, full_body, topic, src_id_opt, src_target));
                }

                if !pending_facts.is_empty() {
                    let embed_inputs: Vec<String> = pending_facts
                        .iter()
                        .map(|(t, c, _, _, _)| format!("{t} {c}"))
                        .collect();
                    let vecs = if let Some(inf) = infer {
                        let refs: Vec<&str> = embed_inputs.iter().map(|s| s.as_str()).collect();
                        inf.embed_text_batch(&refs).await.ok()
                    } else {
                        None
                    };
                    for (idx, (ftitle, fcontent, topic, src_id_opt, src_target)) in
                        pending_facts.into_iter().enumerate()
                    {
                        let vt = vecs.as_ref().and_then(|v| v.get(idx));
                        if let Ok((actual_target, new_id, _, _)) = self.remember(
                            &RememberRequest {
                                kind: ItemKind::Fact,
                                modality: Modality::Text,
                                origin: Origin::Consolidation,
                                title: ftitle,
                                content: fcontent,
                                permanent: matches!(src_target, StoreTarget::Permanent),
                                topic_path: topic,
                                project_uid: None,
                                agent_id: Some(format!("sleep:{}", cfg.sleep.model)),
                                branch: None,
                                pinned: false,
                                ephemeral: false,
                                event_time: Some(now),
                                expires_at: None,
                                sensitivity: Sensitivity::Normal,
                                file_anchors: vec![],
                                region_override: Some(BrainRegion::Neocortex),
                                metadata_json: Some(
                                    serde_json::json!({
                                        "sleep_llm_model": cfg.sleep.model,
                                        "sleep_extracted_fact": true,
                                    })
                                    .to_string(),
                                ),
                            },
                            vt,
                            None,
                        ) {
                            report.llm_facts_extracted += 1;
                            if replay_nodes.len() < 80 {
                                replay_nodes.push(new_id);
                            }
                            if let Some(sid) = src_id_opt {
                                if let Ok(db) = self.target_db(actual_target) {
                                    let _ = db.write(|conn| {
                                        conn.execute(
                                            "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                                             VALUES (?1, ?2, 'part_of', 0.9, 'sleep_llm', ?3)",
                                            params![new_id, sid, now],
                                        )
                                        .map_err(Into::into)
                                    });
                                }
                            }
                        }
                    }
                }
            }

            if dream_curiosity {
                for seed in batch_out.curiosity_questions.iter().take(2) {
                    let q = scrub_secrets(seed.question.trim());
                    if q.is_empty() {
                        continue;
                    }
                    let parent_id = seed.source_item_ids.first().copied();
                    let topic = seed
                        .topic_path
                        .as_deref()
                        .map(|s| s.trim().trim_matches('/'))
                        .filter(|s| !s.is_empty());
                    let seed_permanent = !targets.contains(&StoreTarget::Project);
                    if let Ok((seed_target, seed_id, _)) =
                        self.add_curiosity_seed(&q, topic, 0, parent_id, seed_permanent)
                    {
                        report.llm_curiosity_seeds += 1;
                        if let Ok(db) = self.target_db(seed_target) {
                            let _ = db.write(|conn| {
                                for sid in &seed.source_item_ids {
                                    let _ = conn.execute(
                                        "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                                         VALUES (?1, ?2, 'part_of', 0.85, 'sleep_dream', ?3)",
                                        params![seed_id, sid, now],
                                    );
                                }
                                Ok(())
                            });
                        }
                    }
                }
            }

            if reflect_self {
                for refl in batch_out.self_reflections.iter().take(2) {
                    let pred = refl.predicate.trim().to_ascii_lowercase();
                    let obj = scrub_secrets(refl.object_val.trim());
                    if obj.is_empty()
                        || !matches!(pred.as_str(), "likes" | "dislikes" | "curious_about")
                    {
                        continue;
                    }
                    let rat = scrub_secrets(refl.rationale.trim());
                    if self
                        .record_self_trait(
                            &pred,
                            &obj,
                            refl.valence.clamp(-1.0, 1.0),
                            if rat.is_empty() {
                                "Reflected during sleep consolidation."
                            } else {
                                &rat
                            },
                            &refl.evidence_item_ids,
                        )
                        .is_ok()
                    {
                        report.llm_self_reflections += 1;
                    }
                }
            }
        }

        for &t in &targets {
            let _ = self.merge_duplicate_sim_problems(t);
            let _ = self.auto_validate_discoveries(t);
        }
        let _ = self.cap_unresolved_curiosity_seeds(24);
        let _ = self.scan_attention_pokes();

        if report.proposed_weights.is_none() && cfg.rsi.enabled && cfg.rsi.auto_tune_recall_in_sleep {
            if let Ok((_run, proposed_map)) = self.tune_recall_weights_cpu(cfg.rsi.auto_apply_cpu_weights) {
                report.proposed_weights = Some(proposed_map);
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
        self.import_items_jsonl_with_trust(content, false)
    }

    pub fn import_items_jsonl_with_trust(
        &self,
        content: &str,
        trust_pack: bool,
    ) -> Result<PackImportResult> {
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
            if !trust_pack {
                if let Some(ref mut l) = rec.lesson {
                    if l.stage == "graduated" {
                        l.stage = "probationary".into();
                        l.success_count = l.success_count.min(2);
                        rec.brain_region = "hippocampus".into();
                    }
                }
            }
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
        self.viewer_topics_filtered(None)
    }

    pub fn viewer_topics_filtered(&self, store_filter: Option<&str>) -> Result<Vec<ViewerTopicDto>> {
        let db = match store_filter.map(str::trim) {
            Some("permanent") => self.permanent_db.clone(),
            Some("project") => match self.project_db.as_ref() {
                Some(p) => p.clone(),
                None => return Ok(vec![]),
            },
            _ => self
                .project_db
                .clone()
                .unwrap_or_else(|| self.permanent_db.clone()),
        };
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
        self.viewer_regions_filtered(None)
    }

    pub fn viewer_regions_filtered(&self, store_filter: Option<&str>) -> Result<Vec<ViewerRegionDto>> {
        let mut counts: HashMap<BrainRegion, (usize, f64, usize, usize, usize)> = HashMap::new();
        for r in BrainRegion::ALL {
            counts.insert(r, (0, 0.0, 0, 0, 0));
        }

        let dbs = match store_filter.map(str::trim) {
            Some("project") => self
                .project_db
                .as_ref()
                .map(|p| vec![p.clone()])
                .unwrap_or_default(),
            Some("permanent") => vec![self.permanent_db.clone()],
            _ => {
                let mut v = vec![self.permanent_db.clone()];
                if let Some(ref p) = self.project_db {
                    v.push(p.clone());
                }
                v
            }
        };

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
        self.viewer_items_as_of(limit, offset, include_private, region_filter, None)
    }

    pub fn viewer_items_as_of(
        &self,
        limit: usize,
        offset: usize,
        include_private: bool,
        region_filter: Option<&str>,
        as_of: Option<i64>,
    ) -> Result<(usize, Vec<ViewerItemDto>)> {
        self.viewer_items_filtered(limit, offset, include_private, region_filter, as_of, None)
    }

    pub fn viewer_items_filtered(
        &self,
        limit: usize,
        offset: usize,
        include_private: bool,
        region_filter: Option<&str>,
        as_of: Option<i64>,
        store_filter: Option<&str>,
    ) -> Result<(usize, Vec<ViewerItemDto>)> {
        let mut all_items = Vec::new();
        let mut seen_uids: HashSet<String> = HashSet::new();
        let mut dbs = match store_filter.map(str::trim) {
            Some("project") => self
                .project_db
                .as_ref()
                .map(|p| vec![(StoreTarget::Project, p.clone())])
                .unwrap_or_default(),
            Some("permanent") => vec![(StoreTarget::Permanent, self.permanent_db.clone())],
            _ => {
                let mut v = vec![(StoreTarget::Permanent, self.permanent_db.clone())];
                if let Some(ref p) = self.project_db {
                    v.push((StoreTarget::Project, p.clone()));
                }
                v
            }
        };
        let _ = &mut dbs;

        for (_target, db) in dbs {
            let chunk: Vec<ViewerItemDto> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.uid, i.kind, i.brain_region, i.title, i.summary_l1, i.content,
                            i.topic_id, t.path, i.agent_id, i.created_at, i.last_accessed,
                            i.tier, i.compression, i.pinned, i.ephemeral, i.event_time, i.expires_at,
                            i.decay_score, i.trust_score, l.stage, l.success_count, l.failure_count,
                            i.sensitivity, m.id, m.kind, m.mime,
                            i.freshness, i.valid_from, i.valid_until, i.superseded_by, i.origin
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
                        freshness: r.get(27)?,
                        valid_from: r.get(28)?,
                        valid_until: r.get(29)?,
                        superseded_by: r.get(30)?,
                        origin: r.get(31).ok(),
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
                if let Some(ts) = as_of {
                    if it.valid_from > ts || it.valid_until.map(|u| u <= ts).unwrap_or(false) {
                        continue;
                    }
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
        self.viewer_edges_filtered(min_strength, limit, None)
    }

    pub fn viewer_edges_filtered(
        &self,
        min_strength: f64,
        limit: usize,
        store_filter: Option<&str>,
    ) -> Result<Vec<ViewerEdgeDto>> {
        let db = match store_filter.map(str::trim) {
            Some("permanent") => self.permanent_db.clone(),
            Some("project") => match self.project_db.as_ref() {
                Some(p) => p.clone(),
                None => return Ok(vec![]),
            },
            _ => self
                .project_db
                .clone()
                .unwrap_or_else(|| self.permanent_db.clone()),
        };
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
        self.viewer_stats_filtered(None)
    }

    pub fn viewer_stats_filtered(&self, store_filter: Option<&str>) -> Result<ViewerStatsDto> {
        let (_, items) = self.viewer_items_filtered(50000, 0, true, None, None, store_filter)?;
        let links = self.viewer_edges_filtered(0.0, 10000, store_filter)?.len();
        let topics = self.viewer_topics_filtered(store_filter)?.len();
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

    pub fn record_recall_trace_sync(&self, trace: &RecallTraceRecord) -> Result<()> {
        let trace_json = serde_json::to_string(trace)?;
        self.permanent_db.write(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO recall_traces
                 (recall_id, query, intent, source, total_ms, item_count, trace_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    trace.recall_id,
                    trace.query,
                    trace.intent,
                    trace.source,
                    trace.total_ms,
                    trace.item_count as i64,
                    trace_json,
                    trace.created_at,
                ],
            )?;
            conn.execute(
                "DELETE FROM recall_traces
                 WHERE id NOT IN (SELECT id FROM recall_traces ORDER BY id DESC LIMIT 200)",
                [],
            )?;
            Ok(())
        })
    }

    pub fn list_recall_traces(&self, limit: usize) -> Result<Vec<RecallTraceRecord>> {
        let cap = limit.clamp(1, 200) as i64;
        self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT trace_json FROM recall_traces ORDER BY id DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![cap], |r| r.get::<_, String>(0))?;
            let mut out = Vec::new();
            for row in rows {
                if let Ok(raw) = row {
                    if let Ok(parsed) = serde_json::from_str::<RecallTraceRecord>(&raw) {
                        out.push(parsed);
                    }
                }
            }
            Ok(out)
        })
    }

    pub fn get_recall_trace(&self, recall_id: &str) -> Result<Option<RecallTraceRecord>> {
        self.permanent_db.read(|conn| {
            let raw: Option<String> = conn
                .query_row(
                    "SELECT trace_json FROM recall_traces WHERE recall_id = ?1",
                    params![recall_id],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(raw.and_then(|s| serde_json::from_str::<RecallTraceRecord>(&s).ok()))
        })
    }

    /// Lightweight read-only change snapshot (`(total_items, newest_item, latest_recall_id)`)
    /// used by the live UI telemetry watcher to notice external SQLite writers (CLI / stdio MCP / Hermes).
    pub fn live_change_snapshot(&self) -> (usize, Option<(i64, BrainRegion, String)>, Option<String>) {
        let mut total_items: usize = 0;
        let mut newest: Option<(i64, i64, BrainRegion, String)> = None;

        for db in [Some(&self.permanent_db), self.project_db.as_ref()]
            .into_iter()
            .flatten()
        {
            if let Ok((cnt, latest_row)) = db.read(|conn| {
                let c: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM items WHERE deleted_at IS NULL",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let row: Option<(i64, i64, String, String)> = conn
                    .query_row(
                        "SELECT created_at, id, brain_region, title FROM items
                         WHERE deleted_at IS NULL
                         ORDER BY created_at DESC, id DESC LIMIT 1",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .unwrap_or(None);
                Ok((c, row))
            }) {
                total_items += cnt.max(0) as usize;
                if let Some((created_at, id, reg_s, title)) = latest_row {
                    let reg = BrainRegion::from_str(&reg_s).unwrap_or(BrainRegion::Hippocampus);
                    let replace = match &newest {
                        None => true,
                        Some((prev_ts, prev_id, _, _)) => {
                            (created_at, id) > (*prev_ts, *prev_id)
                        }
                    };
                    if replace {
                        newest = Some((created_at, id, reg, title));
                    }
                }
            }
        }

        let latest_recall_id = self
            .permanent_db
            .read(|conn| {
                Ok(conn
                    .query_row(
                        "SELECT recall_id FROM recall_traces ORDER BY id DESC LIMIT 1",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?)
            })
            .ok()
            .flatten();

        let newest_item = newest.map(|(_, id, reg, title)| (id, reg, title));
        (total_items, newest_item, latest_recall_id)
    }

    pub fn get_settings_map(&self) -> HashMap<String, Value> {
        self.config.read().to_settings_map()
    }

    pub fn patch_settings(&self, patch: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
        let map = {
            let mut cfg = self.config.write();
            cfg.apply_settings_patch(patch);
            let global_path = self.locira_home.join("config.toml");
            if let Some(ref pd) = self.project_dir {
                cfg.save_atomic(&pd.join("config.toml"))?;
                let mut g_cfg = LociraConfig::load_or_default(&global_path)?;
                g_cfg.apply_settings_patch(patch);
                g_cfg.save_atomic(&global_path)?;
            } else {
                cfg.save_atomic(&global_path)?;
            }
            cfg.to_settings_map()
        };
        Ok(map)
    }

    /// Persist all non-identity sections of the active configuration as the new global default
    /// (`~/.locira/config.toml`) and sync to the active project if one is open.
    pub fn save_current_as_global_default(&self) -> Result<HashMap<String, Value>> {
        let map = {
            let cfg = self.config.read();
            let global_path = self.locira_home.join("config.toml");
            let existing_global = LociraConfig::load_or_default(&global_path)?;
            let mut next_global = cfg.clone();
            next_global.project.uid = existing_global.project.uid;
            next_global.project.name = existing_global.project.name;
            next_global.save_atomic(&global_path)?;
            if let Some(ref pd) = self.project_dir {
                cfg.save_atomic(&pd.join("config.toml"))?;
            }
            cfg.to_settings_map()
        };
        Ok(map)
    }

    /// Reset all settings (preserving active project identity) back to Locira factory defaults
    /// in both the active project and `~/.locira/config.toml`.
    pub fn reset_settings_to_factory_defaults(&self) -> Result<HashMap<String, Value>> {
        let map = {
            let mut cfg = self.config.write();
            let uid = cfg.project.uid.clone();
            let name = cfg.project.name.clone();
            *cfg = LociraConfig::default();
            cfg.project.uid = uid;
            cfg.project.name = name;
            if let Some(ref pd) = self.project_dir {
                cfg.save_atomic(&pd.join("config.toml"))?;
            }
            let global_path = self.locira_home.join("config.toml");
            let existing_global = LociraConfig::load_or_default(&global_path)?;
            let mut fresh_global = LociraConfig::default();
            fresh_global.project.uid = existing_global.project.uid;
            fresh_global.project.name = existing_global.project.name;
            fresh_global.save_atomic(&global_path)?;
            cfg.to_settings_map()
        };
        Ok(map)
    }

    pub fn get_meta_i64(&self, key: &str) -> Option<i64> {
        self.permanent_db
            .read(|conn| {
                let raw: Option<String> = conn
                    .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0))
                    .optional()?;
                Ok(raw.and_then(|s| s.trim().parse::<i64>().ok()))
            })
            .ok()
            .flatten()
    }

    pub fn set_meta_i64(&self, key: &str, val: i64) -> Result<()> {
        self.permanent_db.write(|conn| {
            conn.execute(
                "INSERT INTO meta(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, val.to_string()],
            )?;
            Ok(())
        })
    }

    // ==================== Self-Improvement Memory (SIM) ====================

    fn normalize_root_cause(raw: &str) -> String {
        raw.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
    }

    fn load_sim_record_from_conn(
        conn: &Connection,
        store: StoreTarget,
        prob: SimProblem,
    ) -> Result<SimProblemRecord> {
        let mut astmt = conn.prepare(
            "SELECT id, problem_id, lesson_id, session_id, model_id, provider, domain, project_uid,
                    what, rationale, files_json, predicted_json, fixed_json, missed_json,
                    passed, total, accepted, created_at
             FROM sim_attempts WHERE problem_id = ?1 ORDER BY created_at ASC, id ASC",
        )?;
        let attempts: Vec<SimAttempt> = astmt
            .query_map(params![prob.id], |r| {
                let files_j: String = r.get(10)?;
                let pred_j: String = r.get(11)?;
                let fix_j: String = r.get(12)?;
                let miss_j: String = r.get(13)?;
                Ok(SimAttempt {
                    id: r.get(0)?,
                    problem_id: r.get(1)?,
                    lesson_id: r.get(2)?,
                    session_id: r.get(3)?,
                    model_id: r.get(4)?,
                    provider: r.get(5)?,
                    domain: r.get(6)?,
                    project_uid: r.get(7)?,
                    what: r.get(8)?,
                    rationale: r.get(9)?,
                    files: serde_json::from_str(&files_j).unwrap_or_default(),
                    predicted: serde_json::from_str(&pred_j).unwrap_or_default(),
                    fixed: serde_json::from_str(&fix_j).unwrap_or_default(),
                    missed: serde_json::from_str(&miss_j).unwrap_or_default(),
                    passed: r.get(14)?,
                    total: r.get(15)?,
                    accepted: r.get::<_, i64>(16)? != 0,
                    created_at: r.get(17)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        let mut al_stmt = conn.prepare(
            "SELECT alias_code FROM sim_aliases WHERE canonical_problem_id = ?1 ORDER BY merged_at ASC",
        )?;
        let aliases: Vec<String> = al_stmt
            .query_map(params![prob.id], |r| r.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .collect();

        Ok(SimProblemRecord {
            store,
            problem: prob,
            attempts,
            aliases,
        })
    }

    pub fn open_sim_problem(
        &self,
        target: StoreTarget,
        req: OpenSimProblemRequest,
    ) -> Result<SimProblemRecord> {
        let db = self.target_db(target)?;
        let norm = Self::normalize_root_cause(&req.root_cause);
        if norm.is_empty() {
            anyhow::bail!("root_cause cannot be empty");
        }
        let now = Utc::now().timestamp();
        let proj = req
            .opened_project
            .or_else(|| self.project_uid.clone());

        db.write(|conn| {
            let existing: Option<SimProblem> = conn
                .query_row(
                    "SELECT id, code, root_cause, normalized_cause, status, failure_class, capability_tier, opened_session, opened_project, created_at, updated_at
                     FROM sim_problems
                     WHERE normalized_cause = ?1 AND status != 'superseded'
                     ORDER BY id ASC LIMIT 1",
                    params![norm],
                    |r| {
                        let fc_s: String = r.get(5)?;
                        let tier_s: Option<String> = r.get(6)?;
                        Ok(SimProblem {
                            id: r.get(0)?,
                            code: r.get(1)?,
                            root_cause: r.get(2)?,
                            normalized_cause: r.get(3)?,
                            status: SimProblemStatus::from_str(&r.get::<_, String>(4)?),
                            failure_class: FailureClass::from_str(&fc_s),
                            capability_tier: tier_s.as_deref().map(CapabilityTier::from_str),
                            opened_session: r.get(7)?,
                            opened_project: r.get(8)?,
                            created_at: r.get(9)?,
                            updated_at: r.get(10)?,
                        })
                    },
                )
                .optional()?;

            if let Some(p) = existing {
                return Self::load_sim_record_from_conn(conn, target, p);
            }

            let count: i64 = conn.query_row("SELECT COALESCE(MAX(id), 0) FROM sim_problems", [], |r| r.get(0))?;
            let code = format!("P{}", count + 1);
            let fc = req.failure_class.unwrap_or_default();
            let tier_str = req.capability_tier.map(|t| t.as_str().to_string());
            conn.execute(
                "INSERT INTO sim_problems (code, root_cause, normalized_cause, status, failure_class, capability_tier, opened_session, opened_project, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'open', ?4, ?5, ?6, ?7, ?8, ?8)",
                params![code, req.root_cause.trim(), norm, fc.as_str(), tier_str, req.opened_session, proj, now],
            )?;
            let id = conn.last_insert_rowid();
            let prob = SimProblem {
                id,
                code,
                root_cause: req.root_cause.trim().to_string(),
                normalized_cause: norm,
                status: SimProblemStatus::Open,
                failure_class: fc,
                capability_tier: req.capability_tier,
                opened_session: req.opened_session,
                opened_project: proj,
                created_at: now,
                updated_at: now,
            };
            Self::load_sim_record_from_conn(conn, target, prob)
        })
    }

    pub fn record_sim_attempt(
        &self,
        target: StoreTarget,
        req: RecordSimAttemptRequest,
    ) -> Result<SimAttempt> {
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        let proj_uid = self.project_uid.clone();
        let files_json = serde_json::to_string(&req.files)?;
        let pred_json = serde_json::to_string(&req.predicted)?;

        db.write(|conn| {
            let exists: Option<i64> = conn
                .query_row(
                    "SELECT id FROM sim_problems WHERE id = ?1",
                    params![req.problem_id],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                anyhow::bail!("SIM problem #{} not found in {:?}", req.problem_id, target);
            }
            conn.execute(
                "INSERT INTO sim_attempts (
                    problem_id, lesson_id, session_id, model_id, provider, domain, project_uid,
                    what, rationale, files_json, predicted_json, fixed_json, missed_json,
                    passed, total, accepted, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, '[]', '[]', 0, 0, 0, ?12)",
                params![
                    req.problem_id,
                    req.lesson_id,
                    req.session_id,
                    req.model_id,
                    req.provider,
                    req.domain,
                    proj_uid,
                    req.what,
                    req.rationale,
                    files_json,
                    pred_json,
                    now
                ],
            )?;
            let aid = conn.last_insert_rowid();
            conn.execute(
                "UPDATE sim_problems SET updated_at = ?1 WHERE id = ?2",
                params![now, req.problem_id],
            )?;
            Ok(SimAttempt {
                id: aid,
                problem_id: req.problem_id,
                lesson_id: req.lesson_id,
                session_id: req.session_id,
                model_id: req.model_id,
                provider: req.provider,
                domain: req.domain,
                project_uid: proj_uid,
                what: req.what,
                rationale: req.rationale,
                files: req.files,
                predicted: req.predicted,
                fixed: Vec::new(),
                missed: Vec::new(),
                passed: 0,
                total: 0,
                accepted: false,
                created_at: now,
            })
        })
    }

    pub fn verify_sim_attempt(
        &self,
        target: StoreTarget,
        req: VerifySimAttemptRequest,
    ) -> Result<(SimAttempt, SimProblemStatus)> {
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        let fix_json = serde_json::to_string(&req.fixed)?;
        let miss_json = serde_json::to_string(&req.missed)?;

        let new_status = if req.accepted && req.missed.is_empty() && req.total > 0 && req.passed >= req.total {
            SimProblemStatus::Resolved
        } else {
            SimProblemStatus::Open
        };

        let (attempt, prob_id, prob_code, prob_cause) = db.write(|conn| {
            let prob_id: i64 = conn
                .query_row(
                    "SELECT problem_id FROM sim_attempts WHERE id = ?1",
                    params![req.attempt_id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| anyhow::anyhow!("SIM attempt #{} not found", req.attempt_id))?;

            conn.execute(
                "UPDATE sim_attempts
                 SET fixed_json = ?1, missed_json = ?2, passed = ?3, total = ?4, accepted = ?5
                 WHERE id = ?6",
                params![
                    fix_json,
                    miss_json,
                    req.passed,
                    req.total,
                    if req.accepted { 1i64 } else { 0i64 },
                    req.attempt_id
                ],
            )?;

            conn.execute(
                "UPDATE sim_problems SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![new_status.as_str(), now, prob_id],
            )?;

            let (code, cause): (String, String) = conn.query_row(
                "SELECT code, root_cause FROM sim_problems WHERE id = ?1",
                params![prob_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;

            let att = conn.query_row(
                "SELECT id, problem_id, lesson_id, session_id, model_id, provider, domain, project_uid,
                        what, rationale, files_json, predicted_json, fixed_json, missed_json,
                        passed, total, accepted, created_at
                 FROM sim_attempts WHERE id = ?1",
                params![req.attempt_id],
                |r| {
                    let fj: String = r.get(10)?;
                    let pj: String = r.get(11)?;
                    let fx: String = r.get(12)?;
                    let ms: String = r.get(13)?;
                    Ok(SimAttempt {
                        id: r.get(0)?,
                        problem_id: r.get(1)?,
                        lesson_id: r.get(2)?,
                        session_id: r.get(3)?,
                        model_id: r.get(4)?,
                        provider: r.get(5)?,
                        domain: r.get(6)?,
                        project_uid: r.get(7)?,
                        what: r.get(8)?,
                        rationale: r.get(9)?,
                        files: serde_json::from_str(&fj).unwrap_or_default(),
                        predicted: serde_json::from_str(&pj).unwrap_or_default(),
                        fixed: serde_json::from_str(&fx).unwrap_or_default(),
                        missed: serde_json::from_str(&ms).unwrap_or_default(),
                        passed: r.get(14)?,
                        total: r.get(15)?,
                        accepted: r.get::<_, i64>(16)? != 0,
                        created_at: r.get(17)?,
                    })
                },
            )?;
            Ok((att, prob_id, code, cause))
        })?;

        if !req.missed.is_empty() {
            let proj_root_str = self
                .project_dir
                .as_ref()
                .and_then(|d| d.parent())
                .map(|p| p.display().to_string());
            let key = format!("unresolved_sim:{}:{}", target.as_str(), prob_id);
            let _ = self.upsert_attention_item(
                &key,
                AttentionKind::UnresolvedSim,
                BrainRegion::Hippocampus,
                &format!("Unresolved SIM {prob_code}: {prob_cause}"),
                &format!("Attempt #{} missed predicted tasks: {}", req.attempt_id, req.missed.join(", ")),
                self.project_uid.as_deref(),
                if target == StoreTarget::Project { proj_root_str.as_deref() } else { None },
                Some(target.as_str()),
                Some(prob_id),
                None,
                0.78,
                true,
            );
        }

        Ok((attempt, new_status))
    }

    pub fn list_sim_problems(
        &self,
        target: Option<StoreTarget>,
        query: Option<&str>,
        status: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SimProblemRecord>> {
        let targets = match target {
            Some(t) => vec![t],
            None => {
                if self.project_db.is_some() {
                    vec![StoreTarget::Project, StoreTarget::Permanent]
                } else {
                    vec![StoreTarget::Permanent]
                }
            }
        };

        let q_tokens: Vec<String> = query
            .unwrap_or("")
            .to_ascii_lowercase()
            .split_whitespace()
            .filter(|t| t.len() >= 2)
            .map(|t| t.to_string())
            .collect();

        let mut records = Vec::new();
        for t in targets {
            let db = self.target_db(t)?;
            let recs: Vec<SimProblemRecord> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, code, root_cause, normalized_cause, status, failure_class, capability_tier, opened_session, opened_project, created_at, updated_at
                     FROM sim_problems
                     WHERE status != 'superseded'
                     ORDER BY updated_at DESC LIMIT 200",
                )?;
                let probs: Vec<SimProblem> = stmt
                    .query_map([], |r| {
                        let fc_s: String = r.get(5)?;
                        let tier_s: Option<String> = r.get(6)?;
                        Ok(SimProblem {
                            id: r.get(0)?,
                            code: r.get(1)?,
                            root_cause: r.get(2)?,
                            normalized_cause: r.get(3)?,
                            status: SimProblemStatus::from_str(&r.get::<_, String>(4)?),
                            failure_class: FailureClass::from_str(&fc_s),
                            capability_tier: tier_s.as_deref().map(CapabilityTier::from_str),
                            opened_session: r.get(7)?,
                            opened_project: r.get(8)?,
                            created_at: r.get(9)?,
                            updated_at: r.get(10)?,
                        })
                    })?
                    .filter_map(|r| r.ok())
                    .collect();
                let mut out = Vec::new();
                for p in probs {
                    if let Some(st) = status.filter(|s| !s.trim().is_empty() && *s != "all") {
                        if p.status.as_str() != st {
                            continue;
                        }
                    }
                    let rec = Self::load_sim_record_from_conn(conn, t, p)?;
                    if !q_tokens.is_empty() {
                        let mut hay = format!(
                            "{} {} ",
                            rec.problem.code.to_ascii_lowercase(),
                            rec.problem.root_cause.to_ascii_lowercase()
                        );
                        for a in &rec.attempts {
                            hay.push_str(&a.what.to_ascii_lowercase());
                            hay.push(' ');
                            hay.push_str(&a.rationale.to_ascii_lowercase());
                            hay.push(' ');
                            if let Some(ref d) = a.domain {
                                hay.push_str(&d.to_ascii_lowercase());
                                hay.push(' ');
                            }
                            if let Some(ref m) = a.model_id {
                                hay.push_str(&m.to_ascii_lowercase());
                                hay.push(' ');
                            }
                        }
                        if !q_tokens.iter().any(|tok| hay.contains(tok.as_str())) {
                            continue;
                        }
                    }
                    out.push(rec);
                }
                Ok(out)
            })?;
            records.extend(recs);
        }

        records.sort_by(|a, b| b.problem.updated_at.cmp(&a.problem.updated_at));
        records.truncate(limit);
        Ok(records)
    }

    pub fn merge_duplicate_sim_problems(&self, target: StoreTarget) -> Result<SimMergeReport> {
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        db.write(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, code, normalized_cause FROM sim_problems
                 WHERE status != 'superseded' ORDER BY id ASC",
            )?;
            let rows: Vec<(i64, String, String)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .filter_map(|r| r.ok())
                .collect();

            let mut canonical_by_norm: HashMap<String, i64> = HashMap::new();
            let mut merged = 0usize;
            let mut aliases_recorded = Vec::new();

            for (id, code, norm) in rows {
                if let Some(&canon_id) = canonical_by_norm.get(&norm) {
                    if canon_id != id {
                        conn.execute(
                            "UPDATE sim_attempts SET problem_id = ?1 WHERE problem_id = ?2",
                            params![canon_id, id],
                        )?;
                        conn.execute(
                            "UPDATE sim_aliases SET canonical_problem_id = ?1 WHERE canonical_problem_id = ?2",
                            params![canon_id, id],
                        )?;
                        conn.execute(
                            "INSERT OR REPLACE INTO sim_aliases (alias_code, canonical_problem_id, merged_at)
                             VALUES (?1, ?2, ?3)",
                            params![code, canon_id, now],
                        )?;
                        conn.execute(
                            "UPDATE sim_problems SET status = 'superseded', updated_at = ?1 WHERE id = ?2",
                            params![now, id],
                        )?;
                        merged += 1;
                        aliases_recorded.push((code, canon_id));
                    }
                } else {
                    canonical_by_norm.insert(norm, id);
                }
            }

            Ok(SimMergeReport {
                duplicates_merged: merged,
                aliases_recorded,
            })
        })
    }

    pub fn list_belief_triples(
        &self,
        target: Option<StoreTarget>,
        active_only: bool,
        limit: usize,
    ) -> Result<Vec<BeliefTriple>> {
        let targets = match target {
            Some(t) => vec![t],
            None => {
                if self.project_db.is_some() {
                    vec![StoreTarget::Project, StoreTarget::Permanent]
                } else {
                    vec![StoreTarget::Permanent]
                }
            }
        };

        let mut out = Vec::new();
        for t in targets {
            let db = self.target_db(t)?;
            let rows: Vec<BeliefTriple> = db.read(|conn| {
                let sql = if active_only {
                    "SELECT id, item_id, subject, predicate, object_val, normalized_key, confidence, valid_from, valid_until, superseded_by_item_id, created_at
                     FROM belief_triples WHERE valid_until IS NULL ORDER BY created_at DESC LIMIT ?1"
                } else {
                    "SELECT id, item_id, subject, predicate, object_val, normalized_key, confidence, valid_from, valid_until, superseded_by_item_id, created_at
                     FROM belief_triples ORDER BY created_at DESC LIMIT ?1"
                };
                let mut stmt = conn.prepare(sql)?;
                let mapped = stmt.query_map(params![limit as i64], |r| {
                    Ok(BeliefTriple {
                        id: r.get(0)?,
                        item_id: r.get(1)?,
                        subject: r.get(2)?,
                        predicate: r.get(3)?,
                        object_val: r.get(4)?,
                        normalized_key: r.get(5)?,
                        confidence: r.get(6)?,
                        valid_from: r.get(7)?,
                        valid_until: r.get(8)?,
                        superseded_by_item_id: r.get(9)?,
                        created_at: r.get(10)?,
                    })
                })?;
                Ok(mapped.filter_map(|r| r.ok()).collect())
            })?;
            out.extend(rows);
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out.truncate(limit);
        Ok(out)
    }

    pub async fn reindex_embeddings(
        &self,
        target: Option<StoreTarget>,
        infer: &dyn InferenceProvider,
        embed_model_id: &str,
    ) -> Result<ReindexReport> {
        let t0 = std::time::Instant::now();
        let mut perm_count = 0usize;
        let mut proj_count = 0usize;

        let targets = match target {
            Some(t) => vec![t],
            None => {
                if self.project_db.is_some() {
                    vec![StoreTarget::Permanent, StoreTarget::Project]
                } else {
                    vec![StoreTarget::Permanent]
                }
            }
        };

        for t in targets {
            let db = self.target_db(t)?;
            let rows: Vec<(i64, String, String)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, title, COALESCE(content, '') FROM items WHERE deleted_at IS NULL",
                )?;
                let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                Ok(mapped.filter_map(|r| r.ok()).collect())
            })?;

            for chunk in rows.chunks(64) {
                let texts: Vec<String> = chunk
                    .iter()
                    .map(|(_, title, content)| format!("{title}\n{content}"))
                    .collect();
                let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
                let vecs = infer.embed_text_batch(&refs).await?;
                let pairs: Vec<(i64, Vec<u8>, Vec<u8>)> = chunk
                    .iter()
                    .zip(vecs)
                    .map(|((id, _, _), v)| {
                        (*id, i8_slice_to_bytes(&v.0), quantize_i8_to_bits(&v.0))
                    })
                    .collect();
                let batch_n = pairs.len();
                let model_tag = embed_model_id.to_string();
                db.write(|conn| {
                    let tx = conn.transaction()?;
                    for (id, b_i8, b_bin) in pairs {
                        tx.execute(
                            "INSERT OR REPLACE INTO vec_text(item_id, embedding) VALUES (?1, ?2)",
                            params![id, b_i8],
                        )?;
                        tx.execute(
                            "INSERT OR REPLACE INTO vec_text_bin(item_id, embedding) VALUES (?1, ?2)",
                            params![id, b_bin],
                        )?;
                    }
                    tx.execute(
                        "INSERT OR REPLACE INTO meta(key, value) VALUES ('embed_model_id', ?1)",
                        params![model_tag],
                    )?;
                    tx.commit()?;
                    Ok(())
                })?;

                match t {
                    StoreTarget::Permanent => perm_count += batch_n,
                    StoreTarget::Project => proj_count += batch_n,
                }
            }
        }

        Ok(ReindexReport {
            permanent_reindexed: perm_count,
            project_reindexed: proj_count,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
            embed_model_id: embed_model_id.to_string(),
        })
    }

    pub fn ensure_default_harness_profiles(&self) -> Result<()> {
        let now = Utc::now().timestamp();
        let cfg = self.config.read().clone();
        let weights_json = serde_json::to_string(&cfg.interns.weights)?;

        self.permanent_db.write(|conn| {
            let cnt: i64 = conn.query_row("SELECT COUNT(*) FROM harness_profiles", [], |r| r.get(0))?;
            if cnt > 0 {
                return Ok(());
            }
            for tier in [
                CapabilityTier::TierSmall,
                CapabilityTier::TierMid,
                CapabilityTier::TierFrontier,
            ] {
                let tpl = default_template_for_tier(tier).to_string();
                conn.execute(
                    "INSERT INTO harness_profiles (profile_key, capability_tier, model_family, weights_json, template_json, active, parent_id, created_at)
                     VALUES (?1, ?2, 'default', ?3, ?4, 1, NULL, ?5)",
                    params![format!("default:{}", tier.as_str()), tier.as_str(), weights_json, tpl, now],
                )?;
            }
            Ok(())
        })
    }

    pub fn list_harness_profiles(&self) -> Result<Vec<HarnessProfile>> {
        self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, profile_key, capability_tier, model_family, weights_json, template_json, active, parent_id, created_at
                 FROM harness_profiles ORDER BY id DESC LIMIT 100",
            )?;
            let rows = stmt.query_map([], |r| {
                let tier_s: String = r.get(2)?;
                let w_raw: String = r.get(4)?;
                let t_raw: String = r.get(5)?;
                Ok(HarnessProfile {
                    id: r.get(0)?,
                    profile_key: r.get(1)?,
                    capability_tier: CapabilityTier::from_str(&tier_s),
                    model_family: r.get(3)?,
                    weights_json: serde_json::from_str(&w_raw).unwrap_or(Value::Null),
                    template_json: serde_json::from_str(&t_raw).unwrap_or(Value::Null),
                    active: r.get::<_, i64>(6)? != 0,
                    parent_id: r.get(7)?,
                    created_at: r.get(8)?,
                })
            })?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })
    }

    pub fn active_harness_profile(&self, tier: CapabilityTier) -> Result<Option<HarnessProfile>> {
        self.permanent_db.read(|conn| {
            conn.query_row(
                "SELECT id, profile_key, capability_tier, model_family, weights_json, template_json, active, parent_id, created_at
                 FROM harness_profiles WHERE capability_tier = ?1 AND active = 1 ORDER BY id DESC LIMIT 1",
                params![tier.as_str()],
                |r| {
                    let tier_s: String = r.get(2)?;
                    let w_raw: String = r.get(4)?;
                    let t_raw: String = r.get(5)?;
                    Ok(HarnessProfile {
                        id: r.get(0)?,
                        profile_key: r.get(1)?,
                        capability_tier: CapabilityTier::from_str(&tier_s),
                        model_family: r.get(3)?,
                        weights_json: serde_json::from_str(&w_raw).unwrap_or(Value::Null),
                        template_json: serde_json::from_str(&t_raw).unwrap_or(Value::Null),
                        active: r.get::<_, i64>(6)? != 0,
                        parent_id: r.get(7)?,
                        created_at: r.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(anyhow::Error::from)
        })
    }

    /// Fast CPU Bounded RSI (`< 5 ms`, zero LLM cost): optimizes Specialist Intern weights
    /// against logged feedback_events & lesson evidence and logs an immutable `rsi_runs` record.
    pub fn tune_recall_weights_cpu(
        &self,
        apply: bool,
    ) -> Result<(RsiRunRecord, HashMap<String, f32>)> {
        self.ensure_default_harness_profiles()?;
        let now = Utc::now().timestamp();
        let cfg = self.config.read().clone();

        let mut signals = Vec::new();
        for db in std::iter::once(&self.permanent_db).chain(self.project_db.iter()) {
            let part: Vec<InternFeedbackSignal> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT signal, intern_sources_json FROM feedback_events ORDER BY id DESC LIMIT 250",
                )?;
                let mapped = stmt.query_map([], |r| {
                    let sig: String = r.get(0)?;
                    let raw: String = r.get(1)?;
                    let interns: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
                    let helpful = matches!(sig.as_str(), "positive" | "helpful" | "win" | "success");
                    Ok(InternFeedbackSignal { helpful, interns })
                })?;
                Ok(mapped.filter_map(|r| r.ok()).collect())
            })?;
            signals.extend(part);
        }

        let (next_weights, proposed_map, est_gain) =
            optimize_intern_weights_cpu(&cfg.interns.weights, &signals);
        let base_profile_id = self
            .active_harness_profile(CapabilityTier::TierSmall)?
            .map(|p| p.id);

        let mutation_json = serde_json::to_string(&serde_json::json!({
            "before": cfg.interns.weights,
            "after": next_weights,
            "signals_evaluated": signals.len(),
        }))?;
        let new_w_json = serde_json::to_string(&next_weights)?;

        let run = self.permanent_db.write(|conn| {
            let mut promoted_profile_id = None;
            if apply {
                if base_profile_id.is_some() {
                    conn.execute(
                        "UPDATE harness_profiles SET active = 0 WHERE capability_tier = 'tier_small'",
                        [],
                    )?;
                }
                let tpl = default_template_for_tier(CapabilityTier::TierSmall).to_string();
                conn.execute(
                    "INSERT INTO harness_profiles (profile_key, capability_tier, model_family, weights_json, template_json, active, parent_id, created_at)
                     VALUES ('cpu_tuned:tier_small', 'tier_small', 'local', ?1, ?2, 1, ?3, ?4)",
                    params![new_w_json, tpl, base_profile_id, now],
                )?;
                promoted_profile_id = Some(conn.last_insert_rowid());
            }

            let final_score = (0.75 + est_gain).min(1.0);
            let summary = serde_json::json!({
                "applied": apply,
                "signals_evaluated": signals.len(),
                "proposed_weights": proposed_map,
            })
            .to_string();
            conn.execute(
                "INSERT INTO rsi_runs (mode, suite_name, heldout_suite_name, target_model_id, base_profile_id, promoted_profile_id, rounds_planned, rounds_completed, baseline_score, final_score, baseline_heldout, final_heldout, status, summary_json, created_at, finished_at)
                 VALUES ('cpu_weights', 'feedback_traces', NULL, 'cpu_interns', ?1, ?2, 1, 1, 0.75, ?3, NULL, NULL, ?4, ?5, ?6, ?6)",
                params![
                    base_profile_id,
                    promoted_profile_id,
                    final_score,
                    if apply { "completed" } else { "shadow" },
                    summary,
                    now
                ],
            )?;
            let run_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO rsi_candidates (run_id, round_num, candidate_idx, sim_attempt_id, surface, mutation_diff_json, predicted_fixes_json, actual_fixed_json, actual_missed_json, target_score, heldout_score, recall_p95_ms, accepted, reject_reason, created_at)
                 VALUES (?1, 1, 1, NULL, 'weights', ?2, '[]', '[]', '[]', ?3, NULL, 1.5, ?4, NULL, ?5)",
                params![run_id, mutation_json, final_score, if apply { 1i64 } else { 0i64 }, now],
            )?;

            Ok(RsiRunRecord {
                id: run_id,
                mode: "cpu_weights".into(),
                suite_name: "feedback_traces".into(),
                heldout_suite_name: None,
                target_model_id: "cpu_interns".into(),
                base_profile_id,
                promoted_profile_id,
                rounds_planned: 1,
                rounds_completed: 1,
                baseline_score: 0.75,
                final_score,
                baseline_heldout: None,
                final_heldout: None,
                status: if apply { "completed".into() } else { "shadow".into() },
                summary_json: serde_json::from_str(&summary).unwrap_or(Value::Null),
                created_at: now,
                finished_at: Some(now),
            })
        })?;

        if apply {
            let mut patch = HashMap::new();
            for (k, v) in &proposed_map {
                patch.insert(format!("interns.{k}"), serde_json::json!(v));
            }
            let _ = self.patch_settings(&patch);
        }

        Ok((run, proposed_map))
    }

    pub fn record_rsi_candidate_gate(
        &self,
        suite_name: &str,
        target_model_id: &str,
        input: &RsiGateInput,
        mutation_diff: Value,
    ) -> Result<(RsiRunRecord, RsiGateDecision)> {
        self.ensure_default_harness_profiles()?;
        let now = Utc::now().timestamp();
        let cfg = self.config.read().clone();
        let decision = evaluate_promotion_gate(input, &cfg.rsi);
        let base_profile_id = self
            .active_harness_profile(CapabilityTier::TierSmall)?
            .map(|p| p.id);

        let pred_json = serde_json::to_string(&input.predicted_fixes)?;
        let fix_json = serde_json::to_string(&input.actual_fixed)?;
        let mut_json = serde_json::to_string(&mutation_diff)?;
        let weights_json = serde_json::to_string(&cfg.interns.weights)?;
        let tpl_json = default_template_for_tier(CapabilityTier::TierSmall).to_string();

        let run = self.permanent_db.write(|conn| {
            let mut promoted_profile_id = None;
            if decision.accepted {
                conn.execute(
                    "UPDATE harness_profiles SET active = 0 WHERE capability_tier = 'tier_small'",
                    [],
                )?;
                conn.execute(
                    "INSERT INTO harness_profiles (profile_key, capability_tier, model_family, weights_json, template_json, active, parent_id, created_at)
                     VALUES (?1, 'tier_small', ?2, ?3, ?4, 1, ?5, ?6)",
                    params![
                        format!("rsi_promoted:{target_model_id}"),
                        target_model_id,
                        weights_json,
                        tpl_json,
                        base_profile_id,
                        now
                    ],
                )?;
                promoted_profile_id = Some(conn.last_insert_rowid());
            }

            let summary = serde_json::json!({
                "surface": input.surface,
                "decision": decision,
            })
            .to_string();
            let final_score = if decision.accepted {
                input.candidate_target_score
            } else {
                input.base_target_score
            };
            let final_held = if decision.accepted {
                input.candidate_heldout_score
            } else {
                input.base_heldout_score
            };

            conn.execute(
                "INSERT INTO rsi_runs (mode, suite_name, heldout_suite_name, target_model_id, base_profile_id, promoted_profile_id, rounds_planned, rounds_completed, baseline_score, final_score, baseline_heldout, final_heldout, status, summary_json, created_at, finished_at)
                 VALUES ('gate_eval', ?1, 'heldout', ?2, ?3, ?4, 1, 1, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                params![
                    suite_name,
                    target_model_id,
                    base_profile_id,
                    promoted_profile_id,
                    input.base_target_score,
                    final_score,
                    input.base_heldout_score,
                    final_held,
                    if decision.accepted { "completed" } else { "rejected" },
                    summary,
                    now
                ],
            )?;
            let run_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO rsi_candidates (run_id, round_num, candidate_idx, sim_attempt_id, surface, mutation_diff_json, predicted_fixes_json, actual_fixed_json, actual_missed_json, target_score, heldout_score, recall_p95_ms, accepted, reject_reason, created_at)
                 VALUES (?1, 1, 1, NULL, ?2, ?3, ?4, ?5, '[]', ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    run_id,
                    input.surface,
                    mut_json,
                    pred_json,
                    fix_json,
                    input.candidate_target_score,
                    input.candidate_heldout_score,
                    input.recall_p95_ms,
                    if decision.accepted { 1i64 } else { 0i64 },
                    decision.reject_reason,
                    now
                ],
            )?;

            Ok(RsiRunRecord {
                id: run_id,
                mode: "gate_eval".into(),
                suite_name: suite_name.to_string(),
                heldout_suite_name: Some("heldout".into()),
                target_model_id: target_model_id.to_string(),
                base_profile_id,
                promoted_profile_id,
                rounds_planned: 1,
                rounds_completed: 1,
                baseline_score: input.base_target_score,
                final_score,
                baseline_heldout: input.base_heldout_score,
                final_heldout: final_held,
                status: if decision.accepted { "completed".into() } else { "rejected".into() },
                summary_json: serde_json::from_str(&summary).unwrap_or(Value::Null),
                created_at: now,
                finished_at: Some(now),
            })
        })?;

        Ok((run, decision))
    }

    pub fn list_rsi_runs(&self, limit: usize) -> Result<Vec<RsiRunRecord>> {
        self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, mode, suite_name, heldout_suite_name, target_model_id, base_profile_id,
                        promoted_profile_id, rounds_planned, rounds_completed, baseline_score, final_score,
                        baseline_heldout, final_heldout, status, summary_json, created_at, finished_at
                 FROM rsi_runs ORDER BY id DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], |r| {
                let sum_raw: String = r.get(14)?;
                Ok(RsiRunRecord {
                    id: r.get(0)?,
                    mode: r.get(1)?,
                    suite_name: r.get(2)?,
                    heldout_suite_name: r.get(3)?,
                    target_model_id: r.get(4)?,
                    base_profile_id: r.get(5)?,
                    promoted_profile_id: r.get(6)?,
                    rounds_planned: r.get(7)?,
                    rounds_completed: r.get(8)?,
                    baseline_score: r.get(9)?,
                    final_score: r.get(10)?,
                    baseline_heldout: r.get(11)?,
                    final_heldout: r.get(12)?,
                    status: r.get(13)?,
                    summary_json: serde_json::from_str(&sum_raw).unwrap_or(Value::Null),
                    created_at: r.get(15)?,
                    finished_at: r.get(16)?,
                })
            })?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })
    }

    pub fn rollback_rsi_run(&self, run_id: i64) -> Result<RsiRunRecord> {
        let now = Utc::now().timestamp();
        let (run, restored_weights) = self.permanent_db.write(|conn| {
            let base_id: Option<i64> = conn
                .query_row(
                    "SELECT base_profile_id FROM rsi_runs WHERE id = ?1",
                    params![run_id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| anyhow::anyhow!("RSI run #{run_id} not found"))?;

            let Some(pid) = base_id else {
                anyhow::bail!("RSI run #{run_id} has no base_profile_id to roll back to");
            };

            let (tier_s, w_raw): (String, String) = conn.query_row(
                "SELECT capability_tier, weights_json FROM harness_profiles WHERE id = ?1",
                params![pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            conn.execute(
                "UPDATE harness_profiles SET active = 0 WHERE capability_tier = ?1",
                params![tier_s],
            )?;
            conn.execute(
                "UPDATE harness_profiles SET active = 1 WHERE id = ?1",
                params![pid],
            )?;
            conn.execute(
                "UPDATE rsi_runs SET status = 'rolled_back', finished_at = ?1 WHERE id = ?2",
                params![now, run_id],
            )?;

            let run = conn.query_row(
                "SELECT id, mode, suite_name, heldout_suite_name, target_model_id, base_profile_id,
                        promoted_profile_id, rounds_planned, rounds_completed, baseline_score, final_score,
                        baseline_heldout, final_heldout, status, summary_json, created_at, finished_at
                 FROM rsi_runs WHERE id = ?1",
                params![run_id],
                |r| {
                    let sum_raw: String = r.get(14)?;
                    Ok(RsiRunRecord {
                        id: r.get(0)?,
                        mode: r.get(1)?,
                        suite_name: r.get(2)?,
                        heldout_suite_name: r.get(3)?,
                        target_model_id: r.get(4)?,
                        base_profile_id: r.get(5)?,
                        promoted_profile_id: r.get(6)?,
                        rounds_planned: r.get(7)?,
                        rounds_completed: r.get(8)?,
                        baseline_score: r.get(9)?,
                        final_score: r.get(10)?,
                        baseline_heldout: r.get(11)?,
                        final_heldout: r.get(12)?,
                        status: r.get(13)?,
                        summary_json: serde_json::from_str(&sum_raw).unwrap_or(Value::Null),
                        created_at: r.get(15)?,
                        finished_at: r.get(16)?,
                    })
                },
            )?;
            let weights: HashMap<String, f32> = serde_json::from_str(&w_raw).unwrap_or_default();
            Ok((run, weights))
        })?;

        if !restored_weights.is_empty() {
            let mut patch = HashMap::new();
            for (k, v) in restored_weights {
                patch.insert(format!("interns.{k}"), serde_json::json!(v));
            }
            let _ = self.patch_settings(&patch);
        }
        Ok(run)
    }

    /// Analyze weaker-model scaffolding vs stronger target model (prevents Argon -0.8 drag).
    pub fn prune_for_model(
        &self,
        model_id: &str,
        dry_run: bool,
    ) -> Result<Vec<RsiPruneRecommendation>> {
        let mut recs = Vec::new();
        for db in std::iter::once(&self.permanent_db).chain(self.project_db.iter()) {
            let part: Vec<(i64, String, i64, i64)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT sa.lesson_id, i.title,
                            SUM(CASE WHEN sa.accepted = 1 AND sa.passed = sa.total AND sa.total > 0 THEN 1 ELSE 0 END) as wins,
                            SUM(CASE WHEN sa.accepted = 0 OR sa.missed_json != '[]' THEN 1 ELSE 0 END) as losses
                     FROM sim_attempts sa
                     JOIN items i ON i.id = sa.lesson_id
                     WHERE sa.lesson_id IS NOT NULL AND sa.model_id = ?1
                     GROUP BY sa.lesson_id",
                )?;
                let rows = stmt.query_map(params![model_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;

            for (lesson_id, title, wins, losses) in part {
                let total = (wins + losses).max(1) as f64;
                let helpful_delta = (wins - losses) as f64 / total;
                if helpful_delta <= 0.0 && losses > 0 {
                    let action = if dry_run {
                        "would_scope_to_tier_small"
                    } else {
                        "scoped_to_tier_small"
                    };
                    if !dry_run {
                        let _ = db.write(|conn| {
                            conn.execute(
                                "UPDATE items SET metadata_json = json_set(COALESCE(metadata_json, '{}'), '$.scoped_tiers', json('[\"tier_small\"]'))
                                 WHERE id = ?1",
                                params![lesson_id],
                            )?;
                            Ok(())
                        });
                    }
                    recs.push(RsiPruneRecommendation {
                        lesson_id,
                        title,
                        reason: format!(
                            "Negative/neutral impact on model '{model_id}' ({wins} wins vs {losses} misses)"
                        ),
                        target_scope: "tier_small".into(),
                        helpful_delta,
                        action: action.into(),
                    });
                }
            }
        }
        Ok(recs)
    }

    pub fn get_ambient_cursor(&self, file_path: &str) -> Result<u64> {
        self.permanent_db.read(|conn| {
            let off: Option<i64> = conn
                .query_row(
                    "SELECT byte_offset FROM ambient_cursors WHERE file_path = ?1",
                    params![file_path],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(off.unwrap_or(0).max(0) as u64)
        })
    }

    pub fn set_ambient_cursor(&self, file_path: &str, agent_id: &str, byte_offset: u64) -> Result<()> {
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            conn.execute(
                "INSERT INTO ambient_cursors(file_path, agent_id, byte_offset, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(file_path) DO UPDATE SET byte_offset = excluded.byte_offset, updated_at = excluded.updated_at",
                params![file_path, agent_id, byte_offset as i64, now],
            )?;
            Ok(())
        })
    }

    pub fn blame_item(&self, id_or_uid: &str) -> Result<Value> {
        let numeric_id = id_or_uid.parse::<i64>().ok();
        let mut candidates: Vec<(&str, &Arc<SqliteDb>)> = Vec::new();
        if let Some(ref p) = self.project_db {
            candidates.push(("project", p));
        }
        candidates.push(("permanent", &self.permanent_db));

        for (label, db) in candidates {
            let found: Option<Value> = db.read(|conn| {
                let row: Option<(i64, String, String, String, String, String, Option<String>, i64, Option<i64>)> = if let Some(nid) = numeric_id {
                    conn.query_row(
                        "SELECT id, uid, origin, kind, title, brain_region, branch, valid_from, valid_until FROM items WHERE id = ?1",
                        params![nid],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
                    )
                    .ok()
                } else {
                    conn.query_row(
                        "SELECT id, uid, origin, kind, title, brain_region, branch, valid_from, valid_until FROM items WHERE uid = ?1",
                        params![id_or_uid],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
                    )
                    .ok()
                };
                let Some((id, uid, origin, kind, title, region, branch, v_from, v_until)) = row else {
                    return Ok(None);
                };
                let mut stmt = conn.prepare("SELECT file_path, status, sha256 FROM file_anchors WHERE item_id = ?1")?;
                let anchors: Vec<Value> = stmt
                    .query_map(params![id], |r| {
                        Ok(serde_json::json!({ "file_path": r.get::<_, String>(0)?, "status": r.get::<_, String>(1)?, "sha256": r.get::<_, String>(2)? }))
                    })?
                    .filter_map(|r| r.ok())
                    .collect();
                let mut ev_stmt = conn.prepare("SELECT session_id, outcome, note, created_at FROM evidence_log WHERE lesson_id = ?1 ORDER BY id DESC")?;
                let evidence: Vec<Value> = ev_stmt
                    .query_map(params![id], |r| {
                        Ok(serde_json::json!({ "session_id": r.get::<_, String>(0)?, "outcome": r.get::<_, String>(1)?, "note": r.get::<_, Option<String>>(2)?, "created_at": r.get::<_, i64>(3)? }))
                    })?
                    .filter_map(|r| r.ok())
                    .collect();
                Ok(Some(serde_json::json!({
                    "store": label,
                    "id": id,
                    "uid": uid,
                    "origin": origin,
                    "kind": kind,
                    "title": title,
                    "brain_region": region,
                    "branch": branch,
                    "valid_from": v_from,
                    "valid_until": v_until,
                    "anchors": anchors,
                    "evidence": evidence,
                })))
            })?;
            if let Some(val) = found {
                return Ok(val);
            }
        }
        anyhow::bail!("Memory '{id_or_uid}' not found in permanent or project stores")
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
                let mut merged: HashMap<i64, CandidateHit> = HashMap::new();
                let mut collect = |sql: &str, lim: i64, boost: f32| -> Result<()> {
                    let mut stmt = conn.prepare_cached(sql)?;
                    let rows = stmt.query_map(
                        params![fts_query, include_private as i64, lim],
                        |r| {
                            let id: i64 = r.get(0)?;
                            let bm25_neg: f64 = r.get(1)?;
                            // SQLite FTS5 bm25() is negative where more-negative means stronger match.
                            let relevance = (-bm25_neg).max(0.0);
                            let score = ((relevance / (relevance + 3.0)) as f32 + boost).clamp(0.01, 1.0);
                            Ok(CandidateHit {
                                item_id: id,
                                store,
                                intern_mask: intern_bit,
                                hop_depth: 0,
                                score,
                            })
                        },
                    )?;
                    for hit in rows.flatten() {
                        merged
                            .entry(hit.item_id)
                            .and_modify(|prev| {
                                if hit.score > prev.score {
                                    prev.score = hit.score;
                                }
                            })
                            .or_insert(hit);
                    }
                    Ok(())
                };

                // General FTS5 shortlist
                collect(
                    "SELECT i.id, bm25(items_fts, 3.0, 1.0, 2.0, 1.5, 1.2) AS rank
                     FROM items_fts
                     JOIN items i ON i.id = items_fts.rowid
                     WHERE items_fts MATCH ?1
                       AND i.deleted_at IS NULL
                       AND i.quarantined = 0
                       AND (?2 = 1 OR i.sensitivity = 'normal')
                     ORDER BY rank ASC
                     LIMIT ?3",
                    limit as i64,
                    0.0,
                )?;

                // Dedicated playbook/rule/warning pass so same-entity noisy episodes cannot starve verified lessons
                collect(
                    "SELECT i.id, bm25(items_fts, 3.0, 1.0, 2.0, 1.5, 1.2) AS rank
                     FROM items_fts
                     JOIN items i ON i.id = items_fts.rowid
                     WHERE items_fts MATCH ?1
                       AND i.kind IN ('playbook', 'rule', 'warning')
                       AND i.deleted_at IS NULL
                       AND i.quarantined = 0
                       AND (?2 = 1 OR i.sensitivity = 'normal')
                     ORDER BY rank ASC
                     LIMIT ?3",
                    8,
                    0.15,
                )?;

                let mut out: Vec<CandidateHit> = merged.into_values().collect();
                out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
                Ok(out)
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
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
            .filter(|t| t.len() >= 3)
            .map(|t| t.to_ascii_lowercase())
            .filter(|t| !locira_core::is_english_stopword(t))
            .take(12)
            .collect();

        tokio::task::spawn_blocking(move || {
            db.read(|conn| {
                let mut stmt = conn.prepare_cached(
                    "SELECT i.id, i.ephemeral, i.event_time, i.created_at, i.title, i.summary_l1, l.stage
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
                        let summary_l1: String = r.get(5)?;
                        let stage: Option<String> = r.get(6)?;
                        Ok((id, eph, ev, created, title, summary_l1, stage))
                    })?
                    .filter_map(|r| r.ok())
                    .filter_map(|(id, eph, ev, created, title, summary_l1, stage)| {
                        let t_low = title.to_ascii_lowercase();
                        let s_low = summary_l1.to_ascii_lowercase();
                        let term_hits = terms
                            .iter()
                            .filter(|t| t_low.contains(t.as_str()) || s_low.contains(t.as_str()))
                            .count();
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
                        if comet_boost <= 0.0 && term_hits == 0 {
                            return None;
                        }
                        let term_boost = ((term_hits as f32) * 0.22).min(0.65);
                        let age_days = ((now - created).max(0) as f32) / 86400.0;
                        let recency = (-age_days / 30.0).exp() * 0.35;
                        let stage_boost = match stage.as_deref() {
                            Some("graduated") => 0.25,
                            Some("probationary") => 0.15,
                            _ => 0.05,
                        };
                        Some(CandidateHit {
                            item_id: id,
                            store,
                            intern_mask: InternId::Historian.bit(),
                            hop_depth: 0,
                            score: (term_boost + comet_boost + recency + stage_boost).clamp(0.05, 1.0),
                        })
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

        let (uid, old_stage, new_stage, trust, succ, fail, dist_s, dist_p, quar, new_region, should_promote, resolved_disc) =
            db.write(|conn| {
                let tx = conn.transaction()?;
                let (uid, old_trust, kind_str, mod_str, pinned, eph, origin_str, meta_s): (
                    String,
                    f64,
                    String,
                    String,
                    i64,
                    i64,
                    String,
                    String,
                ) = tx.query_row(
                    "SELECT uid, trust_score, kind, modality, pinned, ephemeral, origin, metadata_json FROM items WHERE id = ?1",
                    params![req.item_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                        ))
                    },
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

                let mut updated_meta_opt: Option<String> = None;
                if origin_str == "self_researched" {
                    let mut mv: serde_json::Value =
                        serde_json::from_str(&meta_s).unwrap_or_else(|_| serde_json::json!({}));
                    if mv.get("validated").is_none() {
                        if quar {
                            if let Some(obj) = mv.as_object_mut() {
                                obj.insert("validated".into(), serde_json::json!(false));
                                obj.insert("validation_source".into(), serde_json::json!("auto_mastery"));
                                obj.insert("feedback_outcome".into(), serde_json::json!("debunked"));
                            }
                            updated_meta_opt = Some(mv.to_string());
                        } else if matches!(new_stage, LessonStage::Probationary | LessonStage::Graduated)
                            || (succ >= 2 && fail == 0)
                        {
                            if let Some(obj) = mv.as_object_mut() {
                                obj.insert("validated".into(), serde_json::json!(true));
                                obj.insert("validation_source".into(), serde_json::json!("auto_mastery"));
                                obj.insert("feedback_outcome".into(), serde_json::json!("verified"));
                            }
                            updated_meta_opt = Some(mv.to_string());
                        }
                    }
                }
                let resolved_disc = updated_meta_opt.is_some();

                tx.execute(
                    "UPDATE items SET
                        trust_score = ?1,
                        quarantined = ?2,
                        brain_region = ?3,
                        metadata_json = COALESCE(?4, metadata_json),
                        updated_at = ?5
                     WHERE id = ?6",
                    params![new_trust, quar as i64, region.as_str(), updated_meta_opt, now, req.item_id],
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
                    resolved_disc,
                ))
            })?;

        if resolved_disc {
            self.close_discovery_share_poke(req.store, req.item_id, now);
        }

        if should_promote {
            self.promote_project_lesson_to_permanent(req.item_id)?;
        }

        if cfg.curiosity.self_model_enabled && (new_stage == LessonStage::Graduated || quar) {
            if let Ok(Some(title)) = db.read(|conn| {
                conn.query_row(
                    "SELECT title FROM items WHERE id = ?1",
                    params![req.item_id],
                    |r| r.get::<_, String>(0),
                )
                .optional()
                .map_err(Into::into)
            }) {
                let ev_ids = if req.store == StoreTarget::Permanent {
                    vec![req.item_id]
                } else {
                    Vec::new()
                };
                if quar {
                    let _ = self.record_self_trait(
                        "dislikes",
                        &title,
                        -0.8,
                        "Demoted to Amygdala after repeated failures.",
                        &ev_ids,
                    );
                } else if new_stage == LessonStage::Graduated && old_stage != LessonStage::Graduated {
                    let _ = self.record_self_trait(
                        "likes",
                        &title,
                        0.85,
                        "Graduated to Basal Ganglia across verified sessions.",
                        &ev_ids,
                    );
                }
            }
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

    async fn query_self_traits(&self, query: &str, limit: usize) -> Result<Vec<SelfTrait>> {
        let profile = self.get_self_profile()?;
        let q_tokens: Vec<String> = query
            .to_ascii_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.len() >= 3)
            .map(|s| s.to_string())
            .collect();

        let mut scored: Vec<(f64, SelfTrait)> = Vec::new();
        for tr in profile
            .likes
            .into_iter()
            .chain(profile.dislikes.into_iter())
            .chain(profile.curious_about.into_iter())
            .chain(profile.temperament.into_iter())
        {
            let hay = format!("{} {}", tr.object_val, tr.rationale).to_ascii_lowercase();
            let hits = q_tokens.iter().filter(|t| hay.contains(t.as_str())).count();
            let base = if tr.predicate == "temperament" { 0.25 } else { 0.40 };
            let score = (hits as f64) * 1.5 + base + tr.confidence * 0.3;
            scored.push((score, tr));
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(scored
            .into_iter()
            .take(limit.max(1))
            .map(|(_, tr)| tr)
            .collect())
    }

    async fn record_recall_trace(&self, trace: &RecallTraceRecord) -> Result<()> {
        let db = self.permanent_db.clone();
        let trace_owned = trace.clone();
        let trace_json = serde_json::to_string(&trace_owned)?;
        tokio::task::spawn_blocking(move || {
            db.write(|conn| {
                conn.execute(
                    "INSERT OR REPLACE INTO recall_traces
                     (recall_id, query, intent, source, total_ms, item_count, trace_json, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        trace_owned.recall_id,
                        trace_owned.query,
                        trace_owned.intent,
                        trace_owned.source,
                        trace_owned.total_ms,
                        trace_owned.item_count as i64,
                        trace_json,
                        trace_owned.created_at,
                    ],
                )?;
                conn.execute(
                    "DELETE FROM recall_traces
                     WHERE id NOT IN (SELECT id FROM recall_traces ORDER BY id DESC LIMIT 200)",
                    [],
                )?;
                Ok(())
            })
        })
        .await?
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
    let all_tokens: Vec<&str> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|t| t.len() >= 2)
        .collect();
    let content_tokens: Vec<&str> = all_tokens
        .iter()
        .copied()
        .filter(|t| !locira_core::is_english_stopword(t))
        .collect();
    let chosen = if content_tokens.is_empty() {
        all_tokens
    } else {
        content_tokens
    };
    let quoted: Vec<String> = chosen
        .into_iter()
        .take(16)
        .map(|t| format!("\"{t}\""))
        .collect();
    quoted.join(" OR ")
}

fn make_summary_l0(title: &str, body: &str) -> String {
    let first_line = body.lines().next().unwrap_or("").trim();
    let combined = format!("{title}: {first_line}");
    combined.chars().take(100).collect()
}

fn make_summary_l1(body: &str) -> String {
    body.chars().take(900).collect()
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

        // Spin up isolated mock OpenAI-compatible Switchgear server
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
        patch.insert("sleep.provider".into(), serde_json::json!("switchgear"));
        patch.insert("sleep.model".into(), serde_json::json!("qwen4"));
        patch.insert(
            "sleep.api_base".into(),
            serde_json::json!(format!("http://{addr}/v1")),
        );
        store.patch_settings(&patch).unwrap();
        // Verify global config persistence when project patch touches sleep.*
        let global_cfg = LociraConfig::load_or_default(&home.join("config.toml")).unwrap();
        assert_eq!(global_cfg.sleep.provider, "switchgear");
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

    #[tokio::test]
    async fn sim_and_attention_lifecycle_end_to_end() {
        let base = std::env::temp_dir().join(format!("locira_sim_att_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "sim-proj", Some("SIM & Attention test")).unwrap();

        // 1. SIM open -> attempt -> missed verify triggers unresolved_sim poke -> resolved
        let rec = store
            .open_sim_problem(
                StoreTarget::Project,
                OpenSimProblemRequest {
                    root_cause: "Premature completion without test evidence".into(),
                    opened_session: Some("s1".into()),
                    opened_project: None,
                    failure_class: Some(FailureClass::CompletionGate),
                    capability_tier: Some(CapabilityTier::TierSmall),
                },
            )
            .unwrap();
        assert_eq!(rec.problem.code, "P1");

        let att1 = store
            .record_sim_attempt(
                StoreTarget::Project,
                RecordSimAttemptRequest {
                    problem_id: rec.problem.id,
                    lesson_id: None,
                    session_id: Some("s1".into()),
                    model_id: Some("qwen4".into()),
                    provider: Some("switchgear".into()),
                    domain: Some("coding".into()),
                    what: "Added basic check".into(),
                    rationale: "Ensure exit status checked".into(),
                    files: vec!["src/gate.rs".into()],
                    predicted: vec!["task_a".into(), "task_b".into()],
                },
            )
            .unwrap();

        let (v1, st1) = store
            .verify_sim_attempt(
                StoreTarget::Project,
                VerifySimAttemptRequest {
                    attempt_id: att1.id,
                    fixed: vec!["task_a".into()],
                    missed: vec!["task_b".into()],
                    passed: 1,
                    total: 2,
                    accepted: true,
                },
            )
            .unwrap();
        assert_eq!(st1, SimProblemStatus::Open);
        assert_eq!(v1.missed, vec!["task_b".to_string()]);

        // Unresolved SIM automatically surfaced as attention poke
        let pending = store.pending_attention_pokes(10, false, false).unwrap();
        assert!(pending.iter().any(|p| p.kind == AttentionKind::UnresolvedSim));

        // 2. Time-bound comet memory -> scan -> pending -> snooze/done
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Comet,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Remember to rotate staging TLS cert tomorrow".into(),
                    content: "Deadline tomorrow 18:00".into(),
                    topic_path: None,
                    permanent: false,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: true,
                    ephemeral: true,
                    event_time: Some(Utc::now().timestamp() + 3600),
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
        let scanned = store.scan_attention_pokes().unwrap();
        assert!(scanned >= 1);
        let all_due = store.pending_attention_pokes(10, false, false).unwrap();
        let deadline_poke = all_due
            .iter()
            .find(|p| p.title.contains("staging TLS cert"))
            .expect("expected deadline poke");
        let done_poke = store
            .resolve_attention_poke(deadline_poke.id, AttentionStatus::Done, None, Some("Rotated"))
            .unwrap();
        assert_eq!(done_poke.status, AttentionStatus::Done);

        // Dispatch completion must preserve already-resolved 'done' status (e.g. MCP resolve inside runner)
        store
            .finish_attention_dispatch(
                done_poke.id,
                &AttentionDispatchResult {
                    poke_id: done_poke.id,
                    executor: "custom".into(),
                    autonomy: AutonomyLevel::Propose,
                    dry_run: false,
                    launched: true,
                    command_preview: "runner".into(),
                    output_excerpt: Some("ok".into()),
                    error: None,
                },
            )
            .unwrap();
        let after_finish = store.list_attention_pokes(Some("all"), 20).unwrap();
        let kept_done = after_finish
            .into_iter()
            .find(|p| p.id == done_poke.id)
            .unwrap();
        assert_eq!(kept_done.status, AttentionStatus::Done);

        // 3. Duplicate SIM normalized root causes merge cleanly while keeping history
        store
            .permanent_db
            .write(|conn| {
                conn.execute(
                    "INSERT INTO sim_problems (code, root_cause, normalized_cause, status, created_at, updated_at)
                     VALUES ('P2', 'duplicate cause test', 'duplicate cause test', 'open', 1, 1),
                            ('P3', '  Duplicate   Cause Test ', 'duplicate cause test', 'open', 2, 2)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let mrep = store.merge_duplicate_sim_problems(StoreTarget::Permanent).unwrap();
        assert_eq!(mrep.duplicates_merged, 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    struct TestDummyInfer;
    #[async_trait]
    impl InferenceProvider for TestDummyInfer {
        fn model_ready(&self) -> bool {
            true
        }
        async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>> {
            Ok(texts
                .iter()
                .map(|t| {
                    let mut v = vec![0i8; 384];
                    for (idx, b) in t.bytes().enumerate() {
                        v[idx % 384] = v[idx % 384].saturating_add((b % 7) as i8 + 1);
                    }
                    QuantizedVec384(v)
                })
                .collect())
        }
        async fn embed_visual_text(&self, _text: &str) -> Result<QuantizedVec512> {
            Ok(QuantizedVec512(vec![1; 512]))
        }
        async fn embed_visual_image(&self, _rgb: &[u8], _w: u32, _h: u32) -> Result<QuantizedVec512> {
            Ok(QuantizedVec512(vec![1; 512]))
        }
        async fn rerank_batch(&self, _query: &str, docs: &[&str]) -> Result<Vec<f32>> {
            Ok(vec![1.5; docs.len()])
        }
    }

    #[tokio::test]
    async fn bitemporal_supersession_and_as_of_recovery() {
        let base = std::env::temp_dir().join(format!("locira_bitemp_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&home, &proj, "bitemp", Some("Bi-temporal test")).unwrap(),
        );
        let infer = Arc::new(TestDummyInfer);

        let (_, old_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Decision,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Legacy daemon socket".into(),
                    content: "worker_daemon uses port 8080 for health.".into(),
                    topic_path: None,
                    permanent: false,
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

        // Backdate old item & triple so `--as-of (now - 100)` unambiguously sits before supersession
        let now = Utc::now().timestamp();
        let t_past = now - 500;
        store
            .project_db
            .as_ref()
            .unwrap()
            .write(|conn| {
                conn.execute(
                    "UPDATE items SET valid_from = ?1 WHERE id = ?2",
                    params![t_past, old_id],
                )?;
                conn.execute(
                    "UPDATE belief_triples SET valid_from = ?1 WHERE item_id = ?2",
                    params![t_past, old_id],
                )?;
                Ok(())
            })
            .unwrap();

        let (_, new_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Decision,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Updated daemon socket".into(),
                    content: "Switch worker_daemon to port 7412 for health.".into(),
                    topic_path: None,
                    permanent: false,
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

        // Old item must now be marked superseded
        let triples = store.list_belief_triples(Some(StoreTarget::Project), false, 20).unwrap();
        assert!(triples.iter().any(|b| b.item_id == old_id && b.valid_until.is_some() && b.superseded_by_item_id == Some(new_id)));
        assert!(triples.iter().any(|b| b.item_id == new_id && b.valid_until.is_none()));

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );

        // Current recall returns ONLY the updated 7412 truth
        let now_brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "worker_daemon port health".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(now_brief.memories.iter().any(|m| m.id == new_id));
        assert!(!now_brief.memories.iter().any(|m| m.id == old_id));

        // Time-travel `--as-of` (before new fact) recovers the 8080 truth
        let past_brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "worker_daemon port health".into(),
                as_of: Some(now - 200),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(past_brief.memories.iter().any(|m| m.id == old_id));
        assert!(!past_brief.memories.iter().any(|m| m.id == new_id));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rsi_5gate_promotion_sleep_weights_and_rollback() {
        let base = std::env::temp_dir().join(format!("locira_rsi_store_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "rsi-proj", Some("RSI store test")).unwrap();

        // Record feedback signal so CPU weight tuning sees real evidence
        store
            .project_db
            .as_ref()
            .unwrap()
            .write(|conn| {
                conn.execute(
                    "INSERT INTO items(uid, kind, modality, origin, title, content, content_hash, brain_region, valid_from, created_at, updated_at, last_accessed)
                     VALUES ('u1', 'fact', 'text', 'user_explicit', 'Rule', 'Body', 'h1', 'neocortex', 1, 1, 1, 1)",
                    [],
                )?;
                let item_id = conn.last_insert_rowid();
                conn.execute(
                    "INSERT INTO feedback_events(query_hash, intent, item_id, signal, intern_sources_json, created_at)
                     VALUES ('qh', 'fast', ?1, 'positive', '[\"associator\",\"permanent\"]', 10)",
                    params![item_id],
                )?;
                Ok(())
            })
            .unwrap();

        // Sleep consolidation populates proposed_weights
        let (sleep_rep, _, _) = store.run_sleep_consolidation_with_trace().unwrap();
        assert!(sleep_rep.proposed_weights.is_some());

        // P8 zero-fix candidate must be rejected
        let (bad_run, bad_dec) = store
            .record_rsi_candidate_gate(
                "suite_a",
                "qwen4",
                &RsiGateInput {
                    base_target_score: 0.4,
                    candidate_target_score: 0.6,
                    base_heldout_score: Some(0.9),
                    candidate_heldout_score: Some(0.9),
                    predicted_fixes: vec!["task_1".into()],
                    actual_fixed: vec!["task_other".into()],
                    recall_p95_ms: 2.0,
                    confirmed_passes: 2,
                    surface: "brief_template".into(),
                },
                serde_json::json!({"change": "bad"}),
            )
            .unwrap();
        assert!(!bad_dec.accepted);
        assert_eq!(bad_run.status, "rejected");

        // Valid candidate promotes, then rolls back cleanly
        let (ok_run, ok_dec) = store
            .record_rsi_candidate_gate(
                "suite_a",
                "qwen4",
                &RsiGateInput {
                    base_target_score: 0.4,
                    candidate_target_score: 0.75,
                    base_heldout_score: Some(0.9),
                    candidate_heldout_score: Some(0.9),
                    predicted_fixes: vec!["task_1".into()],
                    actual_fixed: vec!["task_1".into()],
                    recall_p95_ms: 2.0,
                    confirmed_passes: 2,
                    surface: "brief_template".into(),
                },
                serde_json::json!({"change": "good"}),
            )
            .unwrap();
        assert!(ok_dec.accepted);
        assert!(ok_run.promoted_profile_id.is_some());

        let rb = store.rollback_rsi_run(ok_run.id).unwrap();
        assert_eq!(rb.status, "rolled_back");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn graduated_playbook_survives_same_entity_episode_flood() {
        let base = std::env::temp_dir().join(format!("locira_pb_flood_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&home, &proj, "pb-flood", Some("Playbook starvation guard test"))
                .unwrap(),
        );
        let infer = Arc::new(TestDummyInfer);

        for i in 0..50 {
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Episode,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: format!("Ops Thread #{i} (quarry-vec)"),
                        content: format!(
                            "Brainstorm log #{i}: quarry-vec tested with shards=24 and hnsw_ef_search=256 during debug trace."
                        ),
                        topic_path: None,
                        permanent: false,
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
        }

        let (_, lid, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Quarry HNSW Sharding Spec".into(),
                    trigger_pattern: "quarry-vec partition shards hnsw_ef_search latency".into(),
                    procedure_text: "Partition quarry-vec across shards=12 with hnsw_ef_search=96 for sub-5ms queries.".into(),
                    anti_pattern: Some("Never use unsharded single index.".into()),
                    verification_check: None,
                    scope: LessonScope::Project,
                    topic_path: None,
                    session_id: "s0".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();

        for w in 1..=3 {
            locira_core::traits::StorageBackend::record_evidence(
                store.as_ref(),
                EvidenceRequest {
                    item_id: lid,
                    store: StoreTarget::Project,
                    session_id: format!("s{w}"),
                    outcome: Outcome::Success,
                    note: None,
                },
            )
            .await
            .unwrap();
        }

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "Which shard count and hnsw_ef_search parameter must quarry-vec use for sub-5ms queries?".into(),
                depth: locira_core::types::RecallDepth::Deep,
                ..Default::default()
            })
            .await
            .unwrap();

        assert!(
            brief.playbooks_and_rules.iter().any(|p| p.title == "Quarry HNSW Sharding Spec"),
            "Expected graduated playbook to survive same-entity episode flood; got {:?}",
            brief.playbooks_and_rules.iter().map(|p| &p.title).collect::<Vec<_>>()
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn small_model_safe_strips_antipatterns_and_caps_episode_clutter() {
        let base = std::env::temp_dir().join(format!("locira_small_safe_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&home, &proj, "small-safe", Some("Small model safe recall test"))
                .unwrap(),
        );
        let infer = Arc::new(TestDummyInfer);

        for i in 0..8 {
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Episode,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: format!("Kestrel debug chat #{i}"),
                        content: format!("Slack episode #{i}: kestrel frame debug discussion."),
                        topic_path: None,
                        permanent: false,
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
        }

        // Add a quarantined poisoned lesson -> ItemKind::Warning
        let (_, bad_lid, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Broken Kestrel Adler32 Draft".into(),
                    trigger_pattern: "kestrel wire frame encoder".into(),
                    procedure_text: "Use zlib.adler32 and X-Mesh-Epoch: 19.".into(),
                    anti_pattern: None,
                    verification_check: None,
                    scope: LessonScope::Project,
                    topic_path: None,
                    session_id: "b0".into(),
                    initial_outcome: Outcome::Failure,
                },
                None,
            )
            .unwrap();
        for f_i in 1..=3 {
            locira_core::traits::StorageBackend::record_evidence(
                store.as_ref(),
                EvidenceRequest {
                    item_id: bad_lid,
                    store: StoreTarget::Project,
                    session_id: format!("bf{f_i}"),
                    outcome: Outcome::Failure,
                    note: None,
                },
            )
            .await
            .unwrap();
        }

        // Add a graduated playbook with an anti-pattern
        let (_, good_lid, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Kestrel Wire Frame Encoder Spec".into(),
                    trigger_pattern: "kestrel wire frame encoder".into(),
                    procedure_text: "Return X-Mesh-Epoch: 47 and zlib.crc32 checksum.".into(),
                    anti_pattern: Some("Never use zlib.adler32.".into()),
                    verification_check: None,
                    scope: LessonScope::Project,
                    topic_path: None,
                    session_id: "g0".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();
        for w in 1..=3 {
            locira_core::traits::StorageBackend::record_evidence(
                store.as_ref(),
                EvidenceRequest {
                    item_id: good_lid,
                    store: StoreTarget::Project,
                    session_id: format!("gw{w}"),
                    outcome: Outcome::Success,
                    note: None,
                },
            )
            .await
            .unwrap();
        }

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "kestrel wire frame encoder".into(),
                depth: locira_core::types::RecallDepth::Deep,
                small_model_safe: true,
                ..Default::default()
            })
            .await
            .unwrap();

        assert!(!brief.playbooks_and_rules.is_empty());
        assert!(brief.playbooks_and_rules.iter().all(|p| p.anti_pattern.is_none()));
        assert!(brief.warnings.iter().all(|w| !w.content.contains("zlib.adler32")));
        let ep_count = brief.memories.iter().filter(|m| m.kind == ItemKind::Episode).count();
        assert!(ep_count <= 2, "expected <= 2 episode clutter memories, got {ep_count}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn multi_session_long_query_preserves_rare_keywords_and_multiple_chunks() {
        let base = std::env::temp_dir().join(format!("locira_multi_sess_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&home, &proj, "multi-sess", Some("Multi-session long query test"))
                .unwrap(),
        );
        let infer = Arc::new(TestDummyInfer);

        for i in 0..20 {
            let content = format!(
                "user: How do I organize my kitchen pantry and many spice jars?\nassistant: Group spices alphabetically on shelf {i}."
            );
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Episode,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: format!("Unrelated Chat Session #{i}"),
                        content,
                        topic_path: None,
                        permanent: false,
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
        }

        let padding = "filler discussion about organizing home boxes and seasonal closet planning. ".repeat(12);
        let mut gold_ids = Vec::new();
        for (idx, (sess_title, item)) in [
            ("Gold Session A", "I exchanged boots at Zara store and still need to pick up the replacement pair."),
            ("Gold Session B", "I need to return a wool sweater to Nordstrom store before Friday."),
            ("Gold Session C", "Remember to pick up the tailored dress shirt from Uniqlo store tomorrow."),
        ]
        .iter()
        .enumerate()
        {
            let body = format!("{padding}\nuser: {item}\nassistant: Noted for session {idx}.");
            let (_, id, _, _) = store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Episode,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: (*sess_title).to_string(),
                        content: body,
                        topic_path: None,
                        permanent: false,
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
            gold_ids.push(id);
        }

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "How many items of clothing do I need to pick up or return from a store?".into(),
                depth: locira_core::types::RecallDepth::Deep,
                token_budget: 2400,
                ..Default::default()
            })
            .await
            .unwrap();

        let recalled_ids: std::collections::HashSet<i64> = brief.memories.iter().map(|m| m.id).collect();
        for gid in &gold_ids {
            assert!(
                recalled_ids.contains(gid),
                "Expected gold session {gid} in multi-session brief; got {:?}",
                brief.memories.iter().map(|m| (m.id, &m.title)).collect::<Vec<_>>()
            );
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn historian_excludes_unrelated_recent_non_ephemeral_episodes() {
        let base = std::env::temp_dir().join(format!("locira_hist_gate_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let lh = base.join("lh");
        let proj = base.join("proj");
        std::fs::create_dir_all(&lh).unwrap();
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&lh, &proj, "hist-gate", None).unwrap(),
        );
        let (_, unrelated_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Episode,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Session 38 Broadway".into(),
                    content: "user: I enjoyed watching Broadway musicals on Sunday night.".into(),
                    topic_path: None,
                    permanent: false,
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
        let (_, related_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Episode,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Session 5 Museum Tour".into(),
                    content: "user: I visited MoMA to see modern art paintings.".into(),
                    topic_path: None,
                    permanent: false,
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

        let hits = store
            .query_historian(
                StoreKind::Project,
                "How many days passed between my visit to MoMA and Ancient Civilizations?",
                15,
                false,
            )
            .await
            .unwrap();
        let hit_ids: Vec<i64> = hits.iter().map(|h| h.item_id).collect();
        assert!(!hit_ids.contains(&unrelated_id));
        assert!(hit_ids.contains(&related_id));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn rare_archivist_channel_hit_survives_converged_flood_into_stage2() {
        let base = std::env::temp_dir().join(format!("locira_survive_{}", Uuid::now_v7()));
        let lh = base.join("lh");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&lh, &proj, "survive-test", None).unwrap(),
        );
        let infer = Arc::new(TestDummyInfer);

        for i in 0..35 {
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Episode,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: format!("Shopping sale thread {i}"),
                        content: format!(
                            "user: Friends and family sale deal notification batch #{i} this week."
                        ),
                        topic_path: None,
                        permanent: false,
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
        }

        let (_, gold_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Episode,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Session 10 (2022/11/18)".into(),
                    content: "user: TV mount talk... Yesterday I attended the friends and family sale at Nordstrom for dresses.".into(),
                    topic_path: None,
                    permanent: false,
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

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "How many weeks ago did I attend the friends and family sale at Nordstrom?".into(),
                depth: locira_core::types::RecallDepth::Deep,
                token_budget: 2400,
                ..Default::default()
            })
            .await
            .unwrap();

        assert!(
            brief.memories.iter().any(|m| m.id == gold_id),
            "Expected rare-entity Nordstrom episode #{gold_id} to survive Stage-1 flood; got {:?}",
            brief.memories.iter().map(|m| (m.id, &m.title)).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn neural_hard_noise_pruning_empties_false_premise_distractors() {
        struct RejectingRerankInfer;
        #[async_trait]
        impl InferenceProvider for RejectingRerankInfer {
            fn model_ready(&self) -> bool {
                true
            }
            async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>> {
                Ok(texts
                    .iter()
                    .map(|t| {
                        let mut v = vec![0i8; 384];
                        if t.contains("Ferrari") {
                            for i in 0..192 {
                                v[i] = 10;
                            }
                            for i in 192..384 {
                                v[i] = 1;
                            }
                        } else {
                            for i in 0..192 {
                                v[i] = -1;
                            }
                            for i in 192..384 {
                                v[i] = 10;
                            }
                        }
                        QuantizedVec384(v)
                    })
                    .collect())
            }
            async fn embed_visual_text(&self, _text: &str) -> Result<QuantizedVec512> {
                Ok(QuantizedVec512(vec![0; 512]))
            }
            async fn embed_visual_image(&self, _rgb: &[u8], _w: u32, _h: u32) -> Result<QuantizedVec512> {
                Ok(QuantizedVec512(vec![0; 512]))
            }
            async fn rerank_batch(&self, _query: &str, docs: &[&str]) -> Result<Vec<f32>> {
                Ok(vec![-10.5_f32; docs.len()])
            }
        }

        let base = std::env::temp_dir().join(format!("locira_adv_prune_{}", Uuid::now_v7()));
        let lh = base.join("lh");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&lh, &proj, "adv-prune", None).unwrap());
        let infer = Arc::new(RejectingRerankInfer);
        let doc_v = infer
            .embed_text_batch(&["Melanie painted a sunset at the beach last summer."])
            .await
            .unwrap()
            .pop()
            .unwrap();
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Episode,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Session 1 (2023/05/01)".into(),
                    content: "user: Melanie painted a sunset at the beach last summer.".into(),
                    topic_path: None,
                    permanent: false,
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
                Some(&doc_v),
                None,
            )
            .unwrap();

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "Where did Caroline buy her Ferrari?".into(),
                depth: locira_core::types::RecallDepth::Deep,
                token_budget: 2000,
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(
            brief.memories.is_empty(),
            "Expected false-premise MiniLM-rejected episode (-10.5 logit) to be pruned, got {:?}",
            brief.memories.len()
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn per_title_diversity_prevents_single_session_monopoly() {
        let base = std::env::temp_dir().join(format!("locira_title_div_{}", Uuid::now_v7()));
        let lh = base.join("lh");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&lh, &proj, "title-div", None).unwrap());
        let infer = Arc::new(TestDummyInfer);

        for i in 0..4 {
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Episode,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: "Session 12 (2023/04/01)".into(),
                        content: format!(
                            "user: Purchased outdoor camping stove tent lantern gear lot #{i} at REI."
                        ),
                        topic_path: None,
                        permanent: false,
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
        }
        for (s, detail) in [
            ("Session 19 (2023/04/10)", "outdoor camping hammock rainfly tarp bought during spring trip."),
            ("Session 25 (2023/04/18)", "outdoor camping ultralight钛 sleeping pad insulated quilt."),
            ("Session 31 (2023/04/24)", "outdoor camping bear canister trekking poles alpine trail."),
        ] {
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Episode,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: s.into(),
                        content: format!("user: Bought {detail}"),
                        topic_path: None,
                        permanent: false,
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
        }

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "How many outdoor camping gear sessions do I have?".into(),
                depth: locira_core::types::RecallDepth::Deep,
                token_budget: 2400,
                ..Default::default()
            })
            .await
            .unwrap();

        let titles: HashSet<&str> = brief.memories.iter().map(|m| m.title.as_str()).collect();
        assert!(titles.contains("Session 19 (2023/04/10)"));
        assert!(titles.contains("Session 25 (2023/04/18)"));
        assert!(titles.contains("Session 31 (2023/04/24)"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn curiosity_scanner_discovery_gate_and_emergent_self_model() {
        let base = std::env::temp_dir().join(format!("locira_curiosity_test_{}", Uuid::now_v7()));
        let lh = base.join("lh");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let store = Arc::new(DualBrainStore::init_project(&lh, &proj, "curiosity-test", None).unwrap());

        // 1. Default "curious" temperament seeded automatically
        let prof0 = store.get_self_profile().unwrap();
        assert_eq!(prof0.base_temperament, "curious");
        assert_eq!(prof0.temperament.len(), 3);

        // 2. Disabled by default: scanner emits 0 curiosity pokes
        let (_, stub_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Pan sauce emulsification".into(),
                    content: "Want to learn why cold butter stabilizes pan sauces.".into(),
                    permanent: false,
                    topic_path: Some("cooking/sauces".into()),
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: true,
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
        assert_eq!(store.scan_curiosity_gaps().unwrap(), 0);

        // 3. Enable curiosity with max_pokes_per_day = 2 & test scanner + score_cap
        let mut patch = HashMap::new();
        patch.insert("curiosity.enabled".into(), serde_json::json!(true));
        patch.insert("curiosity.max_pokes_per_day".into(), serde_json::json!(2));
        patch.insert("curiosity.proactivity".into(), serde_json::json!(0.6));
        store.patch_settings(&patch).unwrap();

        let _ = store.add_curiosity_seed("Why do citrus and miso balance rich butter?", Some("cooking/sauces"), 0, Some(stub_id), false).unwrap();
        // Depth 2 seed should be ignored because max_hop_depth = 2
        let _ = store.add_curiosity_seed("Too deep rabbit hole", Some("cooking/sauces"), 2, None, false).unwrap();

        let added = store.scan_curiosity_gaps().unwrap();
        assert!(added >= 1 && added <= 2, "expected 1..=2 curiosity pokes, got {added}");
        let pokes = store.list_attention_pokes(Some("open"), 20).unwrap();
        let cur_pokes: Vec<_> = pokes
            .iter()
            .filter(|p| p.kind == AttentionKind::CuriosityGap)
            .collect();
        assert!(!cur_pokes.is_empty());
        for cp in &cur_pokes {
            assert!(cp.score <= 0.62 + 1e-6);
            assert!(!cp.title.contains("Too deep rabbit hole"));
            assert!(!cp.title.contains("Self temperament"));
        }

        // 4. SelfResearched item lands at provisional trust (0.65) and triggers DiscoveryShare when score >= 0.40
        let (_, disc_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::SelfResearched,
                    title: "Miso + lemon pan sauce synergy".into(),
                    content: "White miso adds glutamates while lemon cuts lipid coating off-heat.".into(),
                    permanent: true,
                    topic_path: Some("cooking/sauces".into()),
                    project_uid: None,
                    agent_id: Some("antigravity".into()),
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: None,
                    metadata_json: Some(serde_json::json!({
                        "novelty_score": 0.85,
                        "relevance_score": 0.90,
                        "cross_topic_bridge": true,
                        "sources": ["Harold McGee"]
                    }).to_string()),
                },
                None,
                None,
            )
            .unwrap();

        let discs = store.list_discoveries(10, false, None).unwrap();
        assert_eq!(discs.len(), 1);
        assert!((discs[0].trust_score - 0.65).abs() < 1e-6);
        assert!(discs[0].shared);
        let share_pokes: Vec<_> = store
            .list_attention_pokes(Some("open"), 20)
            .unwrap()
            .into_iter()
            .filter(|p| p.kind == AttentionKind::DiscoveryShare)
            .collect();
        assert_eq!(share_pokes.len(), 1);

        // 5. Real-world feedback -> flopped quarantines & records dislike, then loved supersedes into mind_changes
        let _ = store.record_discovery_feedback(disc_id, "flopped", Some("Too salty in batch 1"), "s1").await.unwrap();
        let prof_after_flop = store.get_self_profile().unwrap();
        assert!(prof_after_flop.dislikes.iter().any(|t| t.object_val.contains("Miso + lemon")));

        let _ = store.record_discovery_feedback(disc_id, "loved", Some("Amazing with unsalted stock"), "s2").await.unwrap();
        let prof_after_love = store.get_self_profile().unwrap();
        assert!(prof_after_love.likes.iter().any(|t| t.object_val.contains("Miso + lemon")));
        assert!(prof_after_love.mind_changes.iter().any(|t| t.predicate == "dislikes" && t.valid_until.is_some()));

        // 6. ResearchBrief packs self_context in normal mode and omits in small_model_safe
        let infer = Arc::new(TestDummyInfer);
        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "miso lemon sauce".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(!brief.self_context.is_empty());

        let brief_small = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "miso lemon sauce".into(),
                small_model_safe: true,
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(brief_small.self_context.is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn long_horizon_self_and_dream_drift_stays_bounded() {
        let base = std::env::temp_dir().join(format!("locira_drift_test_{}", Uuid::now_v7()));
        let proj = base.join("repo");
        std::fs::create_dir_all(&proj).unwrap();
        let store = DualBrainStore::open(&base.join(".locira"), Some(&proj)).unwrap();

        // 1. Repeated near-duplicate dream seeds merge instead of multiplying
        let (_, id1, _) = store
            .add_curiosity_seed(
                "Why does white miso accelerate Maillard browning in caramelized onions?",
                Some("cooking/umami"),
                0,
                None,
                true,
            )
            .unwrap();
        let (_, id2, _) = store
            .add_curiosity_seed(
                "Why does white miso accelerate Maillard browning in onions?",
                Some("cooking/umami"),
                0,
                None,
                true,
            )
            .unwrap();
        assert_eq!(id1, id2);

        // 2. Active unresolved backlog caps cleanly at 24
        for i in 0..32 {
            let topic = format!("domain_{i}");
            let _ = store
                .add_curiosity_seed(
                    &format!("Unique exploratory question #{i} regarding alpha{i} beta{i} gamma{i}?"),
                    Some(&topic),
                    0,
                    None,
                    true,
                )
                .unwrap();
        }
        let dropped = store.cap_unresolved_curiosity_seeds(24).unwrap();
        assert!(dropped >= 8, "expected cap to trim overflow, dropped={dropped}");

        // 3. Repeated near-duplicate likes reinforce cleanly instead of creating redundant traits
        let tid1 = store
            .record_self_trait(
                "likes",
                "acid balanced caramelized onion pan sauces",
                0.85,
                "Brightens richness",
                &[],
            )
            .unwrap();
        let tid2 = store
            .record_self_trait(
                "likes",
                "balanced caramelized onion acid pan sauces",
                0.90,
                "Repeated success across dishes",
                &[],
            )
            .unwrap();
        assert_eq!(tid1, tid2);
        let prof = store.get_self_profile().unwrap();
        assert_eq!(prof.likes.len(), 1);
        assert_eq!(prof.likes[0].evidence_count, 2);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn manual_curiosity_scan_bypasses_disabled_flag_while_auto_stays_off() {
        let base = std::env::temp_dir().join(format!("locira_curiosity_manual_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let store = DualBrainStore::init_project(&lh, &proj, "curiosity-manual", None).unwrap();

        let _ = store
            .add_curiosity_seed(
                "Why do brown butter solids accelerate Maillard browning?",
                Some("cooking/chemistry"),
                0,
                None,
                false,
            )
            .unwrap();

        assert_eq!(store.scan_curiosity_gaps().unwrap(), 0);
        let manual_ids = store.scan_curiosity_gaps_manual(true).unwrap();
        assert!(!manual_ids.is_empty(), "expected manual scan to return at least 1 poke id");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn link_threshold_sync_adds_updates_and_prunes_only_similarity_edges() {
        let base = std::env::temp_dir().join(format!("locira_link_sync_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let store = DualBrainStore::init_project(&lh, &proj, "link-sync", None).unwrap();

        let mut vec1 = vec![0_i8; 384];
        vec1[0] = 100;
        let mut vec2 = vec![0_i8; 384];
        vec2[0] = 70;
        vec2[1] = 71; // cosine ~= 0.702

        let mk_req = |title: &str| RememberRequest {
            kind: ItemKind::Fact,
            modality: Modality::Text,
            origin: Origin::UserExplicit,
            title: title.into(),
            content: format!("{title} detailed note"),
            permanent: false,
            topic_path: Some("test/links".into()),
            project_uid: None,
            agent_id: None,
            branch: None,
            pinned: false,
            ephemeral: false,
            event_time: None,
            expires_at: None,
            sensitivity: Sensitivity::Normal,
            file_anchors: Vec::new(),
            region_override: None,
            metadata_json: None,
        };
        let (t1, id1, _, _) = store
            .remember(&mk_req("Node A"), Some(&QuantizedVec384(vec1)), None)
            .unwrap();
        let (_, id2, _, _) = store
            .remember(&mk_req("Node B"), Some(&QuantizedVec384(vec2)), None)
            .unwrap();

        // Add a non-similarity semantic edge with weight 0.40 — must never be pruned
        store
            .link_items(t1, id1, id2, EdgeRel::Supports, 0.40, "sleep_llm")
            .unwrap();
        // Add an imported 'similar_to' edge tagged 'curated' (reversed direction so UNIQUE doesn't collide) — must be pruned when raised
        store
            .link_items(t1, id2, id1, EdgeRel::SimilarTo, 0.70, "curated")
            .unwrap();

        // Lower threshold -> creates similarity link
        let mut patch = HashMap::new();
        patch.insert("media.link_threshold".into(), serde_json::json!(0.65));
        store.patch_settings(&patch).unwrap();
        let (added, pruned) = store.sync_similarity_edges().unwrap();
        assert!(added >= 1, "expected >= 1 similarity edge created, got {added}");
        assert_eq!(pruned, 0);

        // Raise threshold above ~0.702 -> prunes ALL 'similar_to' links (both 'similarity' and legacy 'curated'), preserves 'supports'
        let mut patch_hi = HashMap::new();
        patch_hi.insert("media.link_threshold".into(), serde_json::json!(0.85));
        patch_hi.insert("media.near_dup".into(), serde_json::json!(0.60));
        store.patch_settings(&patch_hi).unwrap();
        let (added2, pruned2) = store.sync_similarity_edges().unwrap();
        assert_eq!(added2, 0);
        assert!(pruned2 >= 2, "expected both similar_to edges pruned when threshold raised, got {pruned2}");

        // Even after Sleep with near_dup=0.60 < link_threshold=0.85, similar_to edges must NOT be re-created below link_threshold
        let rep = store.run_sleep_consolidation().unwrap();
        assert!(rep.duplicates_merged >= 1);

        let db = store.target_db(t1).unwrap();
        let (sim_cnt, llm_cnt): (i64, i64) = db
            .read(|conn| {
                let s: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM edges WHERE rel = 'similar_to'",
                    [],
                    |r| r.get(0),
                )?;
                let l: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM edges WHERE origin = 'sleep_llm' AND rel = 'supports'",
                    [],
                    |r| r.get(0),
                )?;
                Ok((s, l))
            })
            .unwrap();
        assert_eq!(sim_cnt, 0);
        assert_eq!(llm_cnt, 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn manual_curiosity_scan_falls_back_on_well_linked_old_low_salience_memories() {
        let base = std::env::temp_dir().join(format!("locira_curiosity_fallback_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let store = DualBrainStore::init_project(&lh, &proj, "curiosity-fb", None).unwrap();

        let mk_req = |title: &str, reg: BrainRegion| RememberRequest {
            kind: ItemKind::Fact,
            modality: Modality::Text,
            origin: Origin::UserExplicit,
            title: title.into(),
            content: format!("{title} detailed technical architecture notes"),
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
            file_anchors: Vec::new(),
            region_override: Some(reg),
            metadata_json: None,
        };
        let (t1, id1, _, _) = store
            .remember(&mk_req("Memory Alpha", BrainRegion::Neocortex), None, None)
            .unwrap();
        let (_, id2, _, _) = store
            .remember(&mk_req("Memory Beta", BrainRegion::Hippocampus), None, None)
            .unwrap();
        let (_, id3, _, _) = store
            .remember(&mk_req("Memory Gamma", BrainRegion::Temporal), None, None)
            .unwrap();

        // Connect all with shallow 'similar_to' edges (> max_edges_for_stub=1) and backdate + lower salience
        store.link_items(t1, id1, id2, EdgeRel::SimilarTo, 0.80, "similarity").unwrap();
        store.link_items(t1, id1, id3, EdgeRel::SimilarTo, 0.79, "similarity").unwrap();
        store.link_items(t1, id2, id3, EdgeRel::SimilarTo, 0.79, "similarity").unwrap();
        let old_ts = Utc::now().timestamp() - 60 * 86400;
        let db = store.target_db(t1).unwrap();
        db.write(|conn| {
            conn.execute(
                "UPDATE items SET salience_score = 0.15, created_at = ?1, last_accessed = ?1",
                params![old_ts],
            )?;
            Ok(())
        })
        .unwrap();

        assert_eq!(store.scan_curiosity_gaps().unwrap(), 0);
        let manual_ids = store.scan_curiosity_gaps_manual(true).unwrap();
        assert!(!manual_ids.is_empty(), "expected Signal 5 manual fallback to produce a curiosity poke");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn settings_persist_as_global_default_and_inherit_on_new_project_and_reset() {
        let base = std::env::temp_dir().join(format!("locira_global_defaults_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let p1 = base.join("proj1");
        let p2 = base.join("proj2");
        std::fs::create_dir_all(&p1).unwrap();
        std::fs::create_dir_all(&p2).unwrap();

        let store1 = DualBrainStore::init_project(&lh, &p1, "proj-one", None).unwrap();
        let mut patch = HashMap::new();
        patch.insert("recall.default_token_budget".into(), serde_json::json!(2400));
        patch.insert("media.link_threshold".into(), serde_json::json!(0.83));
        patch.insert("attention.quiet_start".into(), serde_json::json!(23));
        patch.insert("projects.stall_days".into(), serde_json::json!(14.0));
        store1.patch_settings(&patch).unwrap();

        let global_cfg = LociraConfig::load_or_default(&lh.join("config.toml")).unwrap();
        assert_eq!(global_cfg.recall.default_token_budget, 2400);
        assert!((global_cfg.media.link_threshold - 0.83).abs() < 1e-6);
        assert_eq!(global_cfg.attention.quiet_hours.start_hour, 23);
        assert!((global_cfg.project.stall_days - 14.0).abs() < 1e-6);

        let store2 = DualBrainStore::init_project(&lh, &p2, "proj-two", None).unwrap();
        let m2 = store2.get_settings_map();
        assert_eq!(m2["recall.default_token_budget"], serde_json::json!(2400));
        assert!((m2["media.link_threshold"].as_f64().unwrap() - 0.83).abs() < 1e-6);
        assert_eq!(m2["attention.quiet_start"], serde_json::json!(23));

        // Reset restores factory defaults in both active project and global config.toml
        let reset_map = store2.reset_settings_to_factory_defaults().unwrap();
        assert_eq!(reset_map["recall.default_token_budget"], serde_json::json!(1500));
        let reset_global = LociraConfig::load_or_default(&lh.join("config.toml")).unwrap();
        assert_eq!(reset_global.recall.default_token_budget, 1500);
        assert_eq!(reset_global.attention.quiet_hours.start_hour, 22);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn active_attention_list_keeps_in_flight_first_and_startup_recovers_stale() {
        let base = std::env::temp_dir().join(format!("locira_att_recover_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&lh, &proj, "att-rec", None).unwrap();
        let id1 = store
            .upsert_attention_item(
                "reminder:one",
                AttentionKind::Reminder,
                BrainRegion::Pfc,
                "First active task",
                "Working in Hermes",
                None,
                None,
                None,
                None,
                None,
                0.70,
                false,
            )
            .unwrap();
        let id2 = store
            .upsert_attention_item(
                "reminder:two",
                AttentionKind::Reminder,
                BrainRegion::Pfc,
                "Higher score open task",
                "Waiting in queue",
                None,
                None,
                None,
                None,
                None,
                0.95,
                false,
            )
            .unwrap();

        assert!(store.mark_attention_in_flight(id1).unwrap());
        let active = store.list_attention_pokes(Some("active"), 50).unwrap();
        assert_eq!(active.len(), 2);
        assert_eq!(active[0].id, id1);
        assert_eq!(active[0].status, AttentionStatus::InFlight);
        assert_eq!(active[1].id, id2);

        let recovered = store.recover_stale_in_flight_pokes().unwrap();
        assert_eq!(recovered, 1);
        let after = store.list_attention_pokes(Some("open"), 50).unwrap();
        assert_eq!(after.len(), 2);
        assert_eq!(after[0].id, id2);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn scan_attention_pokes_ignores_self_feeding_poke_turns() {
        let base = std::env::temp_dir().join(format!("locira_att_loop_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&lh, &proj, "att-loop", None).unwrap();
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Episode,
                    modality: Modality::Text,
                    origin: Origin::AgentInferred,
                    title: "Turn local-abc: [LOCIRA ATTENTION POKE #99 (deadline, score=0.85)]".into(),
                    content: "Reminder: due tomorrow [LOCIRA ATTENTION POKE #99]".into(),
                    topic_path: None,
                    permanent: true,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: Some(Utc::now().timestamp() + 3600),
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
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Comet,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Pay utilities before Friday".into(),
                    content: "Reminder due tomorrow".into(),
                    topic_path: None,
                    permanent: true,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: true,
                    ephemeral: true,
                    event_time: Some(Utc::now().timestamp() + 3600),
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

        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Warning,
                    modality: Modality::Text,
                    origin: Origin::Consolidation,
                    title: "Hardware".into(),
                    content: "Workstation specs: 59 GB RAM host connected to compute node.".into(),
                    topic_path: None,
                    permanent: true,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: Some(Utc::now().timestamp() - 30 * 86_400),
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
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "mychart-health-snapshot-2026-11-29.md".into(),
                    content: "Historical lab snapshot captured 2026-11-29.".into(),
                    topic_path: None,
                    permanent: true,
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

        let _ = store.scan_attention_pokes().unwrap();
        let pokes = store.list_attention_pokes(Some("all"), 50).unwrap();
        assert!(!pokes
            .iter()
            .any(|p| p.title.contains("[LOCIRA ATTENTION POKE #99")));
        assert!(!pokes.iter().any(|p| p.title == "Hardware"));
        assert!(!pokes
            .iter()
            .any(|p| p.title == "mychart-health-snapshot-2026-11-29.md"));
        assert!(pokes
            .iter()
            .any(|p| p.title.contains("Pay utilities before Friday")));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn queued_attention_pokes_and_manual_reopen_bypass_auto_gates() {
        let base = std::env::temp_dir().join(format!("locira_att_queue_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&lh, &proj, "att-queue", None).unwrap();
        let mut patch = std::collections::HashMap::new();
        patch.insert("attention.enabled".into(), serde_json::json!(false));
        patch.insert("attention.threshold".into(), serde_json::json!(0.80));
        patch.insert("attention.cadence_hours".into(), serde_json::json!(24.0));
        patch.insert("attention.max_attempts".into(), serde_json::json!(1));
        store.patch_settings(&patch).unwrap();

        let id1 = store
            .upsert_attention_item(
                "reminder:low_score_and_exhausted",
                AttentionKind::Reminder,
                BrainRegion::Pfc,
                "Low-score queued task",
                "Should still run when user clicks Process Queue Now",
                None,
                None,
                None,
                None,
                None,
                0.20,
                false,
            )
            .unwrap();
        let id2 = store
            .upsert_attention_item(
                "reminder:recent_cooldown",
                AttentionKind::Reminder,
                BrainRegion::Pfc,
                "Recently poked task",
                "Inside cadence cooldown",
                None,
                None,
                None,
                None,
                None,
                0.50,
                false,
            )
            .unwrap();
        store.mark_attention_poked(id2).unwrap();

        // Exhaust attempt_count on id1 (failed run stays open for manual retry override)
        assert!(store.mark_attention_in_flight(id1).unwrap());
        store
            .finish_attention_dispatch(
                id1,
                &AttentionDispatchResult {
                    poke_id: id1,
                    executor: "custom".into(),
                    autonomy: AutonomyLevel::Propose,
                    dry_run: false,
                    launched: false,
                    command_preview: "err".into(),
                    output_excerpt: None,
                    error: Some("simulated timeout".into()),
                },
            )
            .unwrap();

        // Auto pending queue respects enabled=false, threshold, cadence
        let auto_due = store.pending_attention_pokes(50, false, false).unwrap();
        assert!(auto_due.is_empty());

        // Auto in-flight transition respects max_attempts
        assert!(!store.mark_attention_in_flight(id1).unwrap());

        // Manual queued_attention_pokes returns both items regardless of enabled/threshold/cadence
        let queued = store.queued_attention_pokes(50).unwrap();
        let queued_ids: Vec<i64> = queued.iter().map(|p| p.id).collect();
        assert_eq!(queued_ids, vec![id2, id1]);

        // Manual in-flight transition bypasses max_attempts, and clean completion resolves to Done
        assert!(store.mark_attention_in_flight_with_options(id1, true).unwrap());
        store
            .finish_attention_dispatch(
                id1,
                &AttentionDispatchResult {
                    poke_id: id1,
                    executor: "custom".into(),
                    autonomy: AutonomyLevel::Propose,
                    dry_run: false,
                    launched: true,
                    command_preview: "ok".into(),
                    output_excerpt: Some("solved".into()),
                    error: None,
                },
            )
            .unwrap();
        let done_item = store.get_attention_poke(id1).unwrap().unwrap();
        assert_eq!(done_item.status, AttentionStatus::Done);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn recover_orphaned_in_flight_pokes_preserves_active_and_reopens_stale() {
        let base = std::env::temp_dir().join(format!("locira_orphan_{}", uuid::Uuid::now_v7()));
        let lh = base.join("home");
        std::fs::create_dir_all(&lh).unwrap();
        let store = DualBrainStore::open(&lh, None).unwrap();

        let id_stale = store
            .upsert_attention_item(
                "curiosity:stale_test",
                AttentionKind::CuriosityGap,
                BrainRegion::Neocortex,
                "Stale in_flight poke",
                "Was interrupted mid-run",
                None,
                None,
                Some("permanent"),
                None,
                None,
                0.62,
                false,
            )
            .unwrap();
        let id_active = store
            .upsert_attention_item(
                "curiosity:active_test",
                AttentionKind::CuriosityGap,
                BrainRegion::Neocortex,
                "Active in_flight poke",
                "Still running in server",
                None,
                None,
                Some("permanent"),
                None,
                None,
                0.62,
                false,
            )
            .unwrap();
        assert!(store.mark_attention_in_flight_with_options(id_stale, true).unwrap());
        assert!(store.mark_attention_in_flight_with_options(id_active, true).unwrap());
        let old_ts = Utc::now().timestamp() - 120;
        store
            .permanent_db
            .write(|conn| {
                conn.execute(
                    "UPDATE attention_items SET updated_at = ?1 WHERE id = ?2 OR id = ?3",
                    params![old_ts, id_stale, id_active],
                )?;
                Ok(())
            })
            .unwrap();

        let recovered = store
            .recover_orphaned_in_flight_pokes(&[id_active], 20)
            .unwrap();
        assert_eq!(recovered, 1);
        assert_eq!(
            store.get_attention_poke(id_stale).unwrap().unwrap().status,
            AttentionStatus::Open
        );
        assert_eq!(
            store.get_attention_poke(id_active).unwrap().unwrap().status,
            AttentionStatus::InFlight
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn targeted_sleep_and_filtered_viewer_isolate_project_and_permanent() {
        let base = std::env::temp_dir().join(format!("locira_targeted_{}", uuid::Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("repo");
        std::fs::create_dir_all(&lh).unwrap();
        std::fs::create_dir_all(&proj).unwrap();
        let store = DualBrainStore::init_project(&lh, &proj, "repo", None).unwrap();
        let base_perm = store.permanent_store_counts().0;

        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Permanent generic fact".into(),
                    content: "Keep permanent workspace benchmarks reproducible across machines".into(),
                    permanent: true,
                    topic_path: Some("general".into()),
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: Some(BrainRegion::Hippocampus),
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();
        let after_perm_insert = store.permanent_store_counts().0;
        assert!(after_perm_insert > base_perm);

        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Project-specific warning note".into(),
                    content: "Failed test pitfall in project solver timeout".into(),
                    permanent: false,
                    topic_path: Some("proj".into()),
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: Some(BrainRegion::Hippocampus),
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();

        assert_eq!(store.permanent_store_counts().0, after_perm_insert);
        assert_eq!(store.project_store_counts().0, 1);
        let perm_stats = store.viewer_stats_filtered(Some("permanent")).unwrap();
        let proj_stats = store.viewer_stats_filtered(Some("project")).unwrap();
        assert_eq!(perm_stats.items, after_perm_insert);
        assert_eq!(proj_stats.items, 1);

        let (_, perm_items) = store
            .viewer_items_filtered(50, 0, true, None, None, Some("permanent"))
            .unwrap();
        assert_eq!(perm_items.len(), after_perm_insert);
        assert!(perm_items.iter().any(|i| i.title == "Permanent generic fact"));
        assert!(!perm_items.iter().any(|i| i.title == "Project-specific warning note"));

        let (_, proj_items) = store
            .viewer_items_filtered(50, 0, true, None, None, Some("project"))
            .unwrap();
        assert_eq!(proj_items.len(), 1);
        assert_eq!(proj_items[0].title, "Project-specific warning note");

        // Running sleep targeted ONLY to Project must reclassify project item without touching Permanent item.
        let (rep, _, _) = store
            .run_sleep_consolidation_with_trace_targets(&[StoreTarget::Project])
            .unwrap();
        assert!(rep.items_reclassified >= 1);
        let (_, perm_after) = store
            .viewer_items_filtered(50, 0, true, None, None, Some("permanent"))
            .unwrap();
        let perm_fact = perm_after
            .iter()
            .find(|i| i.title == "Permanent generic fact")
            .unwrap();
        assert_eq!(perm_fact.brain_region, "hippocampus");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn discoveries_auto_validate_and_remove_resolved_from_list() {
        let base = std::env::temp_dir().join(format!("locira_disc_auto_{}", Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let store = DualBrainStore::init_project(&lh, &proj, "disc-auto", None).unwrap();

        let mk_disc = |kind: ItemKind, title: &str, content: &str, meta: Option<serde_json::Value>| RememberRequest {
            kind,
            modality: Modality::Text,
            origin: Origin::SelfResearched,
            title: title.into(),
            content: content.into(),
            permanent: false,
            topic_path: Some("lean4/test".into()),
            project_uid: None,
            agent_id: Some("curiosity".into()),
            branch: None,
            pinned: false,
            ephemeral: false,
            event_time: None,
            expires_at: None,
            sensitivity: Sensitivity::Normal,
            file_anchors: vec![],
            region_override: None,
            metadata_json: meta.map(|v| v.to_string()),
        };

        // 1. Empirical VERIFIED fact auto-validates on remember and is removed from default list
        let (_, ver_id, _, _) = store
            .remember(
                &mk_disc(
                    ItemKind::Fact,
                    "List.reverse_append verified",
                    "VERDICT: VERIFIED empirically on Lean 4.36.0.",
                    None,
                ),
                None,
                None,
            )
            .unwrap();

        // 2. Empirical REFUTED fact auto-debunks & quarantines on remember
        let (_, ref_id, _, _) = store
            .remember(
                &mk_disc(
                    ItemKind::Fact,
                    "grind interval assumption",
                    "VERDICT: REFUTED after testing minimal Lean probe.",
                    None,
                ),
                None,
                None,
            )
            .unwrap();

        // 3. Empirical REFUTED Warning stays unquarantined (pitfall warning is valid) and verified
        let (_, warn_id, _, _) = store
            .remember(
                &mk_disc(
                    ItemKind::Warning,
                    "Pitfall with partial fun_induction",
                    "VERDICT: REFUTED hypothesis confirmed pitfall.",
                    None,
                ),
                None,
                None,
            )
            .unwrap();

        // 4. Plain / PARTIAL discovery stays pending until usage or feedback
        let (pend_target, pend_id, _, _) = store
            .remember(
                &mk_disc(
                    ItemKind::Fact,
                    "Unverified partial hunch",
                    "Looks promising, marking PARTIAL pending local test.",
                    Some(serde_json::json!({ "novelty_score": 0.85, "relevance_score": 0.9 })),
                ),
                None,
                None,
            )
            .unwrap();

        let pending_before = store.list_discoveries(50, false, None).unwrap();
        assert_eq!(pending_before.len(), 1);
        assert_eq!(pending_before[0].id, pend_id);

        let all_before = store.list_discoveries_filtered(50, false, None, true).unwrap();
        assert_eq!(all_before.len(), 4);
        let ver_item = all_before.iter().find(|d| d.id == ver_id).unwrap();
        assert_eq!(ver_item.validated, Some(true));
        assert_eq!(ver_item.validation_source.as_deref(), Some("auto_empirical"));
        assert!(ver_item.trust_score >= 0.85);

        let ref_item = all_before.iter().find(|d| d.id == ref_id).unwrap();
        assert_eq!(ref_item.validated, Some(false));
        assert_eq!(ref_item.validation_source.as_deref(), Some("auto_empirical"));

        let warn_item = all_before.iter().find(|d| d.id == warn_id).unwrap();
        assert_eq!(warn_item.validated, Some(true));

        let st_mid = store.curiosity_status().unwrap();
        assert_eq!(st_mid.pending_discoveries, 1);
        assert_eq!(st_mid.verified_discoveries, 2);
        assert_eq!(st_mid.debunked_discoveries, 1);

        // Simulate repeated helpful recall usage -> auto_validate_discoveries promotes pending item
        let pdb = store.target_db(pend_target).unwrap();
        pdb.write(|conn| {
            conn.execute("UPDATE items SET access_count = 3 WHERE id = ?1", params![pend_id])?;
            Ok(())
        })
        .unwrap();
        let (v_cnt, d_cnt) = store.auto_validate_all_discoveries().unwrap();
        assert_eq!((v_cnt, d_cnt), (1, 0));

        assert!(store.list_discoveries(50, false, None).unwrap().is_empty());
        let st_after = store.curiosity_status().unwrap();
        assert_eq!(st_after.pending_discoveries, 0);
        assert_eq!(st_after.verified_discoveries, 3);
        assert_eq!(st_after.debunked_discoveries, 1);

        let _ = std::fs::remove_dir_all(&base);
    }
}
