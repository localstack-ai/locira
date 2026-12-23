use super::*;

impl DualBrainStore {
    fn kinds_merge_compatible(a: &str, b: &str) -> bool {
        let non_mergeable = |k: &str| {
            matches!(
                k,
                "document" | "episode" | "comet" | "image" | "video" | "audio" | "keyframe"
            )
        };
        if non_mergeable(a) || non_mergeable(b) {
            return false;
        }
        a == b || (matches!(a, "playbook" | "lesson") && matches!(b, "playbook" | "lesson"))
    }

    fn merge_duplicate_item_tx(
        tx: &rusqlite::Transaction<'_>,
        winner_id: i64,
        loser_id: i64,
        origin: &str,
        now: i64,
    ) -> Result<bool> {
        if winner_id == loser_id {
            return Ok(false);
        }
        let winner_ok: bool = tx
            .query_row(
                "SELECT 1 FROM items WHERE id = ?1 AND deleted_at IS NULL AND freshness != 'superseded'",
                params![winner_id],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        if !winner_ok {
            return Ok(false);
        }
        let loser_acc: Option<i64> = tx
            .query_row(
                "SELECT access_count FROM items
                 WHERE id = ?1 AND pinned = 0 AND deleted_at IS NULL AND freshness != 'superseded'",
                params![loser_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(loser_access) = loser_acc else {
            return Ok(false);
        };

        let changed = tx.execute(
            "UPDATE items
             SET freshness = 'superseded',
                 superseded_by = ?1,
                 valid_until = COALESCE(valid_until, ?2),
                 tier = 'archived',
                 decay_score = MAX(decay_score, 0.85),
                 updated_at = ?2
             WHERE id = ?3 AND pinned = 0 AND deleted_at IS NULL AND freshness != 'superseded'",
            params![winner_id, now, loser_id],
        )?;
        if changed == 0 {
            return Ok(false);
        }

        tx.execute(
            "UPDATE items
             SET access_count = access_count + ?1,
                 updated_at = ?2
             WHERE id = ?3",
            params![loser_access.max(0), now, winner_id],
        )?;

        tx.execute(
            "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
             VALUES (?1, ?2, 'supersedes', 1.0, ?3, ?4)",
            params![winner_id, loser_id, origin, now],
        )?;

        // Re-point valid non-similarity, non-supersedes edges touching loser onto winner.
        let outgoing: Vec<(i64, String, f64, String, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT dst_id, rel, weight, origin, created_at
                 FROM edges
                 WHERE src_id = ?1
                   AND valid_until IS NULL
                   AND rel NOT IN ('similar_to', 'supersedes')
                   AND dst_id != ?2",
            )?;
            let rows = stmt
                .query_map(params![loser_id, winner_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .filter_map(|r| r.ok())
                .collect();
            rows
        };
        for (dst_id, rel, weight, edge_origin, created_at) in outgoing {
            tx.execute(
                "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![winner_id, dst_id, rel, weight, edge_origin, created_at],
            )?;
        }

        let incoming: Vec<(i64, String, f64, String, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT src_id, rel, weight, origin, created_at
                 FROM edges
                 WHERE dst_id = ?1
                   AND valid_until IS NULL
                   AND rel NOT IN ('similar_to', 'supersedes')
                   AND src_id != ?2",
            )?;
            let rows = stmt
                .query_map(params![loser_id, winner_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .filter_map(|r| r.ok())
                .collect();
            rows
        };
        for (src_id, rel, weight, edge_origin, created_at) in incoming {
            tx.execute(
                "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![src_id, winner_id, rel, weight, edge_origin, created_at],
            )?;
        }

        tx.execute(
            "DELETE FROM edges WHERE rel = 'similar_to' AND (src_id = ?1 OR dst_id = ?1)",
            params![loser_id],
        )?;

        tx.execute(
            "UPDATE belief_triples
             SET valid_until = COALESCE(valid_until, ?1),
                 superseded_by_item_id = ?2
             WHERE item_id = ?3 AND valid_until IS NULL",
            params![now, winner_id, loser_id],
        )?;

        let both_lessons = tx
            .query_row(
                "SELECT (SELECT COUNT(*) FROM lessons WHERE item_id = ?1)
                      + (SELECT COUNT(*) FROM lessons WHERE item_id = ?2)",
                params![winner_id, loser_id],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            == 2;
        if both_lessons {
            tx.execute(
                "INSERT INTO evidence_log(lesson_id, project_uid, session_id, outcome, note, created_at)
                 SELECT ?1, e.project_uid, e.session_id, e.outcome, e.note, e.created_at
                 FROM evidence_log e
                 WHERE e.lesson_id = ?2
                   AND e.session_id NOT LIKE 'sleep_%'
                   AND NOT EXISTS (
                       SELECT 1 FROM evidence_log w
                       WHERE w.lesson_id = ?1
                         AND w.session_id = e.session_id
                         AND w.outcome = e.outcome
                   )",
                params![winner_id, loser_id],
            )?;
            let (succ, fail, part, sess, proj): (i64, i64, i64, i64, i64) = tx.query_row(
                "SELECT
                    SUM(CASE WHEN outcome = 'success' THEN 1 ELSE 0 END),
                    SUM(CASE WHEN outcome = 'failure' THEN 1 ELSE 0 END),
                    SUM(CASE WHEN outcome = 'partial' THEN 1 ELSE 0 END),
                    COUNT(DISTINCT session_id),
                    MAX(1, COUNT(DISTINCT COALESCE(project_uid, '')))
                 FROM evidence_log
                 WHERE lesson_id = ?1",
                params![winner_id],
                |r| {
                    Ok((
                        r.get::<_, Option<i64>>(0)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                },
            )?;
            tx.execute(
                "UPDATE lessons
                 SET success_count = MAX(success_count, ?1),
                     failure_count = MAX(failure_count, ?2),
                     partial_count = MAX(partial_count, ?3),
                     distinct_sessions = MAX(distinct_sessions, ?4),
                     distinct_projects = MAX(distinct_projects, ?5)
                 WHERE item_id = ?6",
                params![succ, fail, part, sess, proj, winner_id],
            )?;
        }

        Ok(true)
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

        // 1. Re-evaluate ALL existing similarity edges: prune deleted/quarantined/superseded/archived/below-threshold, refresh live weights.
        let existing_rows: Vec<(i64, f64, Option<Vec<u8>>, Option<Vec<u8>>, i64)> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT e.id, e.weight, v1.embedding, v2.embedding,
                        CASE
                          WHEN i1.id IS NULL OR i1.deleted_at IS NOT NULL OR i1.quarantined != 0
                            OR i1.freshness = 'superseded' OR i1.valid_until IS NOT NULL OR i1.tier = 'archived'
                            OR i2.id IS NULL OR i2.deleted_at IS NOT NULL OR i2.quarantined != 0
                            OR i2.freshness = 'superseded' OR i2.valid_until IS NOT NULL OR i2.tier = 'archived'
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

        // 1b. Exact content_hash deduplication pass during Sleep (when near_dup is enabled).
        let mut hash_merge_pairs: Vec<(i64, i64)> = Vec::new();
        if near_dup.is_some() {
            let dup_groups: Vec<(String, String)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT kind, content_hash
                     FROM items
                     WHERE deleted_at IS NULL
                       AND quarantined = 0
                       AND valid_until IS NULL
                       AND freshness != 'superseded'
                       AND tier != 'archived'
                       AND content_hash != ''
                       AND kind NOT IN ('document', 'episode', 'comet', 'image', 'video', 'audio', 'keyframe')
                     GROUP BY kind, content_hash
                     HAVING COUNT(*) > 1",
                )?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;

            for (kind, chash) in dup_groups {
                let candidates: Vec<(i64, bool)> = db.read(|conn| {
                    let mut stmt = conn.prepare(
                        "SELECT i.id, i.pinned
                         FROM items i
                         LEFT JOIN lessons l ON l.item_id = i.id
                         WHERE i.kind = ?1
                           AND i.content_hash = ?2
                           AND i.deleted_at IS NULL
                           AND i.quarantined = 0
                           AND i.valid_until IS NULL
                           AND i.freshness != 'superseded'
                           AND i.tier != 'archived'
                         ORDER BY i.pinned DESC,
                                  CASE l.stage
                                    WHEN 'graduated' THEN 3
                                    WHEN 'probationary' THEN 2
                                    WHEN 'candidate' THEN 1
                                    ELSE 0
                                  END DESC,
                                  i.trust_score DESC,
                                  i.access_count DESC,
                                  LENGTH(COALESCE(i.content, '')) DESC,
                                  i.id ASC",
                    )?;
                    let rows = stmt.query_map(params![kind, chash], |r| {
                        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? != 0))
                    })?;
                    Ok(rows.filter_map(|r| r.ok()).collect())
                })?;
                if let Some(&(winner_id, _)) = candidates.first() {
                    for &(loser_id, loser_pinned) in candidates.iter().skip(1) {
                        if !loser_pinned {
                            hash_merge_pairs.push((winner_id, loser_id));
                        }
                    }
                }
            }
        }

        let hash_losers: HashSet<i64> = hash_merge_pairs.iter().map(|&(_, l)| l).collect();

        // 2. Scan active embedded vectors (full brain up to 10,000) to discover new similarity links (& near-duplicates during Sleep).
        struct VecEntry {
            id: i64,
            vec: Vec<i8>,
            bits: Vec<u8>,
            trust: f64,
            pinned: bool,
            kind: String,
            content_len: usize,
            stage_rank: u8,
        }

        let vecs: Vec<VecEntry> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT v.item_id, v.embedding, b.embedding, i.trust_score, i.pinned, i.kind,
                        LENGTH(COALESCE(i.content, '')), l.stage
                 FROM vec_text v
                 JOIN items i ON i.id = v.item_id
                 LEFT JOIN vec_text_bin b ON b.item_id = v.item_id
                 LEFT JOIN lessons l ON l.item_id = i.id
                 WHERE i.deleted_at IS NULL
                   AND i.quarantined = 0
                   AND i.valid_until IS NULL
                   AND i.freshness != 'superseded'
                   AND i.tier != 'archived'
                 ORDER BY i.pinned DESC, i.last_accessed DESC
                 LIMIT 10000",
            )?;
            let rows = stmt.query_map([], |r| {
                let id: i64 = r.get(0)?;
                let blob: Vec<u8> = r.get(1)?;
                let bits_opt: Option<Vec<u8>> = r.get(2)?;
                let trust: f64 = r.get(3)?;
                let pinned: bool = r.get::<_, i64>(4)? != 0;
                let kind: String = r.get(5)?;
                let content_len: usize = r.get::<_, i64>(6)?.max(0) as usize;
                let stage_opt: Option<String> = r.get(7)?;
                let vec = bytes_to_i8_vec(&blob);
                let bits = bits_opt.unwrap_or_else(|| quantize_i8_to_bits(&vec));
                let stage_rank = stage_opt.as_deref().map(lesson_stage_rank).unwrap_or(0);
                Ok(VecEntry {
                    id,
                    vec,
                    bits,
                    trust,
                    pinned,
                    kind,
                    content_len,
                    stage_rank,
                })
            })?;
            Ok(rows
                .filter_map(|r| r.ok())
                .filter(|e| !hash_losers.contains(&e.id))
                .collect())
        })?;

        for entry in vecs.iter().take(40) {
            top_nodes.push(entry.id);
        }

        // Preload active belief triples so contradicting claims are never merged as near-duplicates.
        let triples_by_item: HashMap<i64, Vec<(String, String)>> = if near_dup.is_some() {
            db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT item_id, normalized_key, object_val
                     FROM belief_triples
                     WHERE valid_until IS NULL",
                )?;
                let mut map: HashMap<i64, Vec<(String, String)>> = HashMap::new();
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?;
                for (iid, k, v) in rows.flatten() {
                    map.entry(iid).or_default().push((k, v));
                }
                Ok(map)
            })?
        } else {
            HashMap::new()
        };

