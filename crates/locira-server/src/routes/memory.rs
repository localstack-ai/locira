use crate::*;

pub(crate) async fn emit_sleep_telemetry(
    tel: &Arc<dyn TelemetrySink>,
    nodes: &[i64],
    edges: &[(i64, i64)],
) {
    let sid = "sleep_wave".to_string();
    tel.emit(TelemetryEvent::RecallStart {
        recall_id: sid.clone(),
        query: "Sleep Consolidation".into(),
        intent: "sleep_consolidation".into(),
        source: "sleep".into(),
    })
    .await;
    if !nodes.is_empty() {
        tel.emit(TelemetryEvent::InternHit {
            recall_id: sid.clone(),
            intern: "sleep".into(),
            color: "#facc15".into(),
            node_ids: nodes.to_vec(),
            t_offset_ms: 10,
        })
        .await;
    }
    if !edges.is_empty() {
        tel.emit(TelemetryEvent::SpreadingEdge {
            recall_id: sid.clone(),
            edges: edges.to_vec(),
        })
        .await;
    }
    tel.emit(TelemetryEvent::BriefReady {
        recall_id: sid,
        total_ms: 0.0,
        item_count: nodes.len(),
        query: None,
        brief_text: None,
    })
    .await;
}

pub(crate) async fn sleep_brain_and_projects(
    srv: &ServerState,
    brain_id: &str,
    base_store: Arc<DualBrainStore>,
    base_researcher: Arc<LeadResearcher>,
) -> (Value, Vec<i64>, Vec<(i64, i64)>) {
    append_sleep_log(
        &srv.sleep_log,
        &format!("[Sleep] Running consolidation & dreaming on Permanent Brain '{brain_id}'..."),
    );
    let perm_res = base_store
        .run_sleep_consolidation_with_infer(Some(base_researcher.infer.as_ref()))
        .await;
    let mut all_nodes = Vec::new();
    let mut all_edges = Vec::new();
    let perm_json = match perm_res {
        Ok((rep, nodes, edges)) => {
            append_sleep_log(
                &srv.sleep_log,
                &format!(
                    "[Sleep] Permanent '{brain_id}': sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                    rep.items_reclassified,
                    rep.links_created,
                    rep.llm_items_processed,
                    rep.llm_lessons_extracted,
                    rep.llm_curiosity_seeds,
                    rep.lessons_graduated,
                    rep.sleep_warning
                        .as_ref()
                        .map(|w| format!(" (warning: {w})"))
                        .unwrap_or_default()
                ),
            );
            all_nodes.extend(nodes);
            all_edges.extend(edges);
            json!({ "ok": true, "report": rep })
        }
        Err(e) => {
            append_sleep_log(
                &srv.sleep_log,
                &format!("[Sleep] Permanent '{brain_id}' error: {e}"),
            );
            json!({ "ok": false, "error": e.to_string() })
        }
    };

    let startup_proj_canon = base_store
        .project_dir
        .as_ref()
        .and_then(|d| d.parent())
        .and_then(|p| p.canonicalize().ok());
    let mut project_reports = Vec::new();
    let mut projects_slept = 0usize;

    for proj in base_store.list_projects().unwrap_or_default() {
        let proj_path = FsPath::new(&proj.root_path);
        let dot = proj_path.join(".locira");
        let has_db = dot.join("memory.db").is_file() || dot.join("project.db").is_file();
        if !proj_path.is_dir() || !has_db {
            continue;
        }
        if startup_proj_canon
            .as_ref()
            .is_some_and(|sp| proj_path.canonicalize().ok().as_ref() == Some(sp))
        {
            continue;
        }
        append_sleep_log(
            &srv.sleep_log,
            &format!("[Sleep] Running Project Brain '{}' ({})...", proj.name, proj.root_path),
        );
        match srv.open_project_store(brain_id, &base_store, &proj) {
            Ok((p_store, p_res)) => {
                match p_store
                    .run_sleep_consolidation_with_infer(Some(p_res.infer.as_ref()))
                    .await
                {
                    Ok((rep, nodes, edges)) => {
                        projects_slept += 1;
                        append_sleep_log(
                            &srv.sleep_log,
                            &format!(
                                "[Sleep] Project '{}': sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                                proj.name,
                                rep.items_reclassified,
                                rep.links_created,
                                rep.llm_items_processed,
                                rep.llm_lessons_extracted,
                                rep.llm_curiosity_seeds,
                                rep.lessons_graduated,
                                rep.sleep_warning
                                    .as_ref()
                                    .map(|w| format!(" (warning: {w})"))
                                    .unwrap_or_default()
                            ),
                        );
                        all_nodes.extend(nodes);
                        all_edges.extend(edges);
                        project_reports.push(json!({
                            "uid": proj.uid,
                            "name": proj.name,
                            "root_path": proj.root_path,
                            "ok": true,
                            "report": rep,
                        }));
                    }
                    Err(e) => {
                        append_sleep_log(
                            &srv.sleep_log,
                            &format!("[Sleep] Project '{}' error: {e}", proj.name),
                        );
                        project_reports.push(json!({
                            "uid": proj.uid,
                            "name": proj.name,
                            "root_path": proj.root_path,
                            "ok": false,
                            "error": e.to_string(),
                        }));
                    }
                }
            }
            Err(err) => {
                append_sleep_log(
                    &srv.sleep_log,
                    &format!("[Sleep] Project '{}' open error: {err}", proj.name),
                );
                project_reports.push(json!({
                    "uid": proj.uid,
                    "name": proj.name,
                    "root_path": proj.root_path,
                    "ok": false,
                    "error": err,
                }));
            }
        }
    }

    (
        json!({
            "ok": true,
            "brain_id": brain_id,
            "permanent": perm_json,
            "projects": project_reports,
            "projects_slept": projects_slept,
        }),
        all_nodes,
        all_edges,
    )
}


