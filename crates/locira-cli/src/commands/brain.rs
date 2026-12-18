use crate::*;
use crate::commands::CliMeta;

pub(crate) async fn handle_brain(cmd: Commands, meta: &CliMeta) -> Result<()> {
    let home = meta.home.clone();
    let _brain_id = &meta.brain_id;
    let _brain_name = &meta.brain_name;
    match cmd {
        Commands::Init { name, summary, tags } => {
            let root = meta
                .project
                .clone()
                .unwrap_or_else(|| std::env::current_dir().unwrap());
            let proj_name = name.unwrap_or_else(|| {
                root.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("project")
                    .to_string()
            });
            let tag_list = parse_tags_csv(tags.as_deref());
            let store = DualBrainStore::init_project_with_tags(
                &home,
                &root,
                &proj_name,
                summary.as_deref(),
                tag_list.clone(),
            )?;
            let out = json!({
                "status": "initialized",
                "project_uid": store.project_uid,
                "project_dir": store.project_dir,
                "permanent_dir": store.permanent_dir,
                "tags": tag_list,
            });
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("Initialized Locira brain for '{proj_name}' at {}", root.display());
            }
        }
        Commands::Projects { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                ProjectsCmd::List => {
                    let list = store.list_projects()?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else {
                        for p in list {
                            println!("{} ({}) -> {}", p.name, p.uid, p.root_path);
                        }
                    }
                }
                ProjectsCmd::Link { src_id, dst_id, rel } => {
                    let target = if store.project_db.is_some() {
                        StoreTarget::Project
                    } else {
                        StoreTarget::Permanent
                    };
                    let edge_rel = EdgeRel::from_str(&rel).unwrap_or(EdgeRel::ReferencesProject);
                    let id = store.link_items(target, src_id, dst_id, edge_rel, 1.0, "curated")?;
                    println!("{}", json!({ "edge_id": id }));
                }
                ProjectsCmd::Tag { project, tags } => {
                    let mut parsed = Vec::new();
                    for raw in &tags {
                        for t in parse_tags_csv(Some(raw.as_str())) {
                            if !parsed.iter().any(|x: &String| x.eq_ignore_ascii_case(&t)) {
                                parsed.push(t);
                            }
                        }
                    }
                    let updated = store.update_project_tags(&project, &parsed)?;
                    if !updated {
                        anyhow::bail!("Project '{project}' not found");
                    }
                    println!("{}", json!({ "ok": true, "project": project, "tags": parsed }));
                }
            }
        }
        Commands::Sleep => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let cfg = store.config.read().clone();
            let infer = CpuInferenceProvider::with_config(&home, cfg.inference.clone());
            let (rep, _, _) = store
                .run_sleep_consolidation_with_infer(Some(&infer))
                .await?;
            if rep.items_reclassified > 0
                || rep.lessons_graduated > 0
                || rep.duplicates_merged > 0
                || rep.links_created > 0
            {
                let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
                let tel = HttpTelemetrySink::from_url(&tel_url);
                tel.emit(TelemetryEvent::ConsolidationMigrate {
                    item_id: 0,
                    from_region: BrainRegion::Hippocampus,
                    to_region: BrainRegion::BasalGanglia,
                    stage: LessonStage::Graduated,
                })
                .await;
            }
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Sleep complete ({}/{}): reclassified={}, links_created={}, dupes={}, graduated={}, llm_items={}, llm_lessons={}, llm_facts={}, anchors_checked={}, anchors_changed={}, pruned={}",
                    rep.sleep_provider,
                    rep.sleep_model,
                    rep.items_reclassified,
                    rep.links_created,
                    rep.duplicates_merged,
                    rep.lessons_graduated,
                    rep.llm_items_processed,
                    rep.llm_lessons_extracted,
                    rep.llm_facts_extracted,
                    rep.anchors_checked,
                    rep.anchors_changed,
                    rep.items_pruned
                );
                if let Some(ref w) = rep.sleep_warning {
                    eprintln!("Warning: {w}");
                }
            }
        }
        Commands::Rebuild => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let count = store.rebuild_project_from_jsonl()?;
            println!("{}", json!({ "rebuilt_items": count }));
        }
        Commands::Pack { action } => {
            let root = find_project_root(meta.project.as_deref());
            match action {
                PackCmd::Export {
                    out_path,
                    topic,
                    graduated_only,
                    pack_id,
                    domain,
                    summary,
                    tags,
                    tested_models,
                } => {
                    let store = DualBrainStore::open(&home, root.as_deref())?;
                    let tag_list = parse_tags_csv(tags.as_deref());
                    let rep = export_ctxpack_full(
                        &store,
                        &out_path,
                        topic.as_deref(),
                        graduated_only,
                        pack_id.as_deref(),
                        domain.as_deref(),
                        summary.as_deref(),
                        tag_list,
                        tested_models,
                    )?;
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                }
                PackCmd::Inspect { in_path } => {
                    let rep = inspect_ctxpack(&in_path)?;
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                }
                PackCmd::Import {
                    in_path,
                    trust_pack,
                    no_reindex,
                } => {
                    let store = DualBrainStore::open(&home, root.as_deref())?;
                    let rep = import_ctxpack_with_trust(&store, &in_path, trust_pack)?;
                    let mut reindexed = 0usize;
                    if !no_reindex && rep.imported > 0 {
                        let cfg = store.config.read().clone();
                        let infer = CpuInferenceProvider::with_config(&home, cfg.inference.clone());
                        let target = if store.project_db.is_some() {
                            Some(StoreTarget::Project)
                        } else {
                            Some(StoreTarget::Permanent)
                        };
                        let rx = store
                            .reindex_embeddings(target, &infer, &cfg.inference.embed_model)
                            .await?;
                        reindexed = rx.permanent_reindexed + rx.project_reindexed;
                    }
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "imported": rep.imported,
                            "skipped": rep.skipped,
                            "reindexed": reindexed,
                        }))?
                    );
                }
                PackCmd::Install {
                    source,
                    mode,
                    name,
                    tags,
                    summary,
                    trust_pack,
                    no_reindex,
                } => {
                    let src_trimmed = source.trim();
                    let bytes = if src_trimmed.starts_with("http://")
                        || src_trimmed.starts_with("https://")
                    {
                        let client = reqwest::Client::builder()
                            .timeout(std::time::Duration::from_secs(120))
                            .build()?;
                        client
                            .get(src_trimmed)
                            .send()
                            .await?
                            .error_for_status()?
                            .bytes()
                            .await?
                            .to_vec()
                    } else {
                        std::fs::read(src_trimmed)?
                    };

                    let inspected = inspect_ctxpack_bytes(&bytes)?;
                    if !inspected.checksum_valid {
                        anyhow::bail!("ctxpack checksum mismatch");
                    }

                    let eff_mode = mode.trim().to_ascii_lowercase();
                    if eff_mode == "merge" {
                        let store = DualBrainStore::open(&home, root.as_deref())?;
                        let (rep, manifest) =
                            import_ctxpack_bytes_with_trust(&store, &bytes, trust_pack)?;
                        let mut reindexed = 0usize;
                        if !no_reindex && rep.imported > 0 {
                            let cfg = store.config.read().clone();
                            let infer =
                                CpuInferenceProvider::with_config(&home, cfg.inference.clone());
                            let target = if store.project_db.is_some() {
                                Some(StoreTarget::Project)
                            } else {
                                Some(StoreTarget::Permanent)
                            };
                            let rx = store
                                .reindex_embeddings(target, &infer, &cfg.inference.embed_model)
                                .await?;
                            reindexed = rx.permanent_reindexed + rx.project_reindexed;
                        }
                        let out = json!({
                            "ok": true,
                            "mode": "merge",
                            "pack_id": manifest.pack_id,
                            "imported": rep.imported,
                            "skipped": rep.skipped,
                            "reindexed": reindexed,
                        });
                        println!("{}", serde_json::to_string_pretty(&out)?);
                    } else if eff_mode == "sub-brain" || eff_mode == "subbrain" {
                        let raw_slug = name
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .or_else(|| {
                                let p = inspected.manifest.pack_id.trim();
                                if p.is_empty() { None } else { Some(p) }
                            })
                            .or(inspected.manifest.domain.as_deref())
                            .unwrap_or("sub-brain");
                        let slug = slugify_brain_id(raw_slug)?;

                        let mut tag_list = parse_tags_csv(tags.as_deref());
                        if tag_list.is_empty() {
                            tag_list = inspected.manifest.tags.clone();
                        }
                        if !tag_list.iter().any(|t| t.eq_ignore_ascii_case(&slug)) {
                            tag_list.insert(0, slug.clone());
                        }
                        let eff_summary = summary
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                            .or_else(|| inspected.manifest.summary.clone())
                            .unwrap_or_else(|| format!("Sub-brain plugin: {slug}"));

                        let sub_dir = home.join("sub-brains").join(&slug);
                        std::fs::create_dir_all(&sub_dir)?;
                        let sub_store = DualBrainStore::init_project_with_tags(
                            &home,
                            &sub_dir,
                            &slug,
                            Some(&eff_summary),
                            tag_list.clone(),
                        )?;
                        let (rep, manifest) =
                            import_ctxpack_bytes_with_trust(&sub_store, &bytes, trust_pack)?;
                        let mut reindexed = 0usize;
                        if !no_reindex && rep.imported > 0 {
                            let cfg = sub_store.config.read().clone();
                            let infer =
                                CpuInferenceProvider::with_config(&home, cfg.inference.clone());
                            let rx = sub_store
                                .reindex_embeddings(
                                    Some(StoreTarget::Project),
                                    &infer,
                                    &cfg.inference.embed_model,
                                )
                                .await?;
                            reindexed = rx.project_reindexed;
                        }
                        let out = json!({
                            "ok": true,
                            "mode": "sub-brain",
                            "pack_id": manifest.pack_id,
                            "slug": slug,
                            "project_uid": sub_store.project_uid,
                            "sub_brain_path": sub_dir.display().to_string(),
                            "tags": tag_list,
                            "imported": rep.imported,
                            "skipped": rep.skipped,
                            "reindexed": reindexed,
                        });
                        println!("{}", serde_json::to_string_pretty(&out)?);
                    } else {
                        anyhow::bail!("Unknown install mode '{mode}' (expected 'sub-brain' or 'merge')");
                    }
                }
            }
        }
        Commands::Backup { out } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let res = create_brain_backup(&store, "core", None)?;
            let out_path = out.unwrap_or_else(|| PathBuf::from(&res.filename));
            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            std::fs::write(&out_path, &res.bytes)?;
            if meta.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "path": out_path.display().to_string(),
                        "bytes": res.bytes.len(),
                        "manifest": res.manifest,
                    }))?
                );
            } else {
                println!(
                    "Saved full backup to {} ({} bytes · {} memories · {} tracts · {} media files)",
                    out_path.display(),
                    res.bytes.len(),
                    res.manifest.item_count,
                    res.manifest.link_count,
                    res.manifest.media_files
                );
            }
        }
        Commands::Restore {
            archive,
            no_safety_backup,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let bytes = std::fs::read(&archive)?;
            let report = restore_brain_backup(&store, &bytes, !no_safety_backup)?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Restored {} file(s): {} memories · {} tracts · {} media files (project_restored={})",
                    report.restored_files,
                    report.permanent_items,
                    report.links,
                    report.media_files,
                    report.project_restored
                );
                if let Some(sb) = report.safety_backup_path {
                    println!("Safety backup saved at: {sb}");
                }
                if let Some(note) = report.project_note {
                    println!("Note: {note}");
                }
            }
        }
        Commands::Brain { cmd } => {
            use locira_core::brains::{
                assign_hermes_profiles, create_brain, discover_hermes_profiles_for_registry,
                load_or_init_registry, unregister_brain, user_home_dir, CreateBrainRequest,
            };
            match cmd {
                BrainCmd::List => {
                    let reg = load_or_init_registry(&home)?;
                    let profiles = discover_hermes_profiles_for_registry(
                        &home,
                        &user_home_dir(),
                        &reg.brains,
                    );
                    if meta.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&json!({
                                "default_brain": "core",
                                "brains": reg.brains,
                                "hermes_profiles": profiles,
                            }))?
                        );
                    } else {
                        println!("Brains ({}):", reg.brains.len());
                        for b in &reg.brains {
                            let tag = if b.isolated { "private 0700" } else { "shared core" };
                            let agents = if b.agents.is_empty() {
                                "none".to_string()
                            } else {
                                b.agents.join(", ")
                            };
                            println!("  - {} ({}) [{}] -> {} | agents: {}", b.id, b.name, tag, b.path, agents);
                        }
                    }
                }
                BrainCmd::Create {
                    id,
                    name,
                    description,
                    path,
                    hermes_profiles,
                    sync_turns,
                    isolated,
                } => {
                    let entry = create_brain(
                        &home,
                        CreateBrainRequest {
                            id,
                            name,
                            description,
                            path,
                            isolated: Some(isolated),
                            hermes_profiles,
                            sync_turns,
                            ..Default::default()
                        },
                    )?;
                    let _ = DualBrainStore::open(std::path::Path::new(&entry.path), None)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "brain": entry }))?);
                    } else {
                        println!("Created brain '{}' at {}", entry.id, entry.path);
                    }
                }
                BrainCmd::Assign {
                    id,
                    hermes_profiles,
                    sync_turns,
                } => {
                    let entry = assign_hermes_profiles(&home, &id, &hermes_profiles, sync_turns)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "brain": entry }))?);
                    } else {
                        println!("Wired {} -> brain '{}'", entry.agents.join(", "), entry.id);
                    }
                }
                BrainCmd::Remove { id } => {
                    let removed = unregister_brain(&home, &id)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "removed": removed }))?);
                    } else {
                        println!("Unregistered '{}' (directory kept at {})", removed.id, removed.path);
                    }
                }
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

