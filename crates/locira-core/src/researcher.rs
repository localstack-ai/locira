use crate::config::LociraConfig;
use crate::mastery::{compute_salience, mastery_multiplier};
use crate::router::{Intent, IntentRouter};
use crate::traits::{InferenceProvider, NoopTelemetry, StorageBackend, TelemetrySink};
use crate::types::{
    BriefMediaRef, BriefMemory, BriefPlaybook, BriefTiming, CandidateHit, CompressionLevel,
    Freshness, GraphHit, HydratedItem, InternId, InternTrace, ItemKind, LessonStage, ProjectEntry,
    RecallDepth, RecallRequest, RecallTraceInternHit, RecallTraceRecord, ResearchBrief,
    ScoreBreakdown, SelfTrait, StoreKind, StoreTarget, TelemetryEvent, TokenBudgetReport,
};
use anyhow::Result;
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub struct LeadResearcher {
    pub storage: Arc<dyn StorageBackend>,
    pub infer: Arc<dyn InferenceProvider>,
    pub telemetry: Arc<dyn TelemetrySink>,
    pub config: LociraConfig,
}

impl LeadResearcher {
    pub fn new(
        storage: Arc<dyn StorageBackend>,
        infer: Arc<dyn InferenceProvider>,
        config: LociraConfig,
    ) -> Self {
        Self {
            storage,
            infer,
            telemetry: Arc::new(NoopTelemetry),
            config,
        }
    }

    pub fn with_telemetry(mut self, telemetry: Arc<dyn TelemetrySink>) -> Self {
        self.telemetry = telemetry;
        self
    }

    pub fn inference(&self) -> Arc<dyn InferenceProvider> {
        self.infer.clone()
    }