pub(crate) async fn get_sleep_log(State(st): State<ServerState>) -> impl IntoResponse {
    let running = st.sleep_running.load(Ordering::Relaxed);
    let (log, updated_at) = st.sleep_log.read().clone();
    Json(json!({
        "running": running,
        "log": log,
        "updated_at": updated_at,
    }))
    .into_response()
}

pub(crate) async fn post_sleep_project(
    State(st): State<ServerState>,
    Path(uid): Path<String>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (brain_id, base_store, base_researcher) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let (proj_name, proj_root, p_store, p_res) =
        if base_store.project_uid.as_deref() == Some(uid.as_str()) {
            let root = base_store
                .project_dir
                .as_deref()
                .map(|d| {
                    if d.file_name().and_then(|s| s.to_str()) == Some(".locira") {
                        d.parent().unwrap_or(d)
                    } else {
                        d
                    }
                    .to_string_lossy()
                    .to_string()
                })
                .unwrap_or_default();
            let pname = Some(base_store.config.read().project.name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| uid.clone());
            (pname, root, base_store.clone(), base_researcher.clone())
        } else {
            let Some(proj) = base_store
                .list_projects()
                .unwrap_or_default()
                .into_iter()
                .find(|p| p.uid == uid)
            else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "ok": false, "error": format!("Project '{uid}' not found") })),
                )
                    .into_response();
            };
            let (ps, pr) = match st.open_project_store(&brain_id, &base_store, &proj) {
                Ok(pair) => pair,
                Err(e) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "ok": false, "error": e })),
                    )
                        .into_response();
                }
            };
            (proj.name, proj.root_path, ps, pr)
        };
    if st
        .sleep_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "Sleep consolidation is already running" })),
        )
            .into_response();
    }
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());
    reset_sleep_log(
        &st.sleep_log,
        &format!("[Sleep] Starting sleep consolidation for Project '{proj_name}' ({proj_root})..."),
    );
    match p_store
        .run_sleep_consolidation_with_infer(Some(p_res.infer.as_ref()))
        .await
    {
        Ok((rep, nodes, edges)) => {
            append_sleep_log(
                &st.sleep_log,
                &format!(
                    "[Sleep] Finished '{proj_name}': sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                    rep.items_reclassified,
                    rep.links_created,
                    rep.llm_items_processed,
                    rep.llm_lessons_extracted,
                    rep.llm_curiosity_seeds,
                    rep.lessons_graduated,
                    rep.sleep_warning
                        .as_ref()
                        .map(|w| format!(" (warning: {w})"))
                        .unwrap_or_default()
                ),
            );
            emit_sleep_telemetry(&st.default.telemetry_sink, &nodes, &edges).await;
            Json(json!({
                "ok": true,
                "project": { "uid": uid, "name": proj_name, "root_path": proj_root },
                "report": rep,
            }))
            .into_response()
        }
        Err(e) => {
            append_sleep_log(&st.sleep_log, &format!("[Sleep] Error: {e}"));
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response()
        }
    }
}

