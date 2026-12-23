use super::*;
use locira_core::ambient::distill_ambient_chunk;
use locira_core::researcher::LeadResearcher;
use locira_core::types::{AmbientExtraction, RecallDepth, RecallRequest};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbientWatchSummary {
    pub files_scanned: usize,
    pub extracted: usize,
    pub stored: usize,
    pub superseded: usize,
    pub deduplicated: usize,
    pub links_created: usize,
    pub dry_run: bool,
    pub previews: Vec<AmbientExtraction>,
}

#[derive(Debug, Clone)]
pub enum AmbientIngestAction {
    Stored {
        item_id: i64,
        brain_region: BrainRegion,
        links_created: usize,
    },
    Superseded {
        new_id: i64,
        old_id: i64,
        brain_region: BrainRegion,
        links_created: usize,
    },
    Deduplicated {
        item_id: i64,
    },
    Skipped,
}

fn normalized_tokens(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() >= 3 && !locira_core::is_english_stopword(s))
        .collect()
}

fn token_jaccard(a: &str, b: &str) -> f64 {
    let ta = normalized_tokens(a);
    let tb = normalized_tokens(b);
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn parse_ambient_kind(sig: &AmbientExtraction) -> ItemKind {
    match sig.kind.trim().to_ascii_lowercase().as_str() {
        "rule" => ItemKind::Rule,
        "fact" => ItemKind::Fact,
        "warning" => ItemKind::Warning,
        "decision" => ItemKind::Decision,
        "comet" => ItemKind::Comet,
        "lesson" | "playbook" => ItemKind::Rule,
        "episode" => ItemKind::Fact,
        _ => ItemKind::from_str(&sig.kind).unwrap_or(ItemKind::Fact),
    }
}

fn parse_ambient_region(sig: &AmbientExtraction, kind: ItemKind) -> Option<BrainRegion> {
    match sig
        .brain_region
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("pfc") => Some(BrainRegion::Pfc),
        Some("neocortex") => Some(BrainRegion::Neocortex),
        Some("amygdala") => Some(BrainRegion::Amygdala),
        _ => match kind {
            ItemKind::Warning => Some(BrainRegion::Amygdala),
            ItemKind::Rule | ItemKind::Decision | ItemKind::Comet => Some(BrainRegion::Pfc),
            _ => Some(BrainRegion::Neocortex),
        },
    }
}

