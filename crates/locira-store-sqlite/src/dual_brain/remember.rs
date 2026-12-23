use super::*;

impl DualBrainStore {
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

        let allow_exact_dedup = !matches!(req.kind, ItemKind::Document | ItemKind::Episode)
            && !(req.kind == ItemKind::Comet && req.event_time.is_some());

        if allow_exact_dedup {
            let existing: Option<(i64, String, BrainRegion)> = db.write(|conn| {
                let tx = conn.transaction()?;
                let found: Option<(i64, String, String)> = tx
                    .query_row(
                        "SELECT id, uid, brain_region
                         FROM items
                         WHERE content_hash = ?1
                           AND kind = ?2
                           AND sensitivity = ?3
                           AND deleted_at IS NULL
                           AND quarantined = 0
                           AND valid_until IS NULL
                           AND freshness != 'superseded'
                           AND tier != 'archived'
                         ORDER BY pinned DESC, trust_score DESC, id ASC
                         LIMIT 1",
                        params![content_hash, req.kind.as_str(), req.sensitivity.as_str()],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                if let Some((eid, euid, reg_s)) = found {
                    if req.pinned {
                        tx.execute(
                            "UPDATE items
                             SET access_count = access_count + 1,
                                 pinned = 1,
                                 tier = 'core',
                                 updated_at = ?1,
                                 last_accessed = ?1
                             WHERE id = ?2",
                            params![now, eid],
                        )?;
                    } else {
                        tx.execute(
                            "UPDATE items
                             SET access_count = access_count + 1,
                                 updated_at = ?1,
                                 last_accessed = ?1
                             WHERE id = ?2",
                            params![now, eid],
                        )?;
                    }
                    if let Some(vt) = vec_text {
                        let has_vec: bool = tx
                            .query_row(
                                "SELECT 1 FROM vec_text WHERE item_id = ?1",
                                params![eid],
                                |_| Ok(true),
                            )
                            .optional()?
                            .unwrap_or(false);
                        if !has_vec {
                            let text_model = self.configured_text_model_id();
                            write_vec_text_tx(&tx, eid, &vt.0, &text_model)?;
                        }
                    }
                    tx.commit()?;
                    let reg = BrainRegion::from_str(&reg_s).unwrap_or(region);
                    Ok(Some((eid, euid, reg)))
                } else {
                    Ok(None)
                }
            })?;
            if let Some((eid, euid, ereg)) = existing {
                return Ok((target, eid, euid, ereg));
            }
        }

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
                let text_model = self.configured_text_model_id();
                write_vec_text_tx(&tx, id, &vt.0, &text_model)?;
            }