pub(crate) async fn post_sleep_all_projects(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (brain_id, base_store, base_researcher) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    if st
        .sleep_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "Sleep consolidation is already running" })),
        )
            .into_response();
    }
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());
    reset_sleep_log(
        &st.sleep_log,
        &format!("[Sleep All] Sleeping Permanent Brain '{brain_id}' + all registered projects..."),
    );
    let (summary, nodes, edges) =
        sleep_brain_and_projects(&st, &brain_id, base_store, base_researcher).await;
    append_sleep_log(&st.sleep_log, "[Sleep All] Sweep finished.");
    emit_sleep_telemetry(&st.default.telemetry_sink, &nodes, &edges).await;
    Json(summary).into_response()
}

pub(crate) async fn post_sleep(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    if !layers.include_permanent && layers.projects.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": "No brains are turned ON — turn on Permanent or at least one Project Brain first."
            })),
        )
            .into_response();
    }
    if st
        .sleep_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "Sleep consolidation is already running" })),
        )
            .into_response();
    }
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());

    let mut target_names: Vec<String> = Vec::new();
    if layers.include_permanent {
        target_names.push(format!("Permanent ({})", layers.brain_id));
    }
    for (_, pname, _, _, _) in &layers.projects {
        target_names.push(pname.clone());
    }
    reset_sleep_log(
        &st.sleep_log,
        &format!(
            "[Sleep] Starting sleep consolidation on selected layer(s): {}...",
            target_names.join(", ")
        ),
    );

    let cfg_sleep = layers.base_store.config.read().sleep.clone();
    let mut agg = SleepReport {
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
        sleep_provider: cfg_sleep.provider,
        sleep_model: cfg_sleep.model,
        sleep_warning: None,
        topic_coverage_entropy: 1.0,
        max_topic_share: 0.0,
        top_topic_path: None,
    };
    let mut all_nodes: Vec<i64> = Vec::new();
    let mut all_edges: Vec<(i64, i64)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut any_ok = false;
    let mut last_err: Option<String> = None;

    let mut merge_report = |rep: SleepReport, nodes: Vec<i64>, edges: Vec<(i64, i64)>| {
        any_ok = true;
        agg.duplicates_merged += rep.duplicates_merged;
        agg.links_created += rep.links_created;
        agg.links_pruned += rep.links_pruned;
        agg.lessons_graduated += rep.lessons_graduated;
        agg.items_reclassified += rep.items_reclassified;
        agg.anchors_checked += rep.anchors_checked;
        agg.anchors_changed += rep.anchors_changed;
        agg.items_pruned += rep.items_pruned;
        if agg.proposed_weights.is_none() {
            agg.proposed_weights = rep.proposed_weights;
        }
        agg.llm_items_processed += rep.llm_items_processed;
        agg.llm_lessons_extracted += rep.llm_lessons_extracted;
        agg.llm_facts_extracted += rep.llm_facts_extracted;
        agg.llm_curiosity_seeds += rep.llm_curiosity_seeds;
        agg.llm_self_reflections += rep.llm_self_reflections;
        if !rep.sleep_provider.is_empty() {
            agg.sleep_provider = rep.sleep_provider;
        }
        if !rep.sleep_model.is_empty() {
            agg.sleep_model = rep.sleep_model;
        }
        if let Some(w) = rep.sleep_warning {
            warnings.push(w);
        }
        if rep.top_topic_path.is_some() && agg.top_topic_path.is_none() {
            agg.topic_coverage_entropy = rep.topic_coverage_entropy;
            agg.max_topic_share = rep.max_topic_share;
            agg.top_topic_path = rep.top_topic_path;
        }
        all_nodes.extend(nodes);
        all_edges.extend(edges);
    };

    if layers.include_permanent {
        append_sleep_log(
            &st.sleep_log,
            &format!("[Sleep] Consolidating Permanent Brain '{}'...", layers.brain_id),
        );
        match layers
            .base_store
            .run_sleep_consolidation_with_infer_targets(
                Some(layers.base_researcher.infer.as_ref()),
                &[StoreTarget::Permanent],
            )
            .await
        {
            Ok((rep, nodes, edges)) => {
                append_sleep_log(
                    &st.sleep_log,
                    &format!(
                        "[Sleep] Permanent '{}' done: sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds{}",
                        layers.brain_id,
                        rep.items_reclassified,
                        rep.links_created,
                        rep.llm_items_processed,
                        rep.llm_lessons_extracted,
                        rep.llm_curiosity_seeds,
                        rep.sleep_warning
                            .as_ref()
                            .map(|w| format!(" (warning: {w})"))
                            .unwrap_or_default()
                    ),
                );
                merge_report(rep, nodes, edges);
            }
            Err(e) => {
                let es = e.to_string();
                append_sleep_log(&st.sleep_log, &format!("[Sleep] Permanent error: {es}"));
                last_err = Some(es);
            }
        }
    }

    for (_, pname, proot, pstore, pres) in &layers.projects {
        append_sleep_log(
            &st.sleep_log,
            &format!("[Sleep] Consolidating Project '{}' ({})...", pname, proot),
        );
        match pstore
            .run_sleep_consolidation_with_infer_targets(
                Some(pres.infer.as_ref()),
                &[StoreTarget::Project],
            )
            .await
        {
            Ok((rep, nodes, edges)) => {
                append_sleep_log(
                    &st.sleep_log,
                    &format!(
                        "[Sleep] Project '{}' done: sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                        pname,
                        rep.items_reclassified,
                        rep.links_created,
                        rep.llm_items_processed,
                        rep.llm_lessons_extracted,
                        rep.llm_curiosity_seeds,
                        rep.lessons_graduated,
                        rep.sleep_warning
                            .as_ref()
                            .map(|w| format!(" (warning: {w})"))
                            .unwrap_or_default()
                    ),
                );
                merge_report(rep, nodes, edges);
            }
            Err(e) => {
                let es = e.to_string();
                append_sleep_log(&st.sleep_log, &format!("[Sleep] Project '{}' error: {es}", pname));
                last_err = Some(es);
            }
        }
    }

    if !any_ok {
        let err_msg = last_err.unwrap_or_else(|| "Sleep failed on all selected layers".into());
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err_msg })),
        )
            .into_response();
    }

    if !warnings.is_empty() {
        agg.sleep_warning = Some(warnings.join("; "));
    }
    append_sleep_log(
        &st.sleep_log,
        &format!(
            "[Sleep] Done ({}/{} on {}): sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
            agg.sleep_provider,
            agg.sleep_model,
            target_names.join(" + "),
            agg.items_reclassified,
            agg.links_created,
            agg.llm_items_processed,
            agg.llm_lessons_extracted,
            agg.llm_curiosity_seeds,
            agg.lessons_graduated,
            agg.sleep_warning
                .as_ref()
                .map(|w| format!(" (warning: {w})"))
                .unwrap_or_default()
        ),
    );
    emit_sleep_telemetry(&st.default.telemetry_sink, &all_nodes, &all_edges).await;
    let mut payload = serde_json::to_value(&agg).unwrap_or_else(|_| json!({}));
    if let Some(map) = payload.as_object_mut() {
        map.insert("ok".into(), json!(true));
        map.insert("targets".into(), json!(target_names));
    }
    Json(payload).into_response()
}

