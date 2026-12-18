use crate::*;

pub(crate) fn resolve_dream_stores(
    st: &ServerState,
    headers: &HeaderMap,
) -> Result<Vec<Arc<DualBrainStore>>, axum::response::Response> {
    let layers = st.resolve_layers(headers, None)?;
    let mut stores: Vec<Arc<DualBrainStore>> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for (_sf, store) in layers.active_stores() {
        let ptr = Arc::as_ptr(store) as usize;
        if !seen.contains(&ptr) {
            seen.push(ptr);
            stores.push(store.clone());
        }
    }
    if stores.is_empty() {
        stores.push(st.default.store.clone());
    }
    Ok(stores)
}

pub(crate) async fn dream_runs_list(State(st): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
    let stores = match resolve_dream_stores(&st, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut runs = Vec::new();
    for store in stores {
        match store.list_dream_runs(30) {
            Ok(mut r) => runs.append(&mut r),
            Err(e) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))).into_response();
            }
        }
    }
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at).then_with(|| b.id.cmp(&a.id)));
    runs.truncate(30);
    Json(serde_json::json!({ "runs": runs })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct DreamProposalsQuery {
    pub(crate) status: Option<String>,
}

pub(crate) async fn dream_proposals_list(
    State(st): State<ServerState>,
    Query(q): Query<DreamProposalsQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let stores = match resolve_dream_stores(&st, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let filter = q.status.as_deref().filter(|s| !s.is_empty() && *s != "all");
    let mut proposals = Vec::new();
    for store in stores {
        match store.list_dream_proposals(filter) {
            Ok(mut p) => proposals.append(&mut p),
            Err(e) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))).into_response();
            }
        }
    }
    proposals.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    Json(serde_json::json!({ "proposals": proposals })).into_response()
}

