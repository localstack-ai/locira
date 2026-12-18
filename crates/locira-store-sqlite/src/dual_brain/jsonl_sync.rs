use super::*;

impl DualBrainStore {
    pub fn sync_from_jsonl_if_needed(&self, target: StoreTarget) -> Result<usize> {
        let path = self.jsonl_path(target)?;
        if !path.exists() {
            return Ok(0);
        }
        let records = read_records_dedup(&path)?;
        if records.is_empty() {
            return Ok(0);
        }
        self.sync_records_into_db(target, &records)
    }

    fn sync_records_into_db(
        &self,
        target: StoreTarget,
        records: &HashMap<String, JsonlRecord>,
    ) -> Result<usize> {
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
                        ?26, ?27, ?28, ?28, ?29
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
                        updated_at = excluded.updated_at,
                        metadata_json = CASE WHEN excluded.metadata_json != '{}' THEN excluded.metadata_json ELSE items.metadata_json END",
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
                        if rec.metadata_json.trim().is_empty() { "{}" } else { rec.metadata_json.as_str() },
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
                            success_count, failure_count, partial_count, distinct_sessions, distinct_projects
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                         ON CONFLICT(item_id) DO UPDATE SET
                            stage = excluded.stage,
                            success_count = MAX(lessons.success_count, excluded.success_count),
                            failure_count = MAX(lessons.failure_count, excluded.failure_count),
                            partial_count = MAX(lessons.partial_count, excluded.partial_count),
                            distinct_sessions = MAX(lessons.distinct_sessions, excluded.distinct_sessions),
                            distinct_projects = MAX(lessons.distinct_projects, excluded.distinct_projects)",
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
                            l.partial_count,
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
        db.invalidate_slabs();
        Ok(synced)
    }

    pub fn export_items_jsonl(
        &self,
        topic_filter: Option<&str>,
        graduated_only: bool,
    ) -> Result<String> {
        let mut all: HashMap<String, JsonlRecord> = HashMap::new();
        for target in [StoreTarget::Permanent, StoreTarget::Project] {
            let Ok(target_recs) = self.dump_target_records_from_sqlite(target) else {
                continue;
            };
            for (k, v) in target_recs {
                if v.sensitivity == "secret"
                    || v.deleted_at.is_some()
                    || v.freshness == "superseded"
                    || v.valid_until.is_some()
                    || v.freshness == "decaying"
                {
                    continue;
                }
                if let Some(tf) = topic_filter {
                    if !v.topic_path.as_deref().unwrap_or("").starts_with(tf) {
                        continue;
                    }
                }
                if graduated_only {
                    let is_grad = v.lesson.as_ref().is_some_and(|l| l.stage == "graduated");
                    if !is_grad {
                        continue;
                    }
                }
                all.insert(k, v);
            }
        }
        let mut sorted: Vec<&JsonlRecord> = all.values().collect();
        sorted.sort_by(|a, b| a.uid.cmp(&b.uid).then_with(|| a.created_at.cmp(&b.created_at)));
        let mut lines = String::new();
        for r in sorted {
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
        let mut existing = self.dump_target_records_from_sqlite(target)?;
        if self.config.read().storage.live_jsonl_mirror {
            if let Ok(path) = self.jsonl_path(target) {
                for (k, v) in read_records_dedup(&path)? {
                    existing.entry(k).or_insert(v);
                }
            }
        }
        let mut existing_hashes: HashMap<String, String> = existing
            .values()
            .filter(|r| !r.content_hash.trim().is_empty())
            .map(|r| (r.content_hash.clone(), r.uid.clone()))
            .collect();
        let mut imported = 0usize;
        let mut skipped = 0usize;
        let now_ts = chrono::Utc::now().timestamp();

        for line in content.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            let mut rec: JsonlRecord = serde_json::from_str(t)?;
            rec.title = scrub_secrets(&rec.title);
            rec.content = scrub_secrets(&rec.content);
            rec.origin = "consolidation".into();
            if target == StoreTarget::Project {
                if self.project_uid.is_some() {
                    rec.project_uid = self.project_uid.clone();
                }
            } else {
                rec.project_uid = None;
            }
            if !trust_pack {
                if let Some(ref mut l) = rec.lesson {
                    if l.stage == "graduated" {
                        l.stage = "probationary".into();
                        l.success_count = l.success_count.min(2);
                        rec.brain_region = "hippocampus".into();
                    }
                }
            }
            let match_uid = if existing.contains_key(&rec.uid) {
                Some(rec.uid.clone())
            } else if !rec.content_hash.trim().is_empty() {
                existing_hashes.get(&rec.content_hash).cloned()
            } else {
                None
            };
            if let Some(target_uid) = match_uid {
                let upgraded = if let Some(ex) = existing.get_mut(&target_uid) {
                    maybe_upgrade_imported_lesson(ex, &rec, now_ts)
                } else {
                    false
                };
                if upgraded {
                    imported += 1;
                } else {
                    skipped += 1;
                }
            } else {
                if !rec.content_hash.trim().is_empty() {
                    existing_hashes.insert(rec.content_hash.clone(), rec.uid.clone());
                }
                existing.insert(rec.uid.clone(), rec);
                imported += 1;
            }
        }
        if self.config.read().storage.live_jsonl_mirror {
            let path = self.jsonl_path(target)?;
            write_records_atomic(&path, &existing)?;
        }
        self.sync_records_into_db(target, &existing)?;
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
}