#[derive(Deserialize, Default)]
pub(crate) struct SleepOverrideBody {
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) api_base: Option<String>,
    pub(crate) api_key: Option<String>,
    pub(crate) timeout_secs: Option<u64>,
}

pub(crate) fn merge_sleep_override(base: &SleepSection, body: &SleepOverrideBody) -> SleepSection {
    let mut eff = base.clone();
    if let Some(ref p) = body.provider {
        let norm = p.trim().to_ascii_lowercase();
        if SleepSection::is_valid_provider(&norm) {
            eff.provider = norm;
        }
    }
    if let Some(ref m) = body.model {
        let trimmed = m.trim();
        if !trimmed.is_empty() {
            eff.model = trimmed.to_string();
        }
    }
    if let Some(ref b) = body.api_base {
        eff.api_base = b.trim().to_string();
    }
    if let Some(ref k) = body.api_key {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            eff.api_key = trimmed.to_string();
        }
    }
    if let Some(t) = body.timeout_secs {
        eff.timeout_secs = t.clamp(5, 300);
    }
    eff
}

pub(crate) async fn post_sleep_test(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<SleepOverrideBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let base_sleep = store.config.read().sleep.clone();
    let eff = merge_sleep_override(&base_sleep, &body);
    let res = test_sleep_model(&eff).await;
    Json(json!(res)).into_response()
}