        let items_conflict = |a_id: i64, b_id: i64| -> bool {
            let (Some(ta), Some(tb)) = (triples_by_item.get(&a_id), triples_by_item.get(&b_id))
            else {
                return false;
            };
            ta.iter().any(|(ka, va)| {
                tb.iter()
                    .any(|(kb, vb)| ka == kb && values_conflict(va, vb))
            })
        };

        let is_a_better = |a: &VecEntry, b: &VecEntry| -> bool {
            if a.pinned != b.pinned {
                return a.pinned;
            }
            if a.stage_rank != b.stage_rank {
                return a.stage_rank > b.stage_rank;
            }
            if (a.trust - b.trust).abs() > 1e-6 {
                return a.trust > b.trust;
            }
            if a.content_len != b.content_len {
                return a.content_len > b.content_len;
            }
            a.id < b.id
        };

        let min_thr = near_dup
            .map(|nd| link_threshold.min(nd))
            .unwrap_or(link_threshold);
        let use_hamming_prefilter = vecs.len() > 400;
        let hamming_floor = ((min_thr - 0.18).max(0.45)) as f32;

        let mut new_edges = Vec::new();
        let mut raw_near_dup_pairs: Vec<(usize, usize)> = Vec::new();
        for i in 0..vecs.len() {
            for j in (i + 1)..vecs.len() {
                if use_hamming_prefilter
                    && hamming_similarity_bits(&vecs[i].bits, &vecs[j].bits) < hamming_floor
                {
                    continue;
                }
                let sim = cosine_i8(&vecs[i].vec, &vecs[j].vec) as f64;
                if near_dup.is_some_and(|nd| sim >= nd)
                    && Self::kinds_merge_compatible(&vecs[i].kind, &vecs[j].kind)
                    && !items_conflict(vecs[i].id, vecs[j].id)
                {
                    if vecs[i].pinned && vecs[j].pinned {
                        // Never supersede a pinned core item.
                    } else if is_a_better(&vecs[i], &vecs[j]) {
                        raw_near_dup_pairs.push((i, j));
                    } else {
                        raw_near_dup_pairs.push((j, i));
                    }
                }
                if sim >= link_threshold {
                    new_edges.push((vecs[i].id, vecs[j].id, sim));
                }
            }
        }

