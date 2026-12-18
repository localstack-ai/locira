use locira_core::brains::user_home_dir;
use locira_setup::{
    apply_setup_plan, default_locira_bin, hardware_probe, install_single_agent, list_agent_statuses,
    service as setup_service, test_single_agent, uninstall_all, uninstall_single_agent, SetupOptions,
};

use crate::*;
use crate::commands::CliMeta;

pub(crate) async fn handle_ops(cmd: Commands, meta: &CliMeta) -> Result<()> {
    let home = meta.home.clone();
    let _brain_id = &meta.brain_id;
    let _brain_name = &meta.brain_name;
    match cmd {
        Commands::Ui {
            host,
            port,
            lan,
            tls,
            tls_port,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = Arc::new(CpuInferenceProvider::new(&home));
            let (tx, _rx) = broadcast::channel(1024);
            let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
            let researcher = Arc::new(
                LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                    .with_telemetry(tel.clone()),
            );
            locira_server::serve_with_options(
                &host,
                port,
                AppState {
                    store,
                    researcher,
                    telemetry_tx: tx,
                    telemetry_sink: tel,
                },
                locira_server::ServeOptions {
                    lan,
                    tls,
                    tls_port,
                },
            )
            .await?;
        }
        Commands::Mcp {
            transport,
            host,
            port,
            auto_init,
            direct,
        } => {
            if transport != "http" && !meta.direct && !direct {
                if let Some(ep) = try_discover_live_daemon(&home).await {
                    run_stdio_proxy(&ep.mcp_url, ep.proxy_token.as_deref()).await?;
                    return Ok(());
                }
            }
            let mut root = find_project_root(meta.project.as_deref());
            let store = if let Some(ref existing_root) = root {
                Arc::new(DualBrainStore::open(&home, Some(existing_root.as_path()))?)
            } else if auto_init {
                let cwd = std::env::current_dir()?;
                let user_home = std::env::var("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("/"));
                if let Some(detected) = find_auto_project_root(&cwd, &user_home) {
                    let pname = detected
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("project")
                        .to_string();
                    root = Some(detected.clone());
                    Arc::new(DualBrainStore::init_project(&home, &detected, &pname, None)?)
                } else {
                    Arc::new(DualBrainStore::open(&home, None)?)
                }
            } else {
                Arc::new(DualBrainStore::open(&home, root.as_deref())?)
            };
            let _ = &root;
            let infer = Arc::new(CpuInferenceProvider::new(&home));
            let cfg = store.config.read().clone();
            if transport == "http" {
                let (tx, _rx) = broadcast::channel(1024);
                let tel: Arc<dyn TelemetrySink> =
                    Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
                let researcher = Arc::new(
                    LeadResearcher::new(store.clone(), infer, cfg).with_telemetry(tel.clone()),
                );
                serve(
                    &host,
                    port,
                    AppState {
                        store,
                        researcher,
                        telemetry_tx: tx,
                        telemetry_sink: tel,
                    },
                )
                .await?;
            } else {
                let tel_url = resolve_telemetry_url(&home, &cfg.runtime.ui_telemetry_url);
                let tel: Arc<dyn TelemetrySink> = Arc::new(HttpTelemetrySink::from_url(&tel_url));
                let researcher = Arc::new(
                    LeadResearcher::new(store.clone(), infer, cfg).with_telemetry(tel.clone()),
                );
                run_stdio_server(store, researcher, tel).await?;
            }
        }
        Commands::Bench { items } => {
            let report = run_cpu_benchmark(items).await?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Bench ({} items): ingest_total={:.1}ms | recall_p50={:.2}ms | recall_p95={:.2}ms | mastery_graduated={} | delta_saved_tokens={}",
                    report["items"],
                    report["ingest_ms"],
                    report["recall_p50_ms"],
                    report["recall_p95_ms"],
                    report["mastery_graduated"],
                    report["delta_saved_tokens"]
                );
            }
        }
        Commands::ImportFerro {
            url,
            permanent,
            auto_split,
            include_private,
            include_media,
            no_settings,
            limit,
            dry_run,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let infer = CpuInferenceProvider::new(&home);
            let rep = ferro_import::import_from_ferro(
                &store,
                &infer,
                &ferro_import::FerroImportOptions {
                    url,
                    permanent,
                    auto_split,
                    include_private,
                    include_media,
                    sync_settings: !no_settings,
                    limit,
                    dry_run,
                },
            )
            .await?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Imported {} Ferro memories (fetched={}, skipped_existing={}, skipped_secrets={}, media={}, links={}, settings_synced={})",
                    rep.imported_items,
                    rep.fetched_items,
                    rep.skipped_existing,
                    rep.skipped_secrets,
                    rep.media_downloaded,
                    rep.links_imported,
                    rep.settings_synced
                );
                println!("Brain regions: {:?}", rep.by_region);
            }
        }
        Commands::Doctor => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let stats = store.viewer_stats()?;
            let cfg = store.config.read().clone();
            let ui_rt: Option<serde_json::Value> = std::fs::read_to_string(home.join("ui-runtime.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok());
            let _ = store.scan_attention_pokes();
            let due_pokes = store.pending_attention_pokes(10, false, false).unwrap_or_default();
            let open_sim = store.list_sim_problems(None, None, Some("open"), 20).unwrap_or_default();
            let models_rep = verify_model_manifest(&home).ok();
            let onnx_disabled = std::env::var("LOCIRA_DISABLE_ONNX").ok().as_deref() == Some("1");
            let onnx_active = !onnx_disabled
                && models_rep
                    .as_ref()
                    .map(|m| m.ready_count >= 2)
                    .unwrap_or(false);
            let rsi_runs = store.list_rsi_runs(5).unwrap_or_default();

            let doc = json!({
                "ok": true,
                "version": env!("CARGO_PKG_VERSION"),
                "locira_home": home.display().to_string(),
                "config_path": home.join("config.toml").display().to_string(),
                "project_root": root.as_ref().map(|p| p.display().to_string()),
                "stats": stats,
                "sleep": {
                    "provider": cfg.sleep.provider,
                    "model": cfg.sleep.model,
                    "api_base": cfg.sleep.effective_api_base(),
                    "api_key_set": cfg.sleep.resolve_api_key().is_some(),
                },
                "inference": {
                    "provider": cfg.inference.provider,
                    "embed_model": cfg.inference.embed_model,
                    "models_ready": models_rep.as_ref().map(|m| m.ready_count).unwrap_or(0),
                    "onnx_active": onnx_active,
                },
                "attention": {
                    "enabled": cfg.attention.enabled,
                    "default_autonomy": cfg.attention.default_autonomy,
                    "executor": cfg.attention.executor,
                    "due_pokes_count": due_pokes.len(),
                },
                "sim": {
                    "open_problems_count": open_sim.len(),
                },
                "rsi": {
                    "enabled": cfg.rsi.enabled,
                    "recent_runs": rsi_runs.len(),
                },
                "ui_runtime": ui_rt,
            });
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&doc)?);
            } else {
                println!("Locira Doctor v{}", env!("CARGO_PKG_VERSION"));
                println!("  Home:      {}", home.display());
                println!("  Project:   {}", root.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(Permanent Brain only)".into()));
                println!("  Memories:  {} items, {} links", stats.items, stats.links);
                let ready_n = models_rep.as_ref().map(|m| m.ready_count).unwrap_or(0);
                println!("  Inference: {} ({}, onnx_models_ready={}/2)", cfg.inference.provider, cfg.inference.embed_model, ready_n);
                println!("  Sleep LLM: {} / {}", cfg.sleep.provider, cfg.sleep.model);
                println!("  Attention: enabled={}, autonomy={}, executor={}, due_pokes={}", cfg.attention.enabled, cfg.attention.default_autonomy, cfg.attention.executor, due_pokes.len());
                println!("  Open SIM:  {} problems | RSI runs: {}", open_sim.len(), rsi_runs.len());
            }
        }
        Commands::Models { action } => match action {
            ModelsCmd::List => {
                let man = list_model_manifest(&home)?;
                if meta.json {
                    println!("{}", serde_json::to_string_pretty(&man)?);
                } else {
                    for m in &man.models {
                        println!(
                            "{:<13} | ready={} | {} | {}",
                            m.role, m.ready, m.model_id, m.path
                        );
                    }
                }
            }
            ModelsCmd::Verify => {
                let rep = verify_model_manifest(&home)?;
                if meta.json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!("Models verified ({}/{} ready in {})", rep.ready_count, rep.total, rep.models_dir);
                    for e in &rep.entries {
                        println!(
                            "  {:<13} | exists={} | checksum_ok={} | ready={}",
                            e.role, e.exists, e.checksum_ok, e.ready
                        );
                    }
                }
            }
            ModelsCmd::Recommend => {
                let rec = recommend_hardware_profile(&home.join("models"));
                let catalog = vetted_custom_models();
                if meta.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "recommendation": rec,
                            "catalog": catalog,
                        }))?
                    );
                } else {
                    println!(
                        "Hardware: {} CPU cores | {} GiB RAM | {} GiB free disk",
                        rec.cpu_cores, rec.total_ram_gb, rec.free_disk_gb
                    );
                    println!(
                        "Recommended profile: {} ({})",
                        rec.recommended_profile, rec.reason
                    );
                    println!("  text_embed: {}", rec.text_model);
                    println!("  reranker:   {}", rec.reranker_model);
                    println!("  visual:     {}", rec.visual_model);
                    println!(
                        "  est footprint: ~{} MB RAM, ~{} MB disk",
                        rec.estimated_ram_mb, rec.estimated_disk_mb
                    );
                    println!("Commercial-safe vetted models:");
                    for m in catalog {
                        println!("  - {:<42} [{}] ({}d, ~{} MB)", m.id, m.license, m.dims, m.size_mb);
                    }
                }
            }
            ModelsCmd::Bench { samples } => {
                let rep = benchmark_local_inference(&home, samples).await?;
                if meta.json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!(
                        "Bench ({} samples): text_model={} visual_model={}",
                        rep.samples, rep.text_model_id, rep.visual_model_id
                    );
                    println!(
                        "  embed:  {:.2} ms total ({:.2} ms/doc)",
                        rep.embed_total_ms, rep.embed_per_doc_ms
                    );
                    println!(
                        "  rerank: {:.2} ms total ({:.2} ms/doc)",
                        rep.rerank_total_ms, rep.rerank_per_doc_ms
                    );
                }
            }
            ModelsCmd::Pull { role, url } => {
                let entry = pull_model_artifact(&home, &role, url.as_deref()).await?;
                if meta.json {
                    println!("{}", serde_json::to_string_pretty(&entry)?);
                } else {
                    println!(
                        "Pulled model role={} ({}) sha256={}...",
                        entry.role,
                        entry.model_id,
                        &entry.sha256[..entry.sha256.len().min(12)]
                    );
                }
            }
        },
        Commands::Reindex { store: store_arg } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let cfg = store.config.read().clone();
            let infer = CpuInferenceProvider::with_config(&home, cfg.inference.clone());
            let target = match store_arg.as_str() {
                "permanent" => Some(StoreTarget::Permanent),
                "project" => Some(StoreTarget::Project),
                _ => None,
            };
            let rep = store
                .reindex_embeddings(target, &infer, &cfg.inference.embed_model)
                .await?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Reindexed permanent={}, project={} items in {:.2} ms (model={})",
                    rep.permanent_reindexed, rep.project_reindexed, rep.elapsed_ms, rep.embed_model_id
                );
            }
        }
        Commands::Setup {
            non_interactive,
            dry_run,
            profile,
            clients,
            all_detected,
            no_service,
            no_browser: _,
        } => {
            let root = find_project_root(meta.project.as_deref());
            let uh = user_home_dir();
            let probe = hardware_probe(&home);
            let mut chosen_profile = profile.clone();
            let mut use_all_detected = all_detected || clients.is_none();
            let mut install_service = !no_service;

            if !non_interactive && !dry_run && profile.is_none() && clients.is_none() {
                if let Ok(tty) = std::fs::File::open("/dev/tty") {
                    use std::io::{BufRead, BufReader, Write};
                    let mut reader = BufReader::new(tty);
                    println!(
                        "Detected hardware: {} CPU cores | {} GiB RAM -> recommended profile: {}",
                        probe.recommendation.cpu_cores,
                        probe.recommendation.total_ram_gb,
                        probe.recommendation.recommended_profile
                    );
                    print!(
                        "Choose model profile [lite/standard/max] (Enter for {}): ",
                        probe.recommendation.recommended_profile
                    );
                    let _ = std::io::stdout().flush();
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() {
                        let t = line.trim().to_ascii_lowercase();
                        if matches!(t.as_str(), "lite" | "standard" | "max") {
                            chosen_profile = Some(t);
                        }
                    }
                    print!("Configure all detected AI agents now? [Y/n]: ");
                    let _ = std::io::stdout().flush();
                    line.clear();
                    if reader.read_line(&mut line).is_ok()
                        && line.trim().eq_ignore_ascii_case("n")
                    {
                        use_all_detected = false;
                    }
                    if !no_service {
                        print!("Install user background daemon service? [y/N]: ");
                        let _ = std::io::stdout().flush();
                        line.clear();
                        install_service = reader.read_line(&mut line).is_ok()
                            && line.trim().eq_ignore_ascii_case("y");
                    }
                }
            } else if !non_interactive && profile.is_none() {
                // Non-tty or dry-run: keep safe defaults without auto-installing service unless requested
                install_service = !no_service;
            }

            let rep = apply_setup_plan(&SetupOptions {
                locira_home: home.clone(),
                user_home: uh,
                project_root: root,
                locira_bin: default_locira_bin(),
                profile: chosen_profile.or(Some(probe.recommendation.recommended_profile)),
                clients,
                all_detected: use_all_detected,
                install_service,
                enable_service_now: install_service && !dry_run,
                dry_run,
            })?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Setup {} (profile={}, clients={:?}, files={})",
                    if rep.dry_run { "dry-run plan" } else { "complete" },
                    rep.profile,
                    rep.applied_clients,
                    rep.files_written.len()
                );
                for f in &rep.files_written {
                    println!("  - {f}");
                }
                if let Some(ref b) = rep.backup_dir {
                    println!("Backups saved in: {b}");
                }
            }
        }
        Commands::Agents { action } => {
            let root = find_project_root(meta.project.as_deref());
            let uh = user_home_dir();
            let bin = default_locira_bin();
            match action {
                AgentsCmd::List => {
                    let agents = list_agent_statuses(&home, &uh, root.as_deref())?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&agents)?);
                    } else {
                        for a in &agents {
                            println!(
                                "{:<15} | detected={:<5} | configured={:<5} | {:<10} | {}",
                                a.id, a.detected, a.configured, a.method, a.name
                            );
                        }
                    }
                }
                AgentsCmd::Install { id } => {
                    let rep = install_single_agent(&home, &uh, root.as_deref(), &id, &bin)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!("Configured '{}' ({} file(s) updated).", id, rep.files_written.len());
                    }
                }
                AgentsCmd::Uninstall { id } => {
                    let files = uninstall_single_agent(&home, &uh, root.as_deref(), &id)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "removed": files }))?);
                    } else {
                        println!("Uninstalled Locira integration for '{}' ({} file(s) updated).", id, files.len());
                    }
                }
                AgentsCmd::Test { id } => {
                    let rep = test_single_agent(&home, &uh, root.as_deref(), &id, &bin)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!("Agent '{}' test: ok={}", rep.client_id, rep.ok);
                        for d in &rep.details {
                            println!("  - {d}");
                        }
                    }
                }
            }
        }
        Commands::Service { action } => {
            let uh = user_home_dir();
            let bin = default_locira_bin();
            match action {
                ServiceCmd::Install => {
                    let p = setup_service::install_service(&bin, &home, &uh, true)?;
                    println!("Installed Locira user service -> {}", p.display());
                }
                ServiceCmd::Uninstall => {
                    let removed = setup_service::uninstall_service(&uh, true)?;
                    println!("Uninstalled Locira user service (removed={removed}).");
                }
                ServiceCmd::Status => {
                    let st = setup_service::service_status(&home, &uh);
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!(
                            "Service ({}): installed={}, running={}, unit={}",
                            st.platform, st.installed, st.running, st.unit_path
                        );
                    }
                }
            }
        }
        Commands::Uninstall { purge_data } => {
            let root = find_project_root(meta.project.as_deref());
            let uh = user_home_dir();
            let removed = uninstall_all(&home, &uh, root.as_deref(), purge_data)?;
            if meta.json {
                println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "removed": removed, "purge_data": purge_data }))?);
            } else {
                println!("Removed {} integration file(s) (purge_data={}).", removed.len(), purge_data);
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

async fn run_cpu_benchmark(item_count: usize) -> Result<serde_json::Value> {
    let base = std::env::temp_dir().join(format!("locira_bench_{}", uuid::Uuid::now_v7()));
    let home = base.join("home");
    let proj = base.join("proj");
    std::fs::create_dir_all(&proj)?;

    let store = Arc::new(DualBrainStore::init_project(&home, &proj, "bench-proj", None)?);
    let infer = Arc::new(CpuInferenceProvider::new(&home));

    let t_ingest = Instant::now();
    for i in 0..item_count {
        let title = format!("Memory item {i} topic_{}", i % 20);
        let content = format!(
            "Detailed cognitive memory entry {i} covering api_contract, sqlite_wal, and workflow_{}.",
            i % 15
        );
        let vt = infer
            .embed_text_batch(&[content.as_str()])
            .await?
            .pop();
        store.remember(
            &RememberRequest {
                kind: if i % 7 == 0 { ItemKind::Decision } else { ItemKind::Fact },
                modality: Modality::Text,
                origin: Origin::AgentInferred,
                title,
                content,
                permanent: i % 10 == 0,
                topic_path: Some(format!("bench/group_{}", i % 10)),
                project_uid: None,
                agent_id: None,
                branch: None,
                pinned: i % 25 == 0,
                ephemeral: i % 30 == 0,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![],
                region_override: None,
                metadata_json: None,
            },
            vt.as_ref(),
            None,
        )?;
    }
    let ingest_ms = t_ingest.elapsed().as_secs_f64() * 1000.0;

    // Test Mastery Gate 3-win graduation
    let (_, lid, _, _) = store.record_lesson(
        &RecordLessonRequest {
            title: "Bench verify api_contract first".into(),
            trigger_pattern: "api_contract workflow".into(),
            procedure_text: "Always check sqlite_wal and api_contract before edits.".into(),
            anti_pattern: None,
            verification_check: None,
            scope: LessonScope::Universal,
            topic_path: Some("bench/lessons".into()),
            session_id: "b1".into(),
            initial_outcome: Outcome::Success,
        },
        None,
    )?;
    let _ = locira_core::traits::StorageBackend::record_evidence(
        store.as_ref(),
        EvidenceRequest {
            item_id: lid,
            store: StoreTarget::Project,
            session_id: "b2".into(),
            outcome: Outcome::Success,
            note: None,
            verify_output: None,
        },
    )
    .await?;
    let tr3 = locira_core::traits::StorageBackend::record_evidence(
        store.as_ref(),
        EvidenceRequest {
            item_id: lid,
            store: StoreTarget::Project,
            session_id: "b3".into(),
            outcome: Outcome::Success,
            note: None,
            verify_output: None,
        },
    )
    .await?;

    let researcher = LeadResearcher::new(store, infer, locira_core::LociraConfig::default());
    let mut latencies = Vec::with_capacity(25);
    for q_idx in 0..25 {
        let t = Instant::now();
        let _ = researcher
            .recall(&RecallRequest {
                query: format!("api_contract sqlite_wal workflow_{}", q_idx % 10),
                ..Default::default()
            })
            .await?;
        latencies.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = latencies[latencies.len() / 2];
    let p95 = latencies[((latencies.len() as f64) * 0.95) as usize];

    // Measure Session Delta token savings
    let _b1 = researcher
        .recall(&RecallRequest {
            query: "api_contract sqlite_wal".into(),
            session_id: Some("delta_s".into()),
            delta: true,
            ..Default::default()
        })
        .await?;
    let b2 = researcher
        .recall(&RecallRequest {
            query: "api_contract sqlite_wal".into(),
            session_id: Some("delta_s".into()),
            delta: true,
            ..Default::default()
        })
        .await?;

    let _ = std::fs::remove_dir_all(&base);
    Ok(json!({
        "items": item_count,
        "ingest_ms": ingest_ms,
        "recall_p50_ms": p50,
        "recall_p95_ms": p95,
        "mastery_graduated": tr3.graduated_to_permanent,
        "delta_saved_tokens": b2.token_budget.delta_saved_est,
        "delta_omitted_count": b2.delta_omitted_ids.len(),
    }))
}