pub(crate) async fn post_sleep_models(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<SleepOverrideBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let base_sleep = store.config.read().sleep.clone();
    let eff = merge_sleep_override(&base_sleep, &body);
    let res = fetch_provider_models(&eff).await;
    Json(json!(res)).into_response()
}

#[derive(Deserialize)]
pub(crate) struct HttpRememberBody {
    pub(crate) content: String,
    pub(crate) title: Option<String>,
    pub(crate) kind: Option<String>,
    pub(crate) origin: Option<String>,
    pub(crate) permanent: Option<bool>,
    pub(crate) topic: Option<String>,
    pub(crate) pinned: Option<bool>,
    pub(crate) ephemeral: Option<bool>,
    pub(crate) event_time: Option<i64>,
    pub(crate) expires_at: Option<i64>,
    pub(crate) sensitivity: Option<String>,
    pub(crate) file_anchors: Option<Vec<String>>,
    pub(crate) metadata_json: Option<Value>,
    #[serde(default)]
    pub(crate) force: Option<bool>,
}

pub(crate) fn check_brain_contamination(
    st: &ServerState,
    brain_id: &str,
    title: &str,
    content: &str,
    force: bool,
) -> Result<(), Response> {
    if force {
        return Ok(());
    }
    let Ok(reg) = load_or_init_registry(&st.primary_home) else {
        return Ok(());
    };
    let Some(entry) = reg.brains.into_iter().find(|b| b.id == brain_id) else {
        return Ok(());
    };
    if !entry.block_system_noise {
        return Ok(());
    }
    if let Some(reason) = detect_system_contamination(
        title,
        content,
        &entry.id,
        &entry.description,
        &entry.domain_keywords,
    ) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "ok": false,
                "blocked": true,
                "brain_id": entry.id,
                "reason": reason,
            })),
        )
            .into_response());
    }
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct HttpRememberBatchBody {
    pub(crate) items: Vec<HttpRememberBody>,
}

