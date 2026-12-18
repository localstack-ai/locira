use super::*;
use locira_core::types::{ModelSchema, COLLISION_RELS};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamProposedItem {
    pub title: String,
    pub content: String,
    pub kind: Option<String>,
    pub topic_path: Option<String>,
    pub model_schema: Option<ModelSchema>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum DreamOpOutcome {
    Applied { item_id: i64 },
    Staged { proposal_id: i64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamRunRecord {
    pub id: i64,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub model: String,
    pub store_target: String,
    pub ops_count: i64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamProposalRecord {
    pub id: i64,
    pub dream_run_id: i64,
    pub kind: String,
    pub target_store: String,
    pub source_ids: Vec<i64>,
    pub proposed_item: serde_json::Value,
    pub repo_path: Option<String>,
    pub diff_patch: Option<String>,
    pub test_cmd: Option<String>,
    pub test_passed: Option<bool>,
    pub test_output: Option<String>,
    pub reason: String,
    pub status: String,
    pub created_at: i64,
}

fn target_to_str(target: StoreTarget) -> &'static str {
    match target {
        StoreTarget::Permanent => "permanent",
        StoreTarget::Project => "project",
    }
}

fn str_to_target(s: &str) -> StoreTarget {
    if s.eq_ignore_ascii_case("permanent") {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    }
}

fn merge_model_schema(
    base: Option<ModelSchema>,
    overlay: Option<&ModelSchema>,
) -> Option<ModelSchema> {
    match (base, overlay) {
        (None, None) => None,
        (Some(b), None) => Some(b),
        (None, Some(o)) => Some(o.clone()),
        (Some(mut b), Some(o)) => {
            if o.primary_citation.is_some() {
                b.primary_citation = o.primary_citation.clone();
            }
            if o.attribution_scope.is_some() {
                b.attribution_scope = o.attribution_scope.clone();
            }
            if o.ir_cutoff_or_domain_assumptions.is_some() {
                b.ir_cutoff_or_domain_assumptions = o.ir_cutoff_or_domain_assumptions.clone();
            }
            if o.uv_cutoff_or_free_parameters.is_some() {
                b.uv_cutoff_or_free_parameters = o.uv_cutoff_or_free_parameters.clone();
            }
            if o.governing_equation.is_some() {
                b.governing_equation = o.governing_equation.clone();
            }
            if o.parameterization.is_some() {
                b.parameterization = o.parameterization.clone();
            }
            if o.snapshot_and_derivative_tuple.is_some() {
                b.snapshot_and_derivative_tuple = o.snapshot_and_derivative_tuple.clone();
            }
            if o.dimensionality_caveat.is_some() {
                b.dimensionality_caveat = o.dimensionality_caveat.clone();
            }
            if !o.limiting_cases.is_empty() {
                for lc in &o.limiting_cases {
                    if !b.limiting_cases.contains(lc) {
                        b.limiting_cases.push(lc.clone());
                    }
                }
            }
            if o.taxonomy_class.is_some() {
                b.taxonomy_class = o.taxonomy_class.clone();
            }
            Some(b)
        }
    }
}

impl DualBrainStore {
    fn dream_db(&self, target: StoreTarget) -> Result<std::sync::Arc<SqliteDb>> {
        let kind = match target {
            StoreTarget::Permanent => StoreKind::Permanent,
            StoreTarget::Project => StoreKind::Project,
        };
        self.db_for(kind)
            .ok_or_else(|| anyhow::anyhow!("store {:?} is not available", target))
    }

    pub fn is_protected_for_dream(
        &self,
        conn: &Connection,
        target: StoreTarget,
        item_id: i64,
    ) -> Result<bool> {
        let (pinned, kind): (i64, String) = conn
            .query_row(
                "SELECT pinned, kind FROM items WHERE id = ?1 AND deleted_at IS NULL",
                params![item_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .with_context(|| format!("item {} not found in {:?}", item_id, target))?;

        if pinned != 0 {
            return Ok(true);
        }
        if matches!(kind.as_str(), "rule" | "preference" | "decision") {
            return Ok(true);
        }

        let graduated_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM lessons WHERE item_id = ?1 AND stage = 'graduated'",
            params![item_id],
            |r| r.get(0),
        )?;
        if graduated_count > 0 {
            return Ok(true);
        }

        let anchor_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM file_anchors WHERE item_id = ?1",
            params![item_id],
            |r| r.get(0),
        )?;
        if anchor_count > 0 {
            return Ok(true);
        }

        if target == StoreTarget::Project {
            let mode = self.config.read().dream.project_write_mode.clone();
            if mode == "ask" {
                return Ok(true);
            }
            if mode == "auto_untracked" {
                if let Some(proj_root) = &self.project_dir {
                    let out = Command::new("git")
                        .arg("-C")
                        .arg(proj_root)
                        .args(["ls-files", "--error-unmatch", ".locira/memories.jsonl"])
                        .output();
                    if let Ok(o) = out {
                        if o.status.success() {
                            return Ok(true);
                        }
                    }
                }
            }
        }

        Ok(false)
    }

    pub fn start_dream_run(&self, target: StoreTarget, model: &str) -> Result<i64> {
        let now = Utc::now().timestamp();
        let db = self.dream_db(target)?;
        db.write(|conn| {
            conn.execute(
                "INSERT INTO dream_runs (started_at, model, store_target, ops_count, status)
                 VALUES (?1, ?2, ?3, 0, 'running')",
                params![now, model, target_to_str(target)],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn finish_dream_run(&self, target: StoreTarget, dream_run_id: i64, status: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        let db = self.dream_db(target)?;
        db.write(|conn| {
            conn.execute(
                "UPDATE dream_runs SET finished_at = ?1, status = ?2 WHERE id = ?3",
                params![now, status, dream_run_id],
            )?;
            Ok(())
        })
    }

    pub fn consolidate_items(
        &self,
        target: StoreTarget,
        dream_run_id: i64,
        source_ids: &[i64],
        proposed: &DreamProposedItem,
        reason: &str,
    ) -> Result<DreamOpOutcome> {
        let unique: Vec<i64> = {
            let mut seen = HashSet::new();
            source_ids.iter().copied().filter(|id| seen.insert(*id)).collect()
        };
        if !(2..=10).contains(&unique.len()) {
            anyhow::bail!("consolidate_items requires 2..=10 unique source_ids");
        }

        let db = self.dream_db(target)?;
        let now = Utc::now().timestamp();
        let max_ops = self.config.read().dream.max_consolidations_per_run;
        let staged_id = db.write(|conn| -> Result<Option<i64>> {
            let mut should_stage = false;
            for &sid in &unique {
                if self.is_protected_for_dream(conn, target, sid)? {
                    should_stage = true;
                    break;
                }
            }
            if !should_stage {
                let ops_count: i64 = conn
                    .query_row(
                        "SELECT ops_count FROM dream_runs WHERE id = ?1",
                        params![dream_run_id],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                if ops_count as usize >= max_ops {
                    should_stage = true;
                }
            }

            if should_stage {
                conn.execute(
                    "INSERT INTO dream_proposals (
                        dream_run_id, kind, target_store, source_ids_json, proposed_item_json, reason, status, created_at
                     ) VALUES (?1, 'consolidate', ?2, ?3, ?4, ?5, 'pending', ?6)",
                    params![
                        dream_run_id,
                        target_to_str(target),
                        serde_json::to_string(&unique)?,
                        serde_json::to_string(proposed)?,
                        reason,
                        now
                    ],
                )?;
                return Ok(Some(conn.last_insert_rowid()));
            }
            Ok(None)
        })?;

        if let Some(proposal_id) = staged_id {
            return Ok(DreamOpOutcome::Staged { proposal_id });
        }

        let item_id = self.execute_consolidate_tx(target, dream_run_id, &unique, proposed, reason, now)?;
        Ok(DreamOpOutcome::Applied { item_id })
    }

    fn execute_consolidate_tx(
        &self,
        target: StoreTarget,
        dream_run_id: i64,
        source_ids: &[i64],
        proposed: &DreamProposedItem,
        reason: &str,
        now: i64,
    ) -> Result<i64> {
        let db = self.dream_db(target)?;
        let new_id = db.write(|conn| {
            let tx = conn.transaction()?;

            let mut max_salience: f64 = 0.5;
            let mut merged_schema: Option<ModelSchema> = None;
            let mut fallback_kind = "fact".to_string();
            let mut fallback_topic: Option<i64> = None;
            let mut fallback_region = "cortex".to_string();
            let mut fallback_project_uid: Option<String> = None;

            for (idx, &sid) in source_ids.iter().enumerate() {
                let (sal, meta_str, kind, topic_id, region, puid): (
                    f64,
                    String,
                    String,
                    Option<i64>,
                    String,
                    Option<String>,
                ) = tx.query_row(
                    "SELECT salience_score, COALESCE(metadata_json, '{}'), kind, topic_id, brain_region, project_uid
                     FROM items WHERE id = ?1 AND deleted_at IS NULL",
                    params![sid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                )?;
                if sal > max_salience {
                    max_salience = sal;
                }
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&meta_str) {
                    if let Some(ms_val) = val.get("model_schema") {
                        if let Ok(ms) = serde_json::from_value::<ModelSchema>(ms_val.clone()) {
                            merged_schema = merge_model_schema(merged_schema, Some(&ms));
                        }
                    }
                }
                if idx == 0 {
                    fallback_kind = kind;
                    fallback_topic = topic_id;
                    fallback_region = region;
                    fallback_project_uid = puid;
                }
            }

            merged_schema = merge_model_schema(merged_schema, proposed.model_schema.as_ref());
            let final_kind = proposed.kind.clone().unwrap_or(fallback_kind);
            let topic_id = if let Some(tp) = proposed.topic_path.as_deref() {
                Some(ensure_topic_tx(&tx, tp, "dream", now)?)
            } else {
                fallback_topic
            };

            let mut meta_obj = serde_json::Map::new();
            if let Some(ms) = &merged_schema {
                meta_obj.insert("model_schema".to_string(), serde_json::to_value(ms)?);
            }
            let metadata_json = serde_json::Value::Object(meta_obj).to_string();
            let uid = format!(
                "dream_{}_{}",
                now,
                &str_sha256(&format!("{}{}", proposed.title, proposed.content))[..12]
            );
            let content_hash = str_sha256(&proposed.content);
            let summary_l0 = proposed.title.clone();
            let summary_l1 = proposed.content.chars().take(280).collect::<String>();

            tx.execute(
                "INSERT INTO items (
                    uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                    content_hash, topic_id, brain_region, project_uid, agent_id, branch,
                    tier, compression, pinned, ephemeral, event_time, expires_at,
                    sensitivity, freshness, valid_from, valid_until, trust_score, quarantined,
                    deleted_at, salience_score, created_at, updated_at, last_accessed, metadata_json, dream_run_id
                 ) VALUES (
                    ?1, ?2, 'text', 'dream', ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10, 'dream', NULL,
                    'warm', 'L2', 0, 0, NULL, NULL,
                    'normal', 'fresh', ?11, NULL, 0.8, 0,
                    NULL, ?12, ?11, ?11, ?11, ?13, ?14
                 )",
                params![
                    uid,
                    final_kind,
                    proposed.title,
                    proposed.content,
                    summary_l0,
                    summary_l1,
                    content_hash,
                    topic_id,
                    fallback_region,
                    fallback_project_uid,
                    now,
                    max_salience.min(1.0),
                    metadata_json,
                    dream_run_id,
                ],
            )?;
            let new_id = tx.last_insert_rowid();

            for &sid in source_ids {
                tx.execute(
                    "INSERT INTO edges (src_id, dst_id, rel, weight, origin, valid_until, created_at, reason, dream_run_id)
                     VALUES (?1, ?2, 'consolidated_from', 1.0, 'dream', NULL, ?3, ?4, ?5)",
                    params![new_id, sid, now, reason, dream_run_id],
                )?;
                tx.execute(
                    "UPDATE belief_triples SET valid_until = ?1 WHERE item_id = ?2 AND valid_until IS NULL",
                    params![now, sid],
                )?;
                tx.execute(
                    "UPDATE items SET tier = 'archived', updated_at = ?1 WHERE id = ?2",
                    params![now, sid],
                )?;
            }

            tx.execute(
                "UPDATE dream_runs SET ops_count = ops_count + 1 WHERE id = ?1",
                params![dream_run_id],
            )?;
            tx.commit()?;
            Ok(new_id)
        })?;
        let _ = self.export_items_jsonl(None, false);
        Ok(new_id)
    }

    pub fn supersede_for_dream(
        &self,
        target: StoreTarget,
        dream_run_id: i64,
        old_id: i64,
        proposed: &DreamProposedItem,
        reason: &str,
        is_contradiction: bool,
        contradicting_item_id: Option<i64>,
    ) -> Result<DreamOpOutcome> {
        let db = self.dream_db(target)?;
        let now = Utc::now().timestamp();
        let staged_id = db.write(|conn| -> Result<Option<i64>> {
            let protected = self.is_protected_for_dream(conn, target, old_id)?;
            if protected {
                let is_playbook: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM lessons WHERE item_id = ?1 AND stage = 'graduated'",
                    params![old_id],
                    |r| r.get(0),
                )?;
                let proposal_kind = if is_playbook > 0 {
                    "demote_playbook"
                } else {
                    "supersede"
                };
                conn.execute(
                    "INSERT INTO dream_proposals (
                        dream_run_id, kind, target_store, source_ids_json, proposed_item_json, reason, status, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7)",
                    params![
                        dream_run_id,
                        proposal_kind,
                        target_to_str(target),
                        serde_json::to_string(&vec![old_id])?,
                        serde_json::to_string(proposed)?,
                        reason,
                        now
                    ],
                )?;
                return Ok(Some(conn.last_insert_rowid()));
            }
            Ok(None)
        })?;

        if let Some(proposal_id) = staged_id {
            if is_contradiction {
                if let Some(cid) = contradicting_item_id {
                    let _ = self.upsert_collision_edge(
                        target,
                        Some(dream_run_id),
                        cid,
                        old_id,
                        "contradicts",
                        reason,
                    );
                }
            }
            return Ok(DreamOpOutcome::Staged { proposal_id });
        }

        let new_id = self.execute_supersede_tx(target, dream_run_id, old_id, proposed, reason, now)?;
        Ok(DreamOpOutcome::Applied { item_id: new_id })
    }

    fn execute_supersede_tx(
        &self,
        target: StoreTarget,
        dream_run_id: i64,
        old_id: i64,
        proposed: &DreamProposedItem,
        reason: &str,
        now: i64,
    ) -> Result<i64> {
        let db = self.dream_db(target)?;
        let new_id = db.write(|conn| {
            let tx = conn.transaction()?;

            let (old_kind, topic_id, region, puid, sal): (
                String,
                Option<i64>,
                String,
                Option<String>,
                f64,
            ) = tx.query_row(
                "SELECT kind, topic_id, brain_region, project_uid, salience_score
                 FROM items WHERE id = ?1 AND deleted_at IS NULL",
                params![old_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;

            let final_kind = proposed.kind.clone().unwrap_or(old_kind);
            let final_topic = if let Some(tp) = proposed.topic_path.as_deref() {
                Some(ensure_topic_tx(&tx, tp, "dream", now)?)
            } else {
                topic_id
            };

            let mut meta_obj = serde_json::Map::new();
            if let Some(ms) = &proposed.model_schema {
                meta_obj.insert("model_schema".to_string(), serde_json::to_value(ms)?);
            }
            let metadata_json = serde_json::Value::Object(meta_obj).to_string();
            let uid = format!(
                "dream_{}_{}",
                now,
                &str_sha256(&format!("{}{}", proposed.title, proposed.content))[..12]
            );
            let content_hash = str_sha256(&proposed.content);
            let summary_l0 = proposed.title.clone();
            let summary_l1 = proposed.content.chars().take(280).collect::<String>();

            tx.execute(
                "INSERT INTO items (
                    uid, kind, modality, origin, title, content, summary_l0, summary_l1,
                    content_hash, topic_id, brain_region, project_uid, agent_id, branch,
                    tier, compression, pinned, ephemeral, event_time, expires_at,
                    sensitivity, freshness, valid_from, valid_until, trust_score, quarantined,
                    deleted_at, salience_score, created_at, updated_at, last_accessed, metadata_json, dream_run_id
                 ) VALUES (
                    ?1, ?2, 'text', 'dream', ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10, 'dream', NULL,
                    'warm', 'L2', 0, 0, NULL, NULL,
                    'normal', 'fresh', ?11, NULL, 0.8, 0,
                    NULL, ?12, ?11, ?11, ?11, ?13, ?14
                 )",
                params![
                    uid,
                    final_kind,
                    proposed.title,
                    proposed.content,
                    summary_l0,
                    summary_l1,
                    content_hash,
                    final_topic,
                    region,
                    puid,
                    now,
                    sal,
                    metadata_json,
                    dream_run_id,
                ],
            )?;
            let new_id = tx.last_insert_rowid();

            tx.execute(
                "INSERT INTO edges (src_id, dst_id, rel, weight, origin, valid_until, created_at, reason, dream_run_id)
                 VALUES (?1, ?2, 'supersedes', 1.0, 'dream', NULL, ?3, ?4, ?5)",
                params![new_id, old_id, now, reason, dream_run_id],
            )?;
            tx.execute(
                "UPDATE belief_triples SET valid_until = ?1 WHERE item_id = ?2 AND valid_until IS NULL",
                params![now, old_id],
            )?;
            tx.execute(
                "UPDATE items SET tier = 'archived', freshness = 'superseded', valid_until = ?1, updated_at = ?1 WHERE id = ?2",
                params![now, old_id],
            )?;
            tx.execute(
                "UPDATE dream_runs SET ops_count = ops_count + 1 WHERE id = ?1",
                params![dream_run_id],
            )?;
            tx.commit()?;
            Ok(new_id)
        })?;
        let _ = self.export_items_jsonl(None, false);
        Ok(new_id)
    }

    pub fn upsert_collision_edge(
        &self,
        target: StoreTarget,
        dream_run_id: Option<i64>,
        src_id: i64,
        dst_id: i64,
        rel: &str,
        reason: &str,
    ) -> Result<i64> {
        if src_id == dst_id {
            anyhow::bail!("src_id and dst_id must differ");
        }
        let allowed_std = matches!(
            rel,
            "related" | "supports" | "derived_from" | "supersedes" | "consolidated_from"
        );
        if !COLLISION_RELS.contains(&rel) && !allowed_std {
            anyhow::bail!("unsupported edge rel: {}", rel);
        }

        let db = self.dream_db(target)?;
        let now = Utc::now().timestamp();
        db.write(|conn| {
            for id in [src_id, dst_id] {
                let exists: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM items WHERE id = ?1 AND deleted_at IS NULL",
                    params![id],
                    |r| r.get(0),
                )?;
                if exists == 0 {
                    anyhow::bail!("item {} does not exist in {:?}", id, target);
                }
            }

            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM edges WHERE src_id = ?1 AND dst_id = ?2 AND rel = ?3 AND valid_until IS NULL LIMIT 1",
                    params![src_id, dst_id, rel],
                    |r| r.get(0),
                )
                .ok();

            if let Some(eid) = existing {
                conn.execute(
                    "UPDATE edges SET reason = ?1, dream_run_id = COALESCE(?2, dream_run_id) WHERE id = ?3",
                    params![reason, dream_run_id, eid],
                )?;
                Ok(eid)
            } else {
                conn.execute(
                    "INSERT INTO edges (src_id, dst_id, rel, weight, origin, valid_until, created_at, reason, dream_run_id)
                     VALUES (?1, ?2, ?3, 1.0, 'dream', NULL, ?4, ?5, ?6)",
                    params![src_id, dst_id, rel, now, reason, dream_run_id],
                )?;
                Ok(conn.last_insert_rowid())
            }
        })
    }

    pub fn rollback_dream_run(&self, target: StoreTarget, dream_run_id: i64) -> Result<usize> {
        let db = self.dream_db(target)?;
        let now = Utc::now().timestamp();
        let affected = db.write(|conn| {
            let tx = conn.transaction()?;
            let mut count = 0usize;

            count += tx.execute(
                "UPDATE items SET deleted_at = ?1, updated_at = ?1 WHERE dream_run_id = ?2 AND deleted_at IS NULL",
                params![now, dream_run_id],
            )?;

            count += tx.execute(
                "UPDATE items SET tier = 'warm', freshness = 'fresh', valid_until = NULL, updated_at = ?1
                 WHERE id IN (
                     SELECT dst_id FROM edges
                     WHERE dream_run_id = ?2 AND rel IN ('consolidated_from', 'supersedes')
                 )",
                params![now, dream_run_id],
            )?;

            count += tx.execute(
                "DELETE FROM edges WHERE dream_run_id = ?1",
                params![dream_run_id],
            )?;

            count += tx.execute(
                "UPDATE dream_proposals SET status = 'rejected' WHERE dream_run_id = ?1 AND status = 'pending'",
                params![dream_run_id],
            )?;

            tx.execute(
                "UPDATE dream_runs SET status = 'rolled_back', finished_at = COALESCE(finished_at, ?1) WHERE id = ?2",
                params![now, dream_run_id],
            )?;
            tx.commit()?;
            Ok(count)
        })?;
        db.invalidate_slabs();
        let _ = self.export_items_jsonl(None, false);
        Ok(affected)
    }

    pub fn list_dream_runs(&self, limit: usize) -> Result<Vec<DreamRunRecord>> {
        let mut out = Vec::new();
        for target in [StoreTarget::Project, StoreTarget::Permanent] {
            if let Ok(db) = self.dream_db(target) {
                let _ = db.read(|conn| {
                    let mut stmt = conn.prepare(
                        "SELECT id, started_at, finished_at, model, store_target, ops_count, status
                         FROM dream_runs ORDER BY id DESC LIMIT ?1",
                    )?;
                    let rows = stmt.query_map(params![limit as i64], |r| {
                        Ok(DreamRunRecord {
                            id: r.get(0)?,
                            started_at: r.get(1)?,
                            finished_at: r.get(2)?,
                            model: r.get(3)?,
                            store_target: r.get(4)?,
                            ops_count: r.get(5)?,
                            status: r.get(6)?,
                        })
                    })?;
                    for row in rows.flatten() {
                        out.push(row);
                    }
                    Ok(())
                });
            }
        }
        out.sort_by(|a, b| b.started_at.cmp(&a.started_at).then_with(|| b.id.cmp(&a.id)));
        out.truncate(limit);
        Ok(out)
    }

    pub fn list_dream_proposals(&self, status_filter: Option<&str>) -> Result<Vec<DreamProposalRecord>> {
        let mut out = Vec::new();
        for target in [StoreTarget::Project, StoreTarget::Permanent] {
            if let Ok(db) = self.dream_db(target) {
                let _ = db.read(|conn| {
                    let sql = if status_filter.is_some() {
                        "SELECT id, dream_run_id, kind, target_store, source_ids_json, proposed_item_json,
                                repo_path, diff_patch, test_cmd, test_passed, test_output, reason, status, created_at
                         FROM dream_proposals WHERE status = ?1 ORDER BY created_at DESC, id DESC"
                    } else {
                        "SELECT id, dream_run_id, kind, target_store, source_ids_json, proposed_item_json,
                                repo_path, diff_patch, test_cmd, test_passed, test_output, reason, status, created_at
                         FROM dream_proposals ORDER BY created_at DESC, id DESC"
                    };
                    let mut stmt = conn.prepare(sql)?;
                    let map_row = |r: &rusqlite::Row| -> rusqlite::Result<DreamProposalRecord> {
                        let sids_str: String = r.get(4)?;
                        let prop_str: String = r.get(5)?;
                        let tp: Option<i64> = r.get(9)?;
                        Ok(DreamProposalRecord {
                            id: r.get(0)?,
                            dream_run_id: r.get(1)?,
                            kind: r.get(2)?,
                            target_store: r.get(3)?,
                            source_ids: serde_json::from_str(&sids_str).unwrap_or_default(),
                            proposed_item: serde_json::from_str(&prop_str).unwrap_or_else(|_| serde_json::json!({})),
                            repo_path: r.get(6)?,
                            diff_patch: r.get(7)?,
                            test_cmd: r.get(8)?,
                            test_passed: tp.map(|v| v != 0),
                            test_output: r.get(10)?,
                            reason: r.get(11)?,
                            status: r.get(12)?,
                            created_at: r.get(13)?,
                        })
                    };
                    if let Some(st) = status_filter {
                        for row in stmt.query_map(params![st], map_row)?.flatten() {
                            out.push(row);
                        }
                    } else {
                        for row in stmt.query_map([], map_row)?.flatten() {
                            out.push(row);
                        }
                    }
                    Ok(())
                });
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
        Ok(out)
    }

    fn find_proposal(&self, proposal_id: i64) -> Result<(StoreTarget, DreamProposalRecord)> {
        for target in [StoreTarget::Project, StoreTarget::Permanent] {
            if let Ok(db) = self.dream_db(target) {
                if let Ok(Some(rec)) = db.read(|conn| {
                    let res = conn.query_row(
                        "SELECT id, dream_run_id, kind, target_store, source_ids_json, proposed_item_json,
                                repo_path, diff_patch, test_cmd, test_passed, test_output, reason, status, created_at
                         FROM dream_proposals WHERE id = ?1",
                        params![proposal_id],
                        |r| {
                            let sids_str: String = r.get(4)?;
                            let prop_str: String = r.get(5)?;
                            let tp: Option<i64> = r.get(9)?;
                            Ok(DreamProposalRecord {
                                id: r.get(0)?,
                                dream_run_id: r.get(1)?,
                                kind: r.get(2)?,
                                target_store: r.get(3)?,
                                source_ids: serde_json::from_str(&sids_str).unwrap_or_default(),
                                proposed_item: serde_json::from_str(&prop_str).unwrap_or_else(|_| serde_json::json!({})),
                                repo_path: r.get(6)?,
                                diff_patch: r.get(7)?,
                                test_cmd: r.get(8)?,
                                test_passed: tp.map(|v| v != 0),
                                test_output: r.get(10)?,
                                reason: r.get(11)?,
                                status: r.get(12)?,
                                created_at: r.get(13)?,
                            })
                        },
                    );
                    Ok(res.ok())
                }) {
                    return Ok((target, rec));
                }
            }
        }
        anyhow::bail!("dream proposal {} not found", proposal_id)
    }

    pub fn approve_dream_proposal(&self, proposal_id: i64) -> Result<DreamProposalRecord> {
        let (store_target, mut rec) = self.find_proposal(proposal_id)?;
        if rec.status != "pending" {
            anyhow::bail!("proposal {} is already {}", proposal_id, rec.status);
        }
        let target = str_to_target(&rec.target_store);
        let now = Utc::now().timestamp();

        match rec.kind.as_str() {
            "consolidate" => {
                let proposed: DreamProposedItem = serde_json::from_value(rec.proposed_item.clone())?;
                self.execute_consolidate_tx(
                    target,
                    rec.dream_run_id,
                    &rec.source_ids,
                    &proposed,
                    &rec.reason,
                    now,
                )?;
            }
            "supersede" => {
                let old_id = *rec.source_ids.first().context("missing source_id for supersede")?;
                let proposed: DreamProposedItem = serde_json::from_value(rec.proposed_item.clone())?;
                self.execute_supersede_tx(target, rec.dream_run_id, old_id, &proposed, &rec.reason, now)?;
            }
            "demote_playbook" => {
                let old_id = *rec.source_ids.first().context("missing source_id for demote_playbook")?;
                let db = self.dream_db(target)?;
                db.write(|conn| {
                    conn.execute(
                        "UPDATE lessons SET stage = 'probationary' WHERE item_id = ?1",
                        params![old_id],
                    )?;
                    Ok(())
                })?;
                let _ = self.export_items_jsonl(None, false);
            }
            "promote_permanent" => {}
            _ => {}
        }

        let db = self.dream_db(store_target)?;
        db.write(|conn| {
            conn.execute(
                "UPDATE dream_proposals SET status = 'approved' WHERE id = ?1",
                params![proposal_id],
            )?;
            Ok(())
        })?;
        rec.status = "approved".to_string();
        Ok(rec)
    }

    pub fn reject_dream_proposal(&self, proposal_id: i64) -> Result<DreamProposalRecord> {
        let (store_target, mut rec) = self.find_proposal(proposal_id)?;
        let db = self.dream_db(store_target)?;
        db.write(|conn| {
            conn.execute(
                "UPDATE dream_proposals SET status = 'rejected' WHERE id = ?1",
                params![proposal_id],
            )?;
            Ok(())
        })?;
        rec.status = "rejected".to_string();
        Ok(rec)
    }

    pub fn reject_all_pending_dream_proposals(&self, kind_filter: Option<&str>) -> Result<usize> {
        let mut total = 0usize;
        let kind_clean = kind_filter.map(str::trim).filter(|s| !s.is_empty());
        for target in [StoreTarget::Project, StoreTarget::Permanent] {
            if let Ok(db) = self.dream_db(target) {
                let n = db.write(|conn| {
                    let count = if let Some(kind) = kind_clean {
                        conn.execute(
                            "UPDATE dream_proposals SET status = 'rejected' WHERE status = 'pending' AND kind = ?1",
                            params![kind],
                        )?
                    } else {
                        conn.execute(
                            "UPDATE dream_proposals SET status = 'rejected' WHERE status = 'pending'",
                            [],
                        )?
                    };
                    Ok(count)
                })?;
                total += n;
            }
        }
        Ok(total)
    }

    pub fn apply_dream_repo_patch(&self, proposal_id: i64) -> Result<DreamProposalRecord> {
        let (store_target, mut rec) = self.find_proposal(proposal_id)?;
        if rec.kind != "repo_patch" {
            anyhow::bail!("proposal {} is not a repo_patch", proposal_id);
        }
        let repo_path = rec.repo_path.as_deref().context("missing repo_path")?;
        let diff_patch = rec.diff_patch.as_deref().context("missing diff_patch")?;

        let tmp_patch = std::env::temp_dir().join(format!("locira_patch_{}.diff", proposal_id));
        std::fs::write(&tmp_patch, diff_patch)?;

        let check = Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .args(["apply", "--check"])
            .arg(&tmp_patch)
            .output()?;
        if !check.status.success() {
            let _ = std::fs::remove_file(&tmp_patch);
            anyhow::bail!(
                "git apply --check failed: {}",
                String::from_utf8_lossy(&check.stderr)
            );
        }

        let apply = Command::new("git")
            .arg("-C")
            .arg(repo_path)
            .arg("apply")
            .arg(&tmp_patch)
            .output()?;
        let _ = std::fs::remove_file(&tmp_patch);
        if !apply.status.success() {
            anyhow::bail!(
                "git apply failed: {}",
                String::from_utf8_lossy(&apply.stderr)
            );
        }

        let db = self.dream_db(store_target)?;
        db.write(|conn| {
            conn.execute(
                "UPDATE dream_proposals SET status = 'applied' WHERE id = ?1",
                params![proposal_id],
            )?;
            Ok(())
        })?;
        rec.status = "applied".to_string();
        Ok(rec)
    }

    pub async fn run_collision_audit(&self, target: StoreTarget) -> Result<usize> {
        let cfg = self.config.read().clone();
        if !cfg.dream.collision_audit_enabled {
            return Ok(0);
        }
        let cluster_size = cfg.dream.collision_cluster_size.max(2);
        let db = self.dream_db(target)?;

        let (clusters, next_cursor): (Vec<Vec<SleepItemInput>>, i64) = db.read(|conn| {
            let cursor: i64 = conn
                .query_row(
                    "SELECT value FROM meta WHERE key = 'collision_audit_cursor'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .ok()
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);

            let query_from = |start_id: i64| -> Result<Vec<(String, SleepItemInput)>> {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.title, i.kind, i.brain_region, COALESCE(t.path, 'general'),
                            i.summary_l0, i.summary_l1, i.content
                     FROM items i
                     LEFT JOIN topics t ON t.id = i.topic_id
                     WHERE i.deleted_at IS NULL
                       AND i.tier != 'archived'
                       AND i.kind IN ('fact', 'playbook', 'lesson', 'warning', 'decision')
                       AND i.id > ?1
                     ORDER BY i.id ASC
                     LIMIT 200",
                )?;
                let rows = stmt.query_map(params![start_id], |r| {
                    let topic_path: String = r.get(4)?;
                    let item = SleepItemInput {
                        id: r.get(0)?,
                        store: target_to_str(target).to_string(),
                        title: r.get(1)?,
                        kind: r.get(2)?,
                        brain_region: r.get(3)?,
                        content: r.get::<_, String>(7)?.chars().take(600).collect(),
                    };
                    Ok((topic_path, item))
                })?;
                Ok(rows.flatten().collect())
            };

            let mut fetched = query_from(cursor)?;
            let mut wrapped = false;
            if fetched.len() < 2 && cursor > 0 {
                fetched = query_from(0)?;
                wrapped = true;
            }
            let max_id = if wrapped && fetched.len() < 200 {
                0
            } else {
                fetched.iter().map(|(_, it)| it.id).max().unwrap_or(0)
            };

            let mut by_topic: std::collections::HashMap<String, Vec<SleepItemInput>> =
                std::collections::HashMap::new();
            for (tp, item) in fetched {
                by_topic.entry(tp).or_default().push(item);
            }
            let mut out = Vec::new();
            let mut singletons = Vec::new();
            for (_tp, items) in by_topic {
                if items.len() < 2 {
                    singletons.extend(items);
                    continue;
                }
                for chunk in items.chunks(cluster_size) {
                    if chunk.len() >= 2 {
                        out.push(chunk.to_vec());
                    }
                }
            }
            for chunk in singletons.chunks(cluster_size) {
                if chunk.len() >= 2 {
                    out.push(chunk.to_vec());
                }
            }
            Ok((out, max_id))
        })?;

        let _ = db.write(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO meta(key, value) VALUES ('collision_audit_cursor', ?1)",
                params![next_cursor.to_string()],
            )?;
            Ok(())
        });

        if clusters.is_empty() {
            return Ok(0);
        }

        let run_id = self.start_dream_run(target, &cfg.sleep.model)?;
        let mut total_edges = 0usize;
        for cluster in clusters {
            let Ok(audit) = locira_core::sleep_llm::audit_topic_cluster_collisions(&cfg.sleep, &cluster).await else {
                continue;
            };
            for edge in audit.edges {
                if self
                    .upsert_collision_edge(
                        target,
                        Some(run_id),
                        edge.src_id,
                        edge.dst_id,
                        &edge.rel,
                        &edge.reason,
                    )
                    .is_ok()
                {
                    total_edges += 1;
                }
            }
            for patch in audit.schema_patches {
                let _ = db.write(|conn| {
                    let meta_str: String = conn
                        .query_row(
                            "SELECT COALESCE(metadata_json, '{}') FROM items WHERE id = ?1",
                            params![patch.item_id],
                            |r| r.get(0),
                        )
                        .unwrap_or_else(|_| "{}".to_string());
                    let mut root: serde_json::Value =
                        serde_json::from_str(&meta_str).unwrap_or_else(|_| serde_json::json!({}));
                    let mut ms: ModelSchema = root
                        .get("model_schema")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default();
                    if patch.parameterization.is_some() {
                        ms.parameterization = patch.parameterization;
                    }
                    if patch.dimensionality_caveat.is_some() {
                        ms.dimensionality_caveat = patch.dimensionality_caveat;
                    }
                    if patch.attribution_scope.is_some() {
                        ms.attribution_scope = patch.attribution_scope;
                    }
                    if !patch.limiting_cases.is_empty() {
                        for lc in patch.limiting_cases {
                            if !ms.limiting_cases.contains(&lc) {
                                ms.limiting_cases.push(lc);
                            }
                        }
                    }
                    if let Some(obj) = root.as_object_mut() {
                        obj.insert("model_schema".to_string(), serde_json::to_value(&ms)?);
                    }
                    conn.execute(
                        "UPDATE items SET metadata_json = ?1 WHERE id = ?2",
                        params![root.to_string(), patch.item_id],
                    )?;
                    Ok(())
                });
            }
            for ch in audit.playbook_challenges {
                let _ = self.upsert_collision_edge(
                    target,
                    Some(run_id),
                    ch.contradicting_item_id,
                    ch.stale_playbook_id,
                    "contradicts",
                    &ch.reason,
                );
                let _ = db.write(|conn| {
                    conn.execute(
                        "INSERT INTO dream_proposals (
                            dream_run_id, kind, target_store, source_ids_json, proposed_item_json, reason, status, created_at
                         ) VALUES (?1, 'demote_playbook', ?2, ?3, '{}', ?4, 'pending', ?5)",
                        params![
                            run_id,
                            target_to_str(target),
                            serde_json::to_string(&vec![ch.stale_playbook_id])?,
                            ch.reason,
                            Utc::now().timestamp()
                        ],
                    )?;
                    Ok(())
                });
            }
        }
        let _ = self.finish_dream_run(target, run_id, "completed");
        Ok(total_edges)
    }

    pub fn fetch_collision_edges_for_items(
        &self,
        store: StoreKind,
        item_ids: &[i64],
        include_private: bool,
    ) -> Result<std::collections::HashMap<i64, Vec<locira_core::types::CollisionEdgeView>>> {
        let mut out: std::collections::HashMap<i64, Vec<locira_core::types::CollisionEdgeView>> =
            std::collections::HashMap::new();
        if item_ids.is_empty() {
            return Ok(out);
        }
        let Some(db) = self.db_for(store) else {
            return Ok(out);
        };
        let priv_flag: i64 = if include_private { 1 } else { 0 };
        db.read(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT e.rel, peer.title, e.reason
                 FROM edges e
                 JOIN items peer ON peer.id = CASE WHEN e.src_id = ?1 THEN e.dst_id ELSE e.src_id END
                 WHERE (e.src_id = ?1 OR e.dst_id = ?1)
                   AND e.valid_until IS NULL
                   AND e.rel IN ('contradicts', 'collides_at_limit', 'incompatible_parameterization', 'caveat_for')
                   AND peer.deleted_at IS NULL
                   AND (?2 = 1 OR peer.sensitivity = 'normal')
                 ORDER BY e.id DESC
                 LIMIT 3",
            )?;
            for &id in item_ids {
                let rows = stmt.query_map(params![id, priv_flag], |r| {
                    Ok(locira_core::types::CollisionEdgeView {
                        rel: r.get(0)?,
                        peer_title: locira_core::sleep_llm::strip_raw_internal_ids(&r.get::<_, String>(1)?),
                        reason: locira_core::sleep_llm::strip_raw_internal_ids(&r.get::<_, String>(2)?),
                    })
                })?;
                let list: Vec<_> = rows.flatten().collect();
                if !list.is_empty() {
                    out.insert(id, list);
                }
            }
            Ok(out)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use locira_core::types::{ItemKind, Modality, Origin, RecallRequest, RememberRequest, Sensitivity};

    fn make_req(kind: ItemKind, title: &str, content: &str, pinned: bool) -> RememberRequest {
        RememberRequest {
            kind,
            modality: Modality::Text,
            origin: Origin::AgentInferred,
            title: title.into(),
            content: content.into(),
            topic_path: Some("physics/cosmo".into()),
            agent_id: Some("test".into()),
            branch: None,
            pinned,
            ephemeral: false,
            event_time: None,
            expires_at: None,
            sensitivity: Sensitivity::Normal,
            file_anchors: vec![],
            permanent: true,
            project_uid: None,
            region_override: None,
            metadata_json: None,
        }
    }

    #[tokio::test]
    async fn test_dream_guardrail_stages_pinned_and_graduated() {
        let dir = std::env::temp_dir().join(format!("locira_dream_guard_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _cfg = LociraConfig::default();
        let store = std::sync::Arc::new(DualBrainStore::open(&dir, None).unwrap());

        let (_, id_a, _, _) = store.remember(&make_req(ItemKind::Fact, "Unpinned A", "Fact A", false), None, None).unwrap();
        let (_, id_b, _, _) = store.remember(&make_req(ItemKind::Fact, "Unpinned B", "Fact B", false), None, None).unwrap();
        let (_, id_pin, _, _) = store.remember(&make_req(ItemKind::Fact, "Pinned C", "Pinned Fact C", true), None, None).unwrap();

        let run_id = store.start_dream_run(StoreTarget::Permanent, "test-model").unwrap();
        let res1 = store
            .consolidate_items(
                StoreTarget::Permanent,
                run_id,
                &[id_a, id_b],
                &DreamProposedItem {
                    title: "Merged AB".into(),
                    content: "Merged A and B".into(),
                    kind: None,
                    topic_path: None,
                    model_schema: None,
                },
                "dedup",
            )
            .unwrap();
        assert!(matches!(res1, DreamOpOutcome::Applied { .. }));

        let res2 = store
            .supersede_for_dream(
                StoreTarget::Permanent,
                run_id,
                id_pin,
                &DreamProposedItem {
                    title: "New C".into(),
                    content: "Updated C".into(),
                    kind: None,
                    topic_path: None,
                    model_schema: None,
                },
                "contradicts new evidence",
                true,
                Some(id_a),
            )
            .unwrap();
        assert!(matches!(res2, DreamOpOutcome::Staged { .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn test_dream_rollback_restores_parents() {
        let dir = std::env::temp_dir().join(format!("locira_dream_rb_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _cfg = LociraConfig::default();
        let store = std::sync::Arc::new(DualBrainStore::open(&dir, None).unwrap());

        let (_, id_a, _, _) = store.remember(&make_req(ItemKind::Fact, "Parent A", "Content A", false), None, None).unwrap();
        let (_, id_b, _, _) = store.remember(&make_req(ItemKind::Fact, "Parent B", "Content B", false), None, None).unwrap();

        let run_id = store.start_dream_run(StoreTarget::Permanent, "test-model").unwrap();
        let DreamOpOutcome::Applied { item_id: merged_id } = store
            .consolidate_items(
                StoreTarget::Permanent,
                run_id,
                &[id_a, id_b],
                &DreamProposedItem {
                    title: "Merged".into(),
                    content: "Merged content".into(),
                    kind: None,
                    topic_path: None,
                    model_schema: None,
                },
                "merge",
            )
            .unwrap()
        else {
            panic!("expected Applied");
        };

        let db = store.dream_db(StoreTarget::Permanent).unwrap();
        let staged_id = db
            .write(|conn| {
                conn.execute(
                    "INSERT INTO dream_proposals (dream_run_id, kind, target_store, source_ids_json, proposed_item_json, reason, status, created_at)
                     VALUES (?1, 'demote_playbook', 'permanent', '[]', '{}', 'noisy demote', 'pending', 1000)",
                    params![run_id],
                )?;
                Ok(conn.last_insert_rowid())
            })
            .unwrap();

        let affected = store.rollback_dream_run(StoreTarget::Permanent, run_id).unwrap();
        assert!(affected >= 4);

        db.read(|conn| {
            let del: Option<i64> = conn.query_row("SELECT deleted_at FROM items WHERE id = ?1", params![merged_id], |r| r.get(0))?;
            assert!(del.is_some());
            let tier_a: String = conn.query_row("SELECT tier FROM items WHERE id = ?1", params![id_a], |r| r.get(0))?;
            assert_eq!(tier_a, "warm");
            let prop_status: String = conn.query_row("SELECT status FROM dream_proposals WHERE id = ?1", params![staged_id], |r| r.get(0))?;
            assert_eq!(prop_status, "rejected");
            Ok(())
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn test_reject_all_pending_dream_proposals() {
        let dir = std::env::temp_dir().join(format!("locira_dream_rejall_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = std::sync::Arc::new(DualBrainStore::open(&dir, None).unwrap());
        let run_id = store.start_dream_run(StoreTarget::Permanent, "test-model").unwrap();
        let db = store.dream_db(StoreTarget::Permanent).unwrap();
        db.write(|conn| {
            conn.execute(
                "INSERT INTO dream_proposals (dream_run_id, kind, target_store, source_ids_json, proposed_item_json, reason, status, created_at)
                 VALUES (?1, 'demote_playbook', 'permanent', '[]', '{}', 'noisy 1', 'pending', 1000)",
                params![run_id],
            )?;
            conn.execute(
                "INSERT INTO dream_proposals (dream_run_id, kind, target_store, source_ids_json, proposed_item_json, reason, status, created_at)
                 VALUES (?1, 'supersede', 'permanent', '[]', '{}', 'real supersede', 'pending', 1001)",
                params![run_id],
            )?;
            conn.execute(
                "INSERT INTO dream_proposals (dream_run_id, kind, target_store, source_ids_json, proposed_item_json, reason, status, created_at)
                 VALUES (?1, 'demote_playbook', 'permanent', '[]', '{}', 'already approved', 'approved', 1002)",
                params![run_id],
            )?;
            Ok(())
        })
        .unwrap();

        let rejected_demotes = store.reject_all_pending_dream_proposals(Some("demote_playbook")).unwrap();
        assert_eq!(rejected_demotes, 1);
        assert_eq!(store.list_dream_proposals(Some("pending")).unwrap().len(), 1);
        assert_eq!(store.list_dream_proposals(Some("approved")).unwrap().len(), 1);

        let rejected_rest = store.reject_all_pending_dream_proposals(None).unwrap();
        assert_eq!(rejected_rest, 1);
        assert_eq!(store.list_dream_proposals(Some("pending")).unwrap().len(), 0);
        assert_eq!(store.list_dream_proposals(Some("rejected")).unwrap().len(), 2);
        assert_eq!(store.list_dream_proposals(Some("approved")).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn test_collision_edge_recall_copacking() {
        let dir = std::env::temp_dir().join(format!("locira_dream_copack_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _cfg = LociraConfig::default();
        let store = std::sync::Arc::new(DualBrainStore::open(&dir, None).unwrap());

        let mut req_heed = make_req(ItemKind::Fact, "HEED Dark Energy Model", "HEED uses bare Omega_Lambda", false);
        req_heed.metadata_json = Some(
            serde_json::json!({
                "model_schema": {
                    "parameterization": "CPL (w0, wa)",
                    "dimensionality_caveat": "2D posterior covariance; 1D marginals misleading"
                }
            })
            .to_string(),
        );
        let (_, heed_id, _, _) = store.remember(&req_heed, None, None).unwrap();
        let (_, hsu_id, _, _) = store
            .remember(&make_req(
                ItemKind::Warning,
                "Hsu No-Go Warning",
                "Setting bare Omega_Lambda -> 0 violates Hsu no-go theorem",
                false,
            ), None, None)
            .unwrap();

        store
            .upsert_collision_edge(
                StoreTarget::Permanent,
                None,
                heed_id,
                hsu_id,
                "collides_at_limit",
                "Setting bare Omega_Lambda -> 0 triggers Hsu no-go theorem (see #999)",
            )
            .unwrap();

        struct DummyInfer;
        #[async_trait::async_trait]
        impl locira_core::InferenceProvider for DummyInfer {
            fn model_ready(&self) -> bool { true }
            async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<locira_core::QuantizedVec384>> {
                Ok(texts.iter().map(|_| locira_core::QuantizedVec384(vec![1i8; 384])).collect())
            }
            async fn embed_visual_text(&self, _text: &str) -> Result<locira_core::QuantizedVec512> {
                Ok(locira_core::QuantizedVec512(vec![1i8; 512]))
            }
            async fn embed_visual_image(&self, _bytes: &[u8], _w: u32, _h: u32) -> Result<locira_core::QuantizedVec512> {
                Ok(locira_core::QuantizedVec512(vec![1i8; 512]))
            }
            async fn rerank_batch(&self, _q: &str, docs: &[&str]) -> Result<Vec<f32>> {
                Ok(docs.iter().map(|_| 0.85).collect())
            }
        }
        let infer: std::sync::Arc<dyn locira_core::InferenceProvider> = std::sync::Arc::new(DummyInfer);
        let brief = locira_core::LeadResearcher::new(store.clone(), infer, LociraConfig::default())
            .recall(&RecallRequest {
                query: "HEED Dark Energy Model".into(),
                ..Default::default()
            })
            .await
            .unwrap();

        let mem = brief.memories.iter().find(|m| m.id == heed_id).expect("HEED memory recalled");
        assert!(mem.content.contains("[Schema Constraints]"));
        assert!(mem.content.contains("[Active Cross-Memory Collisions]"));
        assert!(!mem.content.contains("#999"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
