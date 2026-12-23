mod ambient_ingest;
mod attention_store;
mod curiosity_self;
pub mod dream;
mod forget;
mod jsonl_sync;
mod recall_queries;
mod remember;
mod sleep;
mod viewer;

pub use ambient_ingest::{AmbientIngestAction, AmbientWatchSummary};

use recall_queries::{
    ensure_topic_tx, hydrate_from_db, lesson_stage_rank, make_summary_l0, make_summary_l1,
    maybe_upgrade_imported_lesson,
};

use crate::jsonl::{
    append_line_fast, file_sha256, read_records_dedup, str_sha256, write_records_atomic,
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
use locira_core::mastery::{
    apply_idle_trust_decay, compute_salience, evaluate_mastery_stage_with_partials, update_trust,
};
use locira_core::region::{assign_brain_region, classify_content_kind_and_region};
use locira_core::rsi::{
    default_template_for_tier, evaluate_promotion_gate, evaluate_verification_check,
    normalize_verification_check, optimize_intern_weights_cpu, InternFeedbackSignal,
};
use locira_core::scrubber::scrub_secrets;
use locira_core::sleep_llm::{
    consolidate_batch_with_options, consolidate_duplicate_pairs, SleepDuplicatePairInput,
    SleepItemInput,
};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_schema: Option<locira_core::types::ModelSchema>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream_run_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReindexReport {
    pub permanent_reindexed: usize,
    pub project_reindexed: usize,
    pub elapsed_ms: f64,
    pub embed_model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgetReport {
    pub store: String,
    pub item_id: i64,
    pub uid: String,
    pub title: String,
    pub hard: bool,
    pub thumbs_removed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashItemDto {
    pub id: i64,
    pub uid: String,
    pub store: String,
    pub kind: String,
    pub title: String,
    pub brain_region: String,
    pub deleted_at: i64,
    pub updated_at: i64,
}

pub(crate) fn write_vec_text_tx(
    conn: &Connection,
    item_id: i64,
    vec_i8: &[i8],
    model_id: &str,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO vec_text(item_id, embedding, model_id, dims) VALUES (?1, ?2, ?3, ?4)",
        params![item_id, i8_slice_to_bytes(vec_i8), model_id, vec_i8.len() as i64],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO vec_text_bin(item_id, embedding) VALUES (?1, ?2)",
        params![item_id, quantize_i8_to_bits(vec_i8)],
    )?;
    Ok(())
}

pub(crate) fn write_vec_visual_tx(
    conn: &Connection,
    item_id: i64,
    vec_i8: &[i8],
    model_id: &str,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO vec_visual(item_id, embedding, model_id, dims) VALUES (?1, ?2, ?3, ?4)",
        params![item_id, i8_slice_to_bytes(vec_i8), model_id, vec_i8.len() as i64],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerEdgeDto {
    pub src: i64,
    pub dst: i64,
    pub strength: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rel: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream_run_id: Option<i64>,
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
    /// Resolve `~/.locira` (honoring `LOCIRA_HOME_OVERRIDE` then `LOCIRA_HOME`).
    pub fn default_locira_home() -> PathBuf {
        Self::resolve_locira_home_from(
            std::env::var("LOCIRA_HOME_OVERRIDE").ok().as_deref(),
            std::env::var("LOCIRA_HOME").ok().as_deref(),
            std::env::var("HOME").ok().as_deref(),
        )
    }

    pub fn resolve_locira_home_from(
        override_home: Option<&str>,
        locira_home: Option<&str>,
        user_home: Option<&str>,
    ) -> PathBuf {
        if let Some(ov) = override_home.map(str::trim).filter(|s| !s.is_empty()) {
            return PathBuf::from(ov);
        }
        if let Some(custom) = locira_home.map(str::trim).filter(|s| !s.is_empty()) {
            return PathBuf::from(custom);
        }
        let base = user_home
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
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

        let global_cfg = if locira_home.join("config.toml").is_file() {
            LociraConfig::load_or_default(&locira_home.join("config.toml"))?
        } else {
            LociraConfig::load_effective_default(locira_home)?
        };
        let mut cfg = global_cfg.clone();
        let mut proj_dir_opt = None;
        let mut proj_db_opt = None;
        let mut proj_uid_opt = None;

        if let Some(root) = project_root {
            let dot = root.join(".locira");
            if dot.exists() {
                let mut p_cfg = LociraConfig::load_or_default(&dot.join("config.toml"))?;
                let uid = if p_cfg.project.uid.is_empty() {
                    let root_str = root
                        .canonicalize()
                        .unwrap_or_else(|_| root.to_path_buf())
                        .display()
                        .to_string();
                    let existing_uid: Option<String> = perm_db
                        .read(|conn| {
                            conn.query_row(
                                "SELECT uid FROM projects WHERE root_path = ?1 LIMIT 1",
                                params![root_str],
                                |r| r.get(0),
                            )
                            .optional()
                            .map_err(Into::into)
                        })
                        .ok()
                        .flatten();
                    let resolved = existing_uid.unwrap_or_else(|| Uuid::now_v7().to_string());
                    p_cfg.project.uid = resolved.clone();
                    let _ = p_cfg.save_atomic(&dot.join("config.toml"));
                    resolved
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
            if let Some(root) = project_root {
                let _ = store.ensure_project_registered(root);
            }
        }

        Ok(store)
    }

    pub fn project_display_name(&self) -> Option<String> {
        self.project_uid.as_ref()?;
        let cfg_name = self.config.read().project.name.trim().to_string();
        if !cfg_name.is_empty() && !cfg_name.eq_ignore_ascii_case("default") {
            return Some(cfg_name);
        }
        self.project_dir
            .as_deref()
            .and_then(|d| {
                if d.file_name().and_then(|s| s.to_str()) == Some(".locira") {
                    d.parent()
                } else {
                    Some(d)
                }
            })
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| (!cfg_name.is_empty()).then_some(cfg_name))
    }

    fn ensure_project_registered(&self, project_root: &Path) -> Result<()> {
        let Some(ref uid) = self.project_uid else {
            return Ok(());
        };
        let canon_root = project_root
            .canonicalize()
            .unwrap_or_else(|_| project_root.to_path_buf())
            .display()
            .to_string();
        let now = Utc::now().timestamp();
        let default_name = self.project_display_name().unwrap_or_else(|| "project".to_string());
        self.permanent_db.write(|conn| {
            let existing: Option<String> = conn
                .query_row(
                    "SELECT uid FROM projects WHERE uid = ?1 OR root_path = ?2 LIMIT 1",
                    params![uid, canon_root],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(existing_uid) = existing {
                conn.execute(
                    "UPDATE projects SET last_active = ?1 WHERE uid = ?2",
                    params![now, existing_uid],
                )?;
            } else {
                conn.execute(
                    "INSERT OR IGNORE INTO projects(uid, name, root_path, summary, tags_json, created_at, last_active)
                     VALUES (?1, ?2, ?3, NULL, '[]', ?4, ?4)",
                    params![uid, default_name, canon_root, now],
                )?;
            }
            Ok(())
        })
    }

    pub fn init_project(
        locira_home: &Path,
        project_root: &Path,
        name: &str,
        summary: Option<&str>,
    ) -> Result<Self> {
        Self::init_project_with_tags(locira_home, project_root, name, summary, Vec::new())
    }

    pub fn init_project_with_tags(
        locira_home: &Path,
        project_root: &Path,
        name: &str,
        summary: Option<&str>,
        tags: Vec<String>,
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
            let home_cfg = locira_home.join("config.toml");
            let mut inherited = if home_cfg.is_file() {
                LociraConfig::load_or_default(&home_cfg)?
            } else {
                LociraConfig::load_effective_default(locira_home)?
            };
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
            tags,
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

    pub fn configured_text_model_id(&self) -> String {
        let cfg = self.config.read();
        if cfg.inference.provider != "cpu_builtin" && !cfg.inference.effective_api_base().is_empty() {
            return cfg.inference.embed_model.clone();
        }
        if cfg.inference.embed_model != "BAAI/bge-small-en-v1.5" {
            return cfg.inference.embed_model.clone();
        }
        if cfg.inference.profile.eq_ignore_ascii_case("max") {
            return "Snowflake/snowflake-arctic-embed-l-v2.0".into();
        }
        "BAAI/bge-small-en-v1.5-int8".into()
    }

    pub fn configured_visual_model_id(&self) -> String {
        let cfg = self.config.read();
        if cfg.inference.visual_model != "color_hist"
            && self
                .locira_home
                .join("models/siglip2-base-patch16-224/vision_model.onnx")
                .exists()
        {
            "google/siglip2-base-patch16-224".into()
        } else {
            "color-layout-512-v1".into()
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

    fn mirror_jsonl_if_enabled(&self, target: StoreTarget, rec: &JsonlRecord) {
        if !self.config.read().storage.live_jsonl_mirror {
            return;
        }
        if let Ok(jpath) = self.jsonl_path(target) {
            let _ = append_line_fast(&jpath, rec);
        }
    }

    fn dump_target_records_from_sqlite(&self, target: StoreTarget) -> Result<HashMap<String, JsonlRecord>> {
        let db = self.target_db(target)?;
        db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT i.id, i.uid, i.kind, i.modality, i.origin, i.title, COALESCE(i.content, ''),
                        COALESCE(i.summary_l0, ''), COALESCE(i.summary_l1, ''), i.content_hash,
                        t.path, i.brain_region, i.project_uid, COALESCE(i.agent_id, 'shared'),
                        i.branch, i.pinned, i.ephemeral, i.event_time, i.expires_at,
                        i.sensitivity, i.freshness, i.valid_from, i.valid_until, i.trust_score,
                        i.quarantined, i.deleted_at, i.created_at, i.updated_at,
                        COALESCE(i.metadata_json, '{}'),
                        l.scope, l.stage, l.trigger_pattern, l.procedure_text, l.anti_pattern,
                        l.verification_check, l.success_count, l.failure_count, l.partial_count,
                        l.distinct_sessions, l.distinct_projects
                 FROM items i
                 LEFT JOIN topics t ON t.id = i.topic_id
                 LEFT JOIN lessons l ON l.item_id = i.id",
            )?;
            let mut map = HashMap::new();
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                let item_id: i64 = r.get(0)?;
                let uid: String = r.get(1)?;
                let lesson_scope: Option<String> = r.get(29)?;
                let lesson = if let Some(scope) = lesson_scope {
                    Some(JsonlLesson {
                        scope,
                        stage: r.get::<_, Option<String>>(30)?.unwrap_or_else(|| "candidate".into()),
                        trigger_pattern: r.get::<_, Option<String>>(31)?.unwrap_or_default(),
                        procedure_text: r.get::<_, Option<String>>(32)?.unwrap_or_default(),
                        anti_pattern: r.get(33)?,
                        verification_check: r.get(34)?,
                        success_count: r.get::<_, Option<i64>>(35)?.unwrap_or(0),
                        failure_count: r.get::<_, Option<i64>>(36)?.unwrap_or(0),
                        partial_count: r.get::<_, Option<i64>>(37)?.unwrap_or(0),
                        distinct_sessions: r.get::<_, Option<i64>>(38)?.unwrap_or(0),
                        distinct_projects: r.get::<_, Option<i64>>(39)?.unwrap_or(0),
                    })
                } else {
                    None
                };
                let mut astmt = conn.prepare_cached(
                    "SELECT file_path FROM file_anchors WHERE item_id = ?1 ORDER BY id ASC",
                )?;
                let anchors: Vec<String> = astmt
                    .query_map(params![item_id], |ar| ar.get::<_, String>(0))?
                    .filter_map(|x| x.ok())
                    .collect();
                let rec = JsonlRecord {
                    uid: uid.clone(),
                    kind: r.get(2)?,
                    modality: r.get(3)?,
                    origin: r.get(4)?,
                    title: r.get(5)?,
                    content: r.get(6)?,
                    summary_l0: r.get(7)?,
                    summary_l1: r.get(8)?,
                    content_hash: r.get(9)?,
                    topic_path: r.get(10)?,
                    brain_region: r.get(11)?,
                    project_uid: r.get(12)?,
                    agent_id: r.get(13)?,
                    branch: r.get(14)?,
                    pinned: r.get::<_, i64>(15)? != 0,
                    ephemeral: r.get::<_, i64>(16)? != 0,
                    event_time: r.get(17)?,
                    expires_at: r.get(18)?,
                    sensitivity: r.get(19)?,
                    freshness: r.get(20)?,
                    valid_from: r.get(21)?,
                    valid_until: r.get(22)?,
                    trust_score: r.get(23)?,
                    quarantined: r.get::<_, i64>(24)? != 0,
                    deleted_at: r.get(25)?,
                    created_at: r.get(26)?,
                    updated_at: r.get(27)?,
                    lesson,
                    anchors,
                    metadata_json: r.get(28)?,
                };
                map.insert(uid, rec);
            }
            Ok(map)
        })
    }

    pub fn register_project(&self, project: &ProjectEntry) -> Result<()> {
        let tags_json = serde_json::to_string(&project.tags)?;
        let preserve_existing_tags = project.tags.is_empty();
        self.permanent_db.write(|conn| {
            conn.execute(
                "INSERT INTO projects(uid, name, root_path, summary, tags_json, created_at, last_active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(root_path) DO UPDATE SET
                    name = excluded.name,
                    summary = COALESCE(excluded.summary, projects.summary),
                    tags_json = CASE WHEN ?8 != 0 THEN projects.tags_json ELSE excluded.tags_json END,
                    last_active = excluded.last_active",
                params![
                    project.uid,
                    project.name,
                    project.root_path,
                    project.summary,
                    tags_json,
                    project.created_at,
                    project.last_active,
                    preserve_existing_tags as i64,
                ],
            )?;
            Ok(())
        })
    }

    pub fn update_project_tags(&self, uid_or_name: &str, tags: &[String]) -> Result<bool> {
        let tags_json = serde_json::to_string(tags)?;
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            let changed = conn.execute(
                "UPDATE projects SET tags_json = ?1, last_active = ?2
                 WHERE uid = ?3 OR LOWER(name) = LOWER(?3)",
                params![tags_json, now, uid_or_name],
            )?;
            Ok(changed > 0)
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

    pub fn rename_project(&self, uid: &str, new_name: &str) -> Result<bool> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 80 {
            anyhow::bail!("Project name must be between 1 and 80 characters");
        }
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            let changed = conn.execute(
                "UPDATE projects SET name = ?1, last_active = ?2 WHERE uid = ?3",
                params![trimmed, now, uid],
            )?;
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
    /// template (`<primary_home>/defaults/config.toml`), sync to `<primary_home>/config.toml`,
    /// this brain's `config.toml` (if different), and the active project if one is open.
    pub fn save_current_as_global_default_in(&self, primary_home: &Path) -> Result<HashMap<String, Value>> {
        let map = {
            let cfg = self.config.read();
            let mut tmpl = cfg.clone();
            tmpl.project.uid.clear();
            tmpl.project.name = "default".into();
            tmpl.save_atomic(&LociraConfig::user_default_path(primary_home))?;

            let primary_path = primary_home.join("config.toml");
            let existing_primary = LociraConfig::load_or_default(&primary_path)?;
            let mut next_primary = cfg.clone();
            next_primary.project.uid = existing_primary.project.uid;
            next_primary.project.name = existing_primary.project.name;
            next_primary.save_atomic(&primary_path)?;

            if self.locira_home != primary_home {
                let local_path = self.locira_home.join("config.toml");
                let existing_local = LociraConfig::load_or_default(&local_path)?;
                let mut next_local = cfg.clone();
                next_local.project.uid = existing_local.project.uid;
                next_local.project.name = existing_local.project.name;
                next_local.save_atomic(&local_path)?;
            }

            if let Some(ref pd) = self.project_dir {
                cfg.save_atomic(&pd.join("config.toml"))?;
            }
            cfg.to_settings_map()
        };
        Ok(map)
    }

    /// Persist all non-identity sections of the active configuration as the new global default
    /// (`~/.locira/defaults/config.toml` and `~/.locira/config.toml`) and sync to the active project if one is open.
    pub fn save_current_as_global_default(&self) -> Result<HashMap<String, Value>> {
        self.save_current_as_global_default_in(&self.locira_home)
    }

    /// Restore settings from `<primary_home>/defaults/config.toml` without deleting the template.
    /// Falls back to factory defaults when no saved user default template exists.
    /// Returns `(settings_map, used_saved_default)`.
    pub fn restore_settings_to_user_default(&self, primary_home: &Path) -> Result<(HashMap<String, Value>, bool)> {
        if !LociraConfig::has_user_default(primary_home) {
            let map = self.reset_settings_to_factory_defaults()?;
            return Ok((map, false));
        }
        let saved = LociraConfig::load_or_default(&LociraConfig::user_default_path(primary_home))?;
        let map = {
            let mut cfg = self.config.write();
            let uid = cfg.project.uid.clone();
            let name = cfg.project.name.clone();
            *cfg = saved.clone();
            cfg.project.uid = uid;
            cfg.project.name = name;
            if let Some(ref pd) = self.project_dir {
                cfg.save_atomic(&pd.join("config.toml"))?;
            }
            let local_path = self.locira_home.join("config.toml");
            let existing_local = LociraConfig::load_or_default(&local_path)?;
            let mut next_local = saved;
            next_local.project.uid = existing_local.project.uid;
            next_local.project.name = existing_local.project.name;
            next_local.save_atomic(&local_path)?;
            cfg.to_settings_map()
        };
        Ok((map, true))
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
                        let dims = b_i8.len() as i64;
                        tx.execute(
                            "INSERT OR REPLACE INTO vec_text(item_id, embedding, model_id, dims) VALUES (?1, ?2, ?3, ?4)",
                            params![id, b_i8, model_tag, dims],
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
                db.invalidate_slabs();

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
                    let helpful = matches!(
                        sig.as_str(),
                        "cited"
                            | "applied"
                            | "pinned"
                            | "confirmed_fix"
                            | "positive"
                            | "helpful"
                            | "win"
                            | "success"
                    );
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
                verify_output: None,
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
                verify_output: None,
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
                    verify_output: None,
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
                    verify_output: None,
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
                    verify_output: None,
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
        assert_eq!(reset_map["recall.default_token_budget"], serde_json::json!(3500));
        let reset_global = LociraConfig::load_or_default(&lh.join("config.toml")).unwrap();
        assert_eq!(reset_global.recall.default_token_budget, 3500);
        assert_eq!(reset_global.attention.quiet_hours.start_hour, 22);

        // Saved user default template survives factory reset and restores cleanly
        let mut custom_patch = HashMap::new();
        custom_patch.insert("recall.default_token_budget".into(), serde_json::json!(4800));
        custom_patch.insert("sleep.provider".into(), serde_json::json!("ollama"));
        custom_patch.insert("sleep.model".into(), serde_json::json!("qwen3:8b"));
        store1.patch_settings(&custom_patch).unwrap();
        store1.save_current_as_global_default_in(&lh).unwrap();
        assert!(LociraConfig::has_user_default(&lh));

        let factory = store1.reset_settings_to_factory_defaults().unwrap();
        assert_eq!(factory["recall.default_token_budget"], serde_json::json!(3500));
        assert!(LociraConfig::has_user_default(&lh));

        let (restored, used_saved) = store1.restore_settings_to_user_default(&lh).unwrap();
        assert!(used_saved);
        assert_eq!(restored["recall.default_token_budget"], serde_json::json!(4800));
        assert_eq!(restored["sleep.provider"], serde_json::json!("ollama"));
        assert_eq!(restored["sleep.model"], serde_json::json!("qwen3:8b"));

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

    #[tokio::test]
    async fn ctxpack_manifest_idempotent_hash_dedup_and_tag_routing() {
        let base = std::env::temp_dir().join(format!("locira_subbrain_pack_{}", Uuid::now_v7()));
        let src_home = base.join("src_home");
        let src_proj = base.join("src_proj");
        let main_home = base.join("main_home");
        let sub_dir = main_home.join("sub-brains").join("food");
        std::fs::create_dir_all(&src_proj).unwrap();
        std::fs::create_dir_all(&sub_dir).unwrap();

        let src_store = DualBrainStore::init_project_with_tags(
            &src_home,
            &src_proj,
            "food",
            Some("Expert Dietitian & Chef"),
            vec!["food".into(), "recipe".into(), "protein".into()],
        )
        .unwrap();

        src_store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Maillard Sear Protocol".into(),
                    content: "Pat chicken dry and sear at 400F for crisp browning with lean protein.".into(),
                    topic_path: Some("food/cooking".into()),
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

        let (bytes, export_res) = crate::pack::export_ctxpack_bytes(
            &src_store,
            None,
            false,
            Some("food"),
            Some("food"),
            Some("Expert Dietitian & Chef"),
            vec!["food".into(), "recipe".into(), "protein".into()],
            vec!["Qwen4-35B-A3B-IQ4R".into()],
        )
        .unwrap();
        assert!(export_res.item_count >= 1);

        let inspected = crate::pack::inspect_ctxpack_bytes(&bytes).unwrap();
        assert!(inspected.checksum_valid);
        assert_eq!(inspected.manifest.summary.as_deref(), Some("Expert Dietitian & Chef"));
        assert_eq!(inspected.manifest.tags, vec!["food", "recipe", "protein"]);

        // Install into main brain as a tag-registered sub-brain
        let sub_store = DualBrainStore::init_project_with_tags(
            &main_home,
            &sub_dir,
            "food",
            inspected.manifest.summary.as_deref(),
            inspected.manifest.tags.clone(),
        )
        .unwrap();
        let (imp1, _) = crate::pack::import_ctxpack_bytes_with_trust(&sub_store, &bytes, true).unwrap();
        assert_eq!(imp1.imported, export_res.item_count);
        assert_eq!(imp1.skipped, 0);

        // Re-importing same content under a different UID must skip via content_hash
        let src_jsonl = src_store.export_items_jsonl(None, false).unwrap();
        let maillard_line = src_jsonl
            .lines()
            .find(|l| l.contains("Maillard Sear Protocol"))
            .unwrap();
        let mut rec: crate::jsonl::JsonlRecord = serde_json::from_str(maillard_line).unwrap();
        rec.uid = Uuid::now_v7().to_string();
        let dup_res = sub_store
            .import_items_jsonl_with_trust(&serde_json::to_string(&rec).unwrap(), true)
            .unwrap();
        assert_eq!(dup_res.imported, 0);
        assert_eq!(dup_res.skipped, 1);

        // Main brain (opened without --project) must summon the 'food' sub-brain via tag match
        let main_store = Arc::new(DualBrainStore::open(&main_home, None).unwrap());
        let researcher = locira_core::LeadResearcher::new(
            main_store,
            Arc::new(TestDummyInfer),
            LociraConfig::default(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "How to sear chicken for high protein recipe?".into(),
                depth: locira_core::types::RecallDepth::Fast,
                include_cross_project: true,
                token_budget: 2000,
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(
            brief.cross_project_refs.iter().any(|p| p.name == "food"),
            "expected food sub-brain in cross_project_refs, got {:?}",
            brief.cross_project_refs
        );
        assert!(
            brief.memories.iter().any(|f| f.title.contains("Maillard Sear")),
            "expected Maillard Sear memory recalled from food sub-brain, got {:?}",
            brief.memories
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn ctxpack_import_upgrades_candidate_lesson_to_graduated() {
        let base = std::env::temp_dir().join(format!("locira_pack_upgrade_{}", Uuid::now_v7()));
        let src_home = base.join("src_home");
        let src_proj = base.join("src_proj");
        let main_home = base.join("main_home");
        let sub_dir = main_home.join("sub-brains").join("food");
        std::fs::create_dir_all(&src_proj).unwrap();
        std::fs::create_dir_all(&sub_dir).unwrap();

        let src_store = DualBrainStore::init_project_with_tags(
            &src_home,
            &src_proj,
            "food",
            Some("Food sub-brain"),
            vec!["food".into()],
        )
        .unwrap();
        let (_, item_id, _, _) = src_store
            .record_lesson(
                &RecordLessonRequest {
                    scope: LessonScope::Universal,
                    title: "Dry-Brine Chicken Skin".into(),
                    trigger_pattern: "roasting chicken skin".into(),
                    procedure_text: "Salt 0.75% by weight uncovered 12-24h before roasting.".into(),
                    anti_pattern: Some("Do not cover tightly in plastic.".into()),
                    verification_check: None,
                    topic_path: Some("food/protein".into()),
                    session_id: "s0".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();

        let sub_store = DualBrainStore::init_project_with_tags(
            &main_home,
            &sub_dir,
            "food",
            Some("Food sub-brain"),
            vec!["food".into()],
        )
        .unwrap();

        // First import while candidate
        let (bytes_v1, _) = crate::pack::export_ctxpack_bytes(
            &src_store,
            None,
            false,
            Some("food"),
            Some("food"),
            Some("Food"),
            vec!["food".into()],
            vec![],
        )
        .unwrap();
        let (imp1, _) = crate::pack::import_ctxpack_bytes_with_trust(&sub_store, &bytes_v1, true).unwrap();
        assert!(imp1.imported >= 1);

        // Graduate lesson in source store across 3 distinct sessions
        for sess in ["s1", "s2", "s3"] {
            StorageBackend::record_evidence(
                &src_store,
                EvidenceRequest {
                    item_id,
                    store: StoreTarget::Project,
                    session_id: sess.into(),
                    outcome: Outcome::Success,
                    note: None,
                    verify_output: None,
                },
            )
            .await
            .unwrap();
        }
        let (bytes_v2, _) = crate::pack::export_ctxpack_bytes(
            &src_store,
            None,
            false,
            Some("food"),
            Some("food"),
            Some("Food"),
            vec!["food".into()],
            vec![],
        )
        .unwrap();
        let (imp2, _) = crate::pack::import_ctxpack_bytes_with_trust(&sub_store, &bytes_v2, true).unwrap();
        assert!(imp2.imported >= 1, "expected graduated lesson upgrade to count as imported");

        let db = sub_store.target_db(StoreTarget::Project).unwrap();
        let (region, stage, succ, sess): (String, String, i64, i64) = db
            .read(|conn| {
                Ok(conn.query_row(
                    "SELECT i.brain_region, l.stage, l.success_count, l.distinct_sessions
                     FROM items i JOIN lessons l ON l.item_id = i.id
                     WHERE i.title = 'Dry-Brine Chicken Skin'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?)
            })
            .unwrap();
        assert_eq!(region, "basal_ganglia");
        assert_eq!(stage, "graduated");
        assert!(succ >= 3);
        assert!(sess >= 3);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn curious_about_retires_on_mastery_staleness_and_cap() {
        let base = std::env::temp_dir().join(format!("locira_curious_retire_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "curious-test", None).unwrap();

        // 1. Add a curious_about trait that matches a playbook we are about to graduate
        let mastered_curious_id = store
            .record_self_trait(
                "curious_about",
                "dry brine searing poultry maillard crust",
                0.85,
                "Testing whether dry brining improves browning",
                &[],
            )
            .unwrap();

        // Record & graduate matching Basal Ganglia lesson through Mastery Gate
        let (_, proj_lesson_id, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    scope: LessonScope::Universal,
                    title: "Dry brine searing poultry maillard crust playbook".into(),
                    trigger_pattern: "when searing chicken or poultry for maillard crust".into(),
                    procedure_text: "Dry brine 1-24h uncovered and sear at 425F.".into(),
                    anti_pattern: Some("Do not sear wet poultry.".into()),
                    verification_check: None,
                    topic_path: Some("food/searing".into()),
                    session_id: "sess_1".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();
        let _ = store
            .record_evidence(EvidenceRequest {
                item_id: proj_lesson_id,
                store: StoreTarget::Project,
                outcome: Outcome::Success,
                session_id: "sess_2".into(),
                note: None,
                verify_output: None,
            })
            .await
            .unwrap();
        let tr3 = store
            .record_evidence(EvidenceRequest {
                item_id: proj_lesson_id,
                store: StoreTarget::Project,
                outcome: Outcome::Success,
                session_id: "sess_3".into(),
                note: None,
                verify_output: None,
            })
            .await
            .unwrap();
        assert!(tr3.graduated_to_permanent);

        // 2. Add a stale low-salience curious_about trait (older than 21 days)
        let stale_curious_id = store
            .record_self_trait(
                "curious_about",
                "fermented black garlic enzymatic kinetics",
                0.70,
                "Old exploratory note",
                &[],
            )
            .unwrap();
        let old_ts = Utc::now().timestamp() - 30 * 86400;
        store
            .permanent_db
            .write(|conn| {
                conn.execute(
                    "UPDATE items SET updated_at = ?1, last_accessed = ?1, salience_score = 0.25 WHERE id = ?2",
                    params![old_ts, stale_curious_id],
                )?;
                Ok(())
            })
            .unwrap();

        // 3. Add a pinned curious_about trait + 21 fresh unpinned traits (total 22 fresh -> cap 16)
        let pinned_curious_id = store
            .record_self_trait(
                "curious_about",
                "long term metabolic adaptation mechanisms",
                0.95,
                "Pinned core curiosity",
                &[],
            )
            .unwrap();
        store
            .permanent_db
            .write(|conn| {
                conn.execute(
                    "UPDATE items SET pinned = 1 WHERE id = ?1",
                    params![pinned_curious_id],
                )?;
                Ok(())
            })
            .unwrap();

        for i in 0..21 {
            store
                .record_self_trait(
                    "curious_about",
                    &format!("distinct culinary chemistry subject alpha{i} beta{i} gamma{i}"),
                    0.75,
                    "Active exploration",
                    &[],
                )
                .unwrap();
        }

        // Run full sleep consolidation (which invokes retire_and_prune_curious_about_traits(16, 21))
        let (rep, _, _) = store
            .run_sleep_consolidation_with_trace_targets(&[StoreTarget::Permanent])
            .unwrap();
        assert!(rep.items_pruned >= 8, "expected mastered + stale + overflow pruned, got {}", rep.items_pruned);

        let prof = store.get_self_profile().unwrap();
        assert!(
            prof.curious_about.len() <= 16,
            "expected <= 16 active curious_about traits, got {}",
            prof.curious_about.len()
        );
        assert!(
            prof.curious_about.iter().any(|t| t.id == pinned_curious_id),
            "expected pinned curious_about trait to be preserved"
        );
        assert!(
            !prof.curious_about.iter().any(|t| t.id == mastered_curious_id),
            "expected mastered curious_about trait to retire from active list"
        );
        assert!(
            !prof.curious_about.iter().any(|t| t.id == stale_curious_id),
            "expected stale curious_about trait to retire from active list"
        );
        assert!(
            prof.mind_changes.iter().any(|t| t.id == mastered_curious_id),
            "expected mastered curious_about trait to move into mind_changes history"
        );
        assert!(
            prof.mind_changes.iter().any(|t| t.id == stale_curious_id),
            "expected stale curious_about trait to move into mind_changes history"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn self_traits_no_false_supersession_and_cap_20_20() {
        let base = std::env::temp_dir().join(format!("locira_self_cap_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "self-cap-test", None).unwrap();

        // 1. Default temperament creates 3 rows with zero false superseded_by links
        let prof0 = store.get_self_profile().unwrap();
        assert_eq!(prof0.temperament.len(), 3);
        let sup0: i64 = store
            .permanent_db
            .read(|conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM items WHERE agent_id = 'locira_self' AND superseded_by IS NOT NULL",
                    [],
                    |r| r.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(sup0, 0, "expected zero false supersession across initial temperament seeds");

        // 2. Record 25 distinct likes (1 pinned) and 25 distinct dislikes -> cap keeps pinned + 20 unpinned each
        let pinned_like_id = store
            .record_self_trait(
                "likes",
                "pinned anchor clarity principle unique0",
                0.95,
                "Core pinned like",
                &[],
            )
            .unwrap();
        store
            .permanent_db
            .write(|conn| {
                conn.execute(
                    "UPDATE items SET pinned = 1 WHERE id = ?1",
                    params![pinned_like_id],
                )?;
                Ok(())
            })
            .unwrap();

        for i in 0..24 {
            store
                .record_self_trait(
                    "likes",
                    &format!("distinct craft taste alpha{i} beta{i} gamma{i}"),
                    0.85,
                    "Verified positive pattern",
                    &[],
                )
                .unwrap();
        }
        for i in 0..25 {
            store
                .record_self_trait(
                    "dislikes",
                    &format!("distinct failure pattern delta{i} epsilon{i} zeta{i}"),
                    -0.80,
                    "Verified negative pattern",
                    &[],
                )
                .unwrap();
        }

        let prof1 = store.get_self_profile().unwrap();
        assert_eq!(
            prof1.likes.len(),
            20,
            "expected 20 likes total (with pinned preserved), got {}",
            prof1.likes.len()
        );
        assert!(
            prof1.likes.iter().any(|t| t.id == pinned_like_id),
            "expected pinned like to survive cap"
        );
        assert_eq!(
            prof1.dislikes.len(),
            20,
            "expected 20 dislikes after cap, got {}",
            prof1.dislikes.len()
        );

        let sup1: i64 = store
            .permanent_db
            .read(|conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM items WHERE deleted_at IS NULL AND agent_id = 'locira_self' AND superseded_by IS NOT NULL",
                    [],
                    |r| r.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(sup1, 0, "expected zero false supersession across distinct likes/dislikes");

        let (active_cnt, fts_cnt): (i64, i64) = store
            .permanent_db
            .read(|conn| {
                conn.query_row(
                    "SELECT (SELECT COUNT(*) FROM items WHERE deleted_at IS NULL), (SELECT COUNT(*) FROM items_fts)",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(active_cnt, fts_cnt, "expected items_fts to stay in parity after pruning");

        // 3. 14 genuine mind-changes (dislike -> like on same object_val) cap mind_changes at <= 10
        for i in 0..14 {
            let obj = format!("mind change flip topic theta{i} iota{i} kappa{i}");
            store
                .record_self_trait("dislikes", &obj, -0.75, "Initial dislike", &[])
                .unwrap();
            store
                .record_self_trait("likes", &obj, 0.90, "Later liked", &[])
                .unwrap();
        }
        let prof2 = store.get_self_profile().unwrap();
        assert!(
            prof2.mind_changes.len() <= 10,
            "expected <= 10 mind_changes retained, got {}",
            prof2.mind_changes.len()
        );
        let (active_cnt2, fts_cnt2): (i64, i64) = store
            .permanent_db
            .read(|conn| {
                conn.query_row(
                    "SELECT (SELECT COUNT(*) FROM items WHERE deleted_at IS NULL), (SELECT COUNT(*) FROM items_fts)",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(active_cnt2, fts_cnt2, "expected items_fts parity after mind_changes trim");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn partial_outcome_updates_counter_and_decays_trust() {
        let base = std::env::temp_dir().join(format!("locira_partial_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "partial-test", None).unwrap();
        let (_, id, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Partial test lesson".into(),
                    trigger_pattern: "partial trigger".into(),
                    procedure_text: "do step 1".into(),
                    anti_pattern: None,
                    verification_check: None,
                    scope: LessonScope::Project,
                    topic_path: None,
                    session_id: "s1".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();

        let tr = store
            .record_evidence(EvidenceRequest {
                item_id: id,
                store: StoreTarget::Project,
                session_id: "s2".into(),
                outcome: Outcome::Partial,
                note: Some("near miss".into()),
                verify_output: None,
            })
            .await
            .unwrap();

        assert_eq!(tr.partial_count, 1);
        assert!(tr.trust_score < 0.699, "expected trust decay from 0.699, got {}", tr.trust_score);
        let lessons = store.list_lessons(StoreTarget::Project).unwrap();
        assert_eq!(lessons[0].1.partial_count, 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn auto_verify_output_downgrades_failed_check() {
        let base = std::env::temp_dir().join(format!("locira_autoverify_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "verify-test", None).unwrap();
        let (_, id, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Verify DSL lesson".into(),
                    trigger_pattern: "verify dsl".into(),
                    procedure_text: "run check".into(),
                    anti_pattern: None,
                    verification_check: Some("POKE509OK".into()),
                    scope: LessonScope::Project,
                    topic_path: None,
                    session_id: "s1".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();

        let tr = store
            .record_evidence(EvidenceRequest {
                item_id: id,
                store: StoreTarget::Project,
                session_id: "s2".into(),
                outcome: Outcome::Success,
                note: None,
                verify_output: Some("unexpected failure output".into()),
            })
            .await
            .unwrap();

        assert_eq!(tr.verification_passed, Some(false));
        assert_eq!(tr.failure_count, 1);
        assert_eq!(tr.success_count, 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn probationary_poke_auto_closes_on_graduation() {
        let base = std::env::temp_dir().join(format!("locira_prob_poke_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "prob-poke", None).unwrap();
        let (_, id, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Graduating lesson".into(),
                    trigger_pattern: "graduating trigger".into(),
                    procedure_text: "step A".into(),
                    anti_pattern: None,
                    verification_check: None,
                    scope: LessonScope::Universal,
                    topic_path: None,
                    session_id: "s1".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();

        // 2nd win -> probationary, scan creates open poke
        store
            .record_evidence(EvidenceRequest {
                item_id: id,
                store: StoreTarget::Project,
                session_id: "s2".into(),
                outcome: Outcome::Success,
                note: None,
                verify_output: None,
            })
            .await
            .unwrap();
        let _ = store.scan_attention_pokes().unwrap();
        let open_before = store.list_attention_pokes(Some("open"), 50).unwrap();
        assert!(
            open_before.iter().any(|p| p.dedupe_key == format!("probationary_lesson:project:{id}")),
            "expected open probationary poke before graduation"
        );

        // 3rd win -> graduated, poke auto-closes immediately
        let tr3 = store
            .record_evidence(EvidenceRequest {
                item_id: id,
                store: StoreTarget::Project,
                session_id: "s3".into(),
                outcome: Outcome::Success,
                note: None,
                verify_output: None,
            })
            .await
            .unwrap();
        assert_eq!(tr3.new_stage, LessonStage::Graduated);

        let open_after = store.list_attention_pokes(Some("open"), 50).unwrap();
        assert!(
            !open_after.iter().any(|p| p.dedupe_key == format!("probationary_lesson:project:{id}")),
            "expected probationary poke to auto-close on graduation"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn chunked_document_recall_fetches_all_siblings_in_order() {
        let base = std::env::temp_dir().join(format!("locira_chunks_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "chunk-test", None).unwrap());
        let infer = Arc::new(TestDummyInfer);

        let chunks = [
            ("snapshot.md [1/4]", "Patient demographics header section one."),
            ("snapshot.md [2/4]", "Active medication: Xyloprofen 42mg daily."),
            ("snapshot.md [3/4]", "Lab panel results section three."),
            ("snapshot.md [4/4]", "Follow-up schedule section four."),
        ];
        for (title, body) in chunks {
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Document,
                        modality: Modality::Document,
                        origin: Origin::MediaIngest,
                        title: title.into(),
                        content: body.into(),
                        topic_path: Some("health/snapshot".into()),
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
        }

        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "Xyloprofen".into(),
                ..Default::default()
            })
            .await
            .unwrap();

        let doc_titles: Vec<&str> = brief
            .memories
            .iter()
            .filter(|m| m.title.starts_with("snapshot.md"))
            .map(|m| m.title.as_str())
            .collect();
        assert_eq!(
            doc_titles,
            vec![
                "snapshot.md [1/4]",
                "snapshot.md [2/4]",
                "snapshot.md [3/4]",
                "snapshot.md [4/4]",
            ]
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn idle_lesson_trust_decay_is_idempotent_across_sleep_runs() {
        let base = std::env::temp_dir().join(format!("locira_idle_decay_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "decay-test", None).unwrap();
        let (_, id, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Old unused lesson".into(),
                    trigger_pattern: "old trigger".into(),
                    procedure_text: "old step".into(),
                    anti_pattern: None,
                    verification_check: None,
                    scope: LessonScope::Project,
                    topic_path: None,
                    session_id: "s1".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();

        // Boost trust to 0.90 and backdate verified/created timestamps by 90 days
        let old_ts = Utc::now().timestamp() - 90 * 86_400;
        store
            .project_db
            .as_ref()
            .unwrap()
            .write(|conn| {
                conn.execute(
                    "UPDATE items SET trust_score = 0.90, created_at = ?1 WHERE id = ?2",
                    params![old_ts, id],
                )?;
                conn.execute(
                    "UPDATE lessons SET last_verified_at = ?1, last_decay_at = NULL WHERE item_id = ?2",
                    params![old_ts, id],
                )?;
                Ok(())
            })
            .unwrap();

        let _ = store.run_sleep_consolidation_with_trace_targets(&[StoreTarget::Project]).unwrap();
        let trust_after_first = store.list_lessons(StoreTarget::Project).unwrap()[0].0.trust_score;
        assert!(trust_after_first < 0.72 && trust_after_first >= 0.55, "got {trust_after_first}");

        // Second immediate sleep run must NOT double-decay
        let _ = store.run_sleep_consolidation_with_trace_targets(&[StoreTarget::Project]).unwrap();
        let trust_after_second = store.list_lessons(StoreTarget::Project).unwrap()[0].0.trust_score;
        assert!((trust_after_second - trust_after_first).abs() < 1e-9);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn semantic_saturation_penalizes_dense_cluster_and_sleep_reports_topic_coverage() {
        let base = std::env::temp_dir().join(format!("locira_sem_sat_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "sat-test", None).unwrap();
        let mut alt_raw = vec![0.0_f32; 384];
        for (idx, val) in alt_raw.iter_mut().enumerate() {
            *val = if idx % 2 == 0 { 1.0 } else { -1.0 };
        }
        let sparse_vec = locira_core::vector::quantize_384(&alt_raw);

        let mut cluster_ids = Vec::new();
        for idx in 0..5 {
            let mut raw = vec![0.0_f32; 384];
            for v in raw.iter_mut().take(256) {
                *v = 1.0;
            }
            let start = 256 + idx * 16;
            for v in raw.iter_mut().skip(start).take(16) {
                *v = 1.65;
            }
            let cluster_vec = locira_core::vector::quantize_384(&raw);
            let (_, id, _, _) = store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Fact,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: format!("Cluster item {idx}"),
                        content: format!("Dense maillard chemistry fact #{idx}."),
                        permanent: false,
                        topic_path: Some("dense/cluster".into()),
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
                    Some(&cluster_vec),
                    None,
                )
                .unwrap();
            cluster_ids.push(id);
        }

        let (_, sparse_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Sparse item".into(),
                    content: "Unique knife-skills mechanics fact.".into(),
                    permanent: false,
                    topic_path: Some("sparse/topic".into()),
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
                Some(&sparse_vec),
                None,
            )
            .unwrap();

        let (dense_n, dense_share) = store
            .semantic_saturation_for_item(StoreTarget::Project, cluster_ids[0], 0.78)
            .unwrap();
        let (sparse_n, sparse_share) = store
            .semantic_saturation_for_item(StoreTarget::Project, sparse_id, 0.78)
            .unwrap();
        assert_eq!(dense_n, 4);
        assert!(dense_share > 0.80, "expected >0.80, got {dense_share}");
        assert_eq!(sparse_n, 0);
        assert!(sparse_share < 0.25, "expected <0.25, got {sparse_share}");

        let (entropy, max_share, top_topic) = store
            .compute_topic_coverage(StoreTarget::Project)
            .unwrap();
        assert!(entropy < 0.75, "expected skewed entropy < 0.75, got {entropy}");
        assert!(max_share > 0.80, "expected max_share > 0.80, got {max_share}");
        assert_eq!(top_topic.as_deref(), Some("dense/cluster"));

        let (sleep_rep, _, _) = store
            .run_sleep_consolidation_with_trace_targets(&[StoreTarget::Project])
            .unwrap();
        assert!(sleep_rep.max_topic_share > 0.75);
        assert_eq!(sleep_rep.top_topic_path.as_deref(), Some("dense/cluster"));

        // Make both stubs equally salient & edge-free, then verify manual scan ranks the sparse topic first
        store
            .project_db
            .as_ref()
            .unwrap()
            .write(|conn| {
                conn.execute(
                    "UPDATE items SET salience_score = 0.85 WHERE id IN (?1, ?2)",
                    params![cluster_ids[0], sparse_id],
                )?;
                Ok(())
            })
            .unwrap();
        let poke_ids = store.scan_curiosity_gaps_manual(true).unwrap();
        assert!(!poke_ids.is_empty());
        let first_poke = store.get_attention_poke(poke_ids[0]).unwrap().unwrap();
        assert_eq!(first_poke.source_item_id, Some(sparse_id));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn write_time_dedup_prevents_exact_duplicate_facts_and_lessons() {
        let base = std::env::temp_dir().join(format!("locira_write_dedup_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "write-dedup", None).unwrap();
        let req = RememberRequest {
            kind: ItemKind::Fact,
            modality: Modality::Text,
            origin: Origin::UserExplicit,
            title: "Dry-brine poultry ratio".into(),
            content: "Kosher salt + baking powder at 3-4:1 ratio.".into(),
            permanent: false,
            topic_path: Some("food/poultry".into()),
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
        };
        let (_, id1, uid1, _) = store.remember(&req, None, None).unwrap();
        let (_, id2, uid2, _) = store.remember(&req, None, None).unwrap();
        assert_eq!(id1, id2);
        assert_eq!(uid1, uid2);

        let lreq1 = RecordLessonRequest {
            title: "Use baking powder for crisp poultry skin".into(),
            trigger_pattern: "roasting skin-on chicken".into(),
            procedure_text: "Mix kosher salt and baking powder 3-4:1 and air-chill 12-24h.".into(),
            anti_pattern: Some("Do not use baking soda".into()),
            verification_check: None,
            scope: LessonScope::Universal,
            topic_path: Some("food/poultry".into()),
            session_id: "s1".into(),
            initial_outcome: Outcome::Success,
        };
        let (_, lid1, luid1, _) = store.record_lesson(&lreq1, None).unwrap();
        // Same content under a different title, and same title under slightly varied content
        let lreq2 = RecordLessonRequest {
            title: "Poultry crisp skin baking powder rule".into(),
            session_id: "s2".into(),
            ..lreq1.clone()
        };
        let (_, lid2, luid2, _) = store.record_lesson(&lreq2, None).unwrap();
        assert_eq!(lid1, lid2);
        assert_eq!(luid1, luid2);

        let lreq3 = RecordLessonRequest {
            procedure_text: "Different wording".into(),
            session_id: "s3".into(),
            ..lreq1
        };
        let (_, lid3, _, _) = store.record_lesson(&lreq3, None).unwrap();
        assert_eq!(lid1, lid3);

        // Must NOT inflate lesson success_count via duplicate calls
        let lessons = store.list_lessons(StoreTarget::Project).unwrap();
        assert_eq!(lessons.len(), 1);
        assert_eq!(lessons[0].1.success_count, 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn sleep_extracts_embedded_stamped_lessons_without_reextraction_loop() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let base = std::env::temp_dir().join(format!("locira_sleep_loop_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "sleep-loop", None).unwrap();
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Episode,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Roast chicken test".into(),
                    content: "Used 1 Tbsp kosher salt + 1 tsp baking powder for crispy skin.".into(),
                    permanent: false,
                    topic_path: Some("food/poultry".into()),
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

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let call_count = Arc::new(AtomicUsize::new(0));
        let call_count_srv = Arc::clone(&call_count);

        let srv = tokio::spawn(async move {
            for _ in 0..4 {
                let Ok(Ok((mut s, _))) =
                    tokio::time::timeout(std::time::Duration::from_secs(3), listener.accept()).await
                else {
                    break;
                };
                let idx = call_count_srv.fetch_add(1, Ordering::SeqCst);
                let mut buf = vec![0u8; 16384];
                let _ = s.read(&mut buf).await;
                let payload = if idx == 0 {
                    serde_json::json!({
                        "items": [],
                        "edges": [],
                        "lessons": [{
                            "title": "Salt plus baking powder dry brine",
                            "trigger_pattern": "roasting skin-on chicken",
                            "procedure_text": "Rub kosher salt + baking powder 3-4:1 and chill uncovered 12-24h.",
                            "anti_pattern": "Do not use baking soda",
                            "topic_path": "food/poultry",
                            "scope": "universal"
                        }],
                        "facts": [{
                            "title": "Baking powder chicken ratio",
                            "content": "1 Tbsp kosher salt + 1 tsp baking powder per bird.",
                            "topic_path": "food/poultry"
                        }]
                    })
                } else {
                    serde_json::json!({
                        "items": [],
                        "edges": [],
                        "lessons": [{
                            "title": format!("Duplicate re-extracted lesson #{idx}"),
                            "trigger_pattern": "roasting skin-on chicken",
                            "procedure_text": "Should never be reached from self-extracted items.",
                            "scope": "universal"
                        }]
                    })
                };
                let resp_body = serde_json::json!({
                    "choices": [{ "message": { "content": payload.to_string() } }]
                })
                .to_string();
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = s.write_all(http.as_bytes()).await;
            }
        });

        let mut patch = HashMap::new();
        patch.insert("sleep.provider".into(), serde_json::json!("openai_compatible"));
        patch.insert("sleep.model".into(), serde_json::json!("qwen4"));
        patch.insert("sleep.api_base".into(), serde_json::json!(format!("http://{addr}/v1")));
        store.patch_settings(&patch).unwrap();

        store.config.write().dream.collision_audit_enabled = false;
        let infer = TestDummyInfer;
        let (rep1, _, _) = store
            .run_sleep_consolidation_with_infer_targets(Some(&infer), &[StoreTarget::Project])
            .await
            .unwrap();
        assert_eq!(rep1.llm_lessons_extracted, 1);
        assert_eq!(rep1.llm_facts_extracted, 1);

        // Extracted lesson MUST have a vec_text embedding and sleep_llm_model + sleep_extracted_lesson metadata
        let db = store.project_db.as_ref().unwrap();
        let lessons = store.list_lessons(StoreTarget::Project).unwrap();
        assert_eq!(lessons.len(), 1);
        let lid = lessons[0].0.id;
        let (has_vec, meta_str): (bool, String) = db
            .read(|conn| {
                let hv = conn
                    .query_row("SELECT 1 FROM vec_text WHERE item_id = ?1", params![lid], |_| Ok(true))
                    .optional()?
                    .unwrap_or(false);
                let ms: String = conn.query_row(
                    "SELECT metadata_json FROM items WHERE id = ?1",
                    params![lid],
                    |r| r.get(0),
                )?;
                Ok((hv, ms))
            })
            .unwrap();
        assert!(has_vec, "Sleep-extracted lesson must be embedded in vec_text");
        let meta_val: Value = serde_json::from_str(&meta_str).unwrap();
        assert_eq!(meta_val.get("sleep_llm_model").and_then(|v| v.as_str()), Some("qwen4"));
        assert_eq!(
            meta_val.get("sleep_extracted_lesson").and_then(|v| v.as_bool()),
            Some(true)
        );

        // Second sleep run must NOT feed the sleep-extracted lesson/fact or already-consolidated items back in
        store.config.write().dream.collision_audit_enabled = false;
        let (rep2, _, _) = store
            .run_sleep_consolidation_with_infer_targets(Some(&infer), &[StoreTarget::Project])
            .await
            .unwrap();
        assert_eq!(rep2.llm_items_processed, 0);
        assert_eq!(call_count.load(Ordering::SeqCst), 1);
        assert_eq!(rep2.llm_lessons_extracted, 0);
        assert_eq!(rep2.llm_facts_extracted, 0);
        assert_eq!(store.list_lessons(StoreTarget::Project).unwrap().len(), 1);

        drop(srv);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn sleep_merges_exact_and_near_duplicates_beyond_500_items_and_excludes_from_recall_and_ctxpack() {
        let base = std::env::temp_dir().join(format!("locira_merge_500_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "merge-500", None).unwrap());

        // Helper for orthogonal-ish 384-dim unit vectors so 520 filler items stay distinct
        let mk_sparse_vec = |slot_a: usize, slot_b: usize| -> QuantizedVec384 {
            let mut raw = vec![0.0_f32; 384];
            raw[slot_a % 384] = 1.0;
            raw[slot_b % 384] = 0.7;
            locira_core::vector::quantize_384(&raw)
        };

        // Insert old duplicate facts that will be pushed outside the top-500 last_accessed window.
        let mut dup_base_raw = vec![0.0_f32; 384];
        for i in 0..80 {
            dup_base_raw[i] = 1.0;
        }
        let dup_winner_vec = locira_core::vector::quantize_384(&dup_base_raw);
        let mut near_dup_raw = dup_base_raw.clone();
        near_dup_raw[80] = 0.25; // cos ~ 0.996 >= 0.92
        let dup_loser_vec = locira_core::vector::quantize_384(&near_dup_raw);

        let (_, winner_id, winner_uid, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Poultry dry-brine salt and baking powder formula".into(),
                    content: "Use kosher salt + baking powder at 3-4:1 ratio (1 Tbsp salt + 1 tsp BP per bird), chill uncovered 12-24 hr, roast at 400F+. Never substitute baking soda (metallic taste).".into(),
                    permanent: false,
                    topic_path: Some("food/poultry".into()),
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
                Some(&dup_winner_vec),
                None,
            )
            .unwrap();

        let (_, loser_near_id, loser_near_uid, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::Consolidation,
                    title: "Chicken skin BP dry brine".into(),
                    content: "Dry brine chicken with 3-4:1 kosher salt and baking powder.".into(),
                    permanent: false,
                    topic_path: Some("food/poultry".into()),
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
                Some(&dup_loser_vec),
                None,
            )
            .unwrap();

        let (_, anchor_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Serious Eats poultry test note".into(),
                    content: "Baking soda causes metallic off-flavor on poultry skin.".into(),
                    permanent: false,
                    topic_path: Some("food/poultry".into()),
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
                Some(&mk_sparse_vec(370, 371)),
                None,
            )
            .unwrap();
        store
            .link_items(
                StoreTarget::Project,
                loser_near_id,
                anchor_id,
                EdgeRel::Supports,
                0.9,
                "curated",
            )
            .unwrap();

        // Also inject an exact content_hash duplicate directly into SQLite (e.g. legacy pre-dedup DB)
        let db = store.project_db.as_ref().unwrap();
        let loser_hash_uid = Uuid::now_v7().to_string();
        let loser_hash_id: i64 = db
            .write(|conn| {
                let (title, content, l0, l1, chash): (String, String, String, String, String) =
                    conn.query_row(
                        "SELECT title, content, summary_l0, summary_l1, content_hash FROM items WHERE id = ?1",
                        params![winner_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )?;
                conn.execute(
                    "INSERT INTO items(
                        uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                        content_hash, brain_region, agent_id, tier, compression, pinned, ephemeral,
                        sensitivity, freshness, valid_from, trust_score, quarantined,
                        access_count, salience_score, decay_score, created_at, updated_at, last_accessed, metadata_json
                     ) VALUES (
                        ?1, 'fact', 'text', 'consolidation', ?2, ?3, ?4, ?5,
                        ?6, 'hippocampus', 'shared', 'active', 'L2', 0, 0,
                        'normal', 'fresh', 100, 0.7, 0,
                        2, 0.5, 0.0, 100, 100, 100, '{}'
                     )",
                    params![loser_hash_uid, title, content, l0, l1, chash],
                )?;
                let lid = conn.last_insert_rowid();
                conn.execute(
                    "INSERT INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text)
                     VALUES (?1, ?2, ?3, ?4, '', '')",
                    params![lid, title, content, l1],
                )?;
                Ok(lid)
            })
            .unwrap();

        // Backdate winner + losers by 1 hour and insert 510 newer distinct items so duplicates sit outside LIMIT 500
        let older_ts = Utc::now().timestamp() - 3600;
        db.write(|conn| {
            conn.execute(
                "UPDATE items SET last_accessed = ?1, updated_at = ?1 WHERE id IN (?2, ?3, ?4)",
                params![older_ts, winner_id, loser_near_id, loser_hash_id],
            )?;
            Ok(())
        })
        .unwrap();

        for i in 0..510 {
            let slot_a = 100 + (i % 260);
            let slot_b = 100 + ((i / 260) * 37 + (i * 7)) % 260;
            let mut raw = vec![0.0_f32; 384];
            raw[slot_a] = 1.0;
            raw[slot_b] = if slot_a == slot_b { 1.0 } else { 0.45 };
            raw[350 + (i % 19)] = 0.25;
            let vec_i = locira_core::vector::quantize_384(&raw);
            store
                .remember(
                    &RememberRequest {
                        kind: ItemKind::Fact,
                        modality: Modality::Text,
                        origin: Origin::UserExplicit,
                        title: format!("Filler topic #{i}"),
                        content: format!("Distinct culinary measurement filler fact #{i} with unique seed {}.", i * 17),
                        permanent: false,
                        topic_path: Some(format!("misc/t{}", i % 10)),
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
                    Some(&vec_i),
                    None,
                )
                .unwrap();
        }

        let (rep, _, _) = store
            .run_sleep_consolidation_with_trace_targets(&[StoreTarget::Project])
            .unwrap();
        assert!(
            rep.duplicates_merged >= 2,
            "expected >= 2 merged duplicates beyond 500-item window, got {}",
            rep.duplicates_merged
        );

        // Verify losers were truly merged/superseded and NOT turned into Amygdala warnings
        let (ln_fresh, ln_sup, ln_tier, ln_kind): (String, Option<i64>, String, String) = db
            .read(|conn| {
                conn.query_row(
                    "SELECT freshness, superseded_by, tier, kind FROM items WHERE id = ?1",
                    params![loser_near_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(ln_fresh, "superseded");
        assert_eq!(ln_sup, Some(winner_id));
        assert_eq!(ln_tier, "archived");
        assert_eq!(ln_kind, "fact");

        let (lh_fresh, lh_sup, lh_tier): (String, Option<i64>, String) = db
            .read(|conn| {
                conn.query_row(
                    "SELECT freshness, superseded_by, tier FROM items WHERE id = ?1",
                    params![loser_hash_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(lh_fresh, "superseded");
        assert_eq!(lh_sup, Some(winner_id));
        assert_eq!(lh_tier, "archived");

        // Winner retained the non-similarity 'supports' edge from loser_near_id and has supersedes edges
        let (has_supports, has_supersedes): (bool, bool) = db
            .read(|conn| {
                let s = conn
                    .query_row(
                        "SELECT 1 FROM edges WHERE src_id = ?1 AND dst_id = ?2 AND rel = 'supports'",
                        params![winner_id, anchor_id],
                        |_| Ok(true),
                    )
                    .optional()?
                    .unwrap_or(false);
                let sup = conn
                    .query_row(
                        "SELECT 1 FROM edges WHERE src_id = ?1 AND dst_id = ?2 AND rel = 'supersedes'",
                        params![winner_id, loser_near_id],
                        |_| Ok(true),
                    )
                    .optional()?
                    .unwrap_or(false);
                Ok((s, sup))
            })
            .unwrap();
        assert!(has_supports, "winner must inherit non-similarity edges from merged loser");
        assert!(has_supersedes, "supersedes edge must link winner -> loser");

        // Recall omits merged losers by default, while include_history recovers them
        let researcher = locira_core::LeadResearcher::new(
            store.clone(),
            Arc::new(TestDummyInfer),
            store.config.read().clone(),
        );
        let brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "Chicken skin BP dry brine kosher salt baking powder".into(),
                depth: locira_core::types::RecallDepth::Fast,
                token_budget: 2500,
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(brief.memories.iter().any(|m| m.id == winner_id));
        assert!(!brief.memories.iter().any(|m| m.id == loser_near_id || m.id == loser_hash_id));

        let hist_brief = researcher
            .recall(&locira_core::types::RecallRequest {
                query: "Chicken skin BP dry brine".into(),
                depth: locira_core::types::RecallDepth::Fast,
                token_budget: 2500,
                include_history: true,
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(hist_brief.memories.iter().any(|m| m.id == loser_near_id));

        // .ctxpack export includes winner and excludes superseded/archived losers
        let exported = store.export_items_jsonl(None, false).unwrap();
        assert!(exported.contains(&winner_uid));
        assert!(!exported.contains(&loser_near_uid));
        assert!(!exported.contains(&loser_hash_uid));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn sleep_llm_semantic_merge_consolidates_paraphrased_pairs_below_near_dup() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let base = std::env::temp_dir().join(format!("locira_llm_sem_merge_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "llm-sem-merge", None).unwrap();

        // Construct two vectors with cosine similarity 0.89 (above 0.85 semantic floor, below 0.92 near_dup)
        let mut raw_a = vec![0.0_f32; 384];
        for v in raw_a.iter_mut().take(100) {
            *v = 1.0;
        }
        let mut raw_b = vec![0.0_f32; 384];
        for v in raw_b.iter_mut().take(89) {
            *v = 1.0;
        }
        for v in raw_b.iter_mut().skip(100).take(11) {
            *v = 1.0;
        }
        let vec_a = locira_core::vector::quantize_384(&raw_a);
        let vec_b = locira_core::vector::quantize_384(&raw_b);

        let pre_stamped_meta = serde_json::json!({ "sleep_llm_model": "qwen4", "sleep_extracted_fact": true }).to_string();
        let (_, id_a, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::Consolidation,
                    title: "Baking powder poultry ratio".into(),
                    content: "Use 3-4:1 kosher salt to baking powder for crisp skin.".into(),
                    permanent: false,
                    topic_path: Some("food/poultry".into()),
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
                    metadata_json: Some(pre_stamped_meta.clone()),
                },
                Some(&vec_a),
                None,
            )
            .unwrap();
        let (_, id_b, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::Consolidation,
                    title: "Poultry dry brine alkaline agent".into(),
                    content: "Baking powder raises pH for browning; baking soda tastes metallic.".into(),
                    permanent: false,
                    topic_path: Some("food/poultry".into()),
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
                    metadata_json: Some(pre_stamped_meta),
                },
                Some(&vec_b),
                None,
            )
            .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let merge_calls = Arc::new(AtomicUsize::new(0));
        let merge_calls_srv = Arc::clone(&merge_calls);

        let srv = tokio::spawn(async move {
            for _ in 0..4 {
                let Ok(Ok((mut s, _))) =
                    tokio::time::timeout(std::time::Duration::from_secs(3), listener.accept()).await
                else {
                    break;
                };
                let mut buf = vec![0u8; 32768];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req_txt = String::from_utf8_lossy(&buf[..n]);
                let payload = if req_txt.contains("candidate duplicate memory pairs") {
                    merge_calls_srv.fetch_add(1, Ordering::SeqCst);
                    serde_json::json!({
                        "merges": [{
                            "keep_id": id_b,
                            "drop_id": id_a,
                            "merged_title": "Dry-brine poultry with baking powder + salt (3-4:1)",
                            "merged_content": "Use 3-4:1 kosher salt to baking powder for crisp skin; avoid baking soda due to metallic bitterness (Serious Eats).",
                            "reason": "Paraphrased duplicate of same poultry dry-brine rule"
                        }]
                    })
                } else {
                    serde_json::json!({ "items": [], "edges": [], "lessons": [] })
                };
                let resp_body = serde_json::json!({
                    "choices": [{ "message": { "content": payload.to_string() } }]
                })
                .to_string();
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = s.write_all(http.as_bytes()).await;
            }
        });

        let mut patch = HashMap::new();
        patch.insert("sleep.provider".into(), serde_json::json!("openai_compatible"));
        patch.insert("sleep.model".into(), serde_json::json!("qwen4"));
        patch.insert("sleep.api_base".into(), serde_json::json!(format!("http://{addr}/v1")));
        store.patch_settings(&patch).unwrap();

        let (rep1, _, _) = store
            .run_sleep_consolidation_with_infer_targets(None, &[StoreTarget::Project])
            .await
            .unwrap();
        assert_eq!(merge_calls.load(Ordering::SeqCst), 1);
        assert_eq!(rep1.duplicates_merged, 1);

        let db = store.project_db.as_ref().unwrap();
        let (kept_content, drop_fresh, drop_sup): (String, String, Option<i64>) = db
            .read(|conn| {
                let kc: String = conn.query_row(
                    "SELECT content FROM items WHERE id = ?1",
                    params![id_b],
                    |r| r.get(0),
                )?;
                let (df, ds): (String, Option<i64>) = conn.query_row(
                    "SELECT freshness, superseded_by FROM items WHERE id = ?1",
                    params![id_a],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                Ok((kc, df, ds))
            })
            .unwrap();
        assert!(kept_content.contains("Serious Eats"));
        assert_eq!(drop_fresh, "superseded");
        assert_eq!(drop_sup, Some(id_b));

        // Second sleep run must NOT re-query the semantic merge LLM for the already-merged/checked pair
        let (rep2, _, _) = store
            .run_sleep_consolidation_with_infer_targets(None, &[StoreTarget::Project])
            .await
            .unwrap();
        assert_eq!(merge_calls.load(Ordering::SeqCst), 1);
        assert_eq!(rep2.duplicates_merged, 0);

        drop(srv);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn locira_home_override_precedence_and_noise_scan() {
        assert_eq!(
            DualBrainStore::resolve_locira_home_from(
                Some("/tmp/override"),
                Some("/tmp/regular"),
                Some("/home/user"),
            ),
            PathBuf::from("/tmp/override")
        );
        assert_eq!(
            DualBrainStore::resolve_locira_home_from(
                Some("  "),
                Some("/tmp/regular"),
                Some("/home/user"),
            ),
            PathBuf::from("/tmp/regular")
        );
        assert_eq!(
            DualBrainStore::resolve_locira_home_from(None, None, Some("/home/user")),
            PathBuf::from("/home/user/.locira")
        );

        let base = std::env::temp_dir().join(format!("locira_noise_{}", Uuid::now_v7()));
        let lh = base.join("lh");
        let store = DualBrainStore::open(&lh, None).unwrap();

        let (_, clean_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::SelfResearched,
                    title: "CadQuery face() selector".into(),
                    content: "Selects faces on solid workplane.".into(),
                    permanent: true,
                    topic_path: Some("cad".into()),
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

        let (_, junk_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::SelfResearched,
                    title: "PROBE: target test".into(),
                    content: "testing brain targeting".into(),
                    permanent: true,
                    topic_path: Some("cad".into()),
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

        let dry = store
            .scan_system_noise("cad-cadquery-v1", "CadQuery CAD Brain", &[], true)
            .unwrap();
        assert_eq!(dry.len(), 1);
        assert_eq!(dry[0]["id"], serde_json::json!(junk_id));

        let cleaned = store
            .scan_system_noise("cad-cadquery-v1", "CadQuery CAD Brain", &[], false)
            .unwrap();
        assert_eq!(cleaned.len(), 1);

        let after = store
            .scan_system_noise("cad-cadquery-v1", "CadQuery CAD Brain", &[], true)
            .unwrap();
        assert!(after.is_empty());

        let clean_still_there: Option<i64> = store
            .permanent_db
            .read(|c| {
                c.query_row(
                    "SELECT deleted_at FROM items WHERE id = ?1",
                    params![clean_id],
                    |r| r.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert!(clean_still_there.is_none());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn open_auto_registers_existing_project_without_overwriting_custom_name_and_snapshot_reports_target() {
        let base = std::env::temp_dir().join(format!("locira_autoreg_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("my_repo");
        std::fs::create_dir_all(proj.join(".locira")).unwrap();

        // Open an existing .locira/ directory that was never registered in permanent_db.projects
        let store = DualBrainStore::open(&home, Some(&proj)).unwrap();
        let projs = store.list_projects().unwrap();
        assert_eq!(projs.len(), 1);
        let registered_uid = projs[0].uid.clone();
        assert_eq!(store.project_uid.as_deref(), Some(registered_uid.as_str()));
        assert_eq!(projs[0].name, "my_repo");

        // Customize project name in permanent_db.projects and re-open; custom name must be preserved
        store
            .permanent_db
            .write(|conn| {
                conn.execute(
                    "UPDATE projects SET name = ?1 WHERE uid = ?2",
                    params!["Custom Display Name", registered_uid],
                )?;
                Ok(())
            })
            .unwrap();
        drop(store);

        let reopened = DualBrainStore::open(&home, Some(&proj)).unwrap();
        let projs_after = reopened.list_projects().unwrap();
        assert_eq!(projs_after.len(), 1);
        assert_eq!(projs_after[0].name, "Custom Display Name");

        let (before_total, _, _) = reopened.live_change_snapshot();

        // Remember a project-scoped memory and verify live_change_snapshot reports StoreTarget::Project
        let (_, id, uid, region) = reopened
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Project Snap Fact".into(),
                    content: "Stored inside project db".into(),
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

        let (total, newest, _) = reopened.live_change_snapshot();
        assert_eq!(total, before_total + 1);
        let (snap_target, snap_id, snap_uid, snap_reg, snap_title) = newest.unwrap();
        assert_eq!(snap_target, StoreTarget::Project);
        assert_eq!(snap_id, id);
        assert_eq!(snap_uid, uid);
        assert_eq!(snap_reg, region);
        assert_eq!(snap_title, "Project Snap Fact");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn forget_soft_restore_and_hard_purge_clean_all_tables_and_thumbs() {
        let base = std::env::temp_dir().join(format!("locira_forget_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let orig_dir = base.join("user_originals");
        std::fs::create_dir_all(&orig_dir).unwrap();
        let user_orig = orig_dir.join("screenshot.png");
        std::fs::write(&user_orig, b"user-original-bytes").unwrap();

        let store = DualBrainStore::open(&home, None).unwrap();
        let thumb_file = store.permanent_dir.join("thumbs/item1_thumb.jpg");
        std::fs::create_dir_all(thumb_file.parent().unwrap()).unwrap();
        std::fs::write(&thumb_file, b"thumb-bytes").unwrap();

        let vec_t = QuantizedVec384(vec![15i8; 384]);
        let vec_v = QuantizedVec512(vec![12i8; 512]);
        let (target, id, uid, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Image,
                    origin: Origin::UserExplicit,
                    title: "Forgettable Screenshot".into(),
                    content: "Contains temporary deployment debug token".into(),
                    permanent: true,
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
                Some(&vec_t),
                Some(&vec_v),
            )
            .unwrap();
        store
            .register_media_asset(
                target,
                id,
                "image",
                "image/png",
                &user_orig.display().to_string(),
                "deadbeef",
                None,
                Some(100),
                Some(100),
                None,
                Some(&thumb_file.display().to_string()),
                None,
                None,
            )
            .unwrap();

        // Verify model_id & dims tagged on vec_text and vec_visual
        let (t_model, t_dims, v_dims): (String, i64, i64) = store
            .permanent_db
            .read(|c| {
                let (tm, td): (String, i64) = c.query_row(
                    "SELECT model_id, dims FROM vec_text WHERE item_id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let vd: i64 = c.query_row(
                    "SELECT dims FROM vec_visual WHERE item_id = ?1",
                    params![id],
                    |r| r.get(0),
                )?;
                Ok((tm, td, vd))
            })
            .unwrap();
        assert!(!t_model.is_empty());
        assert_eq!(t_dims, 384);
        assert_eq!(v_dims, 512);

        // Soft delete hides from FTS/slabs and moves to trash
        let soft_rep = store.forget_item(target, &uid, false).unwrap().unwrap();
        assert!(!soft_rep.hard);
        assert!(store
            .query_fts(StoreKind::Permanent, "Forgettable", 10, true)
            .await
            .unwrap()
            .is_empty());
        assert!(store
            .query_vec_text(StoreKind::Permanent, &vec_t.0, 10, true)
            .await
            .unwrap()
            .is_empty());
        let trash = store.list_trash(Some(target), 20).unwrap();
        assert_eq!(trash.len(), 1);
        assert_eq!(trash[0].id, id);

        // Restore makes it searchable again
        assert!(store.restore_item(target, &id.to_string()).unwrap());
        assert!(store.list_trash(Some(target), 20).unwrap().is_empty());
        assert_eq!(
            store
                .query_fts(StoreKind::Permanent, "Forgettable", 10, true)
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            store
                .query_vec_text(StoreKind::Permanent, &vec_t.0, 10, true)
                .await
                .unwrap()
                .len(),
            1
        );

        // Hard delete removes all rows + Locira thumb while never deleting user's original image
        let hard_rep = store.forget_item(target, &id.to_string(), true).unwrap().unwrap();
        assert!(hard_rep.hard);
        assert_eq!(hard_rep.thumbs_removed, 1);
        assert!(!thumb_file.exists());
        assert!(user_orig.exists(), "User original file must NEVER be deleted");

        let counts: (i64, i64, i64, i64) = store
            .permanent_db
            .read(|c| {
                let c_items: i64 = c.query_row(
                    "SELECT COUNT(*) FROM items WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )?;
                let c_fts: i64 = c.query_row(
                    "SELECT COUNT(*) FROM items_fts WHERE rowid = ?1",
                    params![id],
                    |r| r.get(0),
                )?;
                let c_vt: i64 = c.query_row(
                    "SELECT COUNT(*) FROM vec_text WHERE item_id = ?1",
                    params![id],
                    |r| r.get(0),
                )?;
                let c_med: i64 = c.query_row(
                    "SELECT COUNT(*) FROM media_assets WHERE item_id = ?1",
                    params![id],
                    |r| r.get(0),
                )?;
                Ok((c_items, c_fts, c_vt, c_med))
            })
            .unwrap();
        assert_eq!(counts, (0, 0, 0, 0));

        // Soft-delete another item and test purge_trash(days = 0)
        let (_, id2, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Purge Me Later".into(),
                    content: "Trash item".into(),
                    permanent: true,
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
        store.forget_item(target, &id2.to_string(), false).unwrap();
        assert_eq!(store.purge_trash(target, 0).unwrap(), 1);
        assert!(store.list_trash(Some(target), 20).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn ambient_watch_dedup_supersedes_and_links_related_cards() {
        use locira_core::types::AmbientExtraction;

        struct MockAmbientInfer {
            vec_map: std::collections::HashMap<String, Vec<i8>>,
        }

        impl MockAmbientInfer {
            fn scaled_basis(a: i8, b: i8) -> Vec<i8> {
                let mut v = vec![0i8; 384];
                v[0] = a;
                v[1] = b;
                v
            }
        }

        #[async_trait]
        impl InferenceProvider for MockAmbientInfer {
            fn model_ready(&self) -> bool {
                true
            }
            async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>> {
                Ok(texts
                    .iter()
                    .map(|t| {
                        let key = if t.contains("PRAGMA_SUPERSEDE") || t.contains("PRAGMA_BASE") {
                            "pragma"
                        } else if t.contains("PRAGMA_RELATED") {
                            "related"
                        } else {
                            "other"
                        };
                        let raw = self
                            .vec_map
                            .get(key)
                            .cloned()
                            .unwrap_or_else(|| vec![1i8; 384]);
                        QuantizedVec384(raw)
                    })
                    .collect())
            }
            async fn embed_visual_text(&self, _text: &str) -> Result<QuantizedVec512> {
                Ok(QuantizedVec512(vec![0i8; 512]))
            }
            async fn embed_visual_image(
                &self,
                _rgb_bytes: &[u8],
                _w: u32,
                _h: u32,
            ) -> Result<QuantizedVec512> {
                Ok(QuantizedVec512(vec![0i8; 512]))
            }
            async fn rerank_batch(&self, _query: &str, docs: &[&str]) -> Result<Vec<f32>> {
                Ok(vec![0.5; docs.len()])
            }
        }

        let base =
            std::env::temp_dir().join(format!("locira_amb_dedup_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "amb-dedup", None).unwrap());
        let cfg = store.config.read().clone();

        // Construct deterministic vectors:
        // base == (100, 0), supersede == (98, 20) -> cosine ~0.98 >= 0.85
        // related == (75, 66) -> cosine ~0.75 in [0.65, 0.85)
        let mut vec_map = std::collections::HashMap::new();
        vec_map.insert("pragma".to_string(), MockAmbientInfer::scaled_basis(100, 0));
        vec_map.insert("related".to_string(), MockAmbientInfer::scaled_basis(75, 66));
        let infer = Arc::new(MockAmbientInfer { vec_map });
        let researcher =
            locira_core::LeadResearcher::new(store.clone(), infer.clone(), cfg.clone());

        let sig_initial = AmbientExtraction {
            agent: "claude-code".into(),
            kind: "rule".into(),
            title: "SQLite PRAGMA_BASE foreign keys".into(),
            content: "In Python 3.12+, call PRAGMA foreign_keys = ON with autocommit=True first."
                .into(),
            salience: 0.9,
            trigger_pattern: None,
            procedure_text: None,
            due_at: None,
            is_poke: false,
            is_lesson: false,
            brain_region: Some("pfc".into()),
            signal_type: Some("correction".into()),
            topic_path: Some("coding/sqlite".into()),
            distilled_by_llm: true,
        };
        let a1 = store
            .ingest_ambient_extraction(Some(&researcher), infer.as_ref(), &sig_initial, &cfg)
            .await
            .unwrap();
        let id1 = match a1 {
            AmbientIngestAction::Stored { item_id, brain_region, .. } => {
                assert_eq!(brain_region, BrainRegion::Pfc);
                item_id
            }
            other => panic!("expected Stored, got {other:?}"),
        };

        // Exact duplicate -> Deduplicated
        let a_dup = store
            .ingest_ambient_extraction(Some(&researcher), infer.as_ref(), &sig_initial, &cfg)
            .await
            .unwrap();
        assert!(
            matches!(a_dup, AmbientIngestAction::Deduplicated { item_id } if item_id == id1),
            "expected Deduplicated, got {a_dup:?}"
        );

        // High-similarity updated card -> Superseded (old archived + supersedes edge)
        let sig_update = AmbientExtraction {
            title: "SQLite PRAGMA_SUPERSEDE foreign keys".into(),
            content: "In Python 3.12+, connect autocommit=True, execute PRAGMA foreign_keys = ON, verify fetchone()[0] == 1, then set autocommit=False.".into(),
            ..sig_initial.clone()
        };
        let a2 = store
            .ingest_ambient_extraction(Some(&researcher), infer.as_ref(), &sig_update, &cfg)
            .await
            .unwrap();
        let id2 = match a2 {
            AmbientIngestAction::Superseded { new_id, old_id, .. } => {
                assert_eq!(old_id, id1);
                new_id
            }
            other => panic!("expected Superseded, got {other:?}"),
        };

        let proj_db = store.project_db.as_ref().unwrap();
        let (old_fresh, old_tier, old_sup_by): (String, String, Option<i64>) = proj_db
            .read(|conn| {
                conn.query_row(
                    "SELECT freshness, tier, superseded_by FROM items WHERE id = ?1",
                    params![id1],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(old_fresh, "superseded");
        assert_eq!(old_tier, "archived");
        assert_eq!(old_sup_by, Some(id2));

        let sup_edge: i64 = proj_db
            .read(|conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM edges WHERE src_id = ?1 AND dst_id = ?2 AND rel = 'supersedes'",
                    params![id2, id1],
                    |r| r.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(sup_edge, 1);

        // Related-but-distinct card (cosine ~0.75 in [0.65, 0.85)) -> Stored + relates_to edge
        let sig_related = AmbientExtraction {
            kind: "fact".into(),
            title: "SQLite PRAGMA_RELATED WAL mode".into(),
            content: "WAL mode writes changes to a separate log allowing concurrent readers while checkpoints merge pages back.".into(),
            brain_region: Some("neocortex".into()),
            signal_type: Some("tool_lookup".into()),
            ..sig_initial
        };
        let a3 = store
            .ingest_ambient_extraction(Some(&researcher), infer.as_ref(), &sig_related, &cfg)
            .await
            .unwrap();
        let id3 = match a3 {
            AmbientIngestAction::Stored {
                item_id,
                brain_region,
                links_created,
            } => {
                assert_eq!(brain_region, BrainRegion::Neocortex);
                assert!(links_created >= 1, "expected relates_to link, got 0");
                item_id
            }
            other => panic!("expected Stored with link, got {other:?}"),
        };

        let rel_edge: i64 = proj_db
            .read(|conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM edges WHERE src_id = ?1 AND dst_id = ?2 AND rel = 'relates_to'",
                    params![id3, id2],
                    |r| r.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(rel_edge, 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn sleep_protects_fresh_distilled_and_reference_cards_from_decay_and_trust_erosion() {
        let base =
            std::env::temp_dir().join(format!("locira_fresh_protect_{}", Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store =
            DualBrainStore::init_project(&home, &proj, "fresh-protect-test", None).unwrap();
        // Set aggressive raw_days = 1 and protect_fresh_days = 7.
        {
            let mut cfg = store.config.write();
            cfg.retention.raw_days = 1;
            cfg.ambient.protect_fresh_days = 7;
        }

        // 1. Fresh ambient-distilled PFC rule with error words that reclassification would normally turn into Amygdala
        let (_, pfc_id, _, pfc_reg) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Rule,
                    modality: Modality::Text,
                    origin: Origin::AgentInferred,
                    title: "Fix borrow error with Arc clone".into(),
                    content: "When an async task fails with a borrow error, clone Arc<SqliteDb> before spawn_blocking.".into(),
                    permanent: false,
                    topic_path: Some("ambient/claude-code".into()),
                    project_uid: None,
                    agent_id: Some("claude-code".into()),
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: Some(BrainRegion::Pfc),
                    metadata_json: Some(
                        serde_json::json!({"ambient_distilled": true, "protect_fresh": true})
                            .to_string(),
                    ),
                },
                None,
                None,
            )
            .unwrap();
        assert_eq!(pfc_reg, BrainRegion::Pfc);

        // 2. Fresh neocortex fact reference card
        let (_, neo_id, _, neo_reg) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::AgentInferred,
                    title: "SQLite crash recovery mechanism".into(),
                    content: "WAL replay restores committed frames after a crash without rewriting untouched B-tree pages.".into(),
                    permanent: false,
                    topic_path: Some("coding/sqlite".into()),
                    project_uid: None,
                    agent_id: Some("claude-code".into()),
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: Some(BrainRegion::Neocortex),
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();
        assert_eq!(neo_reg, BrainRegion::Neocortex);

        // 3. Fresh lesson (< 7d old) — idle trust decay must skip it
        let (_, fresh_lesson_id, _, _) = store
            .record_lesson(
                &RecordLessonRequest {
                    title: "Fresh lesson 3d old".into(),
                    trigger_pattern: "fresh trigger".into(),
                    procedure_text: "fresh procedure".into(),
                    anti_pattern: None,
                    verification_check: None,
                    scope: LessonScope::Project,
                    topic_path: None,
                    session_id: "s1".into(),
                    initial_outcome: Outcome::Success,
                },
                None,
            )
            .unwrap();

        // 4. Old unprotected episode (> 7d old) — must STILL decay!
        let (_, old_ep_id, _, _) = store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Episode,
                    modality: Modality::Text,
                    origin: Origin::AgentInferred,
                    title: "Old unpinned scratch note".into(),
                    content: "Temporary debug log from last month.".into(),
                    permanent: false,
                    topic_path: None,
                    project_uid: None,
                    agent_id: Some("shared".into()),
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

        let now = Utc::now().timestamp();
        let hundred_days_ago = now - 100 * 86_400;
        let three_days_ago = now - 3 * 86_400;
        let proj_db = store.project_db.as_ref().unwrap();
        proj_db
            .write(|conn| {
                // Force low salience & old last_accessed (100d -> compute_salience ~0.12 < 0.15)
                // on fresh cards to stress-test fresh protection, and backdate the old episode by 100d.
                conn.execute(
                    "UPDATE items SET last_accessed = ?1, salience_score = 0.01 WHERE id IN (?2, ?3)",
                    params![hundred_days_ago, pfc_id, neo_id],
                )?;
                conn.execute(
                    "UPDATE items SET trust_score = 0.90, created_at = ?1 WHERE id = ?2",
                    params![three_days_ago, fresh_lesson_id],
                )?;
                conn.execute(
                    "UPDATE lessons SET last_verified_at = ?1, last_decay_at = NULL WHERE item_id = ?2",
                    params![three_days_ago, fresh_lesson_id],
                )?;
                conn.execute(
                    "UPDATE items SET created_at = ?1, last_accessed = ?1, salience_score = 0.01 WHERE id = ?2",
                    params![hundred_days_ago, old_ep_id],
                )?;
                Ok(())
            })
            .unwrap();

        let _ = store
            .run_sleep_consolidation_with_trace_targets(&[StoreTarget::Project])
            .unwrap();

        for (id, expected_reg) in [(pfc_id, "pfc"), (neo_id, "neocortex")] {
            let (trust, decay, tier, region): (f64, f64, String, String) = proj_db
                .read(|conn| {
                    conn.query_row(
                        "SELECT trust_score, decay_score, tier, brain_region FROM items WHERE id = ?1",
                        params![id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .map_err(Into::into)
                })
                .unwrap();
            assert!((trust - 1.0).abs() < 1e-9, "id={id} trust eroded to {trust}");
            assert!((decay - 0.0).abs() < 1e-9, "id={id} decay bumped to {decay}");
            assert_eq!(tier, "active", "id={id} tier changed to {tier}");
            assert_eq!(region, expected_reg, "id={id} region reclassified to {region}");
        }

        let fresh_trust: f64 = proj_db
            .read(|conn| {
                conn.query_row(
                    "SELECT trust_score FROM items WHERE id = ?1",
                    params![fresh_lesson_id],
                    |r| r.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert!(
            (fresh_trust - 0.90).abs() < 1e-9,
            "fresh 3d lesson trust eroded to {fresh_trust}"
        );

        let (old_decay, old_tier): (f64, String) = proj_db
            .read(|conn| {
                conn.query_row(
                    "SELECT decay_score, tier FROM items WHERE id = ?1",
                    params![old_ep_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert!(old_decay > 0.0, "expected old unprotected episode to decay");
        assert_eq!(old_tier, "decaying");

        let _ = std::fs::remove_dir_all(&base);
    }
}
