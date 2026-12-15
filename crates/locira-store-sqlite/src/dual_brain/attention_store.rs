use super::*;

impl DualBrainStore {
    // ==================== Attention Layer ("Pokes") ====================

    pub(super) fn close_probationary_lesson_poke(
        &self,
        target: StoreTarget,
        item_id: i64,
        now: i64,
    ) {
        let key = format!("probationary_lesson:{}:{item_id}", target.as_str());
        let _ = self.permanent_db.write(|conn| {
            conn.execute(
                "UPDATE attention_items SET status = 'done', updated_at = ?1
                 WHERE dedupe_key = ?2 AND status IN ('open', 'snoozed', 'in_flight')",
                params![now, key],
            )?;
            Ok(())
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_attention_item(
        &self,
        dedupe_key: &str,
        kind: AttentionKind,
        brain_region: BrainRegion,
        title: &str,
        body: &str,
        project_uid: Option<&str>,
        project_root: Option<&str>,
        source_store: Option<&str>,
        source_item_id: Option<i64>,
        due_at: Option<i64>,
        score: f64,
        reopen: bool,
    ) -> Result<i64> {
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            let existing: Option<(i64, String, Option<i64>)> = conn
                .query_row(
                    "SELECT id, status, snoozed_until FROM attention_items WHERE dedupe_key = ?1",
                    params![dedupe_key],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;

            if let Some((id, status, snoozed_until)) = existing {
                let keep_status = if reopen {
                    "open"
                } else if status == "done" {
                    "done"
                } else if status == "snoozed" && snoozed_until.is_some_and(|u| u > now) {
                    "snoozed"
                } else if status == "in_flight" {
                    "in_flight"
                } else {
                    "open"
                };
                conn.execute(
                    "UPDATE attention_items
                     SET kind=?1, brain_region=?2, title=?3, body=?4, project_uid=?5, project_root=?6,
                         source_store=?7, source_item_id=?8, due_at=?9, score=?10, status=?11, updated_at=?12
                     WHERE id=?13",
                    params![
                        kind.as_str(),
                        brain_region.as_str(),
                        title,
                        body,
                        project_uid,
                        project_root,
                        source_store,
                        source_item_id,
                        due_at,
                        score.clamp(0.0, 1.0),
                        keep_status,
                        now,
                        id
                    ],
                )?;
                Ok(id)
            } else {
                conn.execute(
                    "INSERT INTO attention_items (
                        dedupe_key, kind, brain_region, title, body, project_uid, project_root,
                        source_store, source_item_id, due_at, score, status, created_at, updated_at
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'open', ?12, ?12)",
                    params![
                        dedupe_key,
                        kind.as_str(),
                        brain_region.as_str(),
                        title,
                        body,
                        project_uid,
                        project_root,
                        source_store,
                        source_item_id,
                        due_at,
                        score.clamp(0.0, 1.0),
                        now
                    ],
                )?;
                Ok(conn.last_insert_rowid())
            }
        })
    }

    pub fn scan_attention_pokes(&self) -> Result<usize> {
        let now = Utc::now().timestamp();
        let stall_days = self.config.read().project.stall_days.max(1.0);
        let proj_root_str = self
            .project_dir
            .as_ref()
            .and_then(|d| d.parent())
            .map(|p| p.display().to_string());
        let mut upserted = 0usize;

        let mut stores = vec![(StoreTarget::Permanent, self.permanent_db.clone())];
        if let Some(ref p_db) = self.project_db {
            stores.insert(0, (StoreTarget::Project, p_db.clone()));
        }

        for (target, db) in &stores {
            let store_lbl = target.as_str();
            let this_proj_root = if *target == StoreTarget::Project {
                proj_root_str.as_deref()
            } else {
                None
            };

            // 1. Time-bound / comet / reminder items
            type TimeRow = (
                i64,
                String,
                String,
                Option<String>,
                i64,
                Option<i64>,
                f64,
                i64,
                i64,
                Option<String>,
                i64,
            );
            let time_rows: Vec<TimeRow> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, kind, title, content, pinned, event_time, salience_score, last_accessed, created_at, project_uid, ephemeral
                     FROM items
                     WHERE deleted_at IS NULL AND quarantined = 0 AND valid_until IS NULL
                       AND COALESCE(agent_id, '') != 'locira_self'
                       AND (kind = 'comet' OR event_time IS NOT NULL OR ephemeral = 1)
                     LIMIT 200",
                )?;
                let mut out: Vec<TimeRow> = stmt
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
                            r.get(9)?,
                            r.get(10)?,
                        ))
                    })?
                    .filter_map(|r| r.ok())
                    .collect();

                // Also scan recent reminders / rules / notes for explicit date/reminder text
                let mut stmt2 = conn.prepare(
                    "SELECT id, kind, title, content, pinned, event_time, salience_score, last_accessed, created_at, project_uid, ephemeral
                     FROM items
                     WHERE deleted_at IS NULL AND quarantined = 0 AND valid_until IS NULL
                       AND COALESCE(agent_id, '') != 'locira_self'
                       AND kind != 'comet' AND event_time IS NULL
                     ORDER BY updated_at DESC LIMIT 120",
                )?;
                for row in stmt2
                    .query_map([], |r| {
                        Ok::<TimeRow, rusqlite::Error>((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                            r.get(9)?,
                            r.get(10)?,
                        ))
                    })?
                    .filter_map(|r| r.ok())
                {
                    let combined = format!("{} {}", row.2, row.3.as_deref().unwrap_or(""));
                    if attention::is_time_bound(&combined) || attention::is_explicit_reminder(&combined) {
                        out.push(row);
                    }
                }
                Ok(out)
            })?;

            for (item_id, item_kind, title, content_opt, pinned_i, event_time, sal, last_acc, created_at, p_uid, ephemeral_i) in time_rows {
                let text_all = format!("{title} {}", content_opt.as_deref().unwrap_or(""));
                let upper = text_all.to_ascii_uppercase();
                if upper.contains("[LOCIRA ATTENTION POKE")
                    || upper.contains("[LOCIRA CURIOSITY")
                    || upper.contains("[LOCIRA DISCOVERY")
                {
                    continue;
                }
                let is_bday = attention::is_birthday(&text_all);
                let is_rem = attention::is_explicit_reminder(&text_all);
                let is_comet = item_kind == "comet" || ephemeral_i != 0;
                let has_cue = attention::has_deadline_cue(&text_all);
                if !is_comet && !is_bday && !is_rem && !has_cue {
                    continue;
                }
                let due_at = if is_comet || is_bday {
                    event_time.or_else(|| attention::parse_due_date(&text_all, created_at))
                } else {
                    attention::parse_due_date(&text_all, created_at)
                        .or(if has_cue { event_time } else { None })
                };
                if !is_comet && !is_bday {
                    if let Some(d) = due_at {
                        if d < now - 7 * 86_400 {
                            continue;
                        }
                    }
                }
                if due_at.is_none() && !is_rem && !is_bday {
                    continue;
                }
                let u = if due_at.is_some() {
                    attention::urgency(due_at, now, is_bday)
                } else {
                    0.55
                };
                let imp = attention::importance(pinned_i != 0, is_rem || is_bday, sal);
                let rec = attention::recency(last_acc, created_at, now);
                let score = attention::score_poke(u, imp, rec);
                let kind = if is_bday {
                    AttentionKind::Birthday
                } else if due_at.is_some() {
                    AttentionKind::Deadline
                } else {
                    AttentionKind::Reminder
                };
                let key = format!("{}:{}:{}", kind.as_str(), store_lbl, item_id);
                let body = content_opt.unwrap_or_else(|| title.clone());
                self.upsert_attention_item(
                    &key,
                    kind,
                    BrainRegion::Pfc,
                    &title,
                    &body,
                    p_uid.as_deref(),
                    this_proj_root,
                    Some(store_lbl),
                    Some(item_id),
                    due_at,
                    score,
                    false,
                )?;
                upserted += 1;
            }

            // 2. Probationary 2/3 lessons ready for final graduation
            let prob_rows: Vec<(i64, String, String, i64, i64, Option<String>)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.title, l.trigger_pattern, i.last_accessed, i.created_at, i.project_uid
                     FROM lessons l
                     JOIN items i ON i.id = l.item_id
                     WHERE i.deleted_at IS NULL AND i.quarantined = 0 AND l.stage = 'probationary'",
                )?;
                Ok(stmt
                    .query_map([], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
                    })?
                    .filter_map(|r| r.ok())
                    .collect())
            })?;
            let active_prob_ids: HashSet<i64> = prob_rows.iter().map(|r| r.0).collect();
            for (item_id, title, trigger, last_acc, created_at, p_uid) in prob_rows {
                let rec = attention::recency(last_acc, created_at, now);
                let score = attention::score_poke(0.55, 0.72, rec);
                let key = format!("probationary_lesson:{store_lbl}:{item_id}");
                self.upsert_attention_item(
                    &key,
                    AttentionKind::ProbationaryLesson,
                    BrainRegion::Hippocampus,
                    &format!("Almost graduated (2/3): {title}"),
                    &format!("One more verified session win on trigger '{trigger}' graduates this lesson to Permanent Basal Ganglia."),
                    p_uid.as_deref(),
                    this_proj_root,
                    Some(store_lbl),
                    Some(item_id),
                    None,
                    score,
                    false,
                )?;
                upserted += 1;
            }
            // Auto-close any open/snoozed probationary_lesson pokes whose lesson is no longer probationary
            let proj_uid_filter = self.project_uid.clone();
            let _ = self.permanent_db.write(|conn| {
                let open_pokes: Vec<(i64, Option<i64>)> = if store_lbl == "permanent" {
                    let mut stmt = conn.prepare(
                        "SELECT id, source_item_id FROM attention_items
                         WHERE kind = 'probationary_lesson' AND source_store = 'permanent'
                           AND status IN ('open', 'snoozed', 'in_flight')",
                    )?;
                    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .filter_map(|r| r.ok())
                        .collect()
                } else if let Some(ref puid) = proj_uid_filter {
                    let mut stmt = conn.prepare(
                        "SELECT id, source_item_id FROM attention_items
                         WHERE kind = 'probationary_lesson' AND source_store = 'project'
                           AND project_uid = ?1 AND status IN ('open', 'snoozed', 'in_flight')",
                    )?;
                    stmt.query_map(params![puid], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .filter_map(|r| r.ok())
                        .collect()
                } else {
                    Vec::new()
                };
                for (poke_id, src_id_opt) in open_pokes {
                    let still_prob = src_id_opt.is_some_and(|sid| active_prob_ids.contains(&sid));
                    if !still_prob {
                        conn.execute(
                            "UPDATE attention_items SET status = 'done', updated_at = ?1 WHERE id = ?2",
                            params![now, poke_id],
                        )?;
                    }
                }
                Ok(())
            });

            // 3. Stale anchored files
            let stale_rows: Vec<(i64, String, String, Option<String>, i64)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT i.id, i.title, a.file_path, i.project_uid, a.last_checked_at
                     FROM file_anchors a
                     JOIN items i ON i.id = a.item_id
                     WHERE i.deleted_at IS NULL AND a.status IN ('stale', 'changed', 'missing')
                     LIMIT 50",
                )?;
                Ok(stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                    .filter_map(|r| r.ok())
                    .collect())
            })?;
            for (item_id, title, fpath, p_uid, checked_at) in stale_rows {
                let rec = attention::recency(checked_at, checked_at, now);
                let score = attention::score_poke(0.70, 0.75, rec);
                let key = format!("stale_anchor:{store_lbl}:{item_id}");
                self.upsert_attention_item(
                    &key,
                    AttentionKind::StaleAnchor,
                    BrainRegion::Neocortex,
                    &format!("Source file changed for memory: {title}"),
                    &format!("Anchored file '{fpath}' changed SHA-256 on disk. Re-verify or update memory #{item_id}."),
                    p_uid.as_deref(),
                    this_proj_root,
                    Some(store_lbl),
                    Some(item_id),
                    None,
                    score,
                    false,
                )?;
                upserted += 1;
            }

            // 4. Open SIM problems with missed predictions
            let sim_rows: Vec<(i64, String, String, String, i64)> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT p.id, p.code, p.root_cause, a.missed_json, p.updated_at
                     FROM sim_problems p
                     JOIN sim_attempts a ON a.problem_id = p.id
                     WHERE p.status = 'open'
                       AND a.id = (SELECT MAX(sa.id) FROM sim_attempts sa WHERE sa.problem_id = p.id)
                       AND a.missed_json != '[]' AND a.missed_json != ''
                     ORDER BY a.created_at DESC
                     LIMIT 50",
                )?;
                Ok(stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                    .filter_map(|r| r.ok())
                    .collect())
            })?;
            for (prob_id, code, root_cause, missed_json, upd) in sim_rows {
                let missed: Vec<String> = serde_json::from_str(&missed_json).unwrap_or_default();
                if missed.is_empty() {
                    continue;
                }
                let rec = attention::recency(upd, upd, now);
                let score = attention::score_poke(0.75, 0.85, rec);
                let key = format!("unresolved_sim:{store_lbl}:{prob_id}");
                self.upsert_attention_item(
                    &key,
                    AttentionKind::UnresolvedSim,
                    BrainRegion::Hippocampus,
                    &format!("Unresolved SIM {code}: {root_cause}"),
                    &format!("Previous fix missed expected targets: {}", missed.join(", ")),
                    self.project_uid.as_deref(),
                    this_proj_root,
                    Some(store_lbl),
                    Some(prob_id),
                    None,
                    score,
                    false,
                )?;
                upserted += 1;
            }
        }

        // 5. Stalled registered projects (in Permanent DB)
        let stalled_projects: Vec<(String, String, String, i64)> = self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT uid, name, root_path, last_active FROM projects ORDER BY last_active ASC LIMIT 100",
            )?;
            Ok(stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .filter_map(|r| r.ok())
                .collect())
        })?;
        let stall_cutoff = now - (stall_days * 86400.0) as i64;
        for (uid, name, root_path, last_active) in stalled_projects {
            if last_active < stall_cutoff {
                let days_idle = ((now - last_active) as f64 / 86400.0).round() as i64;
                let u = ((days_idle as f64) / (stall_days * 2.0)).clamp(0.45, 0.9);
                let score = attention::score_poke(u, 0.65, 0.4);
                let key = format!("project_stall:permanent:{uid}");
                self.upsert_attention_item(
                    &key,
                    AttentionKind::ProjectStall,
                    BrainRegion::Pfc,
                    &format!("Stalled project: {name} ({days_idle}d idle)"),
                    &format!("Project '{name}' at {root_path} has had no recorded activity for {days_idle} days."),
                    Some(&uid),
                    Some(&root_path),
                    Some("permanent"),
                    None,
                    None,
                    score,
                    false,
                )?;
                upserted += 1;
            }
        }

        if self.config.read().curiosity.enabled {
            upserted += self.scan_curiosity_gaps().unwrap_or(0);
        }

        Ok(upserted)
    }

    fn row_to_attention_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<AttentionItem> {
        Ok(AttentionItem {
            id: r.get(0)?,
            dedupe_key: r.get(1)?,
            kind: AttentionKind::from_str(&r.get::<_, String>(2)?),
            brain_region: BrainRegion::from_str(&r.get::<_, String>(3)?).unwrap_or(BrainRegion::Pfc),
            title: r.get(4)?,
            body: r.get(5)?,
            project_uid: r.get(6)?,
            project_root: r.get(7)?,
            source_store: r.get(8)?,
            source_item_id: r.get(9)?,
            due_at: r.get(10)?,
            score: r.get(11)?,
            status: AttentionStatus::from_str(&r.get::<_, String>(12)?),
            autonomy: r
                .get::<_, Option<String>>(13)?
                .map(|s| AutonomyLevel::from_str(&s)),
            last_poked_at: r.get(14)?,
            snoozed_until: r.get(15)?,
            attempt_count: r.get::<_, i64>(16)?.max(0) as u32,
            last_dispatch_result: r.get(17)?,
            created_at: r.get(18)?,
            updated_at: r.get(19)?,
        })
    }

    pub fn get_attention_poke(&self, id: i64) -> Result<Option<AttentionItem>> {
        self.permanent_db.read(|conn| {
            conn.query_row(
                "SELECT id, dedupe_key, kind, brain_region, title, body, project_uid, project_root,
                        source_store, source_item_id, due_at, score, status, autonomy,
                        last_poked_at, snoozed_until, attempt_count, last_dispatch_result,
                        created_at, updated_at
                 FROM attention_items WHERE id = ?1",
                params![id],
                Self::row_to_attention_item,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_attention_pokes(
        &self,
        status_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AttentionItem>> {
        self.permanent_db.read(|conn| {
            let mut rows = Vec::new();
            let base_sql = "SELECT id, dedupe_key, kind, brain_region, title, body, project_uid, project_root,
                                   source_store, source_item_id, due_at, score, status, autonomy,
                                   last_poked_at, snoozed_until, attempt_count, last_dispatch_result,
                                   created_at, updated_at
                            FROM attention_items";
            if st_eq_active(status_filter) {
                let mut stmt = conn.prepare(&format!("{base_sql} WHERE status IN ('in_flight', 'open') ORDER BY CASE status WHEN 'in_flight' THEN 0 ELSE 1 END, score DESC, updated_at DESC LIMIT ?1"))?;
                for r in stmt.query_map(params![limit as i64], Self::row_to_attention_item)?.flatten() {
                    rows.push(r);
                }
            } else if let Some(st) = status_filter.filter(|s| !s.trim().is_empty() && *s != "all") {
                let mut stmt = conn.prepare(&format!("{base_sql} WHERE status = ?1 ORDER BY score DESC, updated_at DESC LIMIT ?2"))?;
                for r in stmt.query_map(params![st, limit as i64], Self::row_to_attention_item)?.flatten() {
                    rows.push(r);
                }
            } else {
                let mut stmt = conn.prepare(&format!("{base_sql} ORDER BY CASE status WHEN 'open' THEN 0 WHEN 'in_flight' THEN 1 WHEN 'snoozed' THEN 2 ELSE 3 END, score DESC LIMIT ?1"))?;
                for r in stmt.query_map(params![limit as i64], Self::row_to_attention_item)?.flatten() {
                    rows.push(r);
                }
            }
            Ok(rows)
        })
    }

    pub fn list_open_curiosity_pokes(&self, limit: usize) -> Result<Vec<AttentionItem>> {
        self.permanent_db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, dedupe_key, kind, brain_region, title, body, project_uid, project_root,
                        source_store, source_item_id, due_at, score, status, autonomy,
                        last_poked_at, snoozed_until, attempt_count, last_dispatch_result,
                        created_at, updated_at
                 FROM attention_items
                 WHERE kind = 'curiosity_gap' AND status = 'open'
                 ORDER BY updated_at DESC, score DESC
                 LIMIT ?1",
            )?;
            let rows: Vec<AttentionItem> = stmt
                .query_map(params![limit.max(1) as i64], Self::row_to_attention_item)?
                .flatten()
                .collect();
            Ok(rows)
        })
    }

    pub fn pending_attention_pokes(
        &self,
        limit: usize,
        respect_quiet_hours: bool,
        mark_poked: bool,
    ) -> Result<Vec<AttentionItem>> {
        let now = Utc::now().timestamp();
        let cfg = self.config.read().attention.clone();
        if !cfg.enabled {
            return Ok(Vec::new());
        }
        let quiet = respect_quiet_hours
            && attention::in_quiet_hours(
                attention::local_hour(now),
                cfg.quiet_hours.start_hour,
                cfg.quiet_hours.end_hour,
            );
        let cadence_secs = (cfg.cadence_hours.max(0.05) * 3600.0) as i64;

        let all = self.list_attention_pokes(None, 200)?;
        let mut due: Vec<AttentionItem> = Vec::new();
        for mut item in all {
            match item.status {
                AttentionStatus::Done | AttentionStatus::InFlight => continue,
                AttentionStatus::Snoozed => {
                    if item.snoozed_until.is_some_and(|u| u > now) {
                        continue;
                    }
                    item.status = AttentionStatus::Open;
                }
                AttentionStatus::Open => {}
            }
            if item.score < cfg.threshold {
                continue;
            }
            if let Some(last) = item.last_poked_at {
                if now - last < cadence_secs {
                    continue;
                }
            }
            if quiet {
                let urgent_override = item.due_at.is_some_and(|d| d <= now + 86400);
                if !urgent_override {
                    continue;
                }
            }
            due.push(item);
        }
        due.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        due.truncate(limit);

        if mark_poked && !due.is_empty() {
            let ids: Vec<i64> = due.iter().map(|d| d.id).collect();
            self.permanent_db.write(|conn| {
                for id in ids {
                    conn.execute(
                        "UPDATE attention_items SET last_poked_at = ?1, status = 'open', updated_at = ?1 WHERE id = ?2",
                        params![now, id],
                    )?;
                }
                Ok(())
            })?;
        }
        Ok(due)
    }

    /// Return all open (and expired-snoozed) items currently in the Attention queue,
    /// bypassing `attention.enabled`, score threshold, cadence cooldown, and quiet hours.
    pub fn queued_attention_pokes(&self, limit: usize) -> Result<Vec<AttentionItem>> {
        let now = Utc::now().timestamp();
        let all = self.list_attention_pokes(None, 200)?;
        let mut queued: Vec<AttentionItem> = Vec::new();
        for mut item in all {
            match item.status {
                AttentionStatus::Done | AttentionStatus::InFlight => continue,
                AttentionStatus::Snoozed => {
                    if item.snoozed_until.is_some_and(|u| u > now) {
                        continue;
                    }
                    item.status = AttentionStatus::Open;
                }
                AttentionStatus::Open => {}
            }
            queued.push(item);
        }
        queued.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        queued.truncate(limit.max(1));
        Ok(queued)
    }

    pub fn resolve_attention_poke(
        &self,
        id: i64,
        status: AttentionStatus,
        snooze_hours: Option<f64>,
        note: Option<&str>,
    ) -> Result<AttentionItem> {
        let now = Utc::now().timestamp();
        let snooze_until = if status == AttentionStatus::Snoozed {
            let hrs = snooze_hours.unwrap_or(20.0).max(0.1);
            Some(now + (hrs * 3600.0) as i64)
        } else {
            None
        };
        let item = self.permanent_db.write(|conn| {
            let changed = conn.execute(
                "UPDATE attention_items
                 SET status = ?1, snoozed_until = ?2,
                     last_dispatch_result = COALESCE(?3, last_dispatch_result),
                     updated_at = ?4
                 WHERE id = ?5",
                params![status.as_str(), snooze_until, note, now, id],
            )?;
            if changed == 0 {
                anyhow::bail!("Attention poke #{id} not found");
            }
            conn.query_row(
                "SELECT id, dedupe_key, kind, brain_region, title, body, project_uid, project_root,
                        source_store, source_item_id, due_at, score, status, autonomy,
                        last_poked_at, snoozed_until, attempt_count, last_dispatch_result,
                        created_at, updated_at
                 FROM attention_items WHERE id = ?1",
                params![id],
                Self::row_to_attention_item,
            )
            .map_err(Into::into)
        })?;

        if status == AttentionStatus::Done && item.kind == AttentionKind::CuriosityGap {
            self.mark_curiosity_source_resolved(&item, now);
        }

        Ok(item)
    }

    fn mark_curiosity_source_resolved(&self, item: &AttentionItem, now: i64) {
        if item.kind != AttentionKind::CuriosityGap {
            return;
        }
        if let (Some(store_lbl), Some(src_id)) = (&item.source_store, item.source_item_id) {
            let target = if store_lbl == "project" && self.project_db.is_some() {
                StoreTarget::Project
            } else {
                StoreTarget::Permanent
            };
            if let Ok(db) = self.target_db(target) {
                let _ = db.write(|conn| {
                    let meta_s: Option<String> = conn
                        .query_row(
                            "SELECT metadata_json FROM items WHERE id = ?1",
                            params![src_id],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if let Some(ms) = meta_s {
                        let mut val: Value =
                            serde_json::from_str(&ms).unwrap_or_else(|_| serde_json::json!({}));
                        if let Some(obj) = val.as_object_mut() {
                            obj.insert("curiosity_resolved".into(), serde_json::json!(true));
                            obj.insert("curiosity_resolved_at".into(), serde_json::json!(now));
                        }
                        conn.execute(
                            "UPDATE items SET metadata_json = ?1, updated_at = ?2 WHERE id = ?3",
                            params![val.to_string(), now, src_id],
                        )?;
                    }
                    Ok(())
                });
            }
        }
    }

    pub fn clear_attention_pokes(&self) -> Result<usize> {
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            let changed = conn.execute(
                "UPDATE attention_items
                 SET status = 'done', updated_at = ?1, last_dispatch_result = COALESCE(last_dispatch_result, 'Cleared via HUD')
                 WHERE status IN ('open', 'in_flight', 'snoozed')",
                params![now],
            )?;
            Ok(changed)
        })
    }

    pub fn mark_attention_in_flight(&self, id: i64) -> Result<bool> {
        self.mark_attention_in_flight_with_options(id, false)
    }

    pub fn mark_attention_in_flight_with_options(
        &self,
        id: i64,
        ignore_max_attempts: bool,
    ) -> Result<bool> {
        let now = Utc::now().timestamp();
        let max_attempts = self.config.read().attention.max_attempts.max(1) as i64;
        self.permanent_db.write(|conn| {
            let changed = if ignore_max_attempts {
                conn.execute(
                    "UPDATE attention_items
                     SET status = 'in_flight', attempt_count = attempt_count + 1, updated_at = ?1
                     WHERE id = ?2 AND status IN ('open', 'snoozed')",
                    params![now, id],
                )?
            } else {
                conn.execute(
                    "UPDATE attention_items
                     SET status = 'in_flight', attempt_count = attempt_count + 1, updated_at = ?1
                     WHERE id = ?2 AND status = 'open' AND attempt_count < ?3",
                    params![now, id, max_attempts],
                )?
            };
            Ok(changed == 1)
        })
    }

    pub fn finish_attention_dispatch(&self, id: i64, result: &AttentionDispatchResult) -> Result<()> {
        let now = Utc::now().timestamp();
        let auto_done = !result.dry_run && result.launched && result.error.is_none();
        let summary = if let Some(ref err) = result.error {
            format!("{}: error: {err}", result.executor)
        } else {
            format!(
                "{} (dry_run={}, launched={}): {}",
                result.executor,
                result.dry_run,
                result.launched,
                result.output_excerpt.as_deref().unwrap_or(&result.command_preview)
            )
        };
        let status_sql = if auto_done {
            "UPDATE attention_items
             SET status = CASE WHEN status IN ('snoozed', 'dismissed') THEN status ELSE 'done' END,
                 last_poked_at = CASE WHEN ?1 = 0 THEN ?2 ELSE last_poked_at END,
                 last_dispatch_result = ?3,
                 updated_at = ?2
             WHERE id = ?4"
        } else {
            "UPDATE attention_items
             SET status = CASE WHEN status IN ('done', 'snoozed', 'dismissed') THEN status ELSE 'open' END,
                 last_poked_at = CASE WHEN ?1 = 0 THEN ?2 ELSE last_poked_at END,
                 last_dispatch_result = ?3,
                 updated_at = ?2
             WHERE id = ?4"
        };
        self.permanent_db.write(|conn| {
            conn.execute(
                status_sql,
                params![if result.dry_run { 1i64 } else { 0i64 }, now, summary, id],
            )?;
            Ok(())
        })?;
        if auto_done {
            if let Ok(Some(item)) = self.get_attention_poke(id) {
                if item.status == AttentionStatus::Done && item.kind == AttentionKind::CuriosityGap {
                    self.mark_curiosity_source_resolved(&item, now);
                }
            }
        }
        Ok(())
    }


    pub fn set_attention_autonomy(&self, id: i64, autonomy: AutonomyLevel) -> Result<()> {
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            conn.execute(
                "UPDATE attention_items SET autonomy = ?1, updated_at = ?2 WHERE id = ?3",
                params![autonomy.as_str(), now, id],
            )?;
            Ok(())
        })
    }

    pub fn mark_attention_poked(&self, id: i64) -> Result<()> {
        let now = Utc::now().timestamp();
        self.permanent_db.write(|conn| {
            conn.execute(
                "UPDATE attention_items SET last_poked_at = ?1, status = 'open', updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            Ok(())
        })
    }

    /// Re-open any `in_flight` pokes left behind if the server restarted mid-run.
    pub fn recover_stale_in_flight_pokes(&self) -> Result<usize> {
        self.recover_orphaned_in_flight_pokes(&[], 0)
    }

    /// Re-open `in_flight` pokes whose IDs are no longer active and whose `updated_at`
    /// is at least `min_age_secs` old.
    pub fn recover_orphaned_in_flight_pokes(
        &self,
        active_ids: &[i64],
        min_age_secs: i64,
    ) -> Result<usize> {
        let now = Utc::now().timestamp();
        let cutoff = now - min_age_secs.max(0);
        let active_set: HashSet<i64> = active_ids.iter().copied().collect();
        self.permanent_db.write(|conn| {
            let stale_ids: Vec<i64> = {
                let mut stmt = conn.prepare(
                    "SELECT id FROM attention_items
                     WHERE status = 'in_flight' AND updated_at <= ?1",
                )?;
                let rows = stmt
                    .query_map(params![cutoff], |r| r.get::<_, i64>(0))?
                    .filter_map(|r| r.ok())
                    .filter(|id| !active_set.contains(id))
                    .collect();
                rows
            };
            let mut changed = 0usize;
            for id in stale_ids {
                changed += conn.execute(
                    "UPDATE attention_items
                     SET status = 'open',
                         last_dispatch_result = COALESCE(last_dispatch_result, 'Interrupted by server restart — ready to run'),
                         updated_at = ?1
                     WHERE id = ?2 AND status = 'in_flight'",
                    params![now, id],
                )?;
            }
            Ok(changed)
        })
    }

}

fn st_eq_active(status_filter: Option<&str>) -> bool {
    status_filter.is_some_and(|s| s.trim().eq_ignore_ascii_case("active"))
}