pub(crate) fn build_remember_request(body: HttpRememberBody) -> RememberRequest {
    let kind = body
        .kind
        .as_deref()
        .and_then(ItemKind::from_str)
        .unwrap_or(ItemKind::Fact);
    let origin = body
        .origin
        .as_deref()
        .and_then(Origin::from_str)
        .unwrap_or(Origin::UserExplicit);
    let title = body.title.unwrap_or_else(|| {
        body.content
            .lines()
            .next()
            .unwrap_or("memory")
            .chars()
            .take(80)
            .collect()
    });
    let sensitivity = match body.sensitivity.as_deref() {
        Some("private") => Sensitivity::Private,
        Some("secret") => Sensitivity::Secret,
        _ => Sensitivity::Normal,
    };
    RememberRequest {
        kind,
        modality: Modality::Text,
        origin,
        title,
        content: body.content,
        permanent: body.permanent.unwrap_or(false),
        topic_path: body.topic,
        project_uid: None,
        agent_id: None,
        branch: None,
        pinned: body.pinned.unwrap_or(false),
        ephemeral: body.ephemeral.unwrap_or(false),
        event_time: body.event_time,
        expires_at: body.expires_at,
        sensitivity,
        file_anchors: body.file_anchors.unwrap_or_default(),
        region_override: None,
        metadata_json: body.metadata_json.map(|v| v.to_string()),
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct ForgetQuery {
    #[serde(default)]
    pub(crate) hard: bool,
    pub(crate) permanent: Option<bool>,
    pub(crate) brain: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TrashQuery {
    #[serde(default = "default_trash_limit")]
    pub(crate) limit: usize,
    pub(crate) permanent: Option<bool>,
    pub(crate) brain: Option<String>,
}

pub(crate) fn default_trash_limit() -> usize {
    50
}

#[derive(Debug, Deserialize)]
pub(crate) struct PurgeBody {
    #[serde(default = "default_purge_days")]
    pub(crate) older_than_days: u64,
    pub(crate) permanent: Option<bool>,
    pub(crate) brain: Option<String>,
}

pub(crate) fn default_purge_days() -> u64 {
    30
}

fn build_layer_store_candidates(
    layers: &ResolvedLayers,
    permanent_filter: Option<bool>,
) -> Vec<(StoreTarget, Arc<DualBrainStore>)> {
    let mut out: Vec<(StoreTarget, Arc<DualBrainStore>)> = Vec::new();
    let mut seen: HashSet<(String, PathBuf)> = HashSet::new();
    let mut push_unique = |target: StoreTarget, store: &Arc<DualBrainStore>| {
        let dir = match target {
            StoreTarget::Permanent => store.permanent_dir.clone(),
            StoreTarget::Project => match store.project_dir.as_ref() {
                Some(d) => d.clone(),
                None => return,
            },
        };
        if seen.insert((target.as_str().to_string(), dir)) {
            out.push((target, store.clone()));
        }
    };

    match permanent_filter {
        Some(true) => {
            push_unique(StoreTarget::Permanent, &layers.base_store);
        }
        Some(false) => {
            for (_, _, _, ps, _) in &layers.projects {
                push_unique(StoreTarget::Project, ps);
            }
            if layers.base_store.project_db.is_some() {
                push_unique(StoreTarget::Project, &layers.base_store);
            }
        }
        None => {
            for (_, _, _, ps, _) in &layers.projects {
                push_unique(StoreTarget::Project, ps);
            }
            if layers.base_store.project_db.is_some() {
                push_unique(StoreTarget::Project, &layers.base_store);
            }
            push_unique(StoreTarget::Permanent, &layers.base_store);
        }
    }
    out
}

pub(crate) async fn delete_memory_item(
    State(st): State<ServerState>,
    Path(id_or_uid): Path<String>,
    Query(q): Query<ForgetQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, q.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let candidates = build_layer_store_candidates(&layers, q.permanent);
    for (t, store) in candidates {
        match store.forget_item(t, &id_or_uid, q.hard) {
            Ok(Some(rep)) => {
                layers
                    .base_store
                    .close_attention_for_item(rep.item_id, &rep.store, "Deleted by user");
                return Json(json!({ "ok": true, "report": rep })).into_response();
            }
            Ok(None) => continue,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("Memory '{id_or_uid}' not found") })),
    )
        .into_response()
}

pub(crate) async fn get_memory_trash(
    State(st): State<ServerState>,
    Query(q): Query<TrashQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _researcher) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let target = q.permanent.map(|p| {
        if p {
            StoreTarget::Permanent
        } else {
            StoreTarget::Project
        }
    });
    match store.list_trash(target, q.limit.clamp(1, 500)) {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_memory_restore(
    State(st): State<ServerState>,
    Path(id_or_uid): Path<String>,
    Query(q): Query<ForgetQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, q.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let candidates = build_layer_store_candidates(&layers, q.permanent);
    for (t, store) in candidates {
        match store.restore_item(t, &id_or_uid) {
            Ok(true) => {
                return Json(json!({ "ok": true, "store": t.as_str(), "id": id_or_uid }))
                    .into_response();
            }
            Ok(false) => continue,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("Trashed memory '{id_or_uid}' not found") })),
    )
        .into_response()
}