pub(crate) async fn dream_proposal_approve(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let stores = match resolve_dream_stores(&st, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut last_err = "proposal not found".to_string();
    for store in stores {
        match store.approve_dream_proposal(id) {
            Ok(p) => return Json(serde_json::json!({ "proposal": p })).into_response(),
            Err(e) => last_err = e.to_string(),
        }
    }
    (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": last_err }))).into_response()
}

pub(crate) async fn dream_proposal_reject(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let stores = match resolve_dream_stores(&st, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut last_err = "proposal not found".to_string();
    for store in stores {
        match store.reject_dream_proposal(id) {
            Ok(p) => return Json(serde_json::json!({ "proposal": p })).into_response(),
            Err(e) => last_err = e.to_string(),
        }
    }
    (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": last_err }))).into_response()
}

pub(crate) async fn dream_proposal_reject_all(
    State(st): State<ServerState>,
    headers: HeaderMap,
    body: Option<Json<serde_json::Value>>,
) -> impl IntoResponse {
    let stores = match resolve_dream_stores(&st, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let kind_filter = body
        .as_ref()
        .and_then(|b| b.get("kind"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut rejected = 0usize;
    for store in stores {
        match store.reject_all_pending_dream_proposals(kind_filter) {
            Ok(n) => rejected += n,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    Json(serde_json::json!({ "ok": true, "rejected": rejected })).into_response()
}

pub(crate) async fn dream_proposal_apply_patch(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let stores = match resolve_dream_stores(&st, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut last_err = "proposal not found".to_string();
    for store in stores {
        match store.apply_dream_repo_patch(id) {
            Ok(p) => return Json(serde_json::json!({ "proposal": p })).into_response(),
            Err(e) => last_err = e.to_string(),
        }
    }
    (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": last_err }))).into_response()
}

#[derive(Deserialize, Default)]
pub(crate) struct DreamRollbackBody {
    pub(crate) target: Option<String>,
}

pub(crate) async fn dream_run_rollback(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    body: Option<Json<DreamRollbackBody>>,
) -> impl IntoResponse {
    let stores = match resolve_dream_stores(&st, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let target = match body.and_then(|b| b.0.target) {
        Some(t) if t.eq_ignore_ascii_case("permanent") => StoreTarget::Permanent,
        _ => StoreTarget::Project,
    };
    let mut total_affected = 0usize;
    let mut any_ok = false;
    let mut last_err = "dream run not found".to_string();
    for store in stores {
        match store.rollback_dream_run(target, id) {
            Ok(affected) => {
                total_affected += affected;
                any_ok = true;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    if any_ok {
        Json(serde_json::json!({ "rolled_back": id, "affected": total_affected })).into_response()
    } else {
        (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": last_err }))).into_response()
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct DreamAuditQuery {
    pub(crate) scope: Option<String>,
}

pub(crate) async fn dream_audit_collisions(
    State(st): State<ServerState>,
    Query(q): Query<DreamAuditQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if DREAM_AUDIT_RUNNING
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": "collision audit already running" })),
        )
            .into_response();
    }

    let mut total_edges = 0usize;
    let mut audited_brains: Vec<String> = Vec::new();
    let mut skipped_inactive = 0usize;

    if q.scope.as_deref() == Some("active_brains") {
        let reg = match load_or_init_registry(&st.primary_home) {
            Ok(r) => r,
            Err(e) => {
                DREAM_AUDIT_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        };
        let active_ids = reg.normalized_active_brains();
        skipped_inactive = reg.brains.len().saturating_sub(active_ids.len());
        for entry in reg.brains {
            if !active_ids.iter().any(|id| id == &entry.id) {
                continue;
            }
            if let Some((store, _)) = st.resolve_base_for_entry(&entry) {
                audited_brains.push(entry.id.clone());
                if let Ok(n) = store.run_collision_audit(StoreTarget::Permanent).await {
                    total_edges += n;
                }
            }
        }
    } else {
        let layers = match st.resolve_layers(&headers, None) {
            Ok(l) => l,
            Err(resp) => {
                DREAM_AUDIT_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
                return resp;
            }
        };
        if layers.include_permanent {
            audited_brains.push(layers.brain_id.clone());
            if let Ok(n) = layers
                .base_store
                .run_collision_audit(StoreTarget::Permanent)
                .await
            {
                total_edges += n;
            }
        }
        for (_, pname, _, pstore, _) in &layers.projects {
            audited_brains.push(pname.clone());
            if let Ok(n) = pstore.run_collision_audit(StoreTarget::Project).await {
                total_edges += n;
            }
        }
    }

    DREAM_AUDIT_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    Json(serde_json::json!({
        "ok": true,
        "edges_upserted": total_edges,
        "audited_brains": audited_brains,
        "skipped_inactive": skipped_inactive,
    }))
    .into_response()
}

pub(crate) async fn post_dream_run_active(State(st): State<ServerState>) -> impl IntoResponse {
    if st
        .sleep_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "Sleep / Dreaming cycle is already running" })),
        )
            .into_response();
    }
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());

    let reg = match load_or_init_registry(&st.primary_home) {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let active_ids = reg.normalized_active_brains();
    let active_entries: Vec<BrainEntry> = reg
        .brains
        .iter()
        .filter(|e| active_ids.iter().any(|id| id == &e.id))
        .cloned()
        .collect();
    let skipped_inactive = reg.brains.len().saturating_sub(active_entries.len());
    let active_names: Vec<String> = active_entries.iter().map(|e| e.name.clone()).collect();

    reset_sleep_log(
        &st.sleep_log,
        &format!(
            "[Dream Active] Starting Dreaming & Consolidation across {} active brain(s): {} (skipping {} inactive brain(s))",
            active_entries.len(),
            active_names.join(", "),
            skipped_inactive
        ),
    );

    let mut results: Vec<Value> = Vec::new();
    let mut all_nodes: Vec<i64> = Vec::new();
    let mut all_edges: Vec<(i64, i64)> = Vec::new();

    for entry in &active_entries {
        let Some((b_store, b_res)) = st.resolve_base_for_entry(entry) else {
            results.push(json!({ "brain_id": entry.id, "ok": false, "error": "Unable to open brain store" }));
            continue;
        };
        let (summary, nodes, edges) =
            sleep_brain_and_projects(&st, &entry.id, b_store.clone(), b_res).await;
        let audit_edges = b_store
            .run_collision_audit(StoreTarget::Permanent)
            .await
            .unwrap_or(0);
        append_sleep_log(
            &st.sleep_log,
            &format!(
                "[Dream Active] '{}' collision audit upserted {} edge(s).",
                entry.id, audit_edges
            ),
        );
        all_nodes.extend(nodes);
        all_edges.extend(edges);
        results.push(json!({
            "brain_id": entry.id,
            "brain_name": entry.name,
            "sleep": summary,
            "collision_edges_upserted": audit_edges,
        }));
    }

    append_sleep_log(
        &st.sleep_log,
        &format!(
            "[Dream Active] Finished {} active brain(s); {} inactive brain(s) left untouched.",
            active_entries.len(),
            skipped_inactive
        ),
    );
    emit_sleep_telemetry(&st.default.telemetry_sink, &all_nodes, &all_edges).await;

    Json(json!({
        "ok": true,
        "active_brains": active_ids,
        "skipped_inactive": skipped_inactive,
        "results": results,
    }))
    .into_response()
}