        // Resolve transitive merge chains so A>B and B>C both merge directly into A.
        let mut parent_idx: HashMap<usize, usize> = HashMap::new();
        let resolve_root = |mut cur: usize, map: &HashMap<usize, usize>| -> usize {
            let mut steps = 0usize;
            while let Some(&p) = map.get(&cur) {
                if p == cur || steps >= 64 {
                    break;
                }
                cur = p;
                steps += 1;
            }
            cur
        };
        for (w_idx, l_idx) in raw_near_dup_pairs {
            if vecs[l_idx].pinned {
                continue;
            }
            let rw = resolve_root(w_idx, &parent_idx);
            let rl = resolve_root(l_idx, &parent_idx);
            if rw == rl {
                continue;
            }
            if is_a_better(&vecs[rw], &vecs[rl]) {
                if !vecs[rl].pinned {
                    parent_idx.insert(rl, rw);
                }
            } else if !vecs[rw].pinned {
                parent_idx.insert(rw, rl);
            }
        }

        let mut vec_merge_pairs: Vec<(i64, i64)> = Vec::new();
        let mut all_losers: HashSet<i64> = hash_losers;
        for &l_idx in parent_idx.keys() {
            let root_idx = resolve_root(l_idx, &parent_idx);
            if root_idx != l_idx {
                let w_id = vecs[root_idx].id;
                let l_id = vecs[l_idx].id;
                all_losers.insert(l_id);
                vec_merge_pairs.push((w_id, l_id));
            }
        }

        new_edges.retain(|(a, b, _)| !all_losers.contains(a) && !all_losers.contains(b));