impl DualBrainStore {
    /// Unified everyday-learner ingestion path with recall + vector duplicate detection:
    /// - `score >= dedup_threshold` -> exact match bumps `last_accessed` (dedup);
    ///   otherwise supersedes the old item with `EdgeRel::Supersedes`.
    /// - `0.65 <= score < dedup_threshold` -> gentle high-precision `relates_to` link (up to 2).
    /// - Always stamps `ambient_distilled: true` and `protect_fresh: true` so fresh cards keep
    ///   `trust_score = 1.0`, `decay_score = 0.0`, and their routed `pfc`/`neocortex`/`amygdala` region.
    pub async fn ingest_ambient_extraction(
        self: &Arc<Self>,
        researcher: Option<&LeadResearcher>,
        infer: &dyn InferenceProvider,
        sig: &AmbientExtraction,
        cfg: &LociraConfig,
    ) -> Result<AmbientIngestAction> {
        if sig.is_poke && !cfg.ambient.auto_extract_pokes {
            return Ok(AmbientIngestAction::Skipped);
        }
        if sig.is_lesson && !cfg.ambient.auto_extract_lessons {
            return Ok(AmbientIngestAction::Skipped);
        }

        let target = if self.project_db.is_some() {
            StoreTarget::Project
        } else {
            StoreTarget::Permanent
        };
        let store_kind = match target {
            StoreTarget::Permanent => StoreKind::Permanent,
            StoreTarget::Project => StoreKind::Project,
        };
        let kind = parse_ambient_kind(sig);
        let region_override = parse_ambient_region(sig, kind);

        let full_text = format!("{}\n{}", sig.title, sig.content);
        let vec_text = infer
            .embed_text_batch(&[full_text.as_str()])
            .await
            .ok()
            .and_then(|mut v| v.pop());

        // Gather active candidates via recall + direct vector search for dedup & gentle linking.
        #[derive(Clone)]
        struct MatchCand {
            id: i64,
            score: f64,
            title: String,
            content: String,
            content_hash: String,
        }
        let mut cands: HashMap<i64, MatchCand> = HashMap::new();

        if let Some(res) = researcher {
            if let Ok(brief) = res
                .recall(&RecallRequest {
                    query: format!("{} {}", sig.title, sig.content),
                    depth: RecallDepth::Fast,
                    token_budget: 1500,
                    include_cross_project: false,
                    include_private: false,
                    include_history: false,
                    source_label: Some("ambient_dedup".into()),
                    ..Default::default()
                })
                .await
            {
                for m in brief.memories.into_iter().chain(brief.warnings.into_iter()) {
                    if m.store != target || m.freshness == Freshness::Superseded {
                        continue;
                    }
                    let s = m.score.max(m.breakdown.vec_text);
                    cands
                        .entry(m.id)
                        .and_modify(|prev| {
                            if s > prev.score {
                                prev.score = s;
                            }
                        })
                        .or_insert(MatchCand {
                            id: m.id,
                            score: s,
                            title: m.title,
                            content: m.content,
                            content_hash: m.content_hash,
                        });
                }
            }
        }

        if let Some(ref vt) = vec_text {
            if let Ok(hits) =
                StorageBackend::query_vec_text(self.as_ref(), store_kind, &vt.0, 10, false).await
            {
                let mut missing_keys = Vec::new();
                let mut hit_scores: HashMap<i64, f64> = HashMap::new();
                for h in hits {
                    let s = h.score as f64;
                    hit_scores.insert(h.item_id, s);
                    if let Some(prev) = cands.get_mut(&h.item_id) {
                        if s > prev.score {
                            prev.score = s;
                        }
                    } else {
                        missing_keys.push((store_kind, h.item_id));
                    }
                }
                if !missing_keys.is_empty() {
                    if let Ok(hydrated) =
                        StorageBackend::hydrate_items(self.as_ref(), &missing_keys, false).await
                    {
                        for it in hydrated {
                            if it.store != target
                                || it.freshness == Freshness::Superseded
                                || it.tier == "archived"
                                || it.valid_until.is_some()
                            {
                                continue;
                            }
                            let s = hit_scores.get(&it.id).copied().unwrap_or(0.0);
                            cands.insert(
                                it.id,
                                MatchCand {
                                    id: it.id,
                                    score: s,
                                    title: it.title,
                                    content: it.content,
                                    content_hash: it.content_hash,
                                },
                            );
                        }
                    }
                }
            }
        }

        let mut ranked: Vec<MatchCand> = cands
            .into_values()
            .map(|mut c| {
                let cand_text = format!("{}\n{}", c.title, c.content);
                let jac = token_jaccard(&full_text, &cand_text);
                // Guard against hash-embedding false positives by keeping cosine/recall strong
                // while also boosting true lexical paraphrases via token Jaccard.
                c.score = c.score.max(jac);
                c
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let clean_title = scrub_secrets(&sig.title);
        let clean_content = scrub_secrets(&sig.content);
        let new_hash = str_sha256(&format!("{clean_title}\n{clean_content}"));
        let metadata_json = serde_json::json!({
            "ambient_distilled": true,
            "protect_fresh": true,
            "source_agent": sig.agent,
            "signal_type": sig.signal_type,
            "distilled_by_llm": sig.distilled_by_llm,
        })
        .to_string();

        let req = RememberRequest {
            kind,
            modality: Modality::Text,
            origin: Origin::AgentInferred,
            title: clean_title.clone(),
            content: clean_content.clone(),
            permanent: target == StoreTarget::Permanent,
            topic_path: sig
                .topic_path
                .clone()
                .or_else(|| Some(format!("ambient/{}", sig.agent))),
            project_uid: None,
            agent_id: Some(sig.agent.clone()),
            branch: None,
            pinned: false,
            ephemeral: sig.is_poke && sig.due_at.is_some(),
            event_time: sig.due_at,
            expires_at: None,
            sensitivity: Sensitivity::Normal,
            file_anchors: vec![],
            region_override,
            metadata_json: Some(metadata_json),
        };

        let dedup_thr = cfg.ambient.dedup_threshold.clamp(0.50, 0.99);
        let mut links_created = 0usize;

        let action = if let Some(top) = ranked.first().filter(|c| c.score >= dedup_thr) {
            let exact_match = top.content_hash == new_hash
                || (top.title.trim().eq_ignore_ascii_case(clean_title.trim())
                    && top.content.trim().eq_ignore_ascii_case(clean_content.trim()));
            if exact_match {
                let db = self.target_db(target)?;
                let now = Utc::now().timestamp();
                let _ = db.write(|conn| {
                    conn.execute(
                        "UPDATE items SET access_count = access_count + 1, last_accessed = ?1, updated_at = ?1 WHERE id = ?2",
                        params![now, top.id],
                    )?;
                    Ok(())
                });
                AmbientIngestAction::Deduplicated { item_id: top.id }
            } else {
                let (new_id, _, region, did_sup) =
                    self.supersede_item_with_request(target, top.id, &req, vec_text.as_ref())?;
                if !did_sup {
                    AmbientIngestAction::Deduplicated { item_id: new_id }
                } else {
                    for neigh in ranked
                        .iter()
                        .filter(|c| {
                            c.id != new_id
                                && c.id != top.id
                                && c.score >= 0.65
                                && c.score < dedup_thr
                        })
                        .take(2)
                    {
                        if self
                            .link_items(
                                target,
                                new_id,
                                neigh.id,
                                EdgeRel::RelatesTo,
                                neigh.score.clamp(0.65, 0.84),
                                "ambient",
                            )
                            .is_ok()
                        {
                            links_created += 1;
                        }
                    }
                    AmbientIngestAction::Superseded {
                        new_id,
                        old_id: top.id,
                        brain_region: region,
                        links_created,
                    }
                }
            }
        } else {
            let (_, new_id, _, region) = self.remember(&req, vec_text.as_ref(), None)?;
            for neigh in ranked
                .iter()
                .filter(|c| c.id != new_id && c.score >= 0.65 && c.score < dedup_thr)
                .take(2)
            {
                if self
                    .link_items(
                        target,
                        new_id,
                        neigh.id,
                        EdgeRel::RelatesTo,
                        neigh.score.clamp(0.65, 0.84),
                        "ambient",
                    )
                    .is_ok()
                {
                    links_created += 1;
                }
            }
            AmbientIngestAction::Stored {
                item_id: new_id,
                brain_region: region,
                links_created,
            }
        };

        if sig.is_poke && cfg.ambient.auto_extract_pokes {
            let _ = self.scan_attention_pokes();
        }

        Ok(action)
    }

    /// Unified single-pass watcher tick used by both the background server watcher
    /// and `locira watch` CLI (including `--once --dry-run`).
    pub async fn run_ambient_watch_once(
        self: &Arc<Self>,
        researcher: Option<&LeadResearcher>,
        infer: &dyn InferenceProvider,
        files: &[(String, PathBuf)],
        dry_run: bool,
    ) -> Result<AmbientWatchSummary> {
        let cfg = self.config.read().clone();
        let mut summary = AmbientWatchSummary {
            files_scanned: 0,
            extracted: 0,
            stored: 0,
            superseded: 0,
            deduplicated: 0,
            links_created: 0,
            dry_run,
            previews: Vec::new(),
        };

        for (ag, fpath) in files {
            let Ok(bytes) = std::fs::read(fpath) else {
                continue;
            };
            summary.files_scanned += 1;
            let key = fpath.to_string_lossy().to_string();
            let mut offset = self.get_ambient_cursor(&key).unwrap_or(0) as usize;
            // Handle rotated or truncated transcript files
            if bytes.len() < offset {
                offset = 0;
            }
            if offset >= bytes.len() {
                continue;
            }

            let mut slice_end = (offset + cfg.ambient.max_bytes_per_tick).min(bytes.len());
            // Back up to last newline so JSONL lines are never split mid-object.
            if slice_end < bytes.len() {
                if let Some(rel_nl) = bytes[offset..slice_end].iter().rposition(|&b| b == b'\n') {
                    slice_end = offset + rel_nl + 1;
                }
            }

            let chunk = String::from_utf8_lossy(&bytes[offset..slice_end]);
            let signals = distill_ambient_chunk(ag, &chunk, &cfg.ambient, &cfg.sleep).await;
            summary.extracted += signals.len();

            if dry_run {
                summary.previews.extend(signals);
                continue;
            }

            for sig in &signals {
                match self
                    .ingest_ambient_extraction(researcher, infer, sig, &cfg)
                    .await
                {
                    Ok(AmbientIngestAction::Stored { links_created, .. }) => {
                        summary.stored += 1;
                        summary.links_created += links_created;
                    }
                    Ok(AmbientIngestAction::Superseded { links_created, .. }) => {
                        summary.superseded += 1;
                        summary.links_created += links_created;
                    }
                    Ok(AmbientIngestAction::Deduplicated { .. }) => {
                        summary.deduplicated += 1;
                    }
                    Ok(AmbientIngestAction::Skipped) | Err(_) => {}
                }
            }

            let _ = self.set_ambient_cursor(&key, ag, slice_end as u64);
        }

        Ok(summary)
    }
}
