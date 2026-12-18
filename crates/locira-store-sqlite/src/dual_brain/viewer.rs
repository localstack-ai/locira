use super::*;

impl DualBrainStore {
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
                            i.freshness, i.valid_from, i.valid_until, i.superseded_by, i.origin,
                            COALESCE(i.metadata_json, '{}'), i.dream_run_id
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
                    let meta_str: String = r.get(32).unwrap_or_else(|_| "{}".to_string());
                    let model_schema = if !is_secret {
                        serde_json::from_str::<serde_json::Value>(&meta_str)
                            .ok()
                            .and_then(|v| v.get("model_schema").cloned())
                            .and_then(|mv| serde_json::from_value::<locira_core::types::ModelSchema>(mv).ok())
                    } else {
                        None
                    };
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
                        model_schema,
                        dream_run_id: r.get(33).ok().flatten(),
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
                "SELECT src_id, dst_id, weight, rel, COALESCE(reason, ''), valid_until, dream_run_id FROM edges
                 WHERE weight >= ?1 AND valid_until IS NULL
                 ORDER BY CASE WHEN rel IN ('contradicts','collides_at_limit','incompatible_parameterization','caveat_for') THEN 1 ELSE 0 END DESC, weight DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![min_strength, limit as i64], |r| {
                Ok(ViewerEdgeDto {
                    src: r.get(0)?,
                    dst: r.get(1)?,
                    strength: r.get(2)?,
                    rel: Some(r.get(3)?),
                    reason: r.get(4).unwrap_or_default(),
                    valid_until: r.get(5).ok().flatten(),
                    dream_run_id: r.get(6).ok().flatten(),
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
    pub fn live_change_snapshot(
        &self,
    ) -> (
        usize,
        Option<(StoreTarget, i64, String, BrainRegion, String)>,
        Option<String>,
    ) {
        let mut total_items: usize = 0;
        let mut newest: Option<(i64, i64, StoreTarget, String, BrainRegion, String)> = None;

        for (target, db_opt) in [
            (StoreTarget::Permanent, Some(&self.permanent_db)),
            (StoreTarget::Project, self.project_db.as_ref()),
        ] {
            let Some(db) = db_opt else { continue };
            if let Ok((cnt, latest_row)) = db.read(|conn| {
                let c: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM items WHERE deleted_at IS NULL",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let row: Option<(i64, i64, String, String, String)> = conn
                    .query_row(
                        "SELECT created_at, id, uid, brain_region, title FROM items
                         WHERE deleted_at IS NULL
                         ORDER BY created_at DESC, id DESC LIMIT 1",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .unwrap_or(None);
                Ok((c, row))
            }) {
                total_items += cnt.max(0) as usize;
                if let Some((created_at, id, uid, reg_s, title)) = latest_row {
                    let reg = BrainRegion::from_str(&reg_s).unwrap_or(BrainRegion::Hippocampus);
                    let replace = match &newest {
                        None => true,
                        Some((prev_ts, prev_id, prev_target, _, _, _)) => {
                            if created_at != *prev_ts {
                                created_at > *prev_ts
                            } else if target != *prev_target {
                                target == StoreTarget::Project
                            } else {
                                id > *prev_id
                            }
                        }
                    };
                    if replace {
                        newest = Some((created_at, id, target, uid, reg, title));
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

        let newest_item = newest.map(|(_, id, target, uid, reg, title)| (target, id, uid, reg, title));
        (total_items, newest_item, latest_recall_id)
    }
}
