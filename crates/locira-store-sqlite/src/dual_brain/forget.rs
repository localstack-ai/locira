use super::*;

impl DualBrainStore {
    /// Scan active items for system/harness contamination and optionally soft-delete matches.
    pub fn scan_system_noise(
        &self,
        brain_id: &str,
        brain_description: &str,
        domain_keywords: &[String],
        dry_run: bool,
    ) -> Result<Vec<Value>> {
        let now = Utc::now().timestamp();
        let mut matches: Vec<Value> = Vec::new();
        let mut cleaned_perm_ids: Vec<i64> = Vec::new();
        let mut cleaned_proj_ids: Vec<i64> = Vec::new();

        for target in [StoreTarget::Permanent, StoreTarget::Project] {
            let Ok(db) = self.target_db(target) else {
                continue;
            };
            let store_lbl = target.as_str();
            let mut to_delete: Vec<i64> = Vec::new();
            db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, title, COALESCE(content, ''), brain_region, origin
                     FROM items
                     WHERE deleted_at IS NULL
                     ORDER BY id DESC",
                )?;
                let mut rows = stmt.query([])?;
                while let Some(r) = rows.next()? {
                    let id: i64 = r.get(0)?;
                    let title: String = r.get(1)?;
                    let content: String = r.get(2)?;
                    let brain_region: String = r.get(3)?;
                    let origin: String = r.get(4)?;
                    if let Some(reason) = locira_core::contamination::detect_system_contamination(
                        &title,
                        &content,
                        brain_id,
                        brain_description,
                        domain_keywords,
                    ) {
                        to_delete.push(id);
                        matches.push(serde_json::json!({
                            "id": id,
                            "title": title,
                            "brain_region": brain_region,
                            "origin": origin,
                            "store": store_lbl,
                            "reason": reason,
                        }));
                    }
                }
                Ok(())
            })?;

            if !dry_run && !to_delete.is_empty() {
                db.write(|conn| {
                    for id in &to_delete {
                        conn.execute(
                            "UPDATE items SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
                            params![now, id],
                        )?;
                    }
                    Ok(())
                })?;
                for id in &to_delete {
                    db.slab_remove_text(*id);
                    db.slab_remove_visual(*id);
                }
                if target == StoreTarget::Permanent {
                    cleaned_perm_ids.extend(to_delete);
                } else {
                    cleaned_proj_ids.extend(to_delete);
                }
            }
        }

        if !dry_run && (!cleaned_perm_ids.is_empty() || !cleaned_proj_ids.is_empty()) {
            let _ = self.permanent_db.write(|conn| {
                for id in &cleaned_perm_ids {
                    conn.execute(
                        "UPDATE attention_items
                         SET status = 'done', last_dispatch_result = 'Cleaned system noise', updated_at = ?1
                         WHERE status != 'done' AND source_item_id = ?2 AND COALESCE(source_store, 'permanent') = 'permanent'",
                        params![now, id],
                    )?;
                }
                for id in &cleaned_proj_ids {
                    conn.execute(
                        "UPDATE attention_items
                         SET status = 'done', last_dispatch_result = 'Cleaned system noise', updated_at = ?1
                         WHERE status != 'done' AND source_item_id = ?2 AND source_store = 'project'",
                        params![now, id],
                    )?;
                }
                Ok(())
            });
        }

        Ok(matches)
    }

    fn is_safe_thumb_path(&self, raw_path: &str) -> Option<PathBuf> {
        let p = PathBuf::from(raw_path);
        let perm_thumbs = self.permanent_dir.join("thumbs");
        let home_thumbs = self.locira_home.join("media");
        let proj_thumbs = self.project_dir.as_ref().map(|d| d.join("thumbs"));
        let proj_media = self.project_dir.as_ref().map(|d| d.join("media"));
        let allowed = p.starts_with(&perm_thumbs)
            || p.starts_with(&home_thumbs)
            || proj_thumbs.as_ref().map(|b| p.starts_with(b)).unwrap_or(false)
            || proj_media.as_ref().map(|b| p.starts_with(b)).unwrap_or(false);
        if allowed && p.is_file() {
            Some(p)
        } else {
            None
        }
    }

    fn hard_delete_item_tx(conn: &Connection, item_id: i64) -> Result<()> {
        let _ = conn.execute("DELETE FROM items_fts WHERE rowid = ?1", params![item_id]);
        conn.execute("DELETE FROM vec_text WHERE item_id = ?1", params![item_id])?;
        conn.execute("DELETE FROM vec_text_bin WHERE item_id = ?1", params![item_id])?;
        conn.execute("DELETE FROM vec_visual WHERE item_id = ?1", params![item_id])?;
        conn.execute(
            "DELETE FROM edges WHERE src_id = ?1 OR dst_id = ?1",
            params![item_id],
        )?;
        conn.execute(
            "DELETE FROM belief_triples WHERE item_id = ?1",
            params![item_id],
        )?;
        conn.execute(
            "DELETE FROM evidence_log WHERE lesson_id = ?1",
            params![item_id],
        )?;
        conn.execute("DELETE FROM lessons WHERE item_id = ?1", params![item_id])?;
        conn.execute(
            "DELETE FROM file_anchors WHERE item_id = ?1",
            params![item_id],
        )?;
        conn.execute(
            "DELETE FROM session_deliveries WHERE item_id = ?1",
            params![item_id],
        )?;
        conn.execute(
            "DELETE FROM feedback_events WHERE item_id = ?1",
            params![item_id],
        )?;
        conn.execute(
            "DELETE FROM media_assets WHERE item_id = ?1",
            params![item_id],
        )?;
        conn.execute("DELETE FROM items WHERE id = ?1", params![item_id])?;
        Ok(())
    }

    /// Mark any open attention items referencing a deleted memory as done.
    pub fn close_attention_for_item(&self, source_item_id: i64, source_store: &str, reason: &str) {
        let now = Utc::now().timestamp();
        let _ = self.permanent_db.write(|conn| {
            conn.execute(
                "UPDATE attention_items
                 SET status = 'done', last_dispatch_result = ?1, updated_at = ?2
                 WHERE status != 'done' AND source_item_id = ?3 AND COALESCE(source_store, 'permanent') = ?4",
                params![reason, now, source_item_id, source_store],
            )?;
            Ok(())
        });
    }

    /// Resolve an item by numeric ID or UID string in a store, even if soft-deleted.
    pub fn resolve_item_any_state(
        &self,
        target: StoreTarget,
        id_or_uid: &str,
    ) -> Result<Option<(i64, String, String, Option<i64>)>> {
        let db = self.target_db(target)?;
        let trimmed = id_or_uid.trim();
        let numeric_id = trimmed.parse::<i64>().ok();
        db.read(|conn| {
            let row = if let Some(nid) = numeric_id {
                conn.query_row(
                    "SELECT id, uid, title, deleted_at FROM items WHERE id = ?1 OR uid = ?2 LIMIT 1",
                    params![nid, trimmed],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?
            } else {
                conn.query_row(
                    "SELECT id, uid, title, deleted_at FROM items WHERE uid = ?1 LIMIT 1",
                    params![trimmed],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?
            };
            Ok(row)
        })
    }

    /// Forget (soft-delete or hard-purge) a memory item by ID or UID.
    pub fn forget_item(
        &self,
        target: StoreTarget,
        id_or_uid: &str,
        hard: bool,
    ) -> Result<Option<ForgetReport>> {
        let Some((item_id, uid, title, _deleted_at)) =
            self.resolve_item_any_state(target, id_or_uid)?
        else {
            return Ok(None);
        };
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp_millis();
        let mut thumbs_removed = 0usize;

        if !hard {
            db.write(|conn| {
                let tx = conn.transaction()?;
                tx.execute(
                    "UPDATE items SET deleted_at = COALESCE(deleted_at, ?1), updated_at = ?1 WHERE id = ?2",
                    params![now, item_id],
                )?;
                let _ = tx.execute("DELETE FROM items_fts WHERE rowid = ?1", params![item_id]);
                tx.commit()?;
                Ok(())
            })?;
            db.slab_remove_text(item_id);
            db.slab_remove_visual(item_id);
        } else {
            let thumb_paths: Vec<String> = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT COALESCE(thumb_path, '') FROM media_assets WHERE item_id = ?1",
                )?;
                let rows = stmt.query_map(params![item_id], |r| r.get::<_, String>(0))?;
                Ok(rows.filter_map(|r| r.ok()).filter(|s| !s.is_empty()).collect())
            })?;

            db.write(|conn| {
                let tx = conn.transaction()?;
                Self::hard_delete_item_tx(&tx, item_id)?;
                tx.commit()?;
                let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
                Ok(())
            })?;
            db.slab_remove_text(item_id);
            db.slab_remove_visual(item_id);

            for tp in thumb_paths {
                if let Some(safe) = self.is_safe_thumb_path(&tp) {
                    if std::fs::remove_file(&safe).is_ok() {
                        thumbs_removed += 1;
                    }
                }
            }
        }

        Ok(Some(ForgetReport {
            store: target.as_str().into(),
            item_id,
            uid,
            title,
            hard,
            thumbs_removed,
        }))
    }

    /// Restore a soft-deleted memory back into active FTS + vector slabs.
    pub fn restore_item(&self, target: StoreTarget, id_or_uid: &str) -> Result<bool> {
        let Some((item_id, _uid, _title, deleted_at)) =
            self.resolve_item_any_state(target, id_or_uid)?
        else {
            return Ok(false);
        };
        if deleted_at.is_none() {
            return Ok(true);
        }
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp_millis();
        let (sens, text_opt, vis_opt): (String, Option<(Vec<i8>, String)>, Option<(Vec<i8>, String)>) =
            db.write(|conn| {
                let tx = conn.transaction()?;
                tx.execute(
                    "UPDATE items SET deleted_at = NULL, updated_at = ?1 WHERE id = ?2",
                    params![now, item_id],
                )?;
                let (title, content, summary_l1, sens): (String, String, String, String) = tx
                    .query_row(
                        "SELECT title, COALESCE(content, ''), COALESCE(summary_l1, ''), sensitivity
                         FROM items WHERE id = ?1",
                        params![item_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )?;
                let (ocr, tr): (String, String) = tx
                    .query_row(
                        "SELECT COALESCE(ocr_text, ''), COALESCE(transcript_text, '')
                         FROM media_assets WHERE item_id = ?1 LIMIT 1",
                        params![item_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?
                    .unwrap_or_default();
                tx.execute(
                    "INSERT OR REPLACE INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![item_id, title, content, summary_l1, ocr, tr],
                )?;
                let vt: Option<(Vec<u8>, String)> = tx
                    .query_row(
                        "SELECT embedding, COALESCE(model_id, '') FROM vec_text WHERE item_id = ?1",
                        params![item_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                let vv: Option<(Vec<u8>, String)> = tx
                    .query_row(
                        "SELECT embedding, COALESCE(model_id, '') FROM vec_visual WHERE item_id = ?1",
                        params![item_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                tx.commit()?;
                Ok((
                    sens,
                    vt.map(|(b, m)| (bytes_to_i8_vec(&b), m)),
                    vv.map(|(b, m)| (bytes_to_i8_vec(&b), m)),
                ))
            })?;
        let is_priv = sens != "normal";
        if let Some((v, m)) = text_opt {
            db.slab_upsert_text(item_id, &v, is_priv, &m);
        }
        if let Some((v, m)) = vis_opt {
            db.slab_upsert_visual(item_id, &v, is_priv, &m);
        }
        Ok(true)
    }

    pub fn list_trash(
        &self,
        target: Option<StoreTarget>,
        limit: usize,
    ) -> Result<Vec<TrashItemDto>> {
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
            let Ok(db) = self.target_db(t) else {
                continue;
            };
            let store_lbl = t.as_str().to_string();
            let rows = db.read(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, uid, kind, title, brain_region, deleted_at, updated_at
                     FROM items
                     WHERE deleted_at IS NOT NULL
                     ORDER BY deleted_at DESC
                     LIMIT ?1",
                )?;
                let mapped = stmt.query_map(params![limit as i64], |r| {
                    Ok(TrashItemDto {
                        id: r.get(0)?,
                        uid: r.get(1)?,
                        store: store_lbl.clone(),
                        kind: r.get(2)?,
                        title: r.get(3)?,
                        brain_region: r.get(4)?,
                        deleted_at: r.get(5)?,
                        updated_at: r.get(6)?,
                    })
                })?;
                Ok(mapped.filter_map(|r| r.ok()).collect::<Vec<_>>())
            })?;
            out.extend(rows);
        }
        out.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
        out.truncate(limit);
        Ok(out)
    }

    pub fn purge_trash(&self, target: StoreTarget, older_than_days: u64) -> Result<usize> {
        let db = self.target_db(target)?;
        let now = Utc::now().timestamp_millis();
        let cutoff = if older_than_days == 0 {
            i64::MAX
        } else {
            now.saturating_sub((older_than_days as i64).saturating_mul(86_400_000))
        };
        let targets: Vec<(i64, Option<String>)> = db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT i.id, m.thumb_path
                 FROM items i
                 LEFT JOIN media_assets m ON m.item_id = i.id
                 WHERE i.deleted_at IS NOT NULL AND i.deleted_at <= ?1",
            )?;
            let mapped = stmt.query_map(params![cutoff], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(mapped.filter_map(|r| r.ok()).collect())
        })?;
        if targets.is_empty() {
            return Ok(0);
        }
        let ids: Vec<i64> = targets.iter().map(|(id, _)| *id).collect();
        let count = ids.len();
        db.write(|conn| {
            let tx = conn.transaction()?;
            for &id in &ids {
                Self::hard_delete_item_tx(&tx, id)?;
            }
            tx.commit()?;
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
            Ok(())
        })?;
        for (id, tp_opt) in targets {
            db.slab_remove_text(id);
            db.slab_remove_visual(id);
            if let Some(tp) = tp_opt {
                if let Some(safe) = self.is_safe_thumb_path(&tp) {
                    let _ = std::fs::remove_file(&safe);
                }
            }
        }
        Ok(count)
    }
}