        if !delete_edge_ids.is_empty()
            || !update_weights.is_empty()
            || !new_edges.is_empty()
            || !hash_merge_pairs.is_empty()
            || !vec_merge_pairs.is_empty()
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
                for &(winner_id, loser_id) in &hash_merge_pairs {
                    if Self::merge_duplicate_item_tx(&tx, winner_id, loser_id, "dedup_hash", now)? {
                        duplicates_merged += 1;
                    }
                }
                for &(winner_id, loser_id) in &vec_merge_pairs {
                    if Self::merge_duplicate_item_tx(&tx, winner_id, loser_id, "dedup_merge", now)? {
                        duplicates_merged += 1;
                    }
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
        let protect_fresh_secs = (cfg.ambient.protect_fresh_days as i64).saturating_mul(86_400);
        let fresh_protect_cutoff = now.saturating_sub(protect_fresh_secs);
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
            topic_coverage_entropy: 1.0,
            max_topic_share: 0.0,
            top_topic_path: None,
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
                     WHERE pinned = 0
                       AND last_accessed < ?1
                       AND salience_score < ?2
                       AND decay_score < 1.0
                       AND tier != 'archived'
                       AND freshness != 'superseded'
                       AND valid_until IS NULL
                       AND (?3 = ?4 OR created_at <= ?3)
                       AND NOT (
                           ?3 < ?4
                           AND ephemeral = 0
                           AND (
                               (brain_region IN ('pfc', 'neocortex') AND kind IN ('rule', 'fact'))
                               OR (json_valid(metadata_json) AND (
                                   json_extract(metadata_json, '$.ambient_distilled') = 1
                                   OR json_extract(metadata_json, '$.protect_fresh') = 1
                               ))
                           )
                           AND (created_at > ?3 OR last_accessed > ?3)
                       )",
                    params![raw_cutoff, cfg.value.min_score, fresh_protect_cutoff, now],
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
                i64,
                String,
            )> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.kind, i.modality, i.brain_region, i.quarantined, i.pinned,
                            i.trust_score, i.ephemeral, i.decay_score, i.tier, i.title,
                            COALESCE(i.content, ''), l.stage, i.created_at,
                            COALESCE(i.metadata_json, '{}')
                     FROM items i
                     LEFT JOIN lessons l ON l.item_id = i.id
                     WHERE i.deleted_at IS NULL
                       AND i.valid_until IS NULL
                       AND i.freshness != 'superseded'
                       AND i.tier != 'archived'",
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
                        r.get::<_, i64>(13)?,
                        r.get::<_, String>(14)?,
                    ))
                })?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })?;

            let mut updates: Vec<(i64, ItemKind, BrainRegion)> = Vec::new();
            for (
                id,
                kind_s,
                mod_s,
                cur_reg_s,
                quar,
                pin,
                trust,
                eph,
                decay,
                tier,
                title_body,
                stage_s,
                created_at,
                metadata_json,
            ) in class_rows
            {
                let cur_kind = ItemKind::from_str(&kind_s).unwrap_or(ItemKind::Fact);
                let meta_val: Value =
                    serde_json::from_str(&metadata_json).unwrap_or_else(|_| Value::Null);
                let is_protected_card = meta_val
                    .get("ambient_distilled")
                    .and_then(|v| v.as_bool())
                    == Some(true)
                    || meta_val.get("protect_fresh").and_then(|v| v.as_bool()) == Some(true);
                let is_fresh_ref = protect_fresh_secs > 0
                    && created_at > fresh_protect_cutoff
                    && matches!(cur_reg_s.as_str(), "pfc" | "neocortex")
                    && matches!(cur_kind, ItemKind::Rule | ItemKind::Fact);
                if is_protected_card || is_fresh_ref {
                    continue;
                }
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

        // 3c. Time-based exponential idle trust decay on unused lessons (idempotent via last_decay_at)
        for &t in &targets {
            if let Ok(db) = self.target_db(t) {
                let rows: Vec<(i64, f64, i64)> = db.read(|conn| {
                    let mut stmt = conn.prepare(
                        "SELECT i.id, i.trust_score,
                                MAX(COALESCE(l.last_verified_at, 0), COALESCE(l.last_decay_at, 0), i.created_at)
                         FROM lessons l
                         JOIN items i ON i.id = l.item_id
                         WHERE i.deleted_at IS NULL AND i.quarantined = 0 AND l.stage != 'demoted'",
                    )?;
                    Ok(stmt
                        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                        .filter_map(|r| r.ok())
                        .collect())
                })?;
                let mut cooled: Vec<(i64, f64)> = Vec::new();
                let min_idle_secs = 86_400_i64.max(protect_fresh_secs);
                for (id, trust, anchor_ts) in rows {
                    if now - anchor_ts < min_idle_secs {
                        continue;
                    }
                    let decayed = apply_idle_trust_decay(trust, anchor_ts, now, &cfg.mastery);
                    if (trust - decayed) >= 0.002 {
                        cooled.push((id, decayed));
                    }
                }
                if !cooled.is_empty() {
                    let _ = db.write(|conn| {
                        let tx = conn.transaction()?;
                        for (id, decayed) in cooled {
                            tx.execute(
                                "UPDATE items SET trust_score = ?1, updated_at = ?2 WHERE id = ?3",
                                params![decayed, now, id],
                            )?;
                            tx.execute(
                                "UPDATE lessons SET last_decay_at = ?1 WHERE item_id = ?2",
                                params![now, id],
                            )?;
                        }
                        tx.commit()?;
                        Ok(())
                    });
                }
            }
        }

        // 4. Mastery Gate graduation sweep on active project
        if self.project_db.is_some() && targets.contains(&StoreTarget::Project) {
            let candidates = self.list_lessons(StoreTarget::Project)?;
            for (it, l) in candidates {
                if l.stage != LessonStage::Graduated && l.stage != LessonStage::Demoted {
                    let (next_stage, quar) = evaluate_mastery_stage_with_partials(
                        l.stage,
                        l.success_count,
                        l.failure_count,
                        l.partial_count,
                        l.distinct_sessions,
                        it.trust_score,
                        &cfg.mastery,
                    );
                    if next_stage == LessonStage::Graduated && !quar {
                        self.promote_project_lesson_to_permanent(it.id)?;
                        self.close_probationary_lesson_poke(StoreTarget::Project, it.id, now);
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
        if targets.contains(&StoreTarget::Permanent) {
            if let Ok(retired_curious) = self.retire_and_prune_curious_about_traits(16, 21) {
                report.items_pruned += retired_curious;
            }
            if let Ok(pruned_self) = self.cap_self_traits(20, 20, 10) {
                report.items_pruned += pruned_self;
            }
        }
        let _ = self.scan_attention_pokes();

        if report.proposed_weights.is_none() && cfg.rsi.enabled && cfg.rsi.auto_tune_recall_in_sleep {
            if let Ok((_run, proposed_map)) = self.tune_recall_weights_cpu(cfg.rsi.auto_apply_cpu_weights) {
                report.proposed_weights = Some(proposed_map);
            }
        }

        let primary_target = if targets.contains(&StoreTarget::Project) {
            StoreTarget::Project
        } else {
            StoreTarget::Permanent
        };
        if let Ok((entropy, max_share, top_topic)) = self.compute_topic_coverage(primary_target) {
            report.topic_coverage_entropy = entropy;
            report.max_topic_share = max_share;
            report.top_topic_path = top_topic;
        }

        for &t in &targets {
            if let Ok(db) = self.target_db(t) {
                db.invalidate_slabs();
                if self.config.read().storage.live_jsonl_mirror {
                    if let (Ok(path), Ok(recs)) =
                        (self.jsonl_path(t), self.dump_target_records_from_sqlite(t))
                    {
                        let _ = write_records_atomic(&path, &recs);
                    }
                }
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

        // Backfill missing vec_text embeddings before CPU sleep so similarity/dedup sees all active items.
        if let Some(inf) = infer.filter(|i| i.model_ready()) {
            for &t in &targets {
                if let Ok(db) = self.target_db(t) {
                    let missing: Vec<(i64, String, String)> = db
                        .read(|conn| {
                            let mut stmt = conn.prepare(
                                "SELECT i.id, i.title, COALESCE(i.content, '')
                                 FROM items i
                                 LEFT JOIN vec_text v ON v.item_id = i.id
                                 WHERE v.item_id IS NULL
                                   AND i.deleted_at IS NULL
                                   AND i.quarantined = 0
                                   AND i.valid_until IS NULL
                                   AND i.freshness != 'superseded'
                                   AND i.tier != 'archived'
                                 ORDER BY i.id ASC
                                 LIMIT 2048",
                            )?;
                            let rows = stmt
                                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                                .filter_map(|r| r.ok())
                                .collect();
                            Ok(rows)
                        })
                        .unwrap_or_default();

                    for chunk in missing.chunks(64) {
                        let texts: Vec<String> = chunk
                            .iter()
                            .map(|(_, title, content)| format!("{title}\n{content}"))
                            .collect();
                        let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
                        if let Ok(vecs) = inf.embed_text_batch(&refs).await {
                            if vecs.len() == chunk.len() {
                                let pairs: Vec<(i64, Vec<u8>, Vec<u8>)> = chunk
                                    .iter()
                                    .zip(vecs)
                                    .map(|((id, _, _), v)| {
                                        (*id, i8_slice_to_bytes(&v.0), quantize_i8_to_bits(&v.0))
                                    })
                                    .collect();
                                let _ = db.write(|conn| {
                                    let text_model = self.configured_text_model_id();
                                    let tx = conn.transaction()?;
                                    for (id, b_i8, b_bin) in pairs {
                                        let dims = b_i8.len() as i64;
                                        tx.execute(
                                            "INSERT OR REPLACE INTO vec_text(item_id, embedding, model_id, dims) VALUES (?1, ?2, ?3, ?4)",
                                            params![id, b_i8, text_model, dims],
                                        )?;
                                        tx.execute(
                                            "INSERT OR REPLACE INTO vec_text_bin(item_id, embedding) VALUES (?1, ?2)",
                                            params![id, b_bin],
                                        )?;
                                    }
                                    tx.commit()?;
                                    Ok(())
                                });
                            }
                        }
                    }
                }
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
            let (rows_for_target, lesson_titles, existing_fact_keys) = db.read(|conn| {
                let mut l_stmt = conn.prepare(
                    "SELECT LOWER(TRIM(i.title))
                     FROM lessons l
                     JOIN items i ON i.id = l.item_id
                     WHERE i.deleted_at IS NULL
                       AND i.valid_until IS NULL
                       AND i.freshness != 'superseded'
                       AND i.tier != 'archived'",
                )?;
                let l_titles: Vec<String> = l_stmt
                    .query_map([], |r| r.get::<_, String>(0))?
                    .filter_map(|r| r.ok())
                    .collect();

                let mut f_stmt = conn.prepare(
                    "SELECT LOWER(TRIM(title)), LOWER(TRIM(COALESCE(content, ''))), content_hash
                     FROM items
                     WHERE deleted_at IS NULL
                       AND valid_until IS NULL
                       AND freshness != 'superseded'
                       AND tier != 'archived'
                     LIMIT 5000",
                )?;
                let mut f_keys: Vec<String> = Vec::new();
                let f_rows = f_stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?;
                for (t, c, ch) in f_rows.flatten() {
                    f_keys.push(format!("{t}\n{c}"));
                    if !ch.is_empty() {
                        f_keys.push(ch);
                    }
                }

                let mut stmt = conn.prepare(
                    "SELECT i.id, i.kind, i.modality, i.brain_region, i.title, i.content,
                            COALESCE(i.metadata_json, '{}'), i.quarantined, l.stage
                     FROM items i
                     LEFT JOIN lessons l ON l.item_id = i.id
                     LEFT JOIN topics t ON t.id = i.topic_id
                     WHERE i.deleted_at IS NULL
                       AND i.valid_until IS NULL
                       AND i.freshness != 'superseded'
                       AND i.tier NOT IN ('archived', 'decaying')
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
                Ok((all_rows, l_titles, f_keys))
            })?;
            known_lesson_titles.extend(lesson_titles);
            known_fact_keys.extend(existing_fact_keys);

            // Prioritize memories not yet consolidated by the currently configured sleep model,
            // never feeding Sleep-extracted lessons/facts back into the extractor.
            let mut chosen: Vec<CandidateRow> = rows_for_target
                .into_iter()
                .filter(|row| {
                    let meta: Value =
                        serde_json::from_str(&row.metadata_json).unwrap_or_else(|_| Value::Null);
                    let is_self_extracted = meta
                        .get("sleep_extracted_lesson")
                        .and_then(|v| v.as_bool())
                        == Some(true)
                        || meta.get("sleep_extracted_fact").and_then(|v| v.as_bool())
                            == Some(true)
                        || meta.get("ambient_distilled").and_then(|v| v.as_bool()) == Some(true);
                    !is_self_extracted
                        && meta.get("sleep_llm_model").and_then(|v| v.as_str())
                            != Some(model_name.as_str())
                })
                .collect();

            chosen.truncate(remaining_budget);
            remaining_budget = remaining_budget.saturating_sub(chosen.len());
            for chunk in chosen.chunks(4) {
                target_batches.push(chunk.to_vec());
            }
        }

        let now = Utc::now().timestamp();
        if !target_batches.is_empty() {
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

                // Apply intra-batch associative edges (within same store) and honor `supersedes`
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
                    let (inserted, merged) = db.write(|conn| {
                        let tx = conn.transaction()?;
                        let mut merged = false;
                        let ins = if rel == EdgeRel::Supersedes {
                            merged = Self::merge_duplicate_item_tx(
                                &tx,
                                edge.src_id,
                                edge.dst_id,
                                "sleep_llm",
                                now,
                            )?;
                            if merged {
                                1
                            } else {
                                tx.execute(
                                    "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                                     VALUES (?1, ?2, ?3, ?4, 'sleep_llm', ?5)",
                                    params![edge.src_id, edge.dst_id, rel.as_str(), w, now],
                                )?
                            }
                        } else {
                            tx.execute(
                                "INSERT OR IGNORE INTO edges(src_id, dst_id, rel, weight, origin, created_at)
                                 VALUES (?1, ?2, ?3, ?4, 'sleep_llm', ?5)",
                                params![edge.src_id, edge.dst_id, rel.as_str(), w, now],
                            )?
                        };
                        tx.commit()?;
                        Ok((ins, merged))
                    })?;
                    report.links_created += inserted;
                    if merged {
                        report.duplicates_merged += 1;
                    }
                    if inserted > 0 && replay_edges.len() < 48 {
                        replay_edges.push((edge.src_id, edge.dst_id));
                    }
                }

                // Extract candidate lessons strictly through the Mastery Gate (1/3 candidate),
                // batch-embedding them and stamping sleep_llm_model so they never re-feed Sleep LLM.
                if !batch_out.lessons.is_empty() {
                    let mut pending_lessons: Vec<RecordLessonRequest> = Vec::new();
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
                        pending_lessons.push(RecordLessonRequest {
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
                        });
                    }
                    if !pending_lessons.is_empty() {
                        let lesson_embed_inputs: Vec<String> = pending_lessons
                            .iter()
                            .map(|l| format!("{} {} {}", l.title, l.trigger_pattern, l.procedure_text))
                            .collect();
                        let lesson_vecs = if let Some(inf) = infer.filter(|i| i.model_ready()) {
                            let refs: Vec<&str> =
                                lesson_embed_inputs.iter().map(|s| s.as_str()).collect();
                            inf.embed_text_batch(&refs).await.ok()
                        } else {
                            None
                        };
                        for (idx, lreq) in pending_lessons.into_iter().enumerate() {
                            let vt = lesson_vecs.as_ref().and_then(|v| v.get(idx));
                            if let Ok((ltarget, new_id, _, _, created)) =
                                self.record_lesson_with_status(&lreq, vt)
                            {
                                if let Ok(db) = self.target_db(ltarget) {
                                    let sleep_model = cfg.sleep.model.clone();
                                    let _ = db.write(|conn| {
                                        let cur_meta: String = conn
                                            .query_row(
                                                "SELECT COALESCE(metadata_json, '{}') FROM items WHERE id = ?1",
                                                params![new_id],
                                                |r| r.get(0),
                                            )
                                            .unwrap_or_else(|_| "{}".into());
                                        let mut mv: Value = serde_json::from_str(&cur_meta)
                                            .unwrap_or_else(|_| serde_json::json!({}));
                                        if let Some(obj) = mv.as_object_mut() {
                                            obj.insert(
                                                "sleep_llm_model".into(),
                                                serde_json::json!(sleep_model),
                                            );
                                            obj.insert("sleep_llm_ts".into(), serde_json::json!(now));
                                            obj.insert(
                                                "sleep_extracted_lesson".into(),
                                                serde_json::json!(true),
                                            );
                                        }
                                        conn.execute(
                                            "UPDATE items SET metadata_json = ?1 WHERE id = ?2",
                                            params![mv.to_string(), new_id],
                                        )?;
                                        Ok(())
                                    });
                                }
                                if created {
                                    report.llm_lessons_extracted += 1;
                                    if replay_nodes.len() < 80 {
                                        replay_nodes.push(new_id);
                                    }
                                }
                            }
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
                        let full_body = match f.event_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                            Some(dt) if !clean_content.contains(dt) => format!("[{dt}] {clean_content}"),
                            _ => clean_content,
                        };
                        let dedup_key = format!(
                            "{}\n{}",
                            clean_title.to_ascii_lowercase(),
                            full_body.to_ascii_lowercase()
                        );
                        let chash = str_sha256(&format!("{clean_title}\n{full_body}"));
                        if !known_fact_keys.insert(dedup_key) || !known_fact_keys.insert(chash) {
                            continue;
                        }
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

                const MAX_SELF_REFLECTIONS_PER_SLEEP: usize = 2;
                if reflect_self && report.llm_self_reflections < MAX_SELF_REFLECTIONS_PER_SLEEP {
                    for refl in batch_out.self_reflections.iter().take(2) {
                        if report.llm_self_reflections >= MAX_SELF_REFLECTIONS_PER_SLEEP {
                            break;
                        }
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
        }

        if cfg.sleep.is_llm_enabled() && cfg.dream.collision_audit_enabled {
            for &t in &targets {
                let _ = self.run_collision_audit(t).await;
            }
        }

        // Semantic duplicate merge pass for paraphrased pairs just below media.near_dup ([0.85, near_dup))
        let semantic_merge_floor = 0.85_f64;
        if cfg.sleep.is_llm_enabled() && cfg.media.near_dup > semantic_merge_floor {
            for &t in &targets {
                let Ok(db) = self.target_db(t) else {
                    continue;
                };
                let candidates: Vec<(i64, SleepDuplicatePairInput)> = db
                    .read(|conn| {
                        let mut stmt = conn.prepare(
                            "SELECT e.id, e.weight,
                                    i1.id, i1.kind, i1.title, COALESCE(i1.content, ''),
                                    i2.id, i2.kind, i2.title, COALESCE(i2.content, '')
                             FROM edges e
                             JOIN items i1 ON i1.id = e.src_id
                             JOIN items i2 ON i2.id = e.dst_id
                             WHERE e.rel = 'similar_to'
                               AND e.origin != 'similarity_checked'
                               AND e.valid_until IS NULL
                               AND e.weight >= ?1
                               AND e.weight < ?2
                               AND i1.deleted_at IS NULL AND i1.quarantined = 0 AND i1.valid_until IS NULL
                               AND i1.freshness != 'superseded' AND i1.tier != 'archived'
                               AND i2.deleted_at IS NULL AND i2.quarantined = 0 AND i2.valid_until IS NULL
                               AND i2.freshness != 'superseded' AND i2.tier != 'archived'
                               AND NOT (i1.pinned != 0 AND i2.pinned != 0)
                             ORDER BY e.weight DESC
                             LIMIT 24",
                        )?;
                        let rows = stmt
                            .query_map(params![semantic_merge_floor, cfg.media.near_dup], |r| {
                                Ok((
                                    r.get::<_, i64>(0)?,
                                    SleepDuplicatePairInput {
                                        similarity: r.get(1)?,
                                        a_id: r.get(2)?,
                                        a_kind: r.get(3)?,
                                        a_title: r.get(4)?,
                                        a_content: r.get(5)?,
                                        b_id: r.get(6)?,
                                        b_kind: r.get(7)?,
                                        b_title: r.get(8)?,
                                        b_content: r.get(9)?,
                                    },
                                ))
                            })?
                            .filter_map(|r| r.ok())
                            .filter(|(_, p)| Self::kinds_merge_compatible(&p.a_kind, &p.b_kind))
                            .take(12)
                            .collect();
                        Ok(rows)
                    })
                    .unwrap_or_default();

                if candidates.is_empty() {
                    continue;
                }

                // Filter out pairs with conflicting active belief_triples
                let triples_map: HashMap<i64, Vec<(String, String)>> = db
                    .read(|conn| {
                        let mut stmt = conn.prepare(
                            "SELECT item_id, normalized_key, object_val FROM belief_triples WHERE valid_until IS NULL",
                        )?;
                        let mut m: HashMap<i64, Vec<(String, String)>> = HashMap::new();
                        for (iid, k, v) in stmt
                            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                            .flatten()
                        {
                            m.entry(iid).or_default().push((k, v));
                        }
                        Ok(m)
                    })
                    .unwrap_or_default();

                let edge_ids: Vec<i64> = candidates.iter().map(|(eid, _)| *eid).collect();
                let pair_inputs: Vec<SleepDuplicatePairInput> = candidates
                    .into_iter()
                    .map(|(_, p)| p)
                    .filter(|p| {
                        let (Some(ta), Some(tb)) =
                            (triples_map.get(&p.a_id), triples_map.get(&p.b_id))
                        else {
                            return true;
                        };
                        !ta.iter().any(|(ka, va)| {
                            tb.iter().any(|(kb, vb)| ka == kb && values_conflict(va, vb))
                        })
                    })
                    .collect();

                if pair_inputs.is_empty() {
                    let _ = db.write(|conn| {
                        let tx = conn.transaction()?;
                        for eid in &edge_ids {
                            tx.execute(
                                "UPDATE edges SET origin = 'similarity_checked' WHERE id = ?1",
                                params![eid],
                            )?;
                        }
                        tx.commit()?;
                        Ok(())
                    });
                    continue;
                }

                if let Ok(decisions) = consolidate_duplicate_pairs(&cfg.sleep, &pair_inputs).await {
                    let _ = db.write(|conn| {
                        let tx = conn.transaction()?;
                        for eid in &edge_ids {
                            tx.execute(
                                "UPDATE edges SET origin = 'similarity_checked' WHERE id = ?1",
                                params![eid],
                            )?;
                        }
                        tx.commit()?;
                        Ok(())
                    });

                    for dec in decisions {
                        let updated_text: Option<(String, String)> = db
                            .write(|conn| {
                                let tx = conn.transaction()?;
                                let cur: Option<(String, String)> = tx
                                    .query_row(
                                        "SELECT title, COALESCE(content, '')
                                         FROM items
                                         WHERE id = ?1 AND deleted_at IS NULL AND freshness != 'superseded'",
                                        params![dec.keep_id],
                                        |r| Ok((r.get(0)?, r.get(1)?)),
                                    )
                                    .optional()?;
                                let Some((cur_title, cur_content)) = cur else {
                                    return Ok(None);
                                };
                                let mut reembed_payload = None;
                                if dec.merged_title.is_some() || dec.merged_content.is_some() {
                                    let new_title = dec
                                        .merged_title
                                        .as_deref()
                                        .map(scrub_secrets)
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or(cur_title);
                                    let new_content = dec
                                        .merged_content
                                        .as_deref()
                                        .map(scrub_secrets)
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or(cur_content);
                                    let l0 = make_summary_l0(&new_title, &new_content);
                                    let l1 = make_summary_l1(&new_content);
                                    let chash = str_sha256(&format!("{new_title}\n{new_content}"));
                                    tx.execute(
                                        "UPDATE items
                                         SET title = ?1, content = ?2, summary_l0 = ?3, summary_l1 = ?4,
                                             content_hash = ?5, updated_at = ?6
                                         WHERE id = ?7",
                                        params![
                                            new_title,
                                            new_content,
                                            l0,
                                            l1,
                                            chash,
                                            now,
                                            dec.keep_id
                                        ],
                                    )?;
                                    tx.execute(
                                        "UPDATE items_fts SET title = ?1, content = ?2, summary_l1 = ?3 WHERE rowid = ?4",
                                        params![new_title, new_content, l1, dec.keep_id],
                                    )?;
                                    reembed_payload = Some((new_title, new_content));
                                }
                                let merged = Self::merge_duplicate_item_tx(
                                    &tx,
                                    dec.keep_id,
                                    dec.drop_id,
                                    "sleep_llm_merge",
                                    now,
                                )?;
                                tx.commit()?;
                                if merged {
                                    report.duplicates_merged += 1;
                                }
                                Ok(if merged { reembed_payload } else { None })
                            })
                            .unwrap_or(None);

                        if let (Some((nt, nc)), Some(inf)) =
                            (updated_text, infer.filter(|i| i.model_ready()))
                        {
                            let txt = format!("{nt}\n{nc}");
                            if let Ok(mut vecs) = inf.embed_text_batch(&[txt.as_str()]).await {
                                if let Some(v) = vecs.pop() {
                                    let text_model = self.configured_text_model_id();
                                    let _ = db.write(|conn| {
                                        write_vec_text_tx(conn, dec.keep_id, &v.0, &text_model)
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        for &t in &targets {
            let _ = self.merge_duplicate_sim_problems(t);
            let _ = self.auto_validate_discoveries(t);
        }
        let _ = self.cap_unresolved_curiosity_seeds(24);
        if targets.contains(&StoreTarget::Permanent) {
            if let Ok(retired_curious) = self.retire_and_prune_curious_about_traits(16, 21) {
                report.items_pruned += retired_curious;
            }
            if let Ok(pruned_self) = self.cap_self_traits(20, 20, 10) {
                report.items_pruned += pruned_self;
            }
        }
        let _ = self.scan_attention_pokes();

        if report.proposed_weights.is_none() && cfg.rsi.enabled && cfg.rsi.auto_tune_recall_in_sleep {
            if let Ok((_run, proposed_map)) = self.tune_recall_weights_cpu(cfg.rsi.auto_apply_cpu_weights) {
                report.proposed_weights = Some(proposed_map);
            }
        }

        let primary_target = if targets.contains(&StoreTarget::Project) {
            StoreTarget::Project
        } else {
            StoreTarget::Permanent
        };
        if let Ok((entropy, max_share, top_topic)) = self.compute_topic_coverage(primary_target) {
            report.topic_coverage_entropy = entropy;
            report.max_topic_share = max_share;
            report.top_topic_path = top_topic;
        }

        for &t in &targets {
            if let Ok(db) = self.target_db(t) {
                db.invalidate_slabs();
                if self.config.read().storage.live_jsonl_mirror {
                    if let (Ok(path), Ok(recs)) =
                        (self.jsonl_path(t), self.dump_target_records_from_sqlite(t))
                    {
                        let _ = write_records_atomic(&path, &recs);
                    }
                }
            }
        }

        Ok((report, replay_nodes, replay_edges))
    }

    pub(super) fn promote_project_lesson_to_permanent(&self, proj_item_id: i64) -> Result<()> {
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
                        success_count, failure_count, partial_count, distinct_sessions, distinct_projects, graduated_at, last_verified_at
                     ) VALUES (?1, 'universal', 'graduated', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)
                     ON CONFLICT(item_id) DO UPDATE SET
                        stage = 'graduated',
                        success_count = excluded.success_count,
                        failure_count = excluded.failure_count,
                        partial_count = excluded.partial_count,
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
                        lesson.partial_count,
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
                    let vec_i8 = bytes_to_i8_vec(blob);
                    let text_model = self.configured_text_model_id();
                    write_vec_text_tx(&tx, perm_id, &vec_i8, &text_model)?;
                }
                tx.commit()?;
                Ok(())
            })?;
            self.permanent_db.invalidate_slabs();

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
                    partial_count: lesson.partial_count,
                    distinct_sessions: lesson.distinct_sessions,
                    distinct_projects: lesson.distinct_projects,
                }),
                anchors: vec![],
                metadata_json: "{}".to_string(),
            };
            self.mirror_jsonl_if_enabled(StoreTarget::Permanent, &rec);
        }

        Ok(())
    }
}
