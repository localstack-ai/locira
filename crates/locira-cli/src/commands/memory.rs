use crate::*;
use crate::commands::CliMeta;

pub(crate) async fn handle_memory(cmd: Commands, meta: &CliMeta) -> Result<()> {
    let home = meta.home.clone();
    let brain_id = meta.brain_id.clone();
    let brain_name = meta.brain_name.clone();
    match cmd {
        Commands::Ingest {
            path,
            permanent,
            topic,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let infer = CpuInferenceProvider::new(&home);
            let rep = ingest_file(&store, &infer, &path, permanent, topic.as_deref()).await?;
            let out = json!({
                "item_id": rep.item_id,
                "uid": rep.uid,
                "kind": rep.kind.as_str(),
                "brain_region": rep.brain_region,
                "thumb_path": rep.thumb_path,
                "phash": rep.phash,
                "chunks_created": rep.chunks_created,
            });
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "Ingested {} -> region={} id={} (chunks={})",
                    path.display(),
                    rep.brain_region,
                    rep.item_id,
                    rep.chunks_created
                );
            }
        }
        Commands::Remember {
            kind,
            title,
            content,
            permanent,
            topic,
            pin,
            anchors,
            origin,
            metadata_json,
        } => {
            if !meta.direct {
                if let Some(ep) = try_discover_live_daemon(&home).await {
                    let client = reqwest::Client::new();
                    let payload = json!({
                        "kind": kind,
                        "title": title,
                        "content": content,
                        "permanent": permanent,
                        "topic_path": topic,
                        "pinned": pin,
                        "file_anchors": anchors,
                        "origin": origin,
                        "metadata_json": metadata_json.as_deref().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()),
                    });
                    let mut req = client.post(format!("{}/v1/remember", ep.url)).json(&payload);
                    if let Some(tok) = ep.proxy_token.as_deref() {
                        req = req.header("x-locira-proxy-token", tok);
                    }
                    if let Ok(resp) = req.send().await {
                        if resp.status().is_success() {
                            if let Ok(out) = resp.json::<serde_json::Value>().await {
                                if meta.json {
                                    println!("{}", serde_json::to_string_pretty(&out)?);
                                } else {
                                    println!(
                                        "Remembered #{} ({}) in {} [via daemon]",
                                        out["id"], out["brain_region"], out["store"]
                                    );
                                }
                                return Ok(());
                            }
                        }
                    }
                }
            }
            let root = find_project_root(meta.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = CpuInferenceProvider::new(&home);
            let vt = infer
                .embed_text_batch(&[format!("{title} {content}").as_str()])
                .await
                .ok()
                .and_then(|mut v| v.pop());
            let k = ItemKind::from_str(&kind).unwrap_or(ItemKind::Fact);
            let parsed_origin = origin
                .as_deref()
                .and_then(Origin::from_str)
                .unwrap_or(Origin::UserExplicit);
            let (target, id, uid, region) = store.remember(
                &RememberRequest {
                    kind: k,
                    modality: Modality::Text,
                    origin: parsed_origin,
                    title: title.clone(),
                    content,
                    permanent,
                    topic_path: topic,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: pin,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: anchors,
                    region_override: None,
                    metadata_json,
                },
                vt.as_ref(),
                None,
            )?;
            let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
            let tel = HttpTelemetrySink::from_url(&tel_url);
            let proj_uid = if target == StoreTarget::Project {
                store.project_uid.clone()
            } else {
                None
            };
            let proj_name = if target == StoreTarget::Project {
                store.project_display_name()
            } else {
                None
            };
            tel.emit(TelemetryEvent::MemoryCreated {
                item_id: id,
                brain_region: region,
                title,
                brain_id: Some(brain_id.clone()),
                brain_name: Some(brain_name.clone()),
                item_uid: Some(uid.clone()),
                store_target: Some(target.as_str().to_string()),
                project_uid: proj_uid,
                project_name: proj_name,
            })
            .await;

            let out = json!({ "id": id, "uid": uid, "store": target, "brain_region": region.as_str() });
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("Saved memory #{id} in region={} ({:?})", region.as_str(), target);
            }
        }
        Commands::Link {
            src_id,
            dst_id,
            rel,
            weight,
            permanent,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let norm_rel = rel.trim().to_ascii_lowercase();
            let edge_rel = EdgeRel::from_str(&norm_rel).ok_or_else(|| {
                anyhow::anyhow!(
                    "Invalid --rel '{}'. Expected one of: relates_to, caused_by, fixes, depicts, part_of, supports, contradicts, supersedes, same_event, similar_to, references_project, graduated_from",
                    rel
                )
            })?;
            let target = if permanent || store.project_db.is_none() {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let w = weight.clamp(0.0, 1.0);
            let edge_id = store.link_items(target, src_id, dst_id, edge_rel, w, "curated")?;
            let out = json!({
                "ok": true,
                "edge_id": edge_id,
                "src_id": src_id,
                "dst_id": dst_id,
                "rel": edge_rel.as_str(),
                "weight": w,
                "store": target.as_str(),
            });
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "Linked #{src_id} --[{}]--> #{dst_id} (edge #{edge_id}, weight={w:.2}, store={})",
                    edge_rel.as_str(),
                    target.as_str()
                );
            }
        }
        Commands::Recall {
            query,
            image,
            depth,
            budget,
            session,
            delta,
            include_private,
            as_of,
            small_model,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let cfg = store.config.read().clone();
            let infer = Arc::new(CpuInferenceProvider::with_config(&home, cfg.inference.clone()));
            let tel_url = resolve_telemetry_url(&home, &cfg.runtime.ui_telemetry_url);
            let tel = Arc::new(HttpTelemetrySink::from_url(&tel_url));
            let researcher = LeadResearcher::new(store, infer, cfg).with_telemetry(tel);
            let as_of_ts = as_of
                .as_deref()
                .map(parse_as_of_timestamp)
                .transpose()?;
            let brief = researcher
                .recall(&RecallRequest {
                    query,
                    image_path: image.map(|p| p.display().to_string()),
                    intent_override: None,
                    depth: if depth == "deep" {
                        RecallDepth::Deep
                    } else {
                        RecallDepth::Fast
                    },
                    token_budget: budget,
                    session_id: session,
                    delta,
                    include_cross_project: true,
                    include_private,
                    include_history: false,
                    source_label: Some("cli".into()),
                    as_of: as_of_ts,
                    small_model_safe: small_model,
                })
                .await?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&brief)?);
            } else {
                println!(
                    "Intent: {} | Total: {:.2} ms | Playbooks: {} | Memories: {}",
                    brief.intent,
                    brief.timing_ms.total_ms,
                    brief.playbooks_and_rules.len(),
                    brief.memories.len()
                );
                for pb in &brief.playbooks_and_rules {
                    println!(
                        "  [PLAYBOOK {:?} | {}] {} -> {}",
                        pb.stage, pb.brain_region.as_str(), pb.title, pb.procedure_text
                    );
                }
                for m in &brief.memories {
                    println!(
                        "  [{:.3} | {} | {:?}] {}: {}",
                        m.score,
                        m.brain_region.as_str(),
                        m.interns,
                        m.title,
                        m.content
                    );
                }
            }
        }
        Commands::Explain { query } => {
            let root = find_project_root(meta.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = Arc::new(CpuInferenceProvider::new(&home));
            let cfg = store.config.read().clone();
            let tel_url = resolve_telemetry_url(&home, &cfg.runtime.ui_telemetry_url);
            let tel = Arc::new(HttpTelemetrySink::from_url(&tel_url));
            let researcher = LeadResearcher::new(store, infer, cfg).with_telemetry(tel);
            let brief = researcher
                .recall(&RecallRequest {
                    query,
                    ..Default::default()
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&brief)?);
        }
        Commands::Lesson { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = CpuInferenceProvider::new(&home);
            match action {
                LessonCmd::List { permanent } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let list = store.list_lessons(target)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else {
                        for (it, l) in list {
                            println!(
                                "#{} [{:?} | {:?}] {} (wins={}, fails={}, sessions={}, trust={:.2})",
                                it.id,
                                l.stage,
                                it.brain_region,
                                it.title,
                                l.success_count,
                                l.failure_count,
                                l.distinct_sessions,
                                it.trust_score
                            );
                        }
                    }
                }
                LessonCmd::Add {
                    title,
                    trigger,
                    procedure,
                    anti,
                    verify,
                    scope,
                    session,
                } => {
                    let vt = infer
                        .embed_text_batch(&[format!("{title} {trigger} {procedure}").as_str()])
                        .await
                        .ok()
                        .and_then(|mut v| v.pop());
                    let sc = if scope == "universal" {
                        LessonScope::Universal
                    } else {
                        LessonScope::Project
                    };
                    let (target, id, uid, stage) = store.record_lesson(
                        &RecordLessonRequest {
                            title: title.clone(),
                            trigger_pattern: trigger,
                            procedure_text: procedure,
                            anti_pattern: anti,
                            verification_check: verify,
                            scope: sc,
                            topic_path: None,
                            session_id: session,
                            initial_outcome: Outcome::Success,
                        },
                        vt.as_ref(),
                    )?;
                    let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
                    let tel = HttpTelemetrySink::from_url(&tel_url);
                    let proj_uid = if target == StoreTarget::Project {
                        store.project_uid.clone()
                    } else {
                        None
                    };
                    let proj_name = if target == StoreTarget::Project {
                        store.project_display_name()
                    } else {
                        None
                    };
                    tel.emit(TelemetryEvent::MemoryCreated {
                        item_id: id,
                        brain_region: BrainRegion::Hippocampus,
                        title,
                        brain_id: Some(brain_id.clone()),
                        brain_name: Some(brain_name.clone()),
                        item_uid: Some(uid.clone()),
                        store_target: Some(target.as_str().to_string()),
                        project_uid: proj_uid,
                        project_name: proj_name,
                    })
                    .await;
                    let out = json!({ "id": id, "uid": uid, "store": target, "stage": stage.as_str(), "success_count": 1 });
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&out)?);
                    } else {
                        println!("Recorded lesson #{id} as {:?} (1/3 toward Permanent)", stage);
                    }
                }
                LessonCmd::Outcome {
                    item_id,
                    success,
                    failure,
                    partial,
                    session,
                    note,
                    verify_output,
                } => {
                    let outcome = if failure {
                        Outcome::Failure
                    } else if partial {
                        Outcome::Partial
                    } else if success {
                        Outcome::Success
                    } else {
                        Outcome::Partial
                    };
                    let target = if store.project_db.is_some() {
                        StoreTarget::Project
                    } else {
                        StoreTarget::Permanent
                    };
                    let tr = locira_core::traits::StorageBackend::record_evidence(
                        store.as_ref(),
                        EvidenceRequest {
                            item_id,
                            store: target,
                            session_id: session,
                            outcome,
                            note,
                            verify_output,
                        },
                    )
                    .await?;
                    if tr.quarantined || tr.graduated_to_permanent || tr.new_stage != tr.old_stage {
                        let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
                        let tel = HttpTelemetrySink::from_url(&tel_url);
                        let ev = if tr.quarantined {
                            TelemetryEvent::MemoryQuarantined {
                                item_id: tr.item_id,
                                reason: "repeated failure".into(),
                            }
                        } else {
                            TelemetryEvent::ConsolidationMigrate {
                                item_id: tr.item_id,
                                from_region: BrainRegion::Hippocampus,
                                to_region: tr.brain_region,
                                stage: tr.new_stage,
                            }
                        };
                        tel.emit(ev).await;
                    }
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&tr)?);
                    } else {
                        println!(
                            "Lesson #{} -> stage={:?} region={} trust={:.2} wins={} graduated={}",
                            tr.item_id,
                            tr.new_stage,
                            tr.brain_region.as_str(),
                            tr.trust_score,
                            tr.success_count,
                            tr.graduated_to_permanent
                        );
                    }
                }
            }
        }
        Commands::Forget {
            id,
            hard,
            permanent_store,
        } => {
            if !meta.direct {
                if let Some(ep) = try_discover_live_daemon(&home).await {
                    let client = reqwest::Client::new();
                    let url = format!(
                        "{}/v1/memory/{id}?hard={hard}{}",
                        ep.url,
                        if permanent_store { "&permanent=true" } else { "" }
                    );
                    let mut req = client.delete(&url);
                    if let Some(tok) = ep.proxy_token.as_deref() {
                        req = req.header("x-locira-proxy-token", tok);
                    }
                    if let Ok(resp) = req.send().await {
                        if resp.status().is_success() {
                            if let Ok(body) = resp.json::<serde_json::Value>().await {
                                if meta.json {
                                    println!("{}", serde_json::to_string_pretty(&body)?);
                                } else {
                                    println!("Forgot memory '{id}' via live daemon.");
                                }
                                return Ok(());
                            }
                        }
                    }
                }
            }
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let targets = if permanent_store || store.project_db.is_none() {
                vec![StoreTarget::Permanent]
            } else {
                vec![StoreTarget::Project, StoreTarget::Permanent]
            };
            let mut forgotten = None;
            for t in targets {
                if let Some(rep) = store.forget_item(t, &id, hard)? {
                    forgotten = Some(rep);
                    break;
                }
            }
            match forgotten {
                Some(rep) => {
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "{} item #{} ({}) in {} store (thumbs removed: {})",
                            if rep.hard { "Purged" } else { "Moved to Trash:" },
                            rep.item_id,
                            rep.title,
                            rep.store,
                            rep.thumbs_removed
                        );
                    }
                }
                None => anyhow::bail!("Memory '{id}' not found"),
            }
        }
        Commands::Trash { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                TrashCmd::List { limit, permanent } => {
                    let target = if permanent {
                        Some(StoreTarget::Permanent)
                    } else if store.project_db.is_some() {
                        None
                    } else {
                        Some(StoreTarget::Permanent)
                    };
                    let items = store.list_trash(target, limit)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("Trash is empty.");
                    } else {
                        for it in &items {
                            println!("#{} [{}] {} ({})", it.id, it.store, it.title, it.uid);
                        }
                    }
                }
                TrashCmd::Restore { id, permanent } => {
                    let targets = if permanent || store.project_db.is_none() {
                        vec![StoreTarget::Permanent]
                    } else {
                        vec![StoreTarget::Project, StoreTarget::Permanent]
                    };
                    let mut restored = None;
                    for t in targets {
                        if store.restore_item(t, &id)? {
                            restored = Some(t);
                            break;
                        }
                    }
                    match restored {
                        Some(t) => println!("Restored '{id}' in {} store.", t.as_str()),
                        None => anyhow::bail!("Trashed memory '{id}' not found"),
                    }
                }
                TrashCmd::Purge { days, permanent } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let purged = store.purge_trash(target, days)?;
                    println!("Purged {purged} item(s) from {} trash.", target.as_str());
                }
            }
        }
        Commands::Watch {
            once,
            path,
            agent,
            dry_run,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let cfg = store.config.read().clone();
            let user_home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.clone());

            let run_once = || -> Result<serde_json::Value> {
                let mut files: Vec<(String, PathBuf)> = if let Some(ref p) = path {
                    if p.is_dir() {
                        discover_transcript_files(p, &cfg.ambient.sources, &cfg.ambient.exclude_paths)
                    } else {
                        vec![(agent.clone(), p.clone())]
                    }
                } else {
                    discover_transcript_files(&user_home, &cfg.ambient.sources, &cfg.ambient.exclude_paths)
                };
                if files.is_empty() && path.is_none() {
                    files = Vec::new();
                }

                let mut files_scanned = 0usize;
                let mut extracted_count = 0usize;
                let mut stored_count = 0usize;
                let mut previews = Vec::new();

                for (ag, fpath) in files {
                    let Ok(bytes) = std::fs::read(&fpath) else {
                        continue;
                    };
                    files_scanned += 1;
                    let key = fpath.to_string_lossy().to_string();
                    let offset = store.get_ambient_cursor(&key).unwrap_or(0) as usize;
                    if offset >= bytes.len() {
                        continue;
                    }
                    let slice_end = (offset + cfg.ambient.max_bytes_per_tick).min(bytes.len());
                    let chunk = String::from_utf8_lossy(&bytes[offset..slice_end]);
                    let signals = extract_ambient_signals(&ag, &chunk, cfg.ambient.min_salience);
                    extracted_count += signals.len();

                    for sig in signals {
                        if dry_run {
                            previews.push(sig);
                            continue;
                        }
                        if sig.is_lesson && cfg.ambient.auto_extract_lessons {
                            let _ = store.record_lesson(
                                &RecordLessonRequest {
                                    title: sig.title.clone(),
                                    trigger_pattern: sig.trigger_pattern.clone().unwrap_or_else(|| format!("ambient:{ag}")),
                                    procedure_text: sig.procedure_text.clone().unwrap_or_else(|| sig.content.clone()),
                                    anti_pattern: None,
                                    verification_check: None,
                                    scope: LessonScope::Project,
                                    topic_path: Some(format!("ambient/{ag}")),
                                    session_id: format!("ambient_{ag}"),
                                    initial_outcome: Outcome::Success,
                                },
                                None,
                            );
                            stored_count += 1;
                        } else {
                            let kind = ItemKind::from_str(&sig.kind).unwrap_or(ItemKind::Episode);
                            let _ = store.remember(
                                &RememberRequest {
                                    kind,
                                    modality: Modality::Text,
                                    origin: Origin::AgentInferred,
                                    title: sig.title.clone(),
                                    content: sig.content.clone(),
                                    permanent: false,
                                    topic_path: Some(format!("ambient/{ag}")),
                                    project_uid: None,
                                    agent_id: Some(ag.clone()),
                                    branch: None,
                                    pinned: false,
                                    ephemeral: sig.due_at.is_some(),
                                    event_time: sig.due_at,
                                    expires_at: None,
                                    sensitivity: Sensitivity::Normal,
                                    file_anchors: vec![],
                                    region_override: None,
                                    metadata_json: None,
                                },
                                None,
                                None,
                            );
                            stored_count += 1;
                        }
                        if sig.is_poke && cfg.ambient.auto_extract_pokes {
                            let _ = store.scan_attention_pokes();
                        }
                    }

                    if !dry_run {
                        let _ = store.set_ambient_cursor(&key, &ag, slice_end as u64);
                    }
                }

                Ok(json!({
                    "files_scanned": files_scanned,
                    "extracted": extracted_count,
                    "stored": stored_count,
                    "dry_run": dry_run,
                    "previews": previews,
                }))
            };

            if once || dry_run {
                let res = run_once()?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                let poll = std::time::Duration::from_secs(cfg.ambient.poll_secs.max(3));
                loop {
                    let res = run_once()?;
                    if res["stored"].as_u64().unwrap_or(0) > 0 {
                        println!("{}", serde_json::to_string(&res)?);
                    }
                    tokio::time::sleep(poll).await;
                }
            }
        }
        Commands::Diff { git_ref } => {
            let root = find_project_root(meta.project.as_deref())
                .ok_or_else(|| anyhow::anyhow!("No project .locira/ folder found"))?;
            let diff_rep = compute_git_memory_diff(&root, &git_ref)?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&diff_rep)?);
            } else {
                println!("Locira Memory Diff vs {git_ref}:");
                println!(
                    "  Added: {} | Updated: {} | Superseded/Removed: {}",
                    diff_rep["added"].as_array().map(|a| a.len()).unwrap_or(0),
                    diff_rep["updated"].as_array().map(|a| a.len()).unwrap_or(0),
                    diff_rep["removed"].as_array().map(|a| a.len()).unwrap_or(0),
                );
            }
        }
        Commands::Blame { id_or_uid } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let blame = compute_memory_blame(&store, root.as_deref(), &id_or_uid)?;
            println!("{}", serde_json::to_string_pretty(&blame)?);
        }
        Commands::PrSummary { base_ref } => {
            let root = find_project_root(meta.project.as_deref())
                .ok_or_else(|| anyhow::anyhow!("No project .locira/ folder found"))?;
            let diff_rep = compute_git_memory_diff(&root, &base_ref)?;
            let added = diff_rep["added"].as_array().cloned().unwrap_or_default();
            let updated = diff_rep["updated"].as_array().cloned().unwrap_or_default();
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&diff_rep)?);
            } else {
                println!("### Locira Memory Delta (`{base_ref}..HEAD`)\n");
                println!("- **Added memories/skills:** {}", added.len());
                for a in added.iter().take(10) {
                    println!("  - `{}` — {}", a["kind"].as_str().unwrap_or("fact"), a["title"].as_str().unwrap_or(""));
                }
                println!("- **Updated / superseded:** {}", updated.len());
                for u in updated.iter().take(10) {
                    println!("  - `{}` — {}", u["kind"].as_str().unwrap_or("fact"), u["title"].as_str().unwrap_or(""));
                }
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn parse_jsonl_map_str(raw: &str) -> std::collections::HashMap<String, JsonlRecord> {
    let mut map = std::collections::HashMap::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<JsonlRecord>(t) {
            map.insert(rec.uid.clone(), rec);
        }
    }
    map
}

