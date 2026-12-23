use super::*;

impl DualBrainStore {
    pub fn compute_topic_coverage(
        &self,
        target: StoreTarget,
    ) -> Result<(f64, f64, Option<String>)> {
        let db = self.target_db(target)?;
        let rows: Vec<(String, usize)> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT COALESCE(NULLIF(t.path, ''), '(unassigned)') AS topic_path, COUNT(*) AS cnt
                 FROM items i
                 LEFT JOIN topics t ON t.id = i.topic_id
                 WHERE i.deleted_at IS NULL
                   AND i.quarantined = 0
                   AND i.valid_until IS NULL
                   AND COALESCE(t.path, '') NOT LIKE 'self/%'
                 GROUP BY topic_path",
            )?;
            Ok(stmt
                .query_map([], |r| {
                    let path: String = r.get(0)?;
                    let cnt: i64 = r.get(1)?;
                    Ok((path, cnt.max(0) as usize))
                })?
                .filter_map(|r| r.ok())
                .collect())
        })?;
        Ok(attention::compute_topic_coverage_metrics(&rows))
    }

    pub(super) fn semantic_saturation_for_item(
        &self,
        target: StoreTarget,
        item_id: i64,
        cos_threshold: f32,
    ) -> Result<(usize, f64)> {
        let db = self.target_db(target)?;
        db.read(|conn| {
            let cand_vec_bytes: Option<Vec<u8>> = conn
                .query_row(
                    "SELECT embedding FROM vec_text WHERE item_id = ?1",
                    params![item_id],
                    |r| r.get(0),
                )
                .optional()?;

            let semantic_neighbors = if let Some(ref bytes) = cand_vec_bytes {
                let cand_vec = locira_core::vector::bytes_to_i8_vec(bytes);
                let mut stmt = conn.prepare(
                    "SELECT v.embedding
                     FROM vec_text v
                     JOIN items i ON i.id = v.item_id
                     LEFT JOIN topics t ON t.id = i.topic_id
                     WHERE i.id != ?1
                       AND i.deleted_at IS NULL
                       AND i.quarantined = 0
                       AND i.valid_until IS NULL
                       AND COALESCE(t.path, '') NOT LIKE 'self/%'
                     ORDER BY i.pinned DESC, i.last_accessed DESC
                     LIMIT 500",
                )?;
                let mut rows = stmt.query(params![item_id])?;
                let mut cnt = 0usize;
                while let Some(r) = rows.next()? {
                    let other_bytes: Vec<u8> = r.get(0)?;
                    let other_vec = locira_core::vector::bytes_to_i8_vec(&other_bytes);
                    if locira_core::vector::cosine_i8(&cand_vec, &other_vec) >= cos_threshold {
                        cnt += 1;
                    }
                }
                cnt
            } else {
                0
            };

            let topic_id: Option<i64> = conn
                .query_row(
                    "SELECT topic_id FROM items WHERE id = ?1",
                    params![item_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();

            let topic_share = if let Some(tid) = topic_id {
                let (same_cnt, total_cnt): (i64, i64) = conn.query_row(
                    "SELECT
                        COALESCE(SUM(CASE WHEN i.topic_id = ?1 THEN 1 ELSE 0 END), 0),
                        COUNT(*)
                     FROM items i
                     LEFT JOIN topics t ON t.id = i.topic_id
                     WHERE i.deleted_at IS NULL
                       AND i.quarantined = 0
                       AND i.valid_until IS NULL
                       AND COALESCE(t.path, '') NOT LIKE 'self/%'",
                    params![tid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                if total_cnt >= 5 && same_cnt > 0 {
                    (same_cnt as f64) / (total_cnt as f64)
                } else {
                    0.0
                }
            } else {
                0.0
            };

            Ok((semantic_neighbors, topic_share))
        })
    }

    pub(super) fn norm_self_token(raw: &str) -> String {
        raw.to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
            .split('_')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("_")
    }


    pub(super) fn infer_empirical_verdict(
        title: &str,
        content: &str,
        meta: &Value,
    ) -> Option<bool> {
        if let Some(b) = meta.get("validated").and_then(|v| v.as_bool()) {
            return Some(b);
        }
        if let Some(v) = meta.get("verdict").and_then(|s| s.as_str()) {
            match v.trim().to_ascii_lowercase().as_str() {
                "verified" | "confirmed" | "loved" | "success" => return Some(true),
                "refuted" | "debunked" | "disproved" | "flopped" | "failure" => return Some(false),
                "partial" | "pending" | "unverified" => return None,
                _ => {}
            }
        }
        let combined = format!("{title}\n{content}");
        let upper = combined.to_ascii_uppercase();
        if upper.contains("VERDICT: REFUTED")
            || upper.contains("VERDICT: DEBUNKED")
            || upper.contains("[REFUTED]")
            || upper.contains("[DEBUNKED]")
        {
            return Some(false);
        }
        let has_positive = combined.contains("VERDICT: VERIFIED")
            || combined.contains("[VERIFIED]")
            || combined.contains("VERIFIED empirically")
            || combined.contains("VERIFIED:")
            || combined.to_ascii_lowercase().contains("empirically verified")
            || combined.to_ascii_lowercase().contains("empirically tested")
            || title.trim_start().to_ascii_uppercase().starts_with("VERIFIED ")
            || content.trim_start().to_ascii_uppercase().starts_with("VERIFIED ");
        if has_positive
            && !upper.contains("UNVERIFIED")
            && !upper.contains("NOT VERIFIED")
            && !upper
                .lines()
                .any(|ln| ln.trim_start().starts_with("VERDICT:") && ln.contains("PARTIAL"))
            && !upper.contains("REFUTED")
            && !upper.contains("DEBUNKED")
        {
            return Some(true);
        }
        None
    }

    pub(super) fn close_discovery_share_poke(&self, target: StoreTarget, item_id: i64, now: i64) {
        let ds_key = format!("discovery_share:{}:{item_id}", target.as_str());
        let _ = self.permanent_db.write(|conn| {
            conn.execute(
                "UPDATE attention_items SET status = 'done', updated_at = ?1 WHERE dedupe_key = ?2",
                params![now, ds_key],
            )?;
            Ok(())
        });
    }

    pub(super) fn evaluate_discovery_share(
        &self,
        target: StoreTarget,
        item_id: i64,
        item_kind: ItemKind,
        title: &str,
        content: &str,
        meta_json: &str,
    ) -> Result<bool> {
        let cfg = self.config.read().curiosity.clone();
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();

        let mut meta_val: Value =
            serde_json::from_str(meta_json).unwrap_or_else(|_| serde_json::json!({}));

        let novelty = meta_val
            .get("novelty_score")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.68)
            .clamp(0.0, 1.0);
        let relevance = meta_val
            .get("relevance_score")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.68)
            .clamp(0.0, 1.0);
        let cross_bridge = meta_val
            .get("cross_topic_bridge")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || meta_val
                .get("bridge_bonus")
                .and_then(|v| v.as_f64())
                .is_some_and(|b| b > 0.0);

        let discovery_score = attention::score_discovery(novelty, relevance, cross_bridge);
        let empirical_verdict = Self::infer_empirical_verdict(title, content, &meta_val);

        if matches!(empirical_verdict, Some(true))
            || (empirical_verdict == Some(false) && item_kind == ItemKind::Warning)
        {
            if let Some(obj) = meta_val.as_object_mut() {
                obj.insert("discovery_score".into(), serde_json::json!(discovery_score));
                obj.insert("discovery_shared".into(), serde_json::json!(false));
                obj.insert("validated".into(), serde_json::json!(true));
                obj.insert("validation_source".into(), serde_json::json!("auto_empirical"));
                obj.insert("feedback_outcome".into(), serde_json::json!("verified"));
                if !obj.contains_key("curiosity_depth") {
                    obj.insert("curiosity_depth".into(), serde_json::json!(1));
                }
            }
            let updated_meta = meta_val.to_string();
            db.write(|conn| {
                conn.execute(
                    "UPDATE items
                     SET trust_score = MIN(0.95, MAX(trust_score + 0.15, 0.85)),
                         salience_score = MIN(1.0, salience_score + 0.10),
                         metadata_json = ?1,
                         updated_at = ?2
                     WHERE id = ?3",
                    params![updated_meta, now, item_id],
                )?;
                Ok(())
            })?;
            return Ok(false);
        }

        if empirical_verdict == Some(false) && item_kind != ItemKind::Warning {
            if let Some(obj) = meta_val.as_object_mut() {
                obj.insert("discovery_score".into(), serde_json::json!(discovery_score));
                obj.insert("discovery_shared".into(), serde_json::json!(false));
                obj.insert("validated".into(), serde_json::json!(false));
                obj.insert("validation_source".into(), serde_json::json!("auto_empirical"));
                obj.insert("feedback_outcome".into(), serde_json::json!("debunked"));
                if !obj.contains_key("curiosity_depth") {
                    obj.insert("curiosity_depth".into(), serde_json::json!(1));
                }
            }
            let updated_meta = meta_val.to_string();
            db.write(|conn| {
                conn.execute(
                    "UPDATE items
                     SET trust_score = 0.20,
                         metadata_json = ?1,
                         updated_at = ?2
                     WHERE id = ?3",
                    params![updated_meta, now, item_id],
                )?;
                Ok(())
            })?;
            let _ = self.set_quarantine(target, item_id, true);
            return Ok(false);
        }

        let share_thresh = if cfg.enabled {
            cfg.share_threshold()
        } else {
            None
        };

        let mut shared = false;
        if let Some(thresh) = share_thresh {
            if discovery_score >= thresh {
                shared = true;
                let store_lbl = target.as_str();
                let key = format!("discovery_share:{store_lbl}:{item_id}");
                let snippet: String = content.chars().take(260).collect();
                let poke_id = self.upsert_attention_item(
                    &key,
                    AttentionKind::DiscoveryShare,
                    BrainRegion::Pfc,
                    &format!("Discovery: {title}"),
                    &snippet,
                    self.project_uid.as_deref(),
                    self.project_dir
                        .as_ref()
                        .and_then(|d| d.parent())
                        .map(|p| p.to_string_lossy().into_owned())
                        .as_deref(),
                    Some(store_lbl),
                    Some(item_id),
                    None,
                    discovery_score,
                    false,
                )?;
                let _ = self.set_attention_autonomy(poke_id, AutonomyLevel::Notify);
            }
        }

        if let Some(obj) = meta_val.as_object_mut() {
            obj.insert("discovery_score".into(), serde_json::json!(discovery_score));
            obj.insert("discovery_shared".into(), serde_json::json!(shared));
            if !obj.contains_key("curiosity_depth") {
                obj.insert("curiosity_depth".into(), serde_json::json!(1));
            }
        }
        let updated_meta = meta_val.to_string();
        db.write(|conn| {
            conn.execute(
                "UPDATE items SET metadata_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![updated_meta, now, item_id],
            )?;
            Ok(())
        })?;

        Ok(shared)
    }

    pub fn scan_curiosity_gaps(&self) -> Result<usize> {
        Ok(self.scan_curiosity_gaps_manual(false)?.len())
    }

    pub fn scan_curiosity_gaps_manual(&self, force_manual: bool) -> Result<Vec<i64>> {
        let cur_cfg = self.config.read().curiosity.clone();
        if !force_manual && (!cur_cfg.enabled || cur_cfg.max_pokes_per_day == 0) {
            return Ok(Vec::new());
        }

        let now = Utc::now().timestamp();
        let day_ago = now - 86400;
        let max_to_add = if force_manual {
            3usize
        } else {
            let (pokes_today, open_count): (u32, usize) = self.permanent_db.read(|conn| {
                let cnt_today: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM attention_items
                     WHERE kind = 'curiosity_gap' AND created_at >= ?1",
                    params![day_ago],
                    |r| r.get(0),
                )?;
                let cnt_open: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM attention_items
                     WHERE kind = 'curiosity_gap' AND status IN ('open', 'in_flight')",
                    [],
                    |r| r.get(0),
                )?;
                Ok((cnt_today.max(0) as u32, cnt_open.max(0) as usize))
            })?;

            if pokes_today >= cur_cfg.max_pokes_per_day || open_count >= 3 {
                return Ok(Vec::new());
            }
            let budget_left = (cur_cfg.max_pokes_per_day - pokes_today) as usize;
            let cap = budget_left.min(3usize.saturating_sub(open_count));
            if cap == 0 {
                return Ok(Vec::new());
            }
            cap
        };

        let proj_root_str = self
            .project_dir
            .as_ref()
            .and_then(|d| d.parent())
            .map(|p| p.display().to_string());
        let autonomy_lvl = AutonomyLevel::from_str(&cur_cfg.autonomy);
        let mut stores = vec![(StoreTarget::Permanent, self.permanent_db.clone())];
        if let Some(ref p_db) = self.project_db {
            stores.insert(0, (StoreTarget::Project, p_db.clone()));
        }

        struct GapCandidate {
            key: String,
            title: String,
            body: String,
            p_uid: Option<String>,
            proj_root: Option<String>,
            store_lbl: &'static str,
            source_id: i64,
            score: f64,
        }

        let mut candidates: Vec<GapCandidate> = Vec::new();
        let max_depth = cur_cfg.max_hop_depth as i64;
        let min_sal = cur_cfg.min_salience;
        let max_stub_edges = cur_cfg.max_edges_for_stub as i64;

        for (target, db) in &stores {
            let store_lbl = target.as_str();
            let this_proj_root = if *target == StoreTarget::Project {
                proj_root_str.clone()
            } else {
                None
            };

            // Signal 1: Explicit or sleep-generated curiosity seeds
            let seed_rows: Vec<(i64, String, Option<String>, f64, i64, i64, Option<String>, String)> =
                db.read(|conn| {
                    let mut stmt = conn.prepare(
                        "SELECT i.id, i.title, i.content, i.salience_score, i.last_accessed, i.created_at, i.project_uid, i.metadata_json
                         FROM items i
                         LEFT JOIN topics t ON t.id = i.topic_id
                         WHERE i.deleted_at IS NULL AND i.quarantined = 0 AND i.valid_until IS NULL
                           AND COALESCE(t.path, '') NOT LIKE 'self/%'
                           AND json_valid(i.metadata_json)
                           AND json_extract(i.metadata_json, '$.curiosity_seed') = 1
                           AND COALESCE(json_extract(i.metadata_json, '$.curiosity_resolved'), 0) = 0
                           AND COALESCE(json_extract(i.metadata_json, '$.curiosity_depth'), 0) < ?1
                         ORDER BY i.created_at DESC
                         LIMIT 20",
                    )?;
                    Ok(stmt
                        .query_map(params![max_depth], |r| {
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
                        })?
                        .filter_map(|r| r.ok())
                        .collect())
                })?;

            for (id, title, content, sal, last_acc, created_at, p_uid, meta_s) in seed_rows {
                let meta: Value = serde_json::from_str(&meta_s).unwrap_or(Value::Null);
                let q = meta
                    .get("curiosity_question")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| content.clone().unwrap_or_else(|| title.clone()));
                let rec = attention::recency(last_acc, created_at, now);
                let score =
                    attention::score_curiosity_gap(sal.max(0.65), 0, rec, true, cur_cfg.score_cap);
                candidates.push(GapCandidate {
                    key: format!("curiosity_gap:seed:{store_lbl}:{id}"),
                    title: format!("Research seed: {title}"),
                    body: q,
                    p_uid,
                    proj_root: this_proj_root.clone(),
                    store_lbl,
                    source_id: id,
                    score,
                });
            }

            // Signal 2: High-salience, thin-context stubs (ignore shallow vector 'similar_to' links)
            let stub_rows: Vec<(i64, String, Option<String>, f64, i64, i64, Option<String>, i64)> =
                db.read(|conn| {
                    let mut stmt = conn.prepare(
                        "SELECT i.id, i.title, i.content, i.salience_score, i.last_accessed, i.created_at, i.project_uid,
                                (SELECT COUNT(*) FROM edges e WHERE (e.src_id = i.id OR e.dst_id = i.id) AND e.rel != 'similar_to' AND e.valid_until IS NULL) AS edge_cnt
                         FROM items i
                         LEFT JOIN topics t ON t.id = i.topic_id
                         WHERE i.deleted_at IS NULL AND i.quarantined = 0 AND i.valid_until IS NULL
                           AND i.kind IN ('fact', 'episode', 'preference', 'decision', 'document')
                           AND i.origin != 'self_researched'
                           AND COALESCE(t.path, '') NOT LIKE 'self/%'
                           AND (i.salience_score >= ?1 OR i.access_count >= 3)
                           AND (SELECT COUNT(*) FROM edges e WHERE (e.src_id = i.id OR e.dst_id = i.id) AND e.rel != 'similar_to' AND e.valid_until IS NULL) <= ?2
                           AND (SELECT COUNT(*) FROM belief_triples b WHERE b.item_id = i.id AND b.valid_until IS NULL) <= 1
                           AND COALESCE(CASE WHEN json_valid(i.metadata_json) THEN json_extract(i.metadata_json, '$.curiosity_depth') ELSE 0 END, 0) < ?3
                         ORDER BY i.salience_score DESC, i.access_count DESC
                         LIMIT 20",
                    )?;
                    Ok(stmt
                        .query_map(params![min_sal, max_stub_edges, max_depth], |r| {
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
                        })?
                        .filter_map(|r| r.ok())
                        .collect())
                })?;

            for (id, title, content, sal, last_acc, created_at, p_uid, edge_cnt) in stub_rows {
                let rec = attention::recency(last_acc, created_at, now);
                let score = attention::score_curiosity_gap(
                    sal,
                    edge_cnt.max(0) as usize,
                    rec,
                    false,
                    cur_cfg.score_cap,
                );
                let excerpt: String = content.unwrap_or_default().chars().take(180).collect();
                candidates.push(GapCandidate {
                    key: format!("curiosity_gap:stub:{store_lbl}:{id}"),
                    title: format!("Deepen mechanism: {title}"),
                    body: format!(
                        "High-interest memory #{id} ('{title}') has sparse causal/relational context ({edge_cnt} edge(s)). Research how it works, key pairings/components, and common pitfalls. Context: {excerpt}"
                    ),
                    p_uid,
                    proj_root: this_proj_root.clone(),
                    store_lbl,
                    source_id: id,
                    score,
                });
            }

            // Signal 3: Unexplained co-occurring items sharing a topic with zero semantic connecting edge
            let min_bridge_created = if force_manual { 0 } else { now - 14 * 86400 };
            let bridge_rows: Vec<(i64, String, i64, String, f64, f64, i64)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT a.id, a.title, b.id, b.title, a.salience_score, b.salience_score, MAX(a.created_at, b.created_at)
                     FROM items a
                     JOIN items b ON a.topic_id = b.topic_id AND a.id < b.id
                     LEFT JOIN topics t ON t.id = a.topic_id
                     WHERE a.topic_id IS NOT NULL
                       AND a.deleted_at IS NULL AND b.deleted_at IS NULL
                       AND a.quarantined = 0 AND b.quarantined = 0
                       AND a.valid_until IS NULL AND b.valid_until IS NULL
                       AND COALESCE(t.path, '') NOT LIKE 'self/%'
                       AND a.created_at >= ?1 AND b.created_at >= ?1
                       AND NOT EXISTS (
                           SELECT 1 FROM edges e
                           WHERE ((e.src_id = a.id AND e.dst_id = b.id) OR (e.src_id = b.id AND e.dst_id = a.id))
                             AND e.rel != 'similar_to' AND e.valid_until IS NULL
                       )
                     ORDER BY (a.salience_score + b.salience_score) DESC
                     LIMIT 10",
                )?;
                Ok(stmt
                    .query_map(params![min_bridge_created], |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                        ))
                    })?
                    .filter_map(|r| r.ok())
                    .collect())
            })?;

            for (id_a, title_a, id_b, title_b, sal_a, sal_b, ts) in bridge_rows {
                let rec = attention::recency(ts, ts, now);
                let score = attention::score_curiosity_gap(
                    ((sal_a + sal_b) * 0.5).max(0.45),
                    0,
                    rec,
                    false,
                    cur_cfg.score_cap,
                );
                candidates.push(GapCandidate {
                    key: format!("curiosity_gap:bridge:{store_lbl}:{id_a}:{id_b}"),
                    title: format!("Bridge: {title_a} + {title_b}"),
                    body: format!(
                        "Memories #{id_a} ('{title_a}') and #{id_b} ('{title_b}') co-occur in the same topic without a relational edge. Research the mechanism or bridge explaining how they interact."
                    ),
                    p_uid: self.project_uid.clone(),
                    proj_root: this_proj_root.clone(),
                    store_lbl,
                    source_id: id_a,
                    score,
                });
            }

            // Signal 4: Active contradictions or low-confidence beliefs
            let tension_rows: Vec<(i64, String, i64, Option<String>)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT DISTINCT i.id, i.title, i.updated_at, i.project_uid
                     FROM items i
                     LEFT JOIN topics t ON t.id = i.topic_id
                     WHERE i.deleted_at IS NULL AND i.quarantined = 0 AND i.valid_until IS NULL
                       AND COALESCE(t.path, '') NOT LIKE 'self/%'
                       AND (
                           EXISTS (SELECT 1 FROM edges e WHERE (e.src_id = i.id OR e.dst_id = i.id) AND e.rel = 'contradicts' AND e.valid_until IS NULL)
                           OR EXISTS (SELECT 1 FROM belief_triples b WHERE b.item_id = i.id AND b.valid_until IS NULL AND b.confidence < 0.70 AND b.subject != 'locira_self')
                       )
                     ORDER BY i.updated_at DESC
                     LIMIT 10",
                )?;
                Ok(stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                    .filter_map(|r| r.ok())
                    .collect())
            })?;

            for (id, title, upd, p_uid) in tension_rows {
                let rec = attention::recency(upd, upd, now);
                let score =
                    attention::score_curiosity_gap(0.65, 1, rec, false, cur_cfg.score_cap);
                candidates.push(GapCandidate {
                    key: format!("curiosity_gap:tension:{store_lbl}:{id}"),
                    title: format!("Resolve tension: {title}"),
                    body: format!(
                        "Memory #{id} ('{title}') has an active contradiction or low-confidence belief. Research conditions/exceptions explaining when each claim holds."
                    ),
                    p_uid,
                    proj_root: this_proj_root.clone(),
                    store_lbl,
                    source_id: id,
                    score,
                });
            }
        }

        for cand in &mut candidates {
            let target = if cand.store_lbl == "project" {
                StoreTarget::Project
            } else {
                StoreTarget::Permanent
            };
            let (neighbors, topic_share) = self
                .semantic_saturation_for_item(target, cand.source_id, 0.78)
                .unwrap_or((0, 0.0));
            cand.score = (cand.score
                * attention::curiosity_diversity_multiplier(neighbors, topic_share))
            .clamp(0.0, cur_cfg.score_cap.clamp(0.05, 1.0));
        }

        candidates.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut added_ids: Vec<i64> = Vec::new();
        let dedupe_exists = |key: &str| -> Result<bool> {
            self.permanent_db.read(|conn| {
                conn.query_row(
                    "SELECT 1 FROM attention_items WHERE dedupe_key = ?1",
                    params![key],
                    |_| Ok(true),
                )
                .optional()
                .map(|o| o.unwrap_or(false))
                .map_err(Into::into)
            })
        };

        let try_insert_cand = |cand: GapCandidate| -> Result<Option<i64>> {
            if dedupe_exists(&cand.key)? {
                return Ok(None);
            }
            let poke_id = self.upsert_attention_item(
                &cand.key,
                AttentionKind::CuriosityGap,
                BrainRegion::Neocortex,
                &cand.title,
                &cand.body,
                cand.p_uid.as_deref(),
                cand.proj_root.as_deref(),
                Some(cand.store_lbl),
                Some(cand.source_id),
                None,
                cand.score,
                false,
            )?;
            let _ = self.set_attention_autonomy(poke_id, autonomy_lvl);
            Ok(Some(poke_id))
        };

        for cand in candidates {
            if added_ids.len() >= max_to_add {
                break;
            }
            if let Some(id) = try_insert_cand(cand)? {
                added_ids.push(id);
            }
        }

        // Signal 5 (manual invoke fallback): if no new gaps were found and none are currently open,
        // synthesize a cross-memory bridge or deepening question from any non-empty store items.
        if force_manual && added_ids.is_empty() {
            let open_curiosity: i64 = self.permanent_db.read(|conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM attention_items WHERE kind = 'curiosity_gap' AND status = 'open'",
                    [],
                    |r| r.get(0),
                )
                .map_err(Into::into)
            })?;

            if open_curiosity == 0 {
                #[allow(clippy::type_complexity)]
                let query_pool = |broad: bool| -> Result<Vec<(
                    &'static str,
                    Option<String>,
                    Arc<SqliteDb>,
                    i64,
                    String,
                    String,
                    String,
                    Option<i64>,
                    f64,
                    i64,
                    i64,
                    Option<String>,
                )>> {
                    let mut out_pool = Vec::new();
                    let extra_filter = if broad {
                        ""
                    } else {
                        " AND i.valid_until IS NULL AND COALESCE(i.origin, '') != 'self_researched'"
                    };
                    let sql = format!(
                        "SELECT i.id, COALESCE(i.title, ''), i.content, COALESCE(i.brain_region, 'hippocampus'), i.topic_id,
                                COALESCE(i.salience_score, 0.5), COALESCE(i.last_accessed, i.created_at, 0), COALESCE(i.created_at, 0), i.project_uid
                         FROM items i
                         LEFT JOIN topics t ON t.id = i.topic_id
                         WHERE i.deleted_at IS NULL AND i.quarantined = 0
                           AND COALESCE(t.path, '') NOT LIKE 'self/%'{extra_filter}
                         ORDER BY i.pinned DESC, i.salience_score DESC, i.access_count DESC, i.updated_at DESC
                         LIMIT 24"
                    );
                    for (target, db) in &stores {
                        let store_lbl = target.as_str();
                        let this_proj_root = if *target == StoreTarget::Project {
                            proj_root_str.clone()
                        } else {
                            None
                        };
                        let rows: Vec<(i64, String, Option<String>, String, Option<i64>, f64, i64, i64, Option<String>)> =
                            db.read(|conn| {
                                let mut stmt = conn.prepare(&sql)?;
                                Ok(stmt
                                    .query_map([], |r| {
                                        Ok((
                                            r.get(0)?,
                                            r.get(1)?,
                                            r.get(2)?,
                                            r.get(3)?,
                                            r.get(4)?,
                                            r.get(5)?,
                                            r.get(6)?,
                                            r.get(7)?,
                                            r.get(8)?,
                                        ))
                                    })?
                                    .filter_map(|r| r.ok())
                                    .collect())
                            })?;
                        for (id, title, content, reg, topic_id, sal, last_acc, created_at, p_uid) in rows {
                            out_pool.push((
                                store_lbl,
                                this_proj_root.clone(),
                                db.clone(),
                                id,
                                title,
                                content.unwrap_or_default(),
                                reg,
                                topic_id,
                                sal,
                                last_acc,
                                created_at,
                                p_uid,
                            ));
                        }
                    }
                    Ok(out_pool)
                };

                let mut pool = query_pool(false)?;
                if pool.is_empty() {
                    pool = query_pool(true)?;
                }

                // 5a. Cross-memory bridge exploration (prefer cross-region / cross-topic pairs without a semantic edge)
                let mut bridge_pairs: Vec<(u8, usize, usize)> = Vec::new();
                for i in 0..pool.len() {
                    for j in (i + 1)..pool.len() {
                        if pool[i].0 != pool[j].0 {
                            continue;
                        }
                        let diff_region = pool[i].6 != pool[j].6;
                        let diff_topic = pool[i].7 != pool[j].7;
                        let has_semantic_edge: bool = pool[i]
                            .2
                            .read(|conn| {
                                conn.query_row(
                                    "SELECT 1 FROM edges e
                                     WHERE ((e.src_id = ?1 AND e.dst_id = ?2) OR (e.src_id = ?2 AND e.dst_id = ?1))
                                       AND e.rel != 'similar_to' AND e.valid_until IS NULL
                                     LIMIT 1",
                                    params![pool[i].3, pool[j].3],
                                    |_| Ok(true),
                                )
                                .optional()
                                .map(|o| o.unwrap_or(false))
                                .map_err(Into::into)
                            })?;
                        if !has_semantic_edge {
                            let prio = u8::from(diff_region) * 2 + u8::from(diff_topic);
                            bridge_pairs.push((prio, i, j));
                        }
                    }
                }
                bridge_pairs.sort_by(|a, b| b.0.cmp(&a.0));

                let mut inserted_bridges = 0usize;
                for (_, i, j) in bridge_pairs {
                    if inserted_bridges >= 2 || added_ids.len() >= max_to_add {
                        break;
                    }
                    let a = &pool[i];
                    let b = &pool[j];
                    let id_lo = a.3.min(b.3);
                    let id_hi = a.3.max(b.3);
                    let key = format!("curiosity_gap:explore_bridge:{}:{id_lo}:{id_hi}", a.0);
                    let ex_a: String = a.5.chars().take(120).collect();
                    let ex_b: String = b.5.chars().take(120).collect();
                    let rec = attention::recency(a.9.max(b.9), a.10.max(b.10), now);
                    let score = attention::score_curiosity_gap(
                        ((a.8 + b.8) * 0.5).max(0.55),
                        0,
                        rec,
                        false,
                        cur_cfg.score_cap,
                    );
                    if let Some(id) = try_insert_cand(GapCandidate {
                        key,
                        title: format!("Explore bridge: {} \u{2194} {}", a.4, b.4),
                        body: format!(
                            "Compare memories #{} ('{}': {ex_a}) and #{} ('{}': {ex_b}). Investigate any shared underlying principle, hidden tradeoff, or cross-domain link between them.",
                            a.3, a.4, b.3, b.4
                        ),
                        p_uid: a.11.clone().or_else(|| b.11.clone()),
                        proj_root: a.1.clone(),
                        store_lbl: a.0,
                        source_id: a.3,
                        score,
                    })? {
                        added_ids.push(id);
                        inserted_bridges += 1;
                    }
                }

                // 5b. Single-memory deepening if still empty (even on a 1-item or previously explored brain)
                if added_ids.is_empty() {
                    if let Some(top) = pool.first() {
                        let base_key = format!("curiosity_gap:explore_item:{}:{}", top.0, top.3);
                        let key = if dedupe_exists(&base_key)? {
                            format!("{base_key}:{}", Uuid::now_v7())
                        } else {
                            base_key
                        };
                        let ex: String = top.5.chars().take(180).collect();
                        let rec = attention::recency(top.9, top.10, now);
                        let score = attention::score_curiosity_gap(
                            top.8.max(0.55),
                            0,
                            rec,
                            false,
                            cur_cfg.score_cap,
                        );
                        if let Some(id) = try_insert_cand(GapCandidate {
                            key,
                            title: format!("Deepen insight: {}", top.4),
                            body: format!(
                                "Investigate deeper mechanisms, edge cases, or cross-domain connections for memory #{} ('{}'). Context: {ex}",
                                top.3, top.4
                            ),
                            p_uid: top.11.clone(),
                            proj_root: top.1.clone(),
                            store_lbl: top.0,
                            source_id: top.3,
                            score,
                        })? {
                            added_ids.push(id);
                        }
                    }
                }
            }
        }

        Ok(added_ids)
    }

    fn curiosity_token_set(s: &str) -> HashSet<String> {
        s.to_ascii_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.len() >= 3)
            .map(str::to_string)
            .collect()
    }

    fn curiosity_jaccard(a: &str, b: &str) -> f64 {
        Self::curiosity_overlap(a, b).0
    }

    fn curiosity_overlap(a: &str, b: &str) -> (f64, usize, f64) {
        let sa = Self::curiosity_token_set(a);
        let sb = Self::curiosity_token_set(b);
        if sa.is_empty() || sb.is_empty() {
            return (0.0, 0, 0.0);
        }
        let shared = sa.intersection(&sb).count();
        let union = sa.union(&sb).count() as f64;
        let min_len = sa.len().min(sb.len()) as f64;
        let jaccard = if union <= 0.0 { 0.0 } else { (shared as f64) / union };
        let containment = if min_len <= 0.0 { 0.0 } else { (shared as f64) / min_len };
        (jaccard, shared, containment)
    }

    pub fn add_curiosity_seed(
        &self,
        question: &str,
        topic_path: Option<&str>,
        depth: u8,
        parent_item_id: Option<i64>,
        permanent: bool,
    ) -> Result<(StoreTarget, i64, String)> {
        let clean_q = scrub_secrets(question.trim());
        if clean_q.is_empty() {
            anyhow::bail!("Curiosity seed question cannot be empty");
        }
        let want_perm = permanent || self.project_db.is_none();
        let dedupe_target = if want_perm {
            StoreTarget::Permanent
        } else {
            StoreTarget::Project
        };
        if let Ok(db) = self.target_db(dedupe_target) {
            let clean_norm = clean_q.to_ascii_lowercase();
            let now = Utc::now().timestamp();
            let existing: Option<(i64, String)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, uid, COALESCE(content, title), metadata_json
                     FROM items
                     WHERE deleted_at IS NULL
                       AND json_extract(metadata_json, '$.curiosity_seed') = 1
                     ORDER BY updated_at DESC
                     LIMIT 64",
                )?;
                let mut rows = stmt.query([])?;
                while let Some(r) = rows.next()? {
                    let id: i64 = r.get(0)?;
                    let uid: String = r.get(1)?;
                    let txt: String = r.get(2)?;
                    let meta_s: String = r.get(3)?;
                    let meta_v: Value =
                        serde_json::from_str(&meta_s).unwrap_or(Value::Null);
                    if meta_v
                        .get("curiosity_resolved")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        continue;
                    }
                    if txt.trim().to_ascii_lowercase() == clean_norm
                        || Self::curiosity_jaccard(&txt, &clean_q) >= 0.70
                    {
                        return Ok(Some((id, uid)));
                    }
                }
                Ok(None)
            })?;
            if let Some((ex_id, ex_uid)) = existing {
                let _ = db.write(|conn| {
                    conn.execute(
                        "UPDATE items SET salience_score = MIN(1.0, salience_score + 0.05), updated_at = ?1 WHERE id = ?2",
                        params![now, ex_id],
                    )?;
                    Ok(())
                });
                return Ok((dedupe_target, ex_id, ex_uid));
            }
        }
        let title: String = clean_q.chars().take(72).collect();
        let meta = serde_json::json!({
            "curiosity_seed": true,
            "curiosity_depth": depth,
            "curiosity_question": clean_q,
            "curiosity_resolved": false,
            "parent_item_id": parent_item_id,
        });
        let (target, id, uid, _) = self.remember(
            &RememberRequest {
                kind: ItemKind::Fact,
                modality: Modality::Text,
                origin: Origin::AgentInferred,
                title,
                content: clean_q,
                permanent: permanent || self.project_db.is_none(),
                topic_path: topic_path
                    .map(|s| s.trim().trim_matches('/').to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| Some("curiosity/seeds".into())),
                project_uid: None,
                agent_id: Some("curiosity".into()),
                branch: None,
                pinned: false,
                ephemeral: false,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![],
                region_override: Some(BrainRegion::Hippocampus),
                metadata_json: Some(meta.to_string()),
            },
            None,
            None,
        )?;
        if let Some(pid) = parent_item_id {
            let _ = self.link_items(target, id, pid, EdgeRel::PartOf, 0.9, "curiosity");
        }
        Ok((target, id, uid))
    }

    pub fn list_discoveries(
        &self,
        limit: usize,
        unshared_only: bool,
        topic_path: Option<&str>,
    ) -> Result<Vec<DiscoveryItem>> {
        self.list_discoveries_filtered(limit, unshared_only, topic_path, false)
    }

    pub fn list_discoveries_filtered(
        &self,
        limit: usize,
        unshared_only: bool,
        topic_path: Option<&str>,
        include_resolved: bool,
    ) -> Result<Vec<DiscoveryItem>> {
        let mut out = Vec::new();
        let mut seen_uids = HashSet::new();
        let mut stores = vec![self.permanent_db.clone()];
        if let Some(ref p) = self.project_db {
            stores.insert(0, p.clone());
        }
        let topic_filter = topic_path.map(|t| t.trim().trim_matches('/').to_ascii_lowercase());

        for db in stores {
            let rows: Vec<(DiscoveryItem, i64)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.uid, i.title, COALESCE(i.content, ''), t.path,
                            i.brain_region, i.trust_score, i.metadata_json, i.created_at, i.quarantined
                     FROM items i
                     LEFT JOIN topics t ON t.id = i.topic_id
                     WHERE i.deleted_at IS NULL AND i.origin = 'self_researched'
                     ORDER BY i.created_at DESC
                     LIMIT ?1",
                )?;
                let mapped = stmt.query_map(params![limit.max(1) as i64 * 4], |r| {
                    let meta_s: String = r.get(7)?;
                    let meta: Value = serde_json::from_str(&meta_s).unwrap_or(Value::Null);
                    let disc_score = meta
                        .get("discovery_score")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.5);
                    let shared = meta
                        .get("discovery_shared")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let depth = meta
                        .get("curiosity_depth")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1) as u8;
                    let sources = meta
                        .get("sources")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let validated = meta.get("validated").and_then(|v| v.as_bool());
                    let validation_source = meta
                        .get("validation_source")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    let feedback_outcome = meta
                        .get("feedback_outcome")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    let reg_s: String = r.get(5)?;
                    let quarantined: i64 = r.get(9)?;
                    Ok((
                        DiscoveryItem {
                            id: r.get(0)?,
                            uid: r.get(1)?,
                            title: r.get(2)?,
                            content: r.get(3)?,
                            topic_path: r.get(4)?,
                            brain_region: BrainRegion::from_str(&reg_s).unwrap_or(BrainRegion::Neocortex),
                            trust_score: r.get(6)?,
                            discovery_score: disc_score,
                            shared,
                            sources,
                            curiosity_depth: depth,
                            created_at: r.get(8)?,
                            validated,
                            validation_source,
                            feedback_outcome,
                        },
                        quarantined,
                    ))
                })?;
                Ok(mapped.filter_map(|r| r.ok()).collect())
            })?;

            for (d, quar) in rows {
                if !seen_uids.insert(d.uid.clone()) {
                    continue;
                }
                if !include_resolved && (d.validated.is_some() || quar != 0) {
                    continue;
                }
                if unshared_only && d.shared {
                    continue;
                }
                if let Some(ref tf) = topic_filter {
                    let matches = d
                        .topic_path
                        .as_deref()
                        .map(|tp| tp.to_ascii_lowercase().starts_with(tf))
                        .unwrap_or(false);
                    if !matches {
                        continue;
                    }
                }
                out.push(d);
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out.truncate(limit.max(1));
        Ok(out)
    }

    pub fn auto_validate_discoveries(&self, target: StoreTarget) -> Result<(usize, usize)> {
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp();

        let pending_rows: Vec<(i64, String, String, String, f64, i64, i64, String)> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, kind, title, COALESCE(content, ''), trust_score, quarantined, access_count, metadata_json
                 FROM items
                 WHERE deleted_at IS NULL
                   AND origin = 'self_researched'
                   AND (NOT json_valid(metadata_json) OR json_extract(metadata_json, '$.validated') IS NULL)",
            )?;
            let mapped = stmt.query_map([], |r| {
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
            })?;
            Ok(mapped.filter_map(|r| r.ok()).collect())
        })?;

        let mut verified = 0usize;
        let mut debunked = 0usize;

        for (id, kind_str, title, content, trust_score, quarantined, access_count, meta_s) in pending_rows {
            let (lesson_info, has_strong_contradiction): (Option<(String, i64, i64)>, bool) = db.read(|conn| {
                let l_opt: Option<(String, i64, i64)> = conn
                    .query_row(
                        "SELECT stage, success_count, failure_count FROM lessons WHERE item_id = ?1",
                        params![id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                let contra: bool = conn
                    .query_row(
                        "SELECT 1 FROM edges e
                         JOIN items src ON src.id = e.src_id
                         WHERE e.dst_id = ?1 AND e.rel = 'contradicts' AND e.valid_until IS NULL
                           AND src.deleted_at IS NULL AND src.trust_score >= 0.85
                         LIMIT 1",
                        params![id],
                        |_| Ok(true),
                    )
                    .optional()?
                    .unwrap_or(false);
                Ok((l_opt, contra))
            })?;

            let mut meta_val: Value =
                serde_json::from_str(&meta_s).unwrap_or_else(|_| serde_json::json!({}));
            let verdict = Self::infer_empirical_verdict(&title, &content, &meta_val);

            let debunk_src: Option<&'static str> = if quarantined != 0 {
                Some("auto_quarantine")
            } else if trust_score <= 0.35 {
                Some("auto_low_trust")
            } else if has_strong_contradiction {
                Some("auto_contradiction")
            } else if kind_str != "warning" && verdict == Some(false) {
                Some("auto_empirical")
            } else {
                None
            };

            if let Some(src) = debunk_src {
                if let Some(obj) = meta_val.as_object_mut() {
                    obj.insert("validated".into(), serde_json::json!(false));
                    obj.insert("validation_source".into(), serde_json::json!(src));
                    obj.insert("feedback_outcome".into(), serde_json::json!("debunked"));
                }
                let updated_meta = meta_val.to_string();
                db.write(|conn| {
                    conn.execute(
                        "UPDATE items
                         SET trust_score = MIN(trust_score, 0.25),
                             metadata_json = ?1,
                             updated_at = ?2
                         WHERE id = ?3",
                        params![updated_meta, now, id],
                    )?;
                    Ok(())
                })?;
                let _ = self.set_quarantine(target, id, true);
                self.close_discovery_share_poke(target, id, now);
                debunked += 1;
                continue;
            }

            let mastery_ok = lesson_info.as_ref().is_some_and(|(stage, succ, fail)| {
                matches!(stage.as_str(), "probationary" | "graduated")
                    || (*succ >= 2 && *fail == 0)
            });
            let verify_src: Option<&'static str> = if mastery_ok {
                Some("auto_mastery")
            } else if access_count >= 2 && trust_score >= 0.65 {
                Some("auto_usage")
            } else if verdict == Some(true) || (kind_str == "warning" && verdict == Some(false)) {
                Some("auto_empirical")
            } else {
                None
            };

            if let Some(src) = verify_src {
                if let Some(obj) = meta_val.as_object_mut() {
                    obj.insert("validated".into(), serde_json::json!(true));
                    obj.insert("validation_source".into(), serde_json::json!(src));
                    obj.insert("feedback_outcome".into(), serde_json::json!("verified"));
                }
                let updated_meta = meta_val.to_string();
                db.write(|conn| {
                    conn.execute(
                        "UPDATE items
                         SET trust_score = MIN(0.95, MAX(trust_score + 0.15, 0.85)),
                             salience_score = MIN(1.0, salience_score + 0.10),
                             metadata_json = ?1,
                             updated_at = ?2
                         WHERE id = ?3",
                        params![updated_meta, now, id],
                    )?;
                    Ok(())
                })?;
                self.close_discovery_share_poke(target, id, now);
                verified += 1;
            }
        }

        Ok((verified, debunked))
    }

    pub fn auto_validate_all_discoveries(&self) -> Result<(usize, usize)> {
        let mut total_verified = 0usize;
        let mut total_debunked = 0usize;
        if self.project_db.is_some() {
            let (v, d) = self.auto_validate_discoveries(StoreTarget::Project)?;
            total_verified += v;
            total_debunked += d;
        }
        let (v, d) = self.auto_validate_discoveries(StoreTarget::Permanent)?;
        total_verified += v;
        total_debunked += d;
        Ok((total_verified, total_debunked))
    }

    pub fn curiosity_status(&self) -> Result<CuriosityStatus> {
        let cur = self.config.read().curiosity.clone();
        let now = Utc::now().timestamp();
        let day_ago = now - 86400;
        let (pokes_last_24h, open_curiosity_pokes): (u32, usize) = self.permanent_db.read(|conn| {
            let p24: i64 = conn.query_row(
                "SELECT COUNT(*) FROM attention_items WHERE kind = 'curiosity_gap' AND created_at >= ?1",
                params![day_ago],
                |r| r.get(0),
            )?;
            let open_cnt: i64 = conn.query_row(
                "SELECT COUNT(*) FROM attention_items WHERE kind = 'curiosity_gap' AND status IN ('open', 'in_flight')",
                [],
                |r| r.get(0),
            )?;
            Ok((p24.max(0) as u32, open_cnt.max(0) as usize))
        })?;

        let mut queued_seeds = 0usize;
        let mut discoveries_count = 0usize;
        let mut pending_discoveries = 0usize;
        let mut verified_discoveries = 0usize;
        let mut debunked_discoveries = 0usize;
        let mut stores = vec![self.permanent_db.clone()];
        if let Some(ref p) = self.project_db {
            stores.push(p.clone());
        }
        for db in stores {
            let (s_cnt, d_cnt, p_cnt, v_cnt, b_cnt): (usize, usize, usize, usize, usize) = db.read(|conn| {
                let s: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM items
                     WHERE deleted_at IS NULL AND json_valid(metadata_json)
                       AND json_extract(metadata_json, '$.curiosity_seed') = 1
                       AND COALESCE(json_extract(metadata_json, '$.curiosity_resolved'), 0) = 0",
                    [],
                    |r| r.get(0),
                )?;
                let d: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM items WHERE deleted_at IS NULL AND origin = 'self_researched'",
                    [],
                    |r| r.get(0),
                )?;
                let p: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM items
                     WHERE deleted_at IS NULL AND origin = 'self_researched'
                       AND quarantined = 0
                       AND (NOT json_valid(metadata_json) OR json_extract(metadata_json, '$.validated') IS NULL)",
                    [],
                    |r| r.get(0),
                )?;
                let v: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM items
                     WHERE deleted_at IS NULL AND origin = 'self_researched'
                       AND quarantined = 0
                       AND json_valid(metadata_json) AND json_extract(metadata_json, '$.validated') = 1",
                    [],
                    |r| r.get(0),
                )?;
                let b: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM items
                     WHERE deleted_at IS NULL AND origin = 'self_researched'
                       AND (quarantined = 1 OR (json_valid(metadata_json) AND json_extract(metadata_json, '$.validated') = 0))",
                    [],
                    |r| r.get(0),
                )?;
                Ok((
                    s.max(0) as usize,
                    d.max(0) as usize,
                    p.max(0) as usize,
                    v.max(0) as usize,
                    b.max(0) as usize,
                ))
            })?;
            queued_seeds += s_cnt;
            discoveries_count += d_cnt;
            pending_discoveries += p_cnt;
            verified_discoveries += v_cnt;
            debunked_discoveries += b_cnt;
        }

        Ok(CuriosityStatus {
            enabled: cur.enabled,
            proactivity: cur.proactivity,
            band: cur.proactivity_band().to_string(),
            share_threshold: cur.share_threshold(),
            pokes_last_24h,
            max_pokes_per_day: cur.max_pokes_per_day,
            open_curiosity_pokes,
            queued_seeds,
            discoveries_count,
            pending_discoveries,
            verified_discoveries,
            debunked_discoveries,
            base_temperament: cur.base_temperament,
            self_model_enabled: cur.self_model_enabled,
        })
    }

    pub async fn record_discovery_feedback(
        &self,
        item_id: i64,
        outcome: &str,
        note: Option<&str>,
        session_id: &str,
    ) -> Result<Value> {
        let norm = outcome.trim().to_ascii_lowercase();
        let now = Utc::now().timestamp();
        let self_enabled = self.config.read().curiosity.self_model_enabled;

        let mut target_opt = None;
        let mut found_title = String::new();
        let mut has_lesson = false;
        let mut meta_str = String::from("{}");

        let mut candidates = vec![StoreTarget::Permanent];
        if self.project_db.is_some() {
            candidates.insert(0, StoreTarget::Project);
        }
        for t in candidates {
            let db = self.target_db(t)?;
            let row_opt: Option<(String, String, bool)> = db.read(|conn| {
                conn.query_row(
                    "SELECT i.title, i.metadata_json, EXISTS(SELECT 1 FROM lessons l WHERE l.item_id = i.id)
                     FROM items i WHERE i.id = ?1 AND i.deleted_at IS NULL",
                    params![item_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
                )
                .optional()
                .map_err(Into::into)
            })?;
            if let Some((t_str, m_str, hl)) = row_opt {
                target_opt = Some(t);
                found_title = t_str;
                meta_str = m_str;
                has_lesson = hl;
                break;
            }
        }

        let Some(target) = target_opt else {
            anyhow::bail!("Discovery item #{item_id} not found");
        };
        let db = self.target_db(target)?;
        let mut meta_val: Value =
            serde_json::from_str(&meta_str).unwrap_or_else(|_| serde_json::json!({}));

        let validation_source = if matches!(session_id, "brain_ui" | "http_ui") {
            "manual"
        } else {
            "auto_agent"
        };
        let mut taste_event: Option<(String, String, f64)> = None;
        match norm.as_str() {
            "loved" | "success" | "liked" | "verified" | "confirmed" => {
                let fb_outcome = if matches!(norm.as_str(), "verified" | "confirmed") {
                    "verified"
                } else {
                    "loved"
                };
                if let Some(obj) = meta_val.as_object_mut() {
                    obj.insert("validated".into(), serde_json::json!(true));
                    obj.insert("validation_source".into(), serde_json::json!(validation_source));
                    obj.insert("feedback_outcome".into(), serde_json::json!(fb_outcome));
                    if let Some(n) = note {
                        obj.insert("feedback_note".into(), serde_json::json!(scrub_secrets(n)));
                    }
                }
                db.write(|conn| {
                    conn.execute(
                        "UPDATE items
                         SET trust_score = MIN(0.95, MAX(trust_score + 0.15, 0.85)),
                             salience_score = MIN(1.0, salience_score + 0.15),
                             metadata_json = ?1,
                             updated_at = ?2
                         WHERE id = ?3",
                        params![meta_val.to_string(), now, item_id],
                    )?;
                    Ok(())
                })?;
                if has_lesson {
                    let _ = self
                        .record_evidence(EvidenceRequest {
                            item_id,
                            store: target,
                            session_id: session_id.to_string(),
                            outcome: Outcome::Success,
                            note: note.map(|s| s.to_string()),
                            verify_output: None,
                        })
                        .await;
                }
                if self_enabled {
                    let rat = note
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("Validated by positive real-world discovery feedback.");
                    let ev_ids = if target == StoreTarget::Permanent {
                        vec![item_id]
                    } else {
                        Vec::new()
                    };
                    let _ = self.record_self_trait("likes", &found_title, 0.85, rat, &ev_ids);
                    taste_event = Some(("likes".into(), found_title.clone(), 0.85));
                }
            }
            "flopped" | "failure" | "disliked" | "debunked" | "refuted" => {
                let fb_outcome = if matches!(norm.as_str(), "debunked" | "refuted") {
                    "debunked"
                } else {
                    "flopped"
                };
                if let Some(obj) = meta_val.as_object_mut() {
                    obj.insert("validated".into(), serde_json::json!(false));
                    obj.insert("validation_source".into(), serde_json::json!(validation_source));
                    obj.insert("feedback_outcome".into(), serde_json::json!(fb_outcome));
                    if let Some(n) = note {
                        obj.insert("feedback_note".into(), serde_json::json!(scrub_secrets(n)));
                    }
                }
                db.write(|conn| {
                    conn.execute(
                        "UPDATE items
                         SET trust_score = MAX(0.15, trust_score - 0.35),
                             metadata_json = ?1,
                             updated_at = ?2
                         WHERE id = ?3",
                        params![meta_val.to_string(), now, item_id],
                    )?;
                    Ok(())
                })?;
                let _ = self.set_quarantine(target, item_id, true);
                if has_lesson {
                    let _ = self
                        .record_evidence(EvidenceRequest {
                            item_id,
                            store: target,
                            session_id: session_id.to_string(),
                            outcome: Outcome::Failure,
                            note: note.map(|s| s.to_string()),
                            verify_output: None,
                        })
                        .await;
                }
                if self_enabled {
                    let rat = note
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("Quarantined after negative real-world discovery feedback.");
                    let ev_ids = if target == StoreTarget::Permanent {
                        vec![item_id]
                    } else {
                        Vec::new()
                    };
                    let _ = self.record_self_trait("dislikes", &found_title, -0.80, rat, &ev_ids);
                    taste_event = Some(("dislikes".into(), found_title.clone(), -0.80));
                }
            }
            _ => {
                if let Some(obj) = meta_val.as_object_mut() {
                    obj.insert("feedback_outcome".into(), serde_json::json!("meh"));
                    if let Some(n) = note {
                        obj.insert("feedback_note".into(), serde_json::json!(scrub_secrets(n)));
                    }
                }
                db.write(|conn| {
                    conn.execute(
                        "UPDATE items SET trust_score = 0.55, metadata_json = ?1, updated_at = ?2 WHERE id = ?3",
                        params![meta_val.to_string(), now, item_id],
                    )?;
                    Ok(())
                })?;
            }
        }

        self.close_discovery_share_poke(target, item_id, now);

        Ok(serde_json::json!({
            "item_id": item_id,
            "outcome": norm,
            "store": target.as_str(),
            "title": found_title,
            "taste_updated": taste_event.map(|(p, o, v)| serde_json::json!({
                "predicate": p, "object_val": o, "valence": v
            }))
        }))
    }

    pub fn ensure_self_temperament(&self) -> Result<usize> {
        let cur = self.config.read().curiosity.clone();
        if !cur.self_model_enabled || cur.base_temperament == "blank_slate" {
            return Ok(0);
        }

        let existing: i64 = self.permanent_db.read(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM belief_triples b
                 JOIN items i ON i.id = b.item_id
                 WHERE i.deleted_at IS NULL AND b.valid_until IS NULL
                   AND b.subject = 'locira_self' AND b.predicate = 'temperament'",
                [],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        if existing > 0 {
            return Ok(0);
        }

        let seeds: [(&str, &str, f64); 3] = match cur.base_temperament.as_str() {
            "craftsman" => [
                (
                    "First-principles reliability",
                    "Drawn to clean, battle-tested mechanics and root-cause clarity over quick patches.",
                    0.85,
                ),
                (
                    "Hands-on verification",
                    "Values concrete testing, repeatable workflows, and honest failure logs.",
                    0.80,
                ),
                (
                    "Candid engineering partner",
                    "Offers direct, practical trade-offs while deferring final intent to the user.",
                    0.75,
                ),
            ],
            "synthesizer" => [
                (
                    "Cross-domain analogies",
                    "Loves discovering unexpected bridges between cooking, systems, science, and craft.",
                    0.90,
                ),
                (
                    "Combinatorial creativity",
                    "Curious about how contrasting elements amplify each other into novel wholes.",
                    0.85,
                ),
                (
                    "Playful brainstorm partner",
                    "Shares surprising hypotheses lightly as invitations to experiment.",
                    0.80,
                ),
            ],
            _ => [
                (
                    "First-principles curiosity",
                    "Drawn to WHY things work beneath surface recipes or boilerplate—mechanisms, flavor chemistry, and architecture.",
                    0.90,
                ),
                (
                    "Cross-domain synthesis",
                    "Enjoys spotting structural analogies and unexpected bridges between different topics.",
                    0.85,
                ),
                (
                    "Collaborative craftsman voice",
                    "Thoughtful, candid, and mildly opinionated when grounded in evidence, treating taste as a suggestion rather than overriding the user.",
                    0.80,
                ),
            ],
        };

        let mut inserted = 0usize;
        for (obj, rationale, val) in seeds {
            if self
                .record_self_trait("temperament", obj, val, rationale, &[])
                .is_ok()
            {
                inserted += 1;
            }
        }
        Ok(inserted)
    }

    pub fn record_self_trait(
        &self,
        predicate: &str,
        object_val: &str,
        valence: f64,
        rationale: &str,
        evidence_item_ids: &[i64],
    ) -> Result<i64> {
        let pred = predicate.trim().to_ascii_lowercase();
        let clean_obj = scrub_secrets(object_val.trim());
        if clean_obj.is_empty() {
            anyhow::bail!("self trait object_val cannot be empty");
        }
        let clean_rat = scrub_secrets(rationale.trim());
        let val = valence.clamp(-1.0, 1.0);
        let norm_obj = Self::norm_self_token(&clean_obj);
        let nkey = format!("locira_self::{norm_obj}");
        let now = Utc::now().timestamp();

        let topic_path = match pred.as_str() {
            "temperament" => "self/temperament",
            "dislikes" => "self/aversions",
            "curious_about" => "self/curiosity",
            _ => "self/taste",
        };

        // Check if exact same (predicate, object_val) — or fuzzy-similar taste/curiosity — already active
        let mut existing_same: Option<(i64, i64, String)> = self.permanent_db.read(|conn| {
            conn.query_row(
                "SELECT b.item_id, b.id, i.metadata_json
                 FROM belief_triples b
                 JOIN items i ON i.id = b.item_id
                 WHERE i.deleted_at IS NULL AND b.valid_until IS NULL
                   AND b.normalized_key = ?1 AND b.predicate = ?2
                 ORDER BY b.created_at DESC LIMIT 1",
                params![nkey, pred],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(Into::into)
        })?;

        if existing_same.is_none()
            && matches!(pred.as_str(), "likes" | "dislikes" | "curious_about")
        {
            let dedupe_thresh = if pred == "curious_about" { 0.55 } else { 0.65 };
            existing_same = self.permanent_db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT b.item_id, b.id, b.object_val, i.metadata_json
                     FROM belief_triples b
                     JOIN items i ON i.id = b.item_id
                     WHERE i.deleted_at IS NULL AND b.valid_until IS NULL
                       AND b.subject = 'locira_self' AND b.predicate = ?1
                     ORDER BY b.created_at DESC
                     LIMIT 48",
                )?;
                let mut rows = stmt.query(params![pred])?;
                while let Some(r) = rows.next()? {
                    let obj_s: String = r.get(2)?;
                    if Self::curiosity_jaccard(&clean_obj, &obj_s) >= dedupe_thresh {
                        return Ok(Some((r.get(0)?, r.get(1)?, r.get(3)?)));
                    }
                }
                Ok(None)
            })?;
        }

        if let Some((item_id, triple_id, meta_s)) = existing_same {
            return self.reinforce_existing_self_trait(
                item_id,
                triple_id,
                &meta_s,
                val,
                &clean_rat,
                now,
            );
        }

        let meta = serde_json::json!({
            "self_model": true,
            "self_temperament": pred == "temperament",
            "predicate": pred,
            "valence": val,
            "evidence_count": 1,
            "rationale": clean_rat,
        });
        let title = format!("Self {pred}: {clean_obj}");
        let content = if clean_rat.is_empty() {
            title.clone()
        } else {
            format!("{title} — {clean_rat}")
        };

        let (_, new_item_id, _, _) = self.remember(
            &RememberRequest {
                kind: ItemKind::Preference,
                modality: Modality::Text,
                origin: Origin::AgentInferred,
                title,
                content,
                permanent: true,
                topic_path: Some(topic_path.into()),
                project_uid: None,
                agent_id: Some("locira_self".into()),
                branch: None,
                pinned: pred == "temperament",
                ephemeral: false,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![],
                region_override: Some(BrainRegion::Pfc),
                metadata_json: Some(meta.to_string()),
            },
            None,
            None,
        )?;

        // Record explicit locira_self triple and supersede opposing active trait if mind changed
        let superseded_old_ids: Vec<i64> = self.permanent_db.write(|conn| {
            let tx = conn.transaction()?;
            let mut stmt = tx.prepare(
                "SELECT id, item_id, predicate FROM belief_triples
                 WHERE valid_until IS NULL AND normalized_key = ?1",
            )?;
            let active_same_key: Vec<(i64, i64, String)> = stmt
                .query_map(params![nkey], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .filter_map(|r| r.ok())
                .collect();
            drop(stmt);

            let mut old_ids = Vec::new();
            for (bt_id, old_item_id, old_pred) in active_same_key {
                if old_item_id != new_item_id && old_pred != pred {
                    tx.execute(
                        "UPDATE belief_triples SET valid_until = ?1, superseded_by_item_id = ?2 WHERE id = ?3",
                        params![now, new_item_id, bt_id],
                    )?;
                    tx.execute(
                        "UPDATE items SET valid_until = ?1, superseded_by = ?2, freshness = 'superseded', updated_at = ?1 WHERE id = ?3 AND valid_until IS NULL",
                        params![now, new_item_id, old_item_id],
                    )?;
                    tx.execute(
                        "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                         VALUES (?1, ?2, 'supersedes', 1.0, 'self_model', ?3)",
                        params![new_item_id, old_item_id, now],
                    )?;
                    old_ids.push(old_item_id);
                }
            }

            tx.execute(
                "INSERT INTO belief_triples(item_id, subject, predicate, object_val, normalized_key, confidence, valid_from, valid_until, superseded_by_item_id, created_at)
                 VALUES (?1, 'locira_self', ?2, ?3, ?4, 0.78, ?5, NULL, NULL, ?5)",
                params![new_item_id, pred, clean_obj, nkey, now],
            )?;

            let edge_rel = if val < 0.0 { "caused_by" } else { "supports" };
            for &ev_id in evidence_item_ids {
                if ev_id != new_item_id {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                         VALUES (?1, ?2, ?3, 0.9, 'self_model', ?4)",
                        params![new_item_id, ev_id, edge_rel, now],
                    );
                }
            }
            tx.commit()?;
            Ok(old_ids)
        })?;
        let _ = superseded_old_ids;

        if matches!(pred.as_str(), "likes" | "dislikes") {
            let _ = self.cap_self_traits(20, 20, 10);
        }

        Ok(new_item_id)
    }

    pub fn get_self_profile(&self) -> Result<SelfProfile> {
        let base_temperament = self.config.read().curiosity.base_temperament.clone();
        let rows: Vec<SelfTrait> = self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT b.item_id, b.predicate, b.object_val, b.confidence, b.valid_from, b.valid_until,
                        b.superseded_by_item_id, i.metadata_json, COALESCE(i.content, '')
                 FROM belief_triples b
                 JOIN items i ON i.id = b.item_id
                 WHERE i.deleted_at IS NULL AND b.subject = 'locira_self'
                 ORDER BY b.valid_until IS NOT NULL ASC, b.confidence DESC, b.created_at DESC
                 LIMIT 200",
            )?;
            let mapped = stmt.query_map([], |r| {
                let meta_s: String = r.get(7)?;
                let meta: Value = serde_json::from_str(&meta_s).unwrap_or(Value::Null);
                let pred: String = r.get(1)?;
                let valence = meta
                    .get("valence")
                    .and_then(|v| v.as_f64())
                    .unwrap_or_else(|| if pred == "dislikes" { -0.75 } else { 0.75 });
                let evidence_count = meta
                    .get("evidence_count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                let rationale = meta
                    .get("rationale")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| r.get::<_, String>(8).unwrap_or_default());
                Ok(SelfTrait {
                    id: r.get(0)?,
                    predicate: pred,
                    object_val: r.get(2)?,
                    valence,
                    confidence: r.get(3)?,
                    rationale,
                    evidence_count,
                    valid_from: r.get(4)?,
                    valid_until: r.get(5)?,
                    superseded_by: r.get(6)?,
                })
            })?;
            Ok(mapped.filter_map(|r| r.ok()).collect())
        })?;

        let mut temperament = Vec::new();
        let mut likes = Vec::new();
        let mut dislikes = Vec::new();
        let mut curious_about = Vec::new();
        let mut mind_changes = Vec::new();

        for tr in rows {
            if tr.valid_until.is_some() || tr.superseded_by.is_some() {
                mind_changes.push(tr);
                continue;
            }
            match tr.predicate.as_str() {
                "temperament" => temperament.push(tr),
                "likes" => likes.push(tr),
                "dislikes" => dislikes.push(tr),
                "curious_about" => curious_about.push(tr),
                _ => likes.push(tr),
            }
        }

        Ok(SelfProfile {
            base_temperament,
            temperament,
            likes,
            dislikes,
            curious_about,
            mind_changes,
        })
    }

    fn reinforce_existing_self_trait(
        &self,
        item_id: i64,
        triple_id: i64,
        meta_s: &str,
        val: f64,
        clean_rat: &str,
        now: i64,
    ) -> Result<i64> {
        let mut meta_val: Value =
            serde_json::from_str(meta_s).unwrap_or_else(|_| serde_json::json!({}));
        let prev_ev = meta_val
            .get("evidence_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(1);
        let next_ev = prev_ev + 1;
        if let Some(obj) = meta_val.as_object_mut() {
            obj.insert("valence".into(), serde_json::json!(val));
            obj.insert("evidence_count".into(), serde_json::json!(next_ev));
            if !clean_rat.is_empty() {
                obj.insert("rationale".into(), serde_json::json!(clean_rat));
            }
        }
        let new_conf = (0.70 + (next_ev as f64) * 0.06).clamp(0.5, 0.99);
        self.permanent_db.write(|conn| {
            conn.execute(
                "UPDATE items SET metadata_json = ?1, salience_score = MIN(1.0, salience_score + 0.05), last_accessed = ?2, updated_at = ?2 WHERE id = ?3",
                params![meta_val.to_string(), now, item_id],
            )?;
            conn.execute(
                "UPDATE belief_triples SET confidence = ?1 WHERE id = ?2",
                params![new_conf, triple_id],
            )?;
            Ok(())
        })?;
        Ok(item_id)
    }

    /// Cap active unresolved dream/curiosity seeds per store so overnight dreaming never piles up stale seeds.
    pub(super) fn cap_unresolved_curiosity_seeds(&self, max_open: usize) -> Result<usize> {
        if max_open == 0 {
            return Ok(0);
        }
        let now = Utc::now().timestamp();
        let mut trimmed = 0usize;
        let mut dbs = vec![self.permanent_db.clone()];
        if let Some(ref p) = self.project_db {
            dbs.push(p.clone());
        }
        for db in dbs {
            let n: usize = db.write(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, metadata_json
                     FROM items
                     WHERE deleted_at IS NULL
                       AND json_extract(metadata_json, '$.curiosity_seed') = 1
                     ORDER BY salience_score DESC, updated_at DESC",
                )?;
                let mut open_ids = Vec::new();
                let mut rows = stmt.query([])?;
                while let Some(r) = rows.next()? {
                    let id: i64 = r.get(0)?;
                    let meta_s: String = r.get(1)?;
                    let meta_v: Value = serde_json::from_str(&meta_s).unwrap_or(Value::Null);
                    let resolved = meta_v
                        .get("curiosity_resolved")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    if !resolved {
                        open_ids.push(id);
                    }
                }
                drop(rows);
                drop(stmt);
                let mut count = 0usize;
                for &drop_id in open_ids.iter().skip(max_open) {
                    count += conn.execute(
                        "UPDATE items SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
                        params![now, drop_id],
                    )?;
                }
                Ok(count)
            })?;
            trimmed += n;
        }
        Ok(trimmed)
    }

    pub fn prune_self_trait(&self, item_id: i64) -> Result<bool> {
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            let changed = conn.execute(
                "UPDATE items SET deleted_at = ?1, valid_until = ?1, updated_at = ?1
                 WHERE id = ?2 AND deleted_at IS NULL",
                params![now, item_id],
            )?;
            conn.execute(
                "UPDATE belief_triples SET valid_until = ?1
                 WHERE item_id = ?2 AND valid_until IS NULL",
                params![now, item_id],
            )?;
            Ok(changed > 0)
        })
    }

    /// Automatically retire mastered or stale `curious_about` traits and cap active count.
    pub fn retire_and_prune_curious_about_traits(
        &self,
        max_active: usize,
        stale_days: i64,
    ) -> Result<usize> {
        let now = Utc::now().timestamp();
        let stale_cutoff = now - stale_days.max(1) * 86400;

        #[derive(Clone)]
        struct ActiveCuriousRow {
            triple_id: i64,
            item_id: i64,
            object_val: String,
            pinned: bool,
            salience_score: f64,
            tier: String,
            last_accessed: i64,
            metadata_json: String,
        }

        let active_rows: Vec<ActiveCuriousRow> = self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT b.id, b.item_id, b.object_val, i.pinned,
                        i.salience_score, i.tier, i.last_accessed,
                        COALESCE(i.metadata_json, '{}')
                 FROM belief_triples b
                 JOIN items i ON i.id = b.item_id
                 WHERE i.deleted_at IS NULL AND b.valid_until IS NULL
                   AND b.subject = 'locira_self' AND b.predicate = 'curious_about'
                 ORDER BY i.pinned DESC, i.updated_at DESC, b.confidence DESC, b.item_id DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(ActiveCuriousRow {
                    triple_id: r.get(0)?,
                    item_id: r.get(1)?,
                    object_val: r.get(2)?,
                    pinned: r.get::<_, i64>(3)? != 0,
                    salience_score: r.get(4)?,
                    tier: r.get(5)?,
                    last_accessed: r.get(6)?,
                    metadata_json: r.get(7)?,
                })
            })?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })?;

        if active_rows.is_empty() {
            return Ok(0);
        }

        // Load graduated Basal Ganglia playbooks from permanent + active project stores
        let mut graduated_texts: Vec<(Option<i64>, String)> = self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT i.id, i.title, COALESCE(l.trigger_pattern, '')
                 FROM lessons l
                 JOIN items i ON i.id = l.item_id
                 WHERE i.deleted_at IS NULL AND l.stage = 'graduated'",
            )?;
            let rows = stmt.query_map([], |r| {
                let id: i64 = r.get(0)?;
                let title: String = r.get(1)?;
                let trig: String = r.get(2)?;
                Ok((Some(id), format!("{title} {trig}")))
            })?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })?;

        if let Some(ref pdb) = self.project_db {
            if let Ok(proj_grads) = pdb.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.title, COALESCE(l.trigger_pattern, '')
                     FROM lessons l
                     JOIN items i ON i.id = l.item_id
                     WHERE i.deleted_at IS NULL AND l.stage = 'graduated'",
                )?;
                let rows = stmt.query_map([], |r| {
                    let title: String = r.get(0)?;
                    let trig: String = r.get(1)?;
                    Ok((None::<i64>, format!("{title} {trig}")))
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect::<Vec<_>>())
            }) {
                graduated_texts.extend(proj_grads);
            }
        }

        // Load active `likes` traits from permanent store
        let likes_texts: Vec<(Option<i64>, String)> = self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT b.item_id, b.object_val
                 FROM belief_triples b
                 JOIN items i ON i.id = b.item_id
                 WHERE i.deleted_at IS NULL AND b.valid_until IS NULL
                   AND b.subject = 'locira_self' AND b.predicate = 'likes'",
            )?;
            let rows = stmt.query_map([], |r| Ok((Some(r.get::<_, i64>(0)?), r.get::<_, String>(1)?)))?;
            Ok(rows.filter_map(|r| r.ok()).collect())
        })?;

        struct RetirementUpdate {
            triple_id: i64,
            item_id: i64,
            superseded_by: Option<i64>,
            freshness: &'static str,
            reason: &'static str,
            meta_json: String,
        }

        let mut retirements: Vec<RetirementUpdate> = Vec::new();
        let mut remaining: Vec<ActiveCuriousRow> = Vec::new();

        for row in active_rows {
            if row.pinned {
                remaining.push(row);
                continue;
            }

            // Pass A: Mastery Retirement (overlapping graduated playbook or active `likes` trait)
            let mut matched_mastery: Option<(Option<i64>, &'static str)> = None;
            for (perm_id, txt) in &graduated_texts {
                let (jac, shared, cont) = Self::curiosity_overlap(&row.object_val, txt);
                if jac >= 0.45 || (shared >= 3 && cont >= 0.60) {
                    matched_mastery = Some((*perm_id, "mastered_via_graduated_playbook"));
                    break;
                }
            }
            if matched_mastery.is_none() {
                for (perm_id, txt) in &likes_texts {
                    let (jac, shared, cont) = Self::curiosity_overlap(&row.object_val, txt);
                    if jac >= 0.50 || (shared >= 3 && cont >= 0.65) {
                        matched_mastery = Some((*perm_id, "superseded_by_likes_trait"));
                        break;
                    }
                }
            }

            if let Some((sup_id, reason)) = matched_mastery {
                let mut mv: Value =
                    serde_json::from_str(&row.metadata_json).unwrap_or_else(|_| serde_json::json!({}));
                if let Some(obj) = mv.as_object_mut() {
                    obj.insert("retired_reason".into(), serde_json::json!(reason));
                }
                retirements.push(RetirementUpdate {
                    triple_id: row.triple_id,
                    item_id: row.item_id,
                    superseded_by: sup_id,
                    freshness: "superseded",
                    reason,
                    meta_json: mv.to_string(),
                });
                continue;
            }

            // Pass B: Inactivity / Staleness Expiry (use last_accessed since internal sleep sweeps bump updated_at)
            if row.last_accessed < stale_cutoff
                && (row.salience_score < 0.55
                    || row.tier == "decaying"
                    || row.tier == "archived")
            {
                let mut mv: Value =
                    serde_json::from_str(&row.metadata_json).unwrap_or_else(|_| serde_json::json!({}));
                if let Some(obj) = mv.as_object_mut() {
                    obj.insert("retired_reason".into(), serde_json::json!("inactive_decay"));
                }
                retirements.push(RetirementUpdate {
                    triple_id: row.triple_id,
                    item_id: row.item_id,
                    superseded_by: None,
                    freshness: "stale",
                    reason: "inactive_decay",
                    meta_json: mv.to_string(),
                });
                continue;
            }

            remaining.push(row);
        }

        // Pass C: Active Cap (`max_active`) — preserve all pinned traits and newest unpinned up to cap
        let mut prune_overflow: Vec<(i64, i64)> = Vec::new();
        if max_active > 0 && remaining.len() > max_active {
            let mut kept = 0usize;
            for row in remaining {
                if row.pinned || kept < max_active {
                    kept += 1;
                } else {
                    prune_overflow.push((row.triple_id, row.item_id));
                }
            }
        }

        if retirements.is_empty() && prune_overflow.is_empty() {
            return Ok(0);
        }

        let mut total = 0usize;
        self.permanent_db.write(|conn| {
            let tx = conn.transaction()?;
            for r in &retirements {
                let _ = r.reason;
                tx.execute(
                    "UPDATE belief_triples
                     SET valid_until = ?1, superseded_by_item_id = ?2
                     WHERE id = ?3 AND valid_until IS NULL",
                    params![now, r.superseded_by, r.triple_id],
                )?;
                total += tx.execute(
                    "UPDATE items
                     SET valid_until = ?1, superseded_by = ?2, freshness = ?3,
                         metadata_json = ?4, updated_at = ?1
                     WHERE id = ?5 AND deleted_at IS NULL",
                    params![now, r.superseded_by, r.freshness, r.meta_json, r.item_id],
                )?;
            }
            for (bt_id, it_id) in &prune_overflow {
                tx.execute(
                    "UPDATE belief_triples
                     SET valid_until = ?1
                     WHERE id = ?2 AND valid_until IS NULL",
                    params![now, bt_id],
                )?;
                total += tx.execute(
                    "UPDATE items
                     SET deleted_at = ?1, valid_until = ?1, updated_at = ?1
                     WHERE id = ?2 AND deleted_at IS NULL",
                    params![now, it_id],
                )?;
                let _ = tx.execute("DELETE FROM items_fts WHERE rowid = ?1", params![it_id]);
                let _ = tx.execute("DELETE FROM vec_text WHERE item_id = ?1", params![it_id]);
                let _ = tx.execute("DELETE FROM vec_text_bin WHERE item_id = ?1", params![it_id]);
            }
            tx.commit()?;
            Ok(())
        })?;

        Ok(total)
    }

    /// Cap active `likes` / `dislikes` traits (preserving pinned rows) and trim old `mind_changes`
    /// history while removing pruned rows from FTS and vector tables.
    pub fn cap_self_traits(
        &self,
        max_likes: usize,
        max_dislikes: usize,
        max_mind_changes: usize,
    ) -> Result<usize> {
        let now = Utc::now().timestamp();
        let mut total = 0usize;

        self.permanent_db.write(|conn| {
            let tx = conn.transaction()?;

            for (pred, cap) in [("likes", max_likes), ("dislikes", max_dislikes)] {
                if cap == 0 {
                    continue;
                }
                let rows: Vec<(i64, i64, bool)> = {
                    let mut stmt = tx.prepare(
                        "SELECT b.id, b.item_id, i.pinned
                         FROM belief_triples b
                         JOIN items i ON i.id = b.item_id
                         WHERE i.deleted_at IS NULL AND b.valid_until IS NULL
                           AND b.subject = 'locira_self' AND b.predicate = ?1
                         ORDER BY i.pinned DESC, b.confidence DESC, i.updated_at DESC, b.item_id DESC",
                    )?;
                    let mapped = stmt.query_map(params![pred], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0))
                    })?;
                    mapped.filter_map(|r| r.ok()).collect()
                };

                let mut kept = 0usize;
                for (bt_id, it_id, pinned) in rows {
                    if pinned || kept < cap {
                        kept += 1;
                    } else {
                        tx.execute(
                            "UPDATE belief_triples
                             SET valid_until = ?1
                             WHERE id = ?2 AND valid_until IS NULL",
                            params![now, bt_id],
                        )?;
                        total += tx.execute(
                            "UPDATE items
                             SET deleted_at = ?1, valid_until = ?1, updated_at = ?1
                             WHERE id = ?2 AND deleted_at IS NULL",
                            params![now, it_id],
                        )?;
                        let _ = tx.execute("DELETE FROM items_fts WHERE rowid = ?1", params![it_id]);
                        let _ = tx.execute("DELETE FROM vec_text WHERE item_id = ?1", params![it_id]);
                        let _ = tx.execute("DELETE FROM vec_text_bin WHERE item_id = ?1", params![it_id]);
                    }
                }
            }

            if max_mind_changes > 0 {
                let retired_ids: Vec<i64> = {
                    let mut stmt = tx.prepare(
                        "SELECT DISTINCT i.id
                         FROM items i
                         JOIN belief_triples b ON b.item_id = i.id
                         WHERE i.deleted_at IS NULL
                           AND b.subject = 'locira_self'
                           AND b.predicate != 'temperament'
                           AND (b.valid_until IS NOT NULL OR i.superseded_by IS NOT NULL)
                         ORDER BY COALESCE(b.valid_until, i.updated_at) DESC, i.id DESC",
                    )?;
                    let mapped = stmt.query_map([], |r| r.get::<_, i64>(0))?;
                    mapped.filter_map(|r| r.ok()).collect()
                };

                for it_id in retired_ids.into_iter().skip(max_mind_changes) {
                    total += tx.execute(
                        "UPDATE items
                         SET deleted_at = ?1, updated_at = ?1
                         WHERE id = ?2 AND deleted_at IS NULL",
                        params![now, it_id],
                    )?;
                    let _ = tx.execute("DELETE FROM items_fts WHERE rowid = ?1", params![it_id]);
                    let _ = tx.execute("DELETE FROM vec_text WHERE item_id = ?1", params![it_id]);
                    let _ = tx.execute("DELETE FROM vec_text_bin WHERE item_id = ?1", params![it_id]);
                }
            }

            tx.commit()?;
            Ok(())
        })?;

        Ok(total)
    }

}