pub(crate) async fn post_memory_purge(
    State(st): State<ServerState>,
    headers: HeaderMap,
    Json(body): Json<PurgeBody>,
) -> impl IntoResponse {
    let (store, _researcher) = match st.resolve(&headers, body.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let target = if body.permanent.unwrap_or(false) || store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match store.purge_trash(target, body.older_than_days) {
        Ok(purged) => Json(json!({
            "ok": true,
            "store": target.as_str(),
            "purged": purged,
            "older_than_days": body.older_than_days,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn get_models_recommend(State(st): State<ServerState>) -> impl IntoResponse {
    let models_dir = st.primary_home.join("models");
    let rec = locira_infer_onnx::recommend_hardware_profile(&models_dir);
    let profiles = locira_infer_onnx::hardware_profiles();
    let catalog = locira_infer_onnx::vetted_custom_models();
    Json(json!({
        "recommendation": rec,
        "profiles": profiles,
        "catalog": catalog,
    }))
}

pub(crate) async fn post_remember(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpRememberBody>,
) -> impl IntoResponse {
    let (store, researcher) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let force = body.force.unwrap_or(false);
    let req = build_remember_request(body);
    let (brain_id, brain_name) = resolve_brain_identity(&st.primary_home, &store.locira_home);
    if let Err(resp) = check_brain_contamination(&st, &brain_id, &req.title, &req.content, force) {
        return resp;
    }
    let embed_input = format!(
        "{} {}",
        locira_core::scrubber::scrub_secrets(&req.title),
        locira_core::scrubber::scrub_secrets(&req.content)
    );
    let vt = researcher
        .infer
        .embed_text_batch(&[embed_input.as_str()])
        .await
        .ok()
        .and_then(|mut v| v.pop());
    match store.remember(&req, vt.as_ref(), None) {
        Ok((target, id, uid, region)) => {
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
            st.default
                .telemetry_sink
                .emit(TelemetryEvent::MemoryCreated {
                    item_id: id,
                    brain_region: region,
                    title: req.title,
                    brain_id: Some(brain_id.clone()),
                    brain_name: Some(brain_name.clone()),
                    item_uid: Some(uid.clone()),
                    store_target: Some(target.as_str().to_string()),
                    project_uid: proj_uid.clone(),
                    project_name: proj_name.clone(),
                })
                .await;
            Json(json!({
                "id": id,
                "uid": uid,
                "store": target,
                "brain_region": region.as_str(),
                "brain_id": brain_id,
                "brain_name": brain_name,
                "project_uid": proj_uid,
                "project_name": proj_name,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_remember_batch(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpRememberBatchBody>,
) -> impl IntoResponse {
    let (store, researcher) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    if body.items.is_empty() {
        return Json(json!({ "inserted": 0, "ids": [] })).into_response();
    }
    let (brain_id, brain_name) = resolve_brain_identity(&st.primary_home, &store.locira_home);
    let forces: Vec<bool> = body.items.iter().map(|b| b.force.unwrap_or(false)).collect();
    let reqs: Vec<RememberRequest> = body.items.into_iter().map(build_remember_request).collect();
    for (req, force) in reqs.iter().zip(forces.iter()) {
        if let Err(resp) = check_brain_contamination(&st, &brain_id, &req.title, &req.content, *force) {
            return resp;
        }
    }
    let embed_texts: Vec<String> = reqs
        .iter()
        .map(|r| format!("{} {}", r.title, r.content))
        .collect();
    let embed_refs: Vec<&str> = embed_texts.iter().map(|s| s.as_str()).collect();
    let vecs = researcher.infer.embed_text_batch(&embed_refs).await.ok();

    let mut ids = Vec::with_capacity(reqs.len());
    let mut last_created: Option<(StoreTarget, i64, String, BrainRegion, String)> = None;
    for (idx, req) in reqs.iter().enumerate() {
        let vt = vecs.as_ref().and_then(|v| v.get(idx));
        match store.remember(req, vt, None) {
            Ok((target, id, uid, region)) => {
                ids.push(id);
                last_created = Some((target, id, uid, region, req.title.clone()));
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string(), "inserted": ids.len() })),
                )
                    .into_response();
            }
        }
    }
    if let Some((target, item_id, item_uid, brain_region, title)) = last_created {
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
        st.default
            .telemetry_sink
            .emit(TelemetryEvent::MemoryCreated {
                item_id,
                brain_region,
                title,
                brain_id: Some(brain_id),
                brain_name: Some(brain_name),
                item_uid: Some(item_uid),
                store_target: Some(target.as_str().to_string()),
                project_uid: proj_uid,
                project_name: proj_name,
            })
            .await;
    }
    Json(json!({ "inserted": ids.len(), "ids": ids })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct HttpRecallBody {
    pub(crate) query: String,
    pub(crate) depth: Option<String>,
    pub(crate) token_budget: Option<usize>,
    pub(crate) session_id: Option<String>,
    pub(crate) delta: Option<bool>,
    pub(crate) include_cross_project: Option<bool>,
    pub(crate) include_private: Option<bool>,
    pub(crate) source_label: Option<String>,
    pub(crate) as_of: Option<i64>,
    pub(crate) small_model_safe: Option<bool>,
}

pub(crate) async fn post_recall(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpRecallBody>,
) -> impl IntoResponse {
    st.last_activity_at.store(now_unix_ts(), Ordering::Relaxed);
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    if !layers.include_permanent && layers.projects.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "No brains are turned ON — turn on Permanent or at least one Project Brain first." })),
        )
            .into_response();
    }
    let researcher = if let Some((_, _, _, _, pr)) = layers.projects.first() {
        pr.clone()
    } else if layers.base_store.project_db.is_some() {
        match st.open_permanent_store(&layers.brain_id, &layers.base_store) {
            Ok((_, r)) => r,
            Err(_) => layers.base_researcher.clone(),
        }
    } else {
        layers.base_researcher.clone()
    };
    let req = RecallRequest {
        query: body.query,
        image_path: None,
        intent_override: None,
        depth: if body.depth.as_deref() == Some("deep") {
            RecallDepth::Deep
        } else {
            RecallDepth::Fast
        },
        token_budget: body
            .token_budget
            .unwrap_or_else(|| layers.base_store.config.read().recall.default_token_budget),
        session_id: body.session_id,
        delta: body.delta.unwrap_or(false),
        include_cross_project: body.include_cross_project.unwrap_or(true) && layers.include_permanent,
        include_private: body.include_private.unwrap_or(false),
        include_history: false,
        source_label: body.source_label.or_else(|| Some("http".into())),
        as_of: body.as_of,
        small_model_safe: body.small_model_safe.unwrap_or(false),
    };
    match researcher.recall(&req).await {
        Ok(brief) => {
            let preview = brief.format_llm_brief_preview(6000);
            let mut val = json!(brief);
            if let Some(obj) = val.as_object_mut() {
                obj.insert("brief_text".to_string(), Value::String(preview));
            }
            Json(val).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub(crate) async fn post_telemetry_event(
    State(st): State<ServerState>,
    Json(ev): Json<TelemetryEvent>,
) -> impl IntoResponse {
    if let Ok(json_str) = serde_json::to_string(&ev) {
        let _ = st.default.telemetry_tx.send(json_str);
    }
    Json(json!({ "ok": true }))
}