fn compute_git_memory_diff(project_root: &Path, git_ref: &str) -> Result<serde_json::Value> {
    let jsonl_path = project_root.join(".locira/memories.jsonl");
    let current = read_records_dedup(&jsonl_path)?;

    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(project_root)
        .arg("show")
        .arg(format!("{git_ref}:.locira/memories.jsonl"))
        .output();

    let prev = match out {
        Ok(o) if o.status.success() => parse_jsonl_map_str(&String::from_utf8_lossy(&o.stdout)),
        _ => std::collections::HashMap::new(),
    };

    let mut added = Vec::new();
    let mut updated = Vec::new();
    let mut removed = Vec::new();

    for (uid, rec) in &current {
        match prev.get(uid) {
            None => added.push(json!({ "uid": uid, "kind": rec.kind, "title": rec.title, "brain_region": rec.brain_region })),
            Some(old) if old.content_hash != rec.content_hash || old.freshness != rec.freshness => {
                updated.push(json!({
                    "uid": uid,
                    "kind": rec.kind,
                    "title": rec.title,
                    "old_freshness": old.freshness,
                    "new_freshness": rec.freshness,
                }));
            }
            _ => {}
        }
    }
    for (uid, old) in &prev {
        if !current.contains_key(uid) {
            removed.push(json!({ "uid": uid, "kind": old.kind, "title": old.title }));
        }
    }

    Ok(json!({
        "git_ref": git_ref,
        "added": added,
        "updated": updated,
        "removed": removed,
    }))
}

fn compute_memory_blame(
    store: &DualBrainStore,
    project_root: Option<&Path>,
    id_or_uid: &str,
) -> Result<serde_json::Value> {
    let mut val = store.blame_item(id_or_uid)?;
    if let (Some(root), Some(uid)) = (project_root, val["uid"].as_str().map(|s| s.to_string())) {
        if let Ok(out) = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["log", "-n", "3", "--oneline", "-S", &uid, "--", ".locira/memories.jsonl"])
            .output()
        {
            let commits: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.to_string())
                .collect();
            val["git_commits"] = json!(commits);
        }
    }
    Ok(val)
}

