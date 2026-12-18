use super::*;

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
        let fallback_model = self.configured_text_model_id();
        let intern_bit = match store {
            StoreKind::Permanent => InternId::Permanent.bit(),
            _ => InternId::Associator.bit(),
        };

        tokio::task::spawn_blocking(move || {
            let meta_model: Option<String> = db
                .read(|c| {
                    c.query_row(
                        "SELECT value FROM meta WHERE key = 'embed_model_id'",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(Into::into)
                })
                .ok()
                .flatten()
                .filter(|s| !s.is_empty());
            let model_filter_owned = if let Some(m) = meta_model {
                Some(m)
            } else if q_vec.len() != 384 {
                Some(fallback_model)
            } else {
                None
            };
            let raw_hits = db.search_text_slab(
                &q_vec,
                limit,
                include_private,
                model_filter_owned.as_deref(),
            )?;
            Ok(raw_hits
                .into_iter()
                .map(|(item_id, score)| CandidateHit {
                    item_id,
                    store,
                    intern_mask: intern_bit,
                    hop_depth: 0,
                    score,
                })
                .collect())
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
        let fallback_vis_model = self.configured_visual_model_id();
        tokio::task::spawn_blocking(move || {
            let model_filter = if q_vec.len() != 512 {
                Some(fallback_vis_model.as_str())
            } else {
                None
            };
            let raw_hits = db.search_visual_slab(&q_vec, limit, include_private, model_filter)?;
            Ok(raw_hits
                .into_iter()
                .map(|(item_id, score)| CandidateHit {
                    item_id,
                    store,
                    intern_mask: InternId::Visual.bit(),
                    hop_depth: 0,
                    score,
                })
                .collect())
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
                         WHERE (e.src_id = ?1 OR e.dst_id = ?1) AND e.rel IN ('fixes','caused_by') AND e.valid_until IS NULL",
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

        let (
            uid,
            old_stage,
            new_stage,
            trust,
            succ,
            fail,
            part,
            dist_s,
            dist_p,
            quar,
            new_region,
            should_promote,
            resolved_disc,
            verification_passed,
            verification_detail,
        ) =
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

                let (old_stage_s, scope_s, verify_check): (String, String, Option<String>) = tx.query_row(
                    "SELECT stage, scope, verification_check FROM lessons WHERE item_id = ?1",
                    params![req.item_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                let old_stage = LessonStage::from_str(&old_stage_s).unwrap_or(LessonStage::Candidate);

                let mut effective_outcome = req.outcome;
                let mut effective_note = req.note.clone();
                let mut verification_passed: Option<bool> = None;
                let mut verification_detail: Option<String> = None;

                if let (Some(out_txt), Some(vc)) = (
                    req.verify_output.as_deref(),
                    verify_check.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                ) {
                    let (v_ok, v_detail) = evaluate_verification_check(vc, out_txt);
                    verification_passed = Some(v_ok);
                    verification_detail = Some(v_detail.clone());
                    if !v_ok && effective_outcome == Outcome::Success {
                        effective_outcome = Outcome::Failure;
                        let tag = format!("[auto-verify failed: {v_detail}]");
                        effective_note = Some(match effective_note {
                            Some(n) if !n.trim().is_empty() => format!("{n} {tag}"),
                            _ => tag,
                        });
                    }
                }

                tx.execute(
                    "INSERT INTO evidence_log(lesson_id, project_uid, session_id, outcome, note, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        req.item_id,
                        puid,
                        req.session_id,
                        effective_outcome.as_str(),
                        effective_note,
                        now
                    ],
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
                let part: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM evidence_log WHERE lesson_id = ?1 AND outcome = 'partial'",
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

                let new_trust = update_trust(old_trust, effective_outcome);
                let (new_stage, quar) = evaluate_mastery_stage_with_partials(
                    old_stage,
                    succ,
                    fail,
                    part,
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
                        partial_count = ?4,
                        distinct_sessions = ?5,
                        distinct_projects = ?6,
                        graduated_at = CASE WHEN ?1 = 'graduated' THEN COALESCE(graduated_at, ?7) ELSE graduated_at END,
                        last_verified_at = ?7,
                        last_decay_at = ?7
                     WHERE item_id = ?8",
                    params![
                        new_stage.as_str(),
                        succ,
                        fail,
                        part,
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
                    && scope_s == "universal"
                    && !quar;

                tx.commit()?;
                Ok((
                    uid,
                    old_stage,
                    new_stage,
                    new_trust,
                    succ,
                    fail,
                    part,
                    dist_s,
                    dist_p,
                    quar,
                    region,
                    promote,
                    resolved_disc,
                    verification_passed,
                    verification_detail,
                ))
            })?;

        if resolved_disc {
            self.close_discovery_share_poke(req.store, req.item_id, now);
        }

        if new_stage != LessonStage::Probationary {
            self.close_probationary_lesson_poke(req.store, req.item_id, now);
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
            partial_count: part,
            distinct_sessions: dist_s,
            distinct_projects: dist_p,
            graduated_to_permanent: should_promote,
            quarantined: quar,
            brain_region: new_region,
            verification_passed,
            verification_detail,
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

    async fn fetch_document_siblings(
        &self,
        store: StoreTarget,
        title_prefix: &str,
        limit: usize,
    ) -> Result<Vec<HydratedItem>> {
        let trimmed = title_prefix.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let db = self.target_db(store)?;
        let escaped = trimmed
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("{escaped} [%/%]");
        let ids: Vec<i64> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id FROM items
                 WHERE deleted_at IS NULL AND kind = 'document'
                   AND title LIKE ?1 ESCAPE '\\'
                 ORDER BY id ASC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, limit as i64], |r| r.get::<_, i64>(0))?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        tokio::task::spawn_blocking(move || hydrate_from_db(&db, store, &ids, false)).await?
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

pub(super) fn hydrate_from_db(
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
                    graduated_at, last_verified_at, COALESCE(partial_count, 0)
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
                        model_schema: None,
                        collision_edges: vec![],
                    })
                })
                .optional()?;

            if let Some(mut it) = item_opt {
                if !include_history && it.freshness == Freshness::Superseded {
                    continue;
                }
                if let Ok(meta_str) = conn.query_row(
                    "SELECT COALESCE(metadata_json, '{}') FROM items WHERE id = ?1",
                    params![id],
                    |r| r.get::<_, String>(0),
                ) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&meta_str) {
                        if let Some(ms_val) = val.get("model_schema") {
                            if let Ok(ms) = serde_json::from_value::<locira_core::types::ModelSchema>(ms_val.clone()) {
                                it.model_schema = Some(ms);
                            }
                        }
                    }
                }
                if let Ok(mut c_stmt) = conn.prepare_cached(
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
                ) {
                    let priv_flag: i64 = if it.sensitivity != Sensitivity::Normal { 1 } else { 0 };
                    if let Ok(rows) = c_stmt.query_map(params![id, priv_flag], |r| {
                        Ok(locira_core::types::CollisionEdgeView {
                            rel: r.get(0)?,
                            peer_title: locira_core::sleep_llm::strip_raw_internal_ids(&r.get::<_, String>(1)?),
                            reason: locira_core::sleep_llm::strip_raw_internal_ids(&r.get::<_, String>(2)?),
                        })
                    }) {
                        it.collision_edges = rows.flatten().collect();
                    }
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
                            partial_count: r.get(12)?,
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

pub(super) fn ensure_topic_tx(tx: &Connection, path: &str, agent_id: &str, now: i64) -> Result<i64> {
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

pub(super) fn sanitize_fts_query(raw: &str) -> String {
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

pub(super) fn make_summary_l0(title: &str, body: &str) -> String {
    let first_line = body.lines().next().unwrap_or("").trim();
    let combined = format!("{title}: {first_line}");
    combined.chars().take(100).collect()
}

pub(super) fn make_summary_l1(body: &str) -> String {
    body.chars().take(900).collect()
}

pub(super) fn lesson_stage_rank(stage: &str) -> u8 {
    match stage.trim().to_ascii_lowercase().as_str() {
        "graduated" => 3,
        "probationary" => 2,
        "candidate" => 1,
        _ => 0,
    }
}

/// Upgrade an already-imported record in-place if the incoming `.ctxpack` copy carries
/// stronger Mastery Gate evidence (e.g., graduated Basal Ganglia playbook promotion).
pub(super) fn maybe_upgrade_imported_lesson(
    existing: &mut JsonlRecord,
    incoming: &JsonlRecord,
    now_ts: i64,
) -> bool {
    let Some(in_l) = incoming.lesson.as_ref() else {
        return false;
    };
    let stronger = match existing.lesson.as_ref() {
        None => true,
        Some(ex_l) => {
            let in_rank = lesson_stage_rank(&in_l.stage);
            let ex_rank = lesson_stage_rank(&ex_l.stage);
            in_rank > ex_rank
                || (in_rank == ex_rank
                    && (in_l.success_count > ex_l.success_count
                        || in_l.distinct_sessions > ex_l.distinct_sessions
                        || in_l.distinct_projects > ex_l.distinct_projects))
        }
    };
    if !stronger {
        return false;
    }
    let merged = match existing.lesson.as_mut() {
        Some(ex_l) => {
            if lesson_stage_rank(&in_l.stage) >= lesson_stage_rank(&ex_l.stage) {
                ex_l.stage = in_l.stage.clone();
            }
            ex_l.success_count = ex_l.success_count.max(in_l.success_count);
            ex_l.failure_count = ex_l.failure_count.max(in_l.failure_count);
            ex_l.partial_count = ex_l.partial_count.max(in_l.partial_count);
            ex_l.distinct_sessions = ex_l.distinct_sessions.max(in_l.distinct_sessions);
            ex_l.distinct_projects = ex_l.distinct_projects.max(in_l.distinct_projects);
            if !in_l.procedure_text.trim().is_empty() {
                ex_l.procedure_text = in_l.procedure_text.clone();
            }
            if ex_l.anti_pattern.is_none() {
                ex_l.anti_pattern = in_l.anti_pattern.clone();
            }
            if ex_l.verification_check.is_none() {
                ex_l.verification_check = in_l.verification_check.clone();
            }
            true
        }
        None => {
            existing.lesson = Some(in_l.clone());
            true
        }
    };
    if merged {
        if incoming.brain_region == "basal_ganglia" || existing.brain_region == "hippocampus" {
            existing.brain_region = incoming.brain_region.clone();
        }
        existing.trust_score = existing.trust_score.max(incoming.trust_score);
        existing.updated_at = existing.updated_at.max(incoming.updated_at).max(now_ts) + 1;
    }
    merged
}