    pub async fn recall(&self, req: &RecallRequest) -> Result<ResearchBrief> {
        let total_start = Instant::now();
        let brief_id = Uuid::now_v7().to_string();
        let now_ts = Utc::now().timestamp();

        // 1. Intent Router (<1ms)
        let router_start = Instant::now();
        let known_projects = self.storage.known_projects().unwrap_or_default();
        let proj_names: Vec<String> = known_projects.iter().map(|p| p.name.clone()).collect();
        let plan = IntentRouter::route(
            &req.query,
            req.image_path.is_some(),
            req.intent_override.as_deref(),
            &proj_names,
            &self.config.interns.weights,
        );
        let router_ms = router_start.elapsed().as_secs_f64() * 1000.0;

        let source_str = req
            .source_label
            .clone()
            .unwrap_or_else(|| "engine".to_string());

        self.telemetry
            .emit(TelemetryEvent::RecallStart {
                recall_id: brief_id.clone(),
                query: req.query.clone(),
                intent: plan.intent.as_str().to_string(),
                source: source_str.clone(),
            })
            .await;

        // Compute shared query embeddings once (zero redundant ONNX calls)
        let text_vec = if !req.query.trim().is_empty() && self.infer.model_ready() {
            self.infer
                .embed_text_batch(&[req.query.as_str()])
                .await
                .ok()
                .and_then(|mut v| v.pop())
        } else {
            None
        };

        let visual_vec = if self.infer.model_ready()
            && (req.image_path.is_some()
                || matches!(plan.intent, Intent::VisualMedia | Intent::BroadRecall))
        {
            self.infer.embed_visual_text(&req.query).await.ok()
        } else {
            None
        };

        // 2. Parallel Specialist Intern Fan-Out
        let interns_start = Instant::now();
        let has_proj = self.storage.has_project();
        let inc_priv = req.include_private;
        let q = req.query.clone();

        let (perm_fts, perm_vec, proj_fts, proj_vec, proj_vis, proj_hist) = tokio::join!(
            self.storage
                .query_fts(StoreKind::Permanent, &q, 15, inc_priv),
            async {
                if let Some(ref tv) = text_vec {
                    self.storage
                        .query_vec_text(StoreKind::Permanent, &tv.0, 15, inc_priv)
                        .await
                } else {
                    Ok(Vec::new())
                }
            },
            async {
                if has_proj {
                    self.storage
                        .query_fts(StoreKind::Project, &q, 25, inc_priv)
                        .await
                } else {
                    Ok(Vec::new())
                }
            },
            async {
                if has_proj {
                    if let Some(ref tv) = text_vec {
                        self.storage
                            .query_vec_text(StoreKind::Project, &tv.0, 30, inc_priv)
                            .await
                    } else {
                        Ok(Vec::new())
                    }
                } else {
                    Ok(Vec::new())
                }
            },
            async {
                if let Some(ref vv) = visual_vec {
                    let mut out = self
                        .storage
                        .query_vec_visual(StoreKind::Permanent, &vv.0, 10, inc_priv)
                        .await
                        .unwrap_or_default();
                    if has_proj {
                        let mut p = self
                            .storage
                            .query_vec_visual(StoreKind::Project, &vv.0, 15, inc_priv)
                            .await
                            .unwrap_or_default();
                        out.append(&mut p);
                    }
                    Ok::<Vec<CandidateHit>, anyhow::Error>(out)
                } else {
                    Ok(Vec::new())
                }
            },
            async {
                let mut out = self
                    .storage
                    .query_historian(StoreKind::Permanent, &q, 10, inc_priv)
                    .await
                    .unwrap_or_default();
                if has_proj {
                    let mut p = self
                        .storage
                        .query_historian(StoreKind::Project, &q, 15, inc_priv)
                        .await
                        .unwrap_or_default();
                    out.append(&mut p);
                }
                Ok::<Vec<CandidateHit>, anyhow::Error>(out)
            }
        );

        let perm_fts_raw = perm_fts.unwrap_or_default();
        let perm_vec_raw = perm_vec.unwrap_or_default();
        let mut perm_hits = Vec::with_capacity(perm_fts_raw.len() + perm_vec_raw.len());
        perm_hits.extend(perm_fts_raw.iter().copied());
        perm_hits.extend(perm_vec_raw.iter().copied());
        for h in &mut perm_hits {
            h.intern_mask |= InternId::Permanent.bit();
        }

        let mut arch_hits = proj_fts.unwrap_or_default();
        let mut assoc_hits = proj_vec.unwrap_or_default();
        if !has_proj {
            if arch_hits.is_empty() {
                arch_hits = perm_fts_raw
                    .into_iter()
                    .map(|mut h| {
                        h.intern_mask = InternId::Archivist.bit();
                        h
                    })
                    .collect();
            }
            if assoc_hits.is_empty() {
                assoc_hits = perm_vec_raw
                    .into_iter()
                    .map(|mut h| {
                        h.intern_mask = InternId::Associator.bit();
                        h
                    })
                    .collect();
            }
        }
        let vis_hits = proj_hist_dedup_visual(proj_vis.unwrap_or_default());
        let hist_hits = proj_hist.unwrap_or_default();

        // Connector Intern: 1-2 hop traversal from top seed hits
        let perm_seeds: Vec<i64> = perm_hits.iter().take(4).map(|h| h.item_id).collect();
        let proj_seeds: Vec<i64> = arch_hits
            .iter()
            .chain(assoc_hits.iter())
            .take(6)
            .map(|h| h.item_id)
            .collect();

        let (perm_edges, proj_edges) = tokio::join!(
            self.storage
                .traverse_edges(StoreKind::Permanent, &perm_seeds, 2, 16),
            async {
                if has_proj {
                    self.storage
                        .traverse_edges(StoreKind::Project, &proj_seeds, 2, 24)
                        .await
                } else {
                    Ok(Vec::new())
                }
            }
        );
        let perm_edges = perm_edges.unwrap_or_default();
        let proj_edges = proj_edges.unwrap_or_default();

        let conn_hits = build_connector_hits(&perm_edges, &proj_edges);

        // Auditor Intern: fetch safety warnings & check candidate status
        let perm_cand_ids: Vec<i64> = perm_hits.iter().map(|h| h.item_id).collect();
        let proj_cand_ids: Vec<i64> = arch_hits
            .iter()
            .chain(assoc_hits.iter())
            .map(|h| h.item_id)
            .collect();
        let (aud_perm, aud_proj) = tokio::join!(
            self.storage
                .query_auditor(StoreKind::Permanent, &perm_cand_ids),
            async {
                if has_proj {
                    self.storage
                        .query_auditor(StoreKind::Project, &proj_cand_ids)
                        .await
                } else {
                    Ok(Vec::new())
                }
            }
        );
        let mut aud_hits = aud_perm.unwrap_or_default();
        aud_hits.extend(aud_proj.unwrap_or_default());

        let interns_wall_ms = interns_start.elapsed().as_secs_f64() * 1000.0;

        // Emit Intern telemetry beams
        let all_lists: [(InternId, &[CandidateHit]); 7] = [
            (InternId::Permanent, &perm_hits),
            (InternId::Visual, &vis_hits),
            (InternId::Archivist, &arch_hits),
            (InternId::Associator, &assoc_hits),
            (InternId::Connector, &conn_hits),
            (InternId::Historian, &hist_hits),
            (InternId::Auditor, &aud_hits),
        ];

        let mut intern_trace = Vec::with_capacity(7);
        let mut trace_intern_hits = Vec::with_capacity(7);
        for (intern, list) in all_lists {
            let weight = IntentRouter::weight_for(&plan.weights, intern);
            intern_trace.push(InternTrace {
                intern: intern.as_str().to_string(),
                hits: list.len(),
                weight,
            });
            if !list.is_empty() {
                let node_ids: Vec<i64> = list.iter().take(12).map(|h| h.item_id).collect();
                let t_offset_ms = interns_wall_ms.round() as u64;
                trace_intern_hits.push(RecallTraceInternHit {
                    intern: intern.as_str().to_string(),
                    color: intern.color_hex().to_string(),
                    node_ids: node_ids.clone(),
                    t_offset_ms,
                });
                self.telemetry
                    .emit(TelemetryEvent::InternHit {
                        recall_id: brief_id.clone(),
                        intern: intern.as_str().to_string(),
                        color: intern.color_hex().to_string(),
                        node_ids,
                        t_offset_ms,
                    })
                    .await;
            }
        }

        let trace_edges: Vec<(i64, i64)> = if !perm_edges.is_empty() || !proj_edges.is_empty() {
            let edge_pairs: Vec<(i64, i64)> = perm_edges
                .iter()
                .chain(proj_edges.iter())
                .take(24)
                .map(|e| (e.item_id, e.neighbor_id))
                .collect();
            self.telemetry
                .emit(TelemetryEvent::SpreadingEdge {
                    recall_id: brief_id.clone(),
                    edges: edge_pairs.clone(),
                })
                .await;
            edge_pairs
        } else {
            Vec::new()
        };

        let channel_survivors: HashSet<(StoreKind, i64)> = arch_hits
            .iter()
            .take(6)
            .chain(assoc_hits.iter().take(6))
            .chain(perm_hits.iter().take(6))
            .map(|h| (h.store, h.item_id))
            .collect();

        // 3. Stage-1 RRF + Associative Convergence (Spreading Activation)
        let mut fused = fuse_and_converge(
            &all_lists,
            &plan.weights,
            self.config.recall.alpha_conv,
            self.config.recall.beta_spread,
            &perm_edges,
            &proj_edges,
        );

        let conv_nodes: Vec<i64> = fused
            .values()
            .filter(|f| f.intern_count >= 2)
            .take(12)
            .map(|f| f.item_id)
            .collect();
        if !conv_nodes.is_empty() {
            self.telemetry
                .emit(TelemetryEvent::Convergence {
                    recall_id: brief_id.clone(),
                    node_ids: conv_nodes.clone(),
                    intern_count: 2,
                })
                .await;
        }

        // 4. Optional Round-2 Cross-Project Summoner
        let round2_start = Instant::now();
        let mut cross_project_refs = Vec::new();
        if req.include_cross_project
            && (plan.run_round2_cross_project || req.depth == RecallDepth::Deep)
        {
            let matched_projects = match_referenced_projects(
                &req.query,
                &known_projects,
                self.storage.project_uid().as_deref(),
                self.config.recall.max_round2_projects,
            );

            if !matched_projects.is_empty() {
                let timeout = Duration::from_millis(self.config.recall.round2_timeout_ms);
                let _ = tokio::time::timeout(timeout, async {
                    for proj in matched_projects {
                        if let Ok(Some(slot)) =
                            self.storage.register_cross_project_store(&proj).await
                        {
                            let sk = StoreKind::CrossProject(slot);
                            let fts = self
                                .storage
                                .query_fts(sk, &req.query, 8, inc_priv)
                                .await
                                .unwrap_or_default();
                            for (rank, h) in fts.into_iter().enumerate() {
                                let entry = fused.entry((sk, h.item_id)).or_insert_with(|| FusedCandidate {
                                    store: sk,
                                    item_id: h.item_id,
                                    intern_mask: InternId::Permanent.bit(),
                                    intern_count: 1,
                                    bm25: h.score as f64,
                                    vec_text: 0.0,
                                    vec_visual: 0.0,
                                    graph: 0.0,
                                    temporal: 0.0,
                                    stage1_score: 0.0,
                                    convergence_bonus: 0.0,
                                });
                                entry.stage1_score += 0.9 / (60.0 + rank as f64 + 1.0);
                            }
                            cross_project_refs.push(proj);
                        }
                    }
                })
                .await;
            }
        }
        let round2_ms = round2_start.elapsed().as_secs_f64() * 1000.0;

        // Sort Stage-1 and slice Top N (preserving top-6 Archivist & Associator channel hits for Stage-2)
        let mut stage1_vec: Vec<FusedCandidate> = fused.into_values().collect();
        stage1_vec.sort_by(|a, b| {
            b.stage1_score
                .partial_cmp(&a.stage1_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let top_n = self.config.recall.rerank_top_n.max(10);
        if stage1_vec.len() > top_n {
            let mut guaranteed = Vec::with_capacity(channel_survivors.len());
            let mut rest = Vec::with_capacity(stage1_vec.len());
            for cand in stage1_vec {
                if channel_survivors.contains(&(cand.store, cand.item_id)) {
                    guaranteed.push(cand);
                } else {
                    rest.push(cand);
                }
            }
            guaranteed.truncate(top_n);
            let remaining = top_n.saturating_sub(guaranteed.len());
            guaranteed.extend(rest.into_iter().take(remaining));
            guaranteed.sort_by(|a, b| {
                b.stage1_score
                    .partial_cmp(&a.stage1_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            stage1_vec = guaranteed;
        }

        let hydrate_keys: Vec<(StoreKind, i64)> =
            stage1_vec.iter().map(|c| (c.store, c.item_id)).collect();
        let _ = self
            .storage
            .check_file_anchors_for_items(&hydrate_keys)
            .await;
        let hydrated = self
            .storage
            .hydrate_items(&hydrate_keys, req.include_history || req.as_of.is_some())
            .await?;

        let mut hydrated_map: HashMap<(StoreTarget, i64), HydratedItem> = HashMap::new();
        let mut cross_hydrated: Vec<HydratedItem> = Vec::new();
        for item in hydrated {
            if item.store == StoreTarget::Project
                && self.storage.project_uid().as_deref() != item.project_uid.as_deref()
                && item.project_uid.is_some()
            {
                cross_hydrated.push(item);
            } else {
                hydrated_map.insert((item.store, item.id), item);
            }
        }

        // Determine if Stage-2 Cross-Encoder can be safely skipped
        let rerank_start = Instant::now();
        let rerank_skipped = plan.allow_rerank_skip
            && stage1_vec.len() >= 2
            && stage1_vec[0].stage1_score > stage1_vec[1].stage1_score * 2.5;

        let item_visible = |it: &HydratedItem| -> bool {
            if it.quarantined {
                return false;
            }
            if let Some(ts) = req.as_of {
                return it.valid_from <= ts && it.valid_until.map(|u| u > ts).unwrap_or(true);
            }
            if req.include_history {
                return true;
            }
            it.freshness != Freshness::Superseded
                && it.valid_until.map(|u| u > now_ts).unwrap_or(true)
        };

        // Build matched candidate pairs for hydration & rerank
        let mut ordered_items: Vec<(FusedCandidate, HydratedItem)> = Vec::new();
        for cand in stage1_vec {
            let st_opt = match cand.store {
                StoreKind::Permanent => hydrated_map.remove(&(StoreTarget::Permanent, cand.item_id)),
                StoreKind::Project => hydrated_map.remove(&(StoreTarget::Project, cand.item_id)),
                StoreKind::CrossProject(_) => None,
            };
            if let Some(it) = st_opt {
                if item_visible(&it) {
                    ordered_items.push((cand, it));
                }
            }
        }
        for it in cross_hydrated {
            if item_visible(&it) {
                ordered_items.push((
                    FusedCandidate {
                        store: StoreKind::CrossProject(0),
                        item_id: it.id,
                        intern_mask: InternId::Permanent.bit(),
                        intern_count: 1,
                        bm25: 0.4,
                        vec_text: 0.3,
                        vec_visual: 0.0,
                        graph: 0.2,
                        temporal: 0.0,
                        stage1_score: 0.02,
                        convergence_bonus: 0.0,
                    },
                    it,
                ));
            }
        }

        let rerank_scores = if !rerank_skipped && !ordered_items.is_empty() && self.infer.model_ready() {
            let max_chars = self.config.recall.max_rerank_tokens.max(512) * 5;
            let docs: Vec<String> = ordered_items
                .iter()
                .map(|(_, it)| {
                    let s = format!("{} | {}", it.title, it.content);
                    s.chars().take(max_chars).collect()
                })
                .collect();
            let doc_refs: Vec<&str> = docs.iter().map(|s| s.as_str()).collect();
            self.infer
                .rerank_batch(&req.query, &doc_refs)
                .await
                .unwrap_or_else(|_| vec![0.5; ordered_items.len()])
        } else {
            vec![0.5; ordered_items.len()]
        };
        let rerank_ms = rerank_start.elapsed().as_secs_f64() * 1000.0;

        // 5. Final Cognitive Scoring
        let max_s1 = ordered_items
            .iter()
            .map(|(c, _)| c.stage1_score)
            .fold(1e-6_f64, f64::max);

        let mut scored: Vec<(f64, ScoreBreakdown, FusedCandidate, HydratedItem)> = ordered_items
            .into_iter()
            .zip(rerank_scores)
            .map(|((cand, it), rr)| {
                let norm_s1 = (cand.stage1_score / max_s1).clamp(0.0, 1.0);
                let rr_sig = (1.0 / (1.0 + (-(rr as f64) / 2.2).exp())).clamp(0.0, 1.0);
                let salience = compute_salience(
                    it.access_count,
                    it.last_accessed,
                    now_ts,
                    it.pinned,
                    it.ephemeral,
                    it.event_time,
                );
                let stage = it.lesson.as_ref().map(|l| l.stage);
                let m_mult = mastery_multiplier(stage, it.quarantined);
                let fresh_mult = if req.as_of.is_some() {
                    1.0
                } else {
                    match it.freshness {
                        Freshness::Fresh => 1.0,
                        Freshness::AnchorChanged => 0.85,
                        Freshness::Stale => 0.55,
                        Freshness::Superseded => 0.15,
                    }
                };
                let base_score = if rerank_skipped {
                    norm_s1
                } else {
                    0.78 * rr_sig + 0.22 * norm_s1 * (0.25 + 0.75 * rr_sig)
                };
                let final_score = base_score * salience * m_mult * it.trust_score * fresh_mult;

                let bd = ScoreBreakdown {
                    bm25: cand.bm25,
                    vec_text: cand.vec_text,
                    vec_visual: cand.vec_visual,
                    graph: cand.graph,
                    temporal: cand.temporal,
                    convergence: cand.convergence_bonus,
                    rerank: rr_sig,
                    salience,
                    trust: it.trust_score,
                    final_score,
                };
                (final_score, bd, cand, it)
            })
            .collect();

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        // Filter noisy low-rerank candidates & enforce per-title session diversity.
        let min_rr = self.config.recall.min_rerank_score;
        let max_pb = self.config.recall.max_playbooks_packed.max(1);
        let mmr_lambda = self.config.recall.mmr_lambda;
        let best_rr = scored.first().map(|e| e.1.rerank).unwrap_or(0.0);
        let mut filtered_scored = Vec::with_capacity(scored.len());
        let mut deferred_same_title = Vec::new();
        let mut packed_token_sets: Vec<HashSet<String>> = Vec::new();
        let mut title_counts: HashMap<String, usize> = HashMap::new();

        for (rank, entry) in scored.into_iter().enumerate() {
            let norm_s1 = (entry.2.stage1_score / max_s1).clamp(0.0, 1.0);
            let is_graduated_playbook = entry
                .3
                .lesson
                .as_ref()
                .is_some_and(|l| l.stage == LessonStage::Graduated);
            if !rerank_skipped {
                // Hard neural rejection guard: if real MiniLM strongly rejects everything (logit < -8.6),
                // drop false-premise distractors unless strong high-cosine neural vector match (> 0.72),
                // or a Graduated Basal Ganglia playbook matched semantically (vec_text >= 0.45).
                let vec_keep = entry.1.vec_text >= 0.72
                    || (is_graduated_playbook && entry.1.vec_text >= 0.45);
                if best_rr < 0.015 && entry.1.rerank < 0.015 && !vec_keep {
                    continue;
                }
                if rank >= 2
                    && !is_graduated_playbook
                    && entry.1.rerank < 0.025
                    && entry.1.vec_text < 0.72
                    && entry.1.bm25 < 0.70
                {
                    continue;
                }
                if rank >= 8 && entry.1.rerank < min_rr && norm_s1 < 0.72 {
                    continue;
                }
            }
            let cand_tokens: HashSet<String> = format!("{} {}", entry.3.title, entry.3.content)
                .to_ascii_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|t| t.len() >= 3)
                .map(|s| s.to_string())
                .collect();
            let max_sim = packed_token_sets
                .iter()
                .map(|prev| token_jaccard(&cand_tokens, prev))
                .fold(0.0_f64, f64::max);
            if rank > 0 && mmr_lambda < 0.99 && max_sim > 0.88 && max_sim > mmr_lambda {
                continue;
            }
            let title_key = entry.3.title.trim().to_ascii_lowercase();
            let seen_title = title_counts.get(&title_key).copied().unwrap_or(0);
            if seen_title >= 2 {
                deferred_same_title.push((entry, cand_tokens));
                continue;
            }
            *title_counts.entry(title_key).or_insert(0) += 1;
            packed_token_sets.push(cand_tokens);
            filtered_scored.push(entry);
        }
        for (entry, cand_tokens) in deferred_same_title {
            if filtered_scored.len() >= 8 {
                break;
            }
            packed_token_sets.push(cand_tokens);
            filtered_scored.push(entry);
        }
        let scored = filtered_scored;

        // 6. Session Delta & L0-L3 Greedy Token-Budgeted Packing
        let pack_start = Instant::now();
        let budget = if req.token_budget == 0 {
            self.config.recall.default_token_budget
        } else {
            req.token_budget
        };

        let mut delta_omitted_ids = Vec::new();
        let mut omitted_set = HashSet::new();
        if req.delta {
            if let Some(ref sid) = req.session_id {
                let probe: Vec<(i64, String, u8)> = scored
                    .iter()
                    .enumerate()
                    .map(|(idx, (_, _, _, it))| {
                        let lvl = if idx < 10 { 2 } else { 1 };
                        (it.id, it.content_hash.clone(), lvl)
                    })
                    .collect();
                if let Ok(omitted) = self.storage.filter_session_delta(sid, &probe).await {
                    for id in omitted {
                        omitted_set.insert(id);
                        delta_omitted_ids.push(id);
                    }
                }
            }
        }

        let mut used_tokens = 0usize;
        let mut delta_saved_est = 0usize;
        let mut playbooks_and_rules = Vec::new();
        let mut memories = Vec::new();
        let mut warnings = Vec::new();
        let mut media = Vec::new();
        let mut deliveries: Vec<(i64, String, String)> = Vec::new();
        let mut selected_ids = Vec::new();
        let mut score_map = HashMap::new();
        let mut bump_keys = Vec::new();
        let mut seen_uids: HashSet<String> = HashSet::new();

        let mut episode_mem_count = 0usize;
        for (idx, (score, bd, cand, it)) in scored.into_iter().enumerate() {
            if !seen_uids.insert(it.uid.clone()) {
                continue;
            }
            if req.small_model_safe
                && it.lesson.is_none()
                && it.kind == ItemKind::Episode
                && !playbooks_and_rules.is_empty()
                && episode_mem_count >= 2
            {
                continue;
            }
            if omitted_set.contains(&it.id) {
                delta_saved_est += estimate_tokens(&it.content).max(40);
                continue;
            }

            let level = if idx < 10 {
                CompressionLevel::L2
            } else {
                CompressionLevel::L1
            };

            let body = match level {
                CompressionLevel::L0 => it.summary_l0.clone(),
                CompressionLevel::L1 => it.summary_l1.clone(),
                CompressionLevel::L2 | CompressionLevel::L3 => it.content.clone(),
            };
            let cost = estimate_tokens(&body) + estimate_tokens(&it.title) + 12;

            if used_tokens + cost > budget && !memories.is_empty() && !playbooks_and_rules.is_empty() {
                // Try falling back to L0
                let l0_cost = estimate_tokens(&it.summary_l0) + 8;
                if used_tokens + l0_cost > budget {
                    continue;
                }
            }

            used_tokens += cost;
            selected_ids.push(it.id);
            score_map.insert(it.id, bd.clone());
            bump_keys.push((it.store, it.id));
            deliveries.push((it.id, it.content_hash.clone(), level.as_str().to_string()));

            if let Some(ref m) = it.media {
                media.push(BriefMediaRef {
                    id: m.id,
                    brain_region: it.brain_region,
                    kind: m.kind.clone(),
                    file_path: m.file_path.clone(),
                    thumb_url: format!("/v1/viewer/media/{}?thumb=1", m.id),
                    ocr_excerpt: m.ocr_text.as_ref().map(|t| t.chars().take(160).collect()),
                });
            }

            if let Some(ref l) = it.lesson {
                if l.stage != LessonStage::Demoted && playbooks_and_rules.len() < max_pb {
                    playbooks_and_rules.push(BriefPlaybook {
                        id: it.id,
                        uid: it.uid.clone(),
                        stage: l.stage,
                        brain_region: it.brain_region,
                        title: it.title.clone(),
                        trigger_pattern: l.trigger_pattern.clone(),
                        procedure_text: l.procedure_text.clone(),
                        anti_pattern: if req.small_model_safe {
                            None
                        } else {
                            l.anti_pattern.clone()
                        },
                        verification_check: l.verification_check.clone(),
                        trust_score: it.trust_score,
                        evidence: format!(
                            "{}/{} wins across {} sessions, {} projects",
                            l.success_count,
                            l.success_count + l.failure_count,
                            l.distinct_sessions,
                            l.distinct_projects
                        ),
                    });
                    continue;
                } else if l.stage != LessonStage::Demoted {
                    continue;
                }
            }

            let is_warning = it.kind == ItemKind::Warning;
            let bm = BriefMemory {
                id: it.id,
                uid: it.uid.clone(),
                store: it.store,
                brain_region: it.brain_region,
                kind: it.kind,
                compression: level,
                content_hash: it.content_hash.clone(),
                freshness: it.freshness,
                title: it.title.clone(),
                content: if req.small_model_safe && is_warning {
                    format!("Quarantined (do not use): {}", it.title)
                } else {
                    body
                },
                score,
                interns: InternId::decode_mask(cand.intern_mask),
                breakdown: bd,
            };

            if is_warning {
                warnings.push(bm);
            } else {
                if it.kind == ItemKind::Episode {
                    episode_mem_count += 1;
                }
                memories.push(bm);
            }
        }

        if let Some(ref sid) = req.session_id {
            if !deliveries.is_empty() {
                let _ = self.storage.record_session_deliveries(sid, &deliveries).await;
            }
        }
        if !bump_keys.is_empty() {
            let _ = self.storage.bump_access_counts(&bump_keys).await;
        }

        let self_context = if self.config.curiosity.self_model_enabled && !req.small_model_safe {
            let raw_traits = self
                .storage
                .query_self_traits(&req.query, 5)
                .await
                .unwrap_or_default();
            let mut packed_traits: Vec<SelfTrait> = Vec::new();
            let mut self_tokens = 0usize;
            for tr in raw_traits {
                let cost = estimate_tokens(&tr.predicate)
                    + estimate_tokens(&tr.object_val)
                    + estimate_tokens(&tr.rationale)
                    + 6;
                if !packed_traits.is_empty() && self_tokens + cost > 120 {
                    break;
                }
                self_tokens += cost;
                packed_traits.push(tr);
            }
            packed_traits
        } else {
            Vec::new()
        };

        let pack_ms = pack_start.elapsed().as_secs_f64() * 1000.0;
        let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;

        let trace_scores = score_map.clone();
        self.telemetry
            .emit(TelemetryEvent::RerankDone {
                recall_id: brief_id.clone(),
                selected_ids: selected_ids.clone(),
                scores: score_map,
            })
            .await;
        self.telemetry
            .emit(TelemetryEvent::BriefReady {
                recall_id: brief_id.clone(),
                total_ms,
                item_count: selected_ids.len(),
            })
            .await;

        let trace_rec = RecallTraceRecord {
            recall_id: brief_id.clone(),
            query: req.query.clone(),
            intent: plan.intent.as_str().to_string(),
            source: source_str,
            created_at: now_ts,
            total_ms,
            item_count: selected_ids.len(),
            intern_hits: trace_intern_hits,
            spreading_edges: trace_edges,
            convergence_ids: conv_nodes,
            selected_ids: selected_ids.clone(),
            scores: trace_scores,
        };
        let _ = self.storage.record_recall_trace(&trace_rec).await;

        Ok(ResearchBrief {
            brief_id,
            intent: plan.intent.as_str().to_string(),
            rerank_skipped,
            timing_ms: BriefTiming {
                router_ms,
                interns_wall_ms,
                round2_ms,
                rerank_ms,
                pack_ms,
                total_ms,
            },
            token_budget: TokenBudgetReport {
                limit: budget,
                used: used_tokens,
                delta_saved_est,
            },
            playbooks_and_rules,
            memories,
            warnings,
            media,
            cross_project_refs,
            delta_omitted_ids,
            intern_trace,
            attention_pokes: Vec::new(),
            sim_context: Vec::new(),
            self_context,
            active_profile: None,
            as_of: req.as_of,
        })
    }
}

fn token_jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = (a.len() + b.len()) as f64 - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

struct FusedCandidate {
    store: StoreKind,
    item_id: i64,
    intern_mask: u8,
    intern_count: u8,
    bm25: f64,
    vec_text: f64,
    vec_visual: f64,
    graph: f64,
    temporal: f64,
    stage1_score: f64,
    convergence_bonus: f64,
}

fn proj_hist_dedup_visual(hits: Vec<CandidateHit>) -> Vec<CandidateHit> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(hits.len());
    for mut h in hits {
        if seen.insert((h.store, h.item_id)) {
            h.intern_mask |= InternId::Visual.bit();
            out.push(h);
        }
    }
    out
}

fn build_connector_hits(perm_edges: &[GraphHit], proj_edges: &[GraphHit]) -> Vec<CandidateHit> {
    let mut out = Vec::with_capacity(perm_edges.len() + proj_edges.len());
    for e in perm_edges {
        out.push(CandidateHit {
            item_id: e.neighbor_id,
            store: StoreKind::Permanent,
            intern_mask: InternId::Connector.bit(),
            hop_depth: e.hop_depth,
            score: e.weight * 0.65_f32.powi(e.hop_depth as i32),
        });
    }
    for e in proj_edges {
        out.push(CandidateHit {
            item_id: e.neighbor_id,
            store: StoreKind::Project,
            intern_mask: InternId::Connector.bit(),
            hop_depth: e.hop_depth,
            score: e.weight * 0.65_f32.powi(e.hop_depth as i32),
        });
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn fuse_and_converge(
    lists: &[(InternId, &[CandidateHit]); 7],
    weights: &[f32; 7],
    alpha_conv: f32,
    beta_spread: f32,
    perm_edges: &[GraphHit],
    proj_edges: &[GraphHit],
) -> HashMap<(StoreKind, i64), FusedCandidate> {
    const K: f64 = 60.0;
    let mut map: HashMap<(StoreKind, i64), FusedCandidate> = HashMap::new();

    for (intern, list) in lists {
        let w = IntentRouter::weight_for(weights, *intern) as f64;
        for (rank, hit) in list.iter().enumerate() {
            let rrf = w / (K + rank as f64 + 1.0);
            let entry = map
                .entry((hit.store, hit.item_id))
                .or_insert_with(|| FusedCandidate {
                    store: hit.store,
                    item_id: hit.item_id,
                    intern_mask: 0,
                    intern_count: 0,
                    bm25: 0.0,
                    vec_text: 0.0,
                    vec_visual: 0.0,
                    graph: 0.0,
                    temporal: 0.0,
                    stage1_score: 0.0,
                    convergence_bonus: 0.0,
                });

            if (entry.intern_mask & intern.bit()) == 0 {
                entry.intern_mask |= intern.bit();
                entry.intern_count += 1;
            }
            entry.stage1_score += rrf;

            let sc = hit.score as f64;
            match intern {
                InternId::Archivist => entry.bm25 = entry.bm25.max(sc),
                InternId::Associator | InternId::Permanent => entry.vec_text = entry.vec_text.max(sc),
                InternId::Visual => entry.vec_visual = entry.vec_visual.max(sc),
                InternId::Connector => entry.graph = entry.graph.max(sc),
                InternId::Historian => entry.temporal = entry.temporal.max(sc),
                InternId::Auditor => {}
            }
        }
    }

    // Spreading activation boost from neighbor scores
    let base_scores: HashMap<(StoreKind, i64), f64> =
        map.iter().map(|(k, v)| (*k, v.stage1_score)).collect();

    for (store, edges) in [
        (StoreKind::Permanent, perm_edges),
        (StoreKind::Project, proj_edges),
    ] {
        for e in edges {
            if let Some(&src_base) = base_scores.get(&(store, e.item_id)) {
                if let Some(dst) = map.get_mut(&(store, e.neighbor_id)) {
                    dst.stage1_score += (beta_spread as f64) * (e.weight as f64) * src_base;
                }
            }
        }
    }

    for entry in map.values_mut() {
        let extra_interns = entry.intern_count.saturating_sub(1) as f64;
        let mult = 1.0 + (alpha_conv as f64) * extra_interns;
        entry.convergence_bonus = (alpha_conv as f64) * extra_interns;
        entry.stage1_score *= mult;
    }

    map
}

fn match_referenced_projects(
    query: &str,
    known: &[ProjectEntry],
    current_uid: Option<&str>,
    max_projects: usize,
) -> Vec<ProjectEntry> {
    let q = query.to_ascii_lowercase();
    let mut matched = Vec::new();
    for p in known {
        if current_uid == Some(p.uid.as_str()) {
            continue;
        }
        let name_hit = q.contains(&p.name.to_ascii_lowercase());
        let tag_hit = p
            .tags
            .iter()
            .any(|t| !t.is_empty() && q.contains(&t.to_ascii_lowercase()));
        if name_hit || tag_hit {
            matched.push(p.clone());
            if matched.len() >= max_projects {
                break;
            }
        }
    }
    matched
}

fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}
