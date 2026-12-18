use crate::*;
use crate::commands::CliMeta;

pub(crate) async fn handle_cognitive(cmd: Commands, meta: &CliMeta) -> Result<()> {
    let home = meta.home.clone();
    let _brain_id = &meta.brain_id;
    let _brain_name = &meta.brain_name;
    match cmd {
        Commands::Dream { cmd } => {
            let root = find_project_root(meta.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            match cmd {
                DreamCmd::Status => {
                    let runs = store.list_dream_runs(20)?;
                    println!("{}", serde_json::to_string_pretty(&runs)?);
                }
                DreamCmd::Proposals { status } => {
                    let filter = if status == "all" { None } else { Some(status.as_str()) };
                    let props = store.list_dream_proposals(filter)?;
                    println!("{}", serde_json::to_string_pretty(&props)?);
                }
                DreamCmd::Approve { id, all } => {
                    if all {
                        let pending = store.list_dream_proposals(Some("pending"))?;
                        for p in pending {
                            let res = store.approve_dream_proposal(p.id)?;
                            println!("Approved proposal #{} ({})", res.id, res.kind);
                        }
                    } else if let Some(pid) = id {
                        let res = store.approve_dream_proposal(pid)?;
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        anyhow::bail!("Provide proposal <id> or --all");
                    }
                }
                DreamCmd::Reject { id, all, kind } => {
                    if all {
                        let count = store.reject_all_pending_dream_proposals(kind.as_deref())?;
                        println!("Rejected {} pending proposal(s)", count);
                    } else if let Some(pid) = id {
                        let res = store.reject_dream_proposal(pid)?;
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        anyhow::bail!("Provide proposal <id> or --all");
                    }
                }
                DreamCmd::ApplyPatch { id } => {
                    let res = store.apply_dream_repo_patch(id)?;
                    println!("{}", serde_json::to_string_pretty(&res)?);
                }
                DreamCmd::Rollback { run_id, permanent } => {
                    let target = if permanent {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let count = store.rollback_dream_run(target, run_id)?;
                    println!("Rolled back dream run #{} ({} rows affected)", run_id, count);
                }
            }
        }
        Commands::Poke { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                PokeCmd::List { status, no_scan } => {
                    if !no_scan {
                        let _ = store.scan_attention_pokes();
                    }
                    let pokes = match status.as_deref() {
                        None => {
                            let mut combined = store.list_attention_pokes(Some("in_flight"), 50)?;
                            let due = store.pending_attention_pokes(50, false, false)?;
                            for p in due {
                                if !combined.iter().any(|existing| existing.id == p.id) {
                                    combined.push(p);
                                }
                            }
                            combined
                        }
                        Some("due") => store.pending_attention_pokes(50, false, false)?,
                        Some(st) => store.list_attention_pokes(Some(st), 50)?,
                    };
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&pokes)?);
                    } else if pokes.is_empty() {
                        println!("No due attention pokes.");
                    } else {
                        for p in pokes {
                            println!(
                                "#{} [{:?} | score={:.2} | {:?}] {}",
                                p.id, p.kind, p.score, p.status, p.title
                            );
                        }
                    }
                }
                PokeCmd::Scan => {
                    let upserted = store.scan_attention_pokes()?;
                    let due = store.pending_attention_pokes(20, false, false)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "scanned_upserted": upserted, "due": due }))?);
                    } else {
                        println!("Scanned attention sources: upserted={upserted}, due={}", due.len());
                    }
                }
                PokeCmd::Prompt { quiet } => {
                    let _ = store.scan_attention_pokes();
                    let due = store.pending_attention_pokes(3, true, false)?;
                    if !due.is_empty() {
                        let att_cfg = store.config.read().attention.clone();
                        let auto = AutonomyLevel::from_str(&att_cfg.default_autonomy);
                        for p in &due {
                            println!("{}", build_poke_prompt(p, auto));
                        }
                    } else if !quiet {
                        println!("No due Locira attention pokes.");
                    }
                }
                PokeCmd::Resolve {
                    id,
                    done,
                    status,
                    snooze,
                    note,
                } => {
                    let mut effective_snooze = snooze;
                    let st = if let Some(ref raw_status) = status {
                        match raw_status.trim().to_ascii_lowercase().as_str() {
                            "done" | "resolved" => AttentionStatus::Done,
                            "snooze" | "snoozed" => {
                                if effective_snooze.is_none() {
                                    effective_snooze = Some(1.0);
                                }
                                AttentionStatus::Snoozed
                            }
                            other => anyhow::bail!(
                                "invalid --status '{}'; expected 'done' or 'snoozed'",
                                other
                            ),
                        }
                    } else if effective_snooze.is_some() {
                        AttentionStatus::Snoozed
                    } else {
                        let _ = done;
                        AttentionStatus::Done
                    };
                    let item = store
                        .resolve_attention_poke(id, st, effective_snooze, note.as_deref())
                        .with_context(|| format!("brain home={}", store.locira_home.display()))?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&item)?);
                    } else {
                        println!("Poke #{} -> {:?}", item.id, item.status);
                    }
                }
                PokeCmd::Dispatch { id, dry_run } => {
                    let _ = store.scan_attention_pokes();
                    let att_cfg = store.config.read().attention.clone();
                    let target = if let Some(pid) = id {
                        store
                            .list_attention_pokes(Some("all"), 200)?
                            .into_iter()
                            .find(|p| p.id == pid)
                    } else {
                        store
                            .pending_attention_pokes(1, false, false)?
                            .into_iter()
                            .next()
                    };
                    let Some(item) = target else {
                        anyhow::bail!("No matching due attention poke found.");
                    };
                    if !dry_run && !store.mark_attention_in_flight(item.id)? {
                        anyhow::bail!("Poke #{} is already in_flight or reached max_attempts", item.id);
                    }
                    let home_str = store.locira_home.to_string_lossy().into_owned();
                    let mut extra_env = vec![
                        ("LOCIRA_HOME".to_string(), home_str.clone()),
                        ("LOCIRA_HOME_OVERRIDE".to_string(), home_str),
                    ];
                    if let Some(ref pdir) = store.project_dir {
                        let proot = if pdir.file_name().and_then(|s| s.to_str()) == Some(".locira") {
                            pdir.parent().unwrap_or(pdir)
                        } else {
                            pdir.as_path()
                        };
                        let pstr = proot.to_string_lossy().into_owned();
                        extra_env.push(("LOCIRA_PROJECT_ROOT".to_string(), pstr.clone()));
                        extra_env.push(("LOCIRA_PROJECT_ROOT_OVERRIDE".to_string(), pstr));
                    }
                    let res =
                        dispatch_poke_with_log_and_env(&item, &att_cfg, dry_run, None, Some(&extra_env))
                            .await;
                    if !dry_run {
                        let _ = store.finish_attention_dispatch(item.id, &res);
                    }
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        println!(
                            "Dispatch poke #{} (executor={}, autonomy={}, dry_run={}, launched={}): {}",
                            res.poke_id,
                            res.executor,
                            res.autonomy.as_str(),
                            res.dry_run,
                            res.launched,
                            res.command_preview
                        );
                    }
                }
            }
        }
        Commands::Sim { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                SimCmd::Open {
                    root_cause,
                    session,
                    failure_class,
                    tier,
                    permanent,
                } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let rec = store.open_sim_problem(
                        target,
                        OpenSimProblemRequest {
                            root_cause,
                            opened_session: session,
                            opened_project: None,
                            failure_class: failure_class.as_deref().map(FailureClass::from_str),
                            capability_tier: tier.as_deref().map(CapabilityTier::from_str),
                        },
                    )?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&rec)?);
                    } else {
                        println!("SIM {} (#{}) [{}]: {}", rec.problem.code, rec.problem.id, rec.problem.status.as_str(), rec.problem.root_cause);
                    }
                }
                SimCmd::Attempt {
                    problem_id,
                    what,
                    rationale,
                    predicted,
                    files,
                    model_id,
                    provider,
                    domain,
                    session,
                    lesson_id,
                    permanent,
                } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let att = store.record_sim_attempt(
                        target,
                        RecordSimAttemptRequest {
                            problem_id,
                            lesson_id,
                            session_id: session,
                            model_id,
                            provider,
                            domain,
                            what,
                            rationale,
                            files,
                            predicted,
                        },
                    )?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&att)?);
                    } else {
                        println!("SIM attempt #{} recorded under problem #{}", att.id, att.problem_id);
                    }
                }
                SimCmd::Verify {
                    attempt_id,
                    fixed,
                    missed,
                    passed,
                    total,
                    accepted,
                    permanent,
                } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let (att, st) = store.verify_sim_attempt(
                        target,
                        VerifySimAttemptRequest {
                            attempt_id,
                            fixed,
                            missed,
                            passed,
                            total,
                            accepted,
                        },
                    )?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "attempt": att, "problem_status": st.as_str() }))?);
                    } else {
                        println!(
                            "SIM attempt #{} verified ({}/{} passed, accepted={}, problem_status={})",
                            att.id, att.passed, att.total, att.accepted, st.as_str()
                        );
                    }
                }
                SimCmd::List { query, status } => {
                    let list = store.list_sim_problems(None, query.as_deref(), status.as_deref(), 50)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else if list.is_empty() {
                        println!("No matching SIM problems.");
                    } else {
                        for r in list {
                            println!(
                                "{} (#{}) [{}] ({} attempts): {}",
                                r.problem.code,
                                r.problem.id,
                                r.problem.status.as_str(),
                                r.attempts.len(),
                                r.problem.root_cause
                            );
                        }
                    }
                }
                SimCmd::Merge { permanent } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let rep = store.merge_duplicate_sim_problems(target)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!("Merged {} duplicate SIM problems.", rep.duplicates_merged);
                    }
                }
            }
        }
        Commands::Rsi { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                RsiCmd::Status => {
                    let profiles = store.list_harness_profiles()?;
                    let runs = store.list_rsi_runs(10)?;
                    let cfg = store.config.read().rsi.clone();
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "config": cfg, "profiles": profiles, "runs": runs }))?);
                    } else {
                        println!("Locira Bounded RSI (enabled={}, auto_tune_sleep={})", cfg.enabled, cfg.auto_tune_recall_in_sleep);
                        println!("  Active/Saved Profiles: {} | Recorded Runs: {}", profiles.len(), runs.len());
                        for p in profiles.iter().filter(|p| p.active) {
                            println!("  [ACTIVE #{}] {} ({})", p.id, p.profile_key, p.capability_tier.as_str());
                        }
                    }
                }
                RsiCmd::TuneRecall { apply } => {
                    let (run, proposed) = store.tune_recall_weights_cpu(apply)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "run": run, "proposed_weights": proposed }))?);
                    } else {
                        println!(
                            "RSI CPU Tune #{} [{}]: score {:.3} -> {:.3} (weights={:?})",
                            run.id, run.status, run.baseline_score, run.final_score, proposed
                        );
                    }
                }
                RsiCmd::GateCheck {
                    suite,
                    model,
                    base_score,
                    cand_score,
                    base_heldout,
                    cand_heldout,
                    predicted,
                    fixed,
                    p95_ms,
                    passes,
                    surface,
                } => {
                    let input = RsiGateInput {
                        base_target_score: base_score,
                        candidate_target_score: cand_score,
                        base_heldout_score: base_heldout,
                        candidate_heldout_score: cand_heldout,
                        predicted_fixes: predicted,
                        actual_fixed: fixed,
                        recall_p95_ms: p95_ms,
                        confirmed_passes: passes,
                        surface,
                    };
                    let (run, dec) = store.record_rsi_candidate_gate(&suite, &model, &input, json!({ "cli_gate_check": true }))?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "run": run, "decision": dec }))?);
                    } else {
                        println!(
                            "RSI Gate Run #{} [accepted={}]: delta={:+.3}{}",
                            run.id,
                            dec.accepted,
                            dec.target_delta,
                            dec.reject_reason.as_deref().map(|r| format!(" | reject: {r}")).unwrap_or_default()
                        );
                    }
                }
                RsiCmd::Prune { model, dry_run } => {
                    let recs = store.prune_for_model(&model, dry_run)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&recs)?);
                    } else if recs.is_empty() {
                        println!("No over-scaffolding lessons flagged for model '{model}'.");
                    } else {
                        for r in recs {
                            println!("  Lesson #{} ({}) -> {} ({})", r.lesson_id, r.title, r.action, r.reason);
                        }
                    }
                }
                RsiCmd::History { limit } => {
                    let runs = store.list_rsi_runs(limit)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&runs)?);
                    } else {
                        for r in runs {
                            println!(
                                "Run #{} [{}] {} ({}) {:.3} -> {:.3}",
                                r.id, r.status, r.mode, r.target_model_id, r.baseline_score, r.final_score
                            );
                        }
                    }
                }
                RsiCmd::Rollback { run_id } => {
                    let run = store.rollback_rsi_run(run_id)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&run)?);
                    } else {
                        println!("Rolled back RSI Run #{} to base profile {:?}", run.id, run.base_profile_id);
                    }
                }
                RsiCmd::VerifyCheck { check, text } => {
                    let (passed, detail) = evaluate_verification_check(&check, &text);
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "passed": passed, "detail": detail }))?);
                    } else {
                        println!("VerifyCheck passed={passed}: {detail}");
                    }
                }
            }
        }
        Commands::Curiosity { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                CuriosityCmd::Status => {
                    let st = store.curiosity_status()?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!(
                            "Curiosity: {} | proactivity={:.2} ({}) | pokes_24h={}/{} | open={} | seeds={} | discoveries={} | temperament={} (self_model={})",
                            if st.enabled { "ENABLED" } else { "disabled" },
                            st.proactivity,
                            st.band,
                            st.pokes_last_24h,
                            st.max_pokes_per_day,
                            st.open_curiosity_pokes,
                            st.queued_seeds,
                            st.discoveries_count,
                            st.base_temperament,
                            st.self_model_enabled,
                        );
                    }
                }
                CuriosityCmd::Enable => {
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.enabled".into(), json!(true));
                    let map = store.patch_settings(&patch)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&map)?);
                    } else {
                        println!("Proactive Curiosity enabled.");
                    }
                }
                CuriosityCmd::Disable => {
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.enabled".into(), json!(false));
                    let map = store.patch_settings(&patch)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&map)?);
                    } else {
                        println!("Proactive Curiosity disabled.");
                    }
                }
                CuriosityCmd::Proactivity { value } => {
                    let clamped = value.clamp(0.0, 1.0);
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.proactivity".into(), json!(clamped));
                    let _ = store.patch_settings(&patch)?;
                    let st = store.curiosity_status()?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!("Proactivity set to {:.2} (band: {}).", st.proactivity, st.band);
                    }
                }
                CuriosityCmd::Seed {
                    question,
                    topic,
                    depth,
                    permanent,
                } => {
                    let (target, id, uid) = store.add_curiosity_seed(
                        &question,
                        topic.as_deref(),
                        depth,
                        None,
                        permanent,
                    )?;
                    let scanned = if store.config.read().curiosity.enabled {
                        store.scan_curiosity_gaps().unwrap_or(0)
                    } else {
                        0
                    };
                    if meta.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&json!({
                                "id": id, "uid": uid, "store": target.as_str(), "scanned": scanned
                            }))?
                        );
                    } else {
                        println!("Seeded curiosity question #{id} ({}) [scanned={scanned}].", target.as_str());
                    }
                }
                CuriosityCmd::Scan => {
                    let added = store.scan_curiosity_gaps()?;
                    let pokes: Vec<_> = store
                        .list_attention_pokes(Some("open"), 50)?
                        .into_iter()
                        .filter(|p| p.kind == locira_core::types::AttentionKind::CuriosityGap)
                        .collect();
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "added": added, "open_curiosity_pokes": pokes }))?);
                    } else {
                        println!("Curiosity scan: added={added}, open={}", pokes.len());
                        for p in pokes {
                            println!("  #{} [score={:.2}] {}", p.id, p.score, p.title);
                        }
                    }
                }
                CuriosityCmd::Discoveries {
                    limit,
                    unshared,
                    include_resolved,
                } => {
                    let items = store.list_discoveries_filtered(limit, unshared, None, include_resolved)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("No pending self-researched discoveries.");
                    } else {
                        for d in items {
                            println!(
                                "#{} [score={:.2} | trust={:.2} | {}] {}",
                                d.id,
                                d.discovery_score,
                                d.trust_score,
                                if d.shared { "shared" } else { "quiet" },
                                d.title
                            );
                        }
                    }
                }
                CuriosityCmd::Verify { id, outcome, note } => {
                    let res = store
                        .record_discovery_feedback(id, &outcome, note.as_deref(), "cli_agent")
                        .await?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        println!("Discovery #{id} recorded as '{outcome}'.");
                    }
                }
                CuriosityCmd::AutoValidate => {
                    let (verified, debunked) = store.auto_validate_all_discoveries()?;
                    if meta.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&json!({
                                "verified": verified,
                                "debunked": debunked
                            }))?
                        );
                    } else {
                        println!("Auto-validated discoveries: verified={verified}, debunked={debunked}");
                    }
                }
            }
        }
        Commands::SelfModel { action } => {
            let root = find_project_root(meta.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                SelfCmd::Show => {
                    let prof = store.get_self_profile()?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&prof)?);
                    } else {
                        println!("Base Temperament: {}", prof.base_temperament);
                        for (label, list) in [
                            ("Temperament", &prof.temperament),
                            ("Likes", &prof.likes),
                            ("Dislikes", &prof.dislikes),
                            ("Curious About", &prof.curious_about),
                            ("Mind Changes", &prof.mind_changes),
                        ] {
                            if !list.is_empty() {
                                println!("  {label}:");
                                for t in list {
                                    println!("    #{} [{:.2}] {} — {}", t.id, t.valence, t.object_val, t.rationale);
                                }
                            }
                        }
                    }
                }
                SelfCmd::Prune { id } => {
                    let ok = store.prune_self_trait(id)?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "pruned": ok, "id": id }))?);
                    } else if ok {
                        println!("Pruned self trait #{id}.");
                    } else {
                        println!("Self trait #{id} not found or already pruned.");
                    }
                }
                SelfCmd::Temperament { preset } => {
                    let norm = preset.trim().to_ascii_lowercase();
                    if !locira_core::config::CuriositySection::is_valid_temperament(&norm) {
                        anyhow::bail!("Invalid temperament '{preset}'. Allowed: curious, craftsman, synthesizer, blank_slate");
                    }
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.base_temperament".into(), json!(norm));
                    let _ = store.patch_settings(&patch)?;
                    let seeded = store.ensure_self_temperament()?;
                    if meta.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "base_temperament": norm, "seeded": seeded }))?);
                    } else {
                        println!("Base temperament set to '{norm}' (seeded={seeded}).");
                    }
                }
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