            if let Some(vv) = vec_visual {
                let vis_model = self.configured_visual_model_id();
                write_vec_visual_tx(&tx, id, &vv.0, &vis_model)?;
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
            if req.agent_id.as_deref() != Some("locira_self")
                && matches!(
                    req.kind,
                    ItemKind::Fact | ItemKind::Decision | ItemKind::Preference | ItemKind::Rule | ItemKind::ProjectRef
                )
            {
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

        let text_model = self.configured_text_model_id();
        let vis_model = self.configured_visual_model_id();
        if let Some(vt) = vec_text {
            db.slab_upsert_text(item_id, &vt.0, req.sensitivity != Sensitivity::Normal, &text_model);
        }
        if let Some(vv) = vec_visual {
            db.slab_upsert_visual(item_id, &vv.0, req.sensitivity != Sensitivity::Normal, &vis_model);
        }
        if !superseded_uids.is_empty() {
            db.invalidate_slabs();
        }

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
            metadata_json: req.metadata_json.clone().unwrap_or_else(|| "{}".to_string()),
        };
        if self.config.read().storage.live_jsonl_mirror {
            let jpath = self.jsonl_path(target)?;
            if superseded_uids.is_empty() {
                let _ = append_line_fast(&jpath, &rec);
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
                let text_model = self.configured_text_model_id();
                write_vec_text_tx(&tx, id, &vt.0, &text_model)?;
            }

            if let Some(vv) = vec_visual {
                let vis_model = self.configured_visual_model_id();
                write_vec_visual_tx(&tx, id, &vv.0, &vis_model)?;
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
            partial_count: 0,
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
            metadata_json: req.metadata_json.clone().unwrap_or_else(|| "{}".to_string()),
        };
        if !quarantined {
            let text_model = self.configured_text_model_id();
            if let Some(vt) = vec_text {
                db.slab_upsert_text(item_id, &vt.0, false, &text_model);
            }
        }
        self.mirror_jsonl_if_enabled(target, &rec);

        Ok((target, item_id, true, region))
    }

    pub fn record_lesson(
        &self,
        req: &RecordLessonRequest,
        vec_text: Option<&QuantizedVec384>,
    ) -> Result<(StoreTarget, i64, String, LessonStage)> {
        let (target, id, uid, stage, _) = self.record_lesson_with_status(req, vec_text)?;
        Ok((target, id, uid, stage))
    }

    pub(super) fn record_lesson_with_status(
        &self,
        req: &RecordLessonRequest,
        vec_text: Option<&QuantizedVec384>,
    ) -> Result<(StoreTarget, i64, String, LessonStage, bool)> {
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
        let check = req
            .verification_check
            .as_deref()
            .map(scrub_secrets)
            .and_then(|s| normalize_verification_check(&s));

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

        // Write-time deduplication: reuse existing active playbook/lesson matching content_hash or title.
        let existing_lesson: Option<(i64, String, LessonStage)> = db.write(|conn| {
            let tx = conn.transaction()?;
            let found: Option<(i64, String, String)> = tx
                .query_row(
                    "SELECT i.id, i.uid, COALESCE(l.stage, 'candidate')
                     FROM items i
                     LEFT JOIN lessons l ON l.item_id = i.id
                     WHERE i.kind IN ('playbook', 'lesson')
                       AND i.deleted_at IS NULL
                       AND i.quarantined = 0
                       AND i.valid_until IS NULL
                       AND i.freshness != 'superseded'
                       AND i.tier != 'archived'
                       AND (i.content_hash = ?1 OR LOWER(TRIM(i.title)) = LOWER(TRIM(?2)))
                     ORDER BY i.pinned DESC, i.trust_score DESC, i.id ASC
                     LIMIT 1",
                    params![content_hash, title],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            if let Some((eid, euid, stage_s)) = found {
                tx.execute(
                    "UPDATE items SET updated_at = ?1, last_accessed = ?1 WHERE id = ?2",
                    params![now, eid],
                )?;
                if let Some(vt) = vec_text {
                    let has_vec: bool = tx
                        .query_row(
                            "SELECT 1 FROM vec_text WHERE item_id = ?1",
                            params![eid],
                            |_| Ok(true),
                        )
                        .optional()?
                        .unwrap_or(false);
                    if !has_vec {
                        let text_model = self.configured_text_model_id();
                        write_vec_text_tx(&tx, eid, &vt.0, &text_model)?;
                    }
                }
                tx.commit()?;
                let st = LessonStage::from_str(&stage_s).unwrap_or(LessonStage::Candidate);
                Ok(Some((eid, euid, st)))
            } else {
                Ok(None)
            }
        })?;
        if let Some((eid, euid, estage)) = existing_lesson {
            return Ok((target, eid, euid, estage, false));
        }
        let initial_trust = update_trust(0.65, req.initial_outcome);
        let succ = if req.initial_outcome == Outcome::Success { 1 } else { 0 };
        let fail = if req.initial_outcome == Outcome::Failure { 1 } else { 0 };
        let part = if req.initial_outcome == Outcome::Partial { 1 } else { 0 };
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
                    success_count, failure_count, partial_count, distinct_sessions, distinct_projects, last_verified_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, 1, ?11)",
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
                    part,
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
                let text_model = self.configured_text_model_id();
                write_vec_text_tx(&tx, id, &vt.0, &text_model)?;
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
                partial_count: part,
                distinct_sessions: 1,
                distinct_projects: 1,
            }),
            anchors: vec![],
            metadata_json: "{}".to_string(),
        };
        if !quarantined {
            let text_model = self.configured_text_model_id();
            if let Some(vt) = vec_text {
                db.slab_upsert_text(item_id, &vt.0, false, &text_model);
            }
        }
        self.mirror_jsonl_if_enabled(target, &rec);

        Ok((target, item_id, uid, stage, true))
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

    /// Save a replacement memory via `RememberRequest` and supersede `old_item_id`
    /// when it is distinct (never self-superseding on exact content hash match).
    /// Returns `(new_id, uid, region, did_supersede)`.
    pub fn supersede_item_with_request(
        &self,
        target: StoreTarget,
        old_item_id: i64,
        req: &RememberRequest,
        vec_text: Option<&QuantizedVec384>,
    ) -> Result<(i64, String, BrainRegion, bool)> {
        let (_, new_id, uid, region) = self.remember(req, vec_text, None)?;
        if new_id == old_item_id {
            return Ok((new_id, uid, region, false));
        }
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();
        db.write(|conn| {
            conn.execute(
                "UPDATE items
                 SET freshness = 'superseded',
                     superseded_by = ?1,
                     valid_until = ?2,
                     tier = 'archived',
                     updated_at = ?2
                 WHERE id = ?3 AND deleted_at IS NULL",
                params![new_id, now, old_item_id],
            )?;
            Ok(())
        })?;
        db.slab_remove_text(old_item_id);
        db.invalidate_slabs();
        self.link_items(target, new_id, old_item_id, EdgeRel::Supersedes, 1.0, "ambient")?;
        Ok((new_id, uid, region, true))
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
        if quarantined {
            db.slab_remove_text(item_id);
            db.slab_remove_visual(item_id);
        } else {
            db.invalidate_slabs();
        }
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
        let is_priv = db
            .read(|conn| {
                Ok(conn.query_row(
                    "SELECT sensitivity FROM items WHERE id = ?1",
                    params![item_id],
                    |r| r.get::<_, String>(0),
                )?)
            })
            .map(|s| s != "normal")
            .unwrap_or(false);
        let vis_model = self.configured_visual_model_id();
        db.write(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO vec_visual(item_id, embedding, model_id, dims) VALUES (?1, ?2, ?3, ?4)",
                params![item_id, blob, vis_model, vec.0.len() as i64],
            )?;
            Ok(())
        })?;
        db.slab_upsert_visual(item_id, &vec.0, is_priv, &vis_model);
        Ok(())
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
}
