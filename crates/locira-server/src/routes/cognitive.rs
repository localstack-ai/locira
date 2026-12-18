use crate::*;

#[derive(Deserialize)]
pub(crate) struct PokesQuery {
    pub(crate) scan: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) limit: Option<usize>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn get_attention_pokes(
    State(st): State<ServerState>,
    Query(q): Query<PokesQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, q.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let active_ids: Vec<i64> = st
        .attention_proc
        .read()
        .active_pokes
        .iter()
        .map(|r| r.id)
        .collect();
    let _ = layers
        .base_store
        .recover_orphaned_in_flight_pokes(&active_ids, 20);
    if q.scan.as_deref() == Some("1") || q.scan.as_deref() == Some("true") {
        for (_, ps) in layers.active_stores() {
            let _ = ps.scan_attention_pokes();
        }
    }
    let lim = q.limit.unwrap_or(50).clamp(1, 200);
    let filter = AttentionLayerFilter::from_layers(&layers);
    let res = if q.status.is_none() || q.status.as_deref() == Some("due") {
        layers
            .base_store
            .pending_attention_pokes(lim.max(200), false, false)
    } else {
        layers
            .base_store
            .list_attention_pokes(q.status.as_deref(), lim.max(200))
    };
    match res {
        Ok(items) => {
            let filtered: Vec<_> = items
                .into_iter()
                .filter(|it| filter.matches(it))
                .take(lim)
                .collect();
            Json(json!({ "pokes": filtered })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_attention_scan(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.scan_attention_pokes() {
        Ok(n) => {
            let due = store.pending_attention_pokes(12, false, false).unwrap_or_default();
            Json(json!({ "scanned_upserted": n, "due": due })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct ResolvePokeBody {
    pub(crate) status: String,
    pub(crate) snooze_hours: Option<f64>,
    pub(crate) note: Option<String>,
}

pub(crate) async fn post_attention_resolve(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<ResolvePokeBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.resolve_attention_poke(
        id,
        AttentionStatus::from_str(&body.status),
        body.snooze_hours,
        body.note.as_deref(),
    ) {
        Ok(item) => Json(json!(item)).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct DispatchPokeBody {
    pub(crate) id: Option<i64>,
    pub(crate) dry_run: Option<bool>,
}

pub(crate) async fn post_attention_dispatch(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<DispatchPokeBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let dry_run = body.dry_run.unwrap_or(false);
    let _ = store.scan_attention_pokes();
    let cfg = store.config.read().attention.clone();

    let target = if let Some(pid) = body.id {
        store
            .list_attention_pokes(Some("all"), 200)
            .ok()
            .and_then(|v| v.into_iter().find(|p| p.id == pid))
    } else {
        store
            .pending_attention_pokes(1, false, false)
            .ok()
            .and_then(|mut v| if v.is_empty() { None } else { Some(v.remove(0)) })
    };

    let Some(item) = target else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "No matching due attention poke found." })),
        )
            .into_response();
    };

    if dry_run {
        let res = dispatch_poke(&item, &cfg, true).await;
        return Json(json!(res)).into_response();
    }

    let max_slots = cfg.idle_max_concurrent.max(cfg.max_concurrent).clamp(1, 8);
    let now_ts = now_unix_ts();
    let (idle_detected, idle_reason) = detect_system_idle(
        &user_home_dir(),
        st.sleep_running.load(Ordering::Relaxed),
        st.last_activity_at.load(Ordering::Relaxed),
        now_ts,
    );
    let Some(_) = try_reserve_attention_slot(
        &st.attention_proc,
        item.id,
        &item.title,
        max_slots,
        false,
        idle_detected,
        &idle_reason,
    ) else {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "error": "Poke is already active or all agent slots are busy." })),
        )
            .into_response();
    };
    let _slot_guard = SlotGuard {
        proc_state: st.attention_proc.clone(),
        slot_notify: st.attention_slot_notify.clone(),
        item_id: item.id,
    };

    match store.mark_attention_in_flight(item.id) {
        Ok(true) => {}
        Ok(false) => {
            return (
                StatusCode::CONFLICT,
                Json(json!({ "error": "Poke already in flight or reached max_attempts." })),
            )
                .into_response();
        }
        Err(e) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response();
        }
    }

    let res = dispatch_and_log_poke(&item, &cfg, &st.poke_logs, &store).await;
    let _ = store.finish_attention_dispatch(item.id, &res);
    Json(json!(res)).into_response()
}

pub(crate) async fn post_attention_clear(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.clear_attention_pokes() {
        Ok(cleared) => Json(json!({ "ok": true, "cleared": cleared })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct AttentionTestBody {
    pub(crate) mode: Option<String>,
}

pub(crate) async fn post_attention_test(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let body: AttentionTestBody = if raw_body.is_empty() {
        AttentionTestBody::default()
    } else {
        serde_json::from_slice(&raw_body).unwrap_or_default()
    };
    let mode = body.mode.unwrap_or_else(|| "dry_run".into());
    if mode.trim().eq_ignore_ascii_case("notify") {
        st.default
            .telemetry_sink
            .emit(TelemetryEvent::AttentionPoke {
                poke_id: 0,
                kind: "reminder".into(),
                title: "Locira Test Notification".into(),
                score: 1.0,
                autonomy: "notify".into(),
            })
            .await;
    }
    let att_cfg = store.config.read().attention.clone();
    let res = test_attention_channel(&att_cfg, &mode).await;
    Json(res).into_response()
}

pub(crate) async fn get_attention_status(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let active_ids: Vec<i64> = st
        .attention_proc
        .read()
        .active_pokes
        .iter()
        .map(|r| r.id)
        .collect();
    let _ = layers
        .base_store
        .recover_orphaned_in_flight_pokes(&active_ids, 20);
    let store = layers.effective_store().clone();
    let filter = AttentionLayerFilter::from_layers(&layers);
    let att_cfg = store.config.read().attention.clone();
    let proc = st.attention_proc.read().clone();
    let now_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let in_quiet = in_quiet_hours(
        local_hour(now_ts),
        att_cfg.quiet_hours.start_hour,
        att_cfg.quiet_hours.end_hour,
    );
    let open_count = layers
        .base_store
        .list_attention_pokes(Some("active"), 200)
        .map(|v| {
            v.into_iter()
                .filter(|p| p.kind != AttentionKind::DiscoveryShare && filter.matches(p))
                .count()
        })
        .unwrap_or(0);
    let due_count = layers
        .base_store
        .pending_attention_pokes(200, !att_cfg.ignore_quiet_hours, false)
        .map(|v| v.into_iter().filter(|p| filter.matches(p)).count())
        .unwrap_or(0);
    let exec_norm = att_cfg.executor.trim().to_ascii_lowercase();
    let has_executor = !exec_norm.is_empty() && exec_norm != "none";
    let is_notify_only = att_cfg.default_autonomy.trim().eq_ignore_ascii_case("notify");
    let block_reason: Option<String> = if !att_cfg.enabled {
        Some("Automatic processing is turned off (Enable Attention Layer is unchecked).".into())
    } else if !has_executor {
        Some("No Executor Agent is selected (set to None in Agent Harnesses).".into())
    } else if is_notify_only {
        Some("Default Autonomy Level is set to Notify Only — switch to Propose First or Automatic Action to dispatch agents automatically.".into())
    } else if in_quiet && !att_cfg.ignore_quiet_hours {
        Some(format!(
            "Currently inside Quiet Hours ({:02}:00–{:02}:00) — enable Ignore Quiet Hours or click Process Queue Now to run immediately.",
            att_cfg.quiet_hours.start_hour, att_cfg.quiet_hours.end_hour
        ))
    } else {
        None
    };

    let (live_idle, live_idle_reason) = detect_system_idle(
        &user_home_dir(),
        st.sleep_running.load(Ordering::Relaxed),
        st.last_activity_at.load(Ordering::Relaxed),
        now_ts,
    );
    let (idle_detected, idle_reason, active_concurrency) = if proc.running_now {
        (proc.idle_detected, proc.idle_reason.clone(), proc.active_concurrency)
    } else {
        (
            live_idle,
            live_idle_reason,
            effective_attention_concurrency(&att_cfg, live_idle, false),
        )
    };

    Json(json!({
        "running_now": proc.running_now,
        "queue_draining": proc.queue_draining,
        "active_pokes": proc.active_pokes,
        "active_concurrency": active_concurrency,
        "idle_detected": idle_detected,
        "idle_reason": idle_reason,
        "current_poke_id": proc.current_poke_id,
        "current_poke_title": proc.current_poke_title,
        "last_tick_at": proc.last_tick_at,
        "last_summary": proc.last_summary,
        "processed_total": proc.processed_total,
        "enabled": att_cfg.enabled,
        "executor": att_cfg.executor,
        "hermes_profile": att_cfg.hermes_profile,
        "hermes_desktop": att_cfg.hermes_desktop,
        "hermes_yolo": att_cfg.hermes_yolo,
        "hermes_session_mode": att_cfg.hermes_session_mode,
        "default_autonomy": att_cfg.default_autonomy,
        "ignore_quiet_hours": att_cfg.ignore_quiet_hours,
        "tick_secs": att_cfg.tick_secs,
        "max_per_tick": att_cfg.max_per_tick,
        "max_concurrent": att_cfg.max_concurrent,
        "idle_max_concurrent": att_cfg.idle_max_concurrent,
        "dispatch_timeout_secs": att_cfg.dispatch_timeout_secs,
        "in_quiet_hours": in_quiet,
        "quiet_start": att_cfg.quiet_hours.start_hour,
        "quiet_end": att_cfg.quiet_hours.end_hour,
        "open_count": open_count,
        "due_count": due_count,
        "ready_to_auto_dispatch": block_reason.is_none(),
        "block_reason": block_reason,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub(crate) struct AttentionProcessBody {
    pub(crate) limit: Option<usize>,
    pub(crate) ignore_quiet_hours: Option<bool>,
    pub(crate) poke_id: Option<i64>,
}

pub(crate) async fn post_attention_process(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let store = layers.effective_store().clone();
    let layer_filter = AttentionLayerFilter::from_layers(&layers);
    let body: AttentionProcessBody = if raw_body.is_empty() {
        AttentionProcessBody::default()
    } else {
        serde_json::from_slice(&raw_body).unwrap_or_default()
    };

    let att_cfg = store.config.read().attention.clone();
    let exec_norm = att_cfg.executor.trim().to_ascii_lowercase();
    if exec_norm.is_empty() || exec_norm == "none" {
        return Json(json!({
            "ok": false,
            "error": "No Executor Agent is configured — select Hermes Agent (or another harness) in Settings → Agent Harnesses first."
        }))
        .into_response();
    }
    if body.poke_id.is_none() && att_cfg.default_autonomy.trim().eq_ignore_ascii_case("notify") {
        let has_actionable_override = store
            .queued_attention_pokes(200)
            .unwrap_or_default()
            .into_iter()
            .any(|it| {
                it.kind != AttentionKind::DiscoveryShare
                    && it.autonomy.is_some_and(|a| a != AutonomyLevel::Notify)
            });
        if !has_actionable_override {
            return Json(json!({
                "ok": false,
                "error": "Default Autonomy Level is Notify Only — change Default Autonomy to Propose First or Automatic Action in Settings → Attention and Alerts."
            }))
            .into_response();
        }
    }

    let eff_conc = att_cfg
        .idle_max_concurrent
        .max(att_cfg.max_concurrent)
        .clamp(1, 8);
    if let Some(pid) = body.poke_id {
        let mut item = match store.get_attention_poke(pid) {
            Ok(Some(it)) => it,
            Ok(None) => {
                return Json(json!({
                    "ok": false,
                    "error": format!("Attention message #{pid} was not found.")
                }))
                .into_response();
            }
            Err(e) => {
                return Json(json!({
                    "ok": false,
                    "error": format!("Failed to load Attention message #{pid}: {e}")
                }))
                .into_response();
            }
        };
        if item.status == AttentionStatus::Done {
            return Json(json!({
                "ok": false,
                "error": format!("Attention message #{pid} is already solved (Done).")
            }))
            .into_response();
        }
        if item.kind == AttentionKind::DiscoveryShare {
            return Json(json!({
                "ok": false,
                "error": format!("Discovery Share #{pid} is already solved — view it in the Discoveries tab or dismiss it.")
            }))
            .into_response();
        }

        let now_ts = now_unix_ts();
        let (idle_detected, idle_reason) = detect_system_idle(
            &user_home_dir(),
            st.sleep_running.load(Ordering::Relaxed),
            st.last_activity_at.load(Ordering::Relaxed),
            now_ts,
        );
        {
            let p = st.attention_proc.read();
            if p.active_pokes.iter().any(|r| r.id == pid) {
                return Json(json!({
                    "ok": true,
                    "already_running": true,
                    "executor": att_cfg.executor,
                    "hermes_desktop": att_cfg.hermes_desktop,
                    "active_concurrency": eff_conc,
                    "message": format!("Attention message #{pid} is already running."),
                }))
                .into_response();
            }
            if p.active_pokes.len() >= eff_conc {
                return Json(json!({
                    "ok": false,
                    "busy": true,
                    "executor": att_cfg.executor,
                    "active_concurrency": eff_conc,
                    "error": format!("All {eff_conc} concurrent agent slots are currently busy — wait for one to finish or increase Maximum Concurrent Agents in Settings."),
                }))
                .into_response();
            }
        }

        let wants_bot_chat = att_cfg.executor == "hermes"
            && att_cfg.hermes_desktop
            && att_cfg
                .hermes_session_mode
                .trim()
                .eq_ignore_ascii_case("bot_chat");
        let Some(granted_bot_chat) = try_reserve_attention_slot(
            &st.attention_proc,
            item.id,
            &item.title,
            eff_conc,
            wants_bot_chat,
            idle_detected,
            &idle_reason,
        ) else {
            return Json(json!({
                "ok": false,
                "busy": true,
                "executor": att_cfg.executor,
                "active_concurrency": eff_conc,
                "error": format!("Attention message #{pid} could not reserve an agent slot right now."),
            }))
            .into_response();
        };
        let slot_guard = SlotGuard {
            proc_state: st.attention_proc.clone(),
            slot_notify: st.attention_slot_notify.clone(),
            item_id: item.id,
        };

        match store.mark_attention_in_flight_with_options(item.id, true) {
            Ok(true) => {}
            Ok(false) => {
                drop(slot_guard);
                return Json(json!({
                    "ok": false,
                    "error": format!("Attention message #{pid} is already in flight or cannot be started right now."),
                }))
                .into_response();
            }
            Err(e) => {
                drop(slot_guard);
                return Json(json!({
                    "ok": false,
                    "error": format!("Failed to mark Attention message #{pid} in flight: {e}"),
                }))
                .into_response();
            }
        }

        let default_aut = AutonomyLevel::from_str(&att_cfg.default_autonomy);
        if item.autonomy.unwrap_or(default_aut) == AutonomyLevel::Notify {
            item.autonomy = Some(AutonomyLevel::Propose);
        }
        let eff_autonomy = item.autonomy.unwrap_or(default_aut);

        let mut task_cfg = att_cfg.clone();
        if wants_bot_chat && !granted_bot_chat {
            task_cfg.hermes_session_mode = "per_poke".into();
        }

        let tel = st.default.telemetry_sink.clone();
        let proc_state = st.attention_proc.clone();
        let poke_logs = st.poke_logs.clone();
        {
            let mut g = poke_logs.write();
            g.insert(
                item.id,
                (
                    format!(
                        "[Starting #{} · executor={}] {}\n",
                        item.id, task_cfg.executor, item.title
                    ),
                    now_unix_ts(),
                ),
            );
        }
        let store_run = store.clone();
        tokio::spawn(async move {
            let _slot_guard = slot_guard;
            tel.emit(TelemetryEvent::AttentionPoke {
                poke_id: item.id,
                kind: item.kind.as_str().to_string(),
                title: item.title.clone(),
                score: item.score,
                autonomy: eff_autonomy.as_str().to_string(),
            })
            .await;
            if item.kind == AttentionKind::CuriosityGap {
                tel.emit(TelemetryEvent::CuriositySpark {
                    poke_id: item.id,
                    source_item_id: item.source_item_id,
                    title: item.title.clone(),
                    depth: 0,
                })
                .await;
            }
            let res = dispatch_and_log_poke(&item, &task_cfg, &poke_logs, &store_run).await;
            let _ = store_run.finish_attention_dispatch(item.id, &res);

            let done_ts = now_unix_ts();
            let mut p = proc_state.write();
            p.last_tick_at = Some(done_ts);
            if res.launched {
                p.processed_total += 1;
                let desktop_note = if task_cfg.executor == "hermes" && task_cfg.hermes_desktop {
                    if task_cfg.hermes_session_mode.trim().eq_ignore_ascii_case("bot_chat") {
                        " (streamed in Bot Chat in Hermes Desktop)"
                    } else {
                        " (streamed in Hermes Desktop sidebar)"
                    }
                } else {
                    ""
                };
                p.last_summary = format!(
                    "Dispatched #{} via {}{}: {}",
                    item.id, res.executor, desktop_note, item.title
                );
            } else {
                p.last_summary = format!(
                    "Dispatch error on #{}: {}",
                    item.id,
                    res.error.unwrap_or_else(|| "unknown error".into())
                );
            }
        });

        let msg = if att_cfg.executor == "hermes" && att_cfg.hermes_desktop {
            if att_cfg.hermes_session_mode.trim().eq_ignore_ascii_case("bot_chat") {
                format!("Started Attention message #{pid} in Hermes Desktop — watch your bot's Bot Chat window live.")
            } else {
                format!("Started Attention message #{pid} in Hermes Desktop — watch its sidebar for the live named session.")
            }
        } else {
            format!("Started Attention message #{pid} via {}.", att_cfg.executor)
        };

        return Json(json!({
            "ok": true,
            "started": true,
            "executor": att_cfg.executor,
            "hermes_desktop": att_cfg.hermes_desktop,
            "hermes_session_mode": att_cfg.hermes_session_mode,
            "active_concurrency": eff_conc,
            "message": msg,
        }))
        .into_response();
    } else if st.attention_proc.read().queue_draining {
        return Json(json!({
            "ok": true,
            "already_running": true,
            "executor": att_cfg.executor,
            "hermes_desktop": att_cfg.hermes_desktop,
            "active_concurrency": eff_conc,
            "message": "Queue processor is already draining the queue."
        }))
        .into_response();
    }

    let is_manual_queue = body.poke_id.is_none();
    let lim = if is_manual_queue {
        body.limit.unwrap_or(200).clamp(1, 200)
    } else {
        1
    };
    let ignore_quiet = body.ignore_quiet_hours.unwrap_or(true);
    let specific_id = body.poke_id;
    let tel = st.default.telemetry_sink.clone();
    let proc_state = st.attention_proc.clone();
    let poke_logs = st.poke_logs.clone();
    let slot_notify = st.attention_slot_notify.clone();
    let sleep_flag = st.sleep_running.clone();
    let act_ts = st.last_activity_at.clone();
    let store_run = store.clone();
    let layer_filter_run = layer_filter.clone();
    tokio::spawn(async move {
        let _ = run_attention_batch(
            store_run,
            tel,
            proc_state,
            poke_logs,
            slot_notify,
            sleep_flag,
            act_ts,
            lim,
            ignore_quiet,
            specific_id,
            is_manual_queue,
            layer_filter_run,
        )
        .await;
    });

    let parallel_note = if eff_conc > 1 {
        format!(" (up to {eff_conc} in parallel)")
    } else {
        String::new()
    };
    let msg = if let Some(pid) = specific_id {
        if att_cfg.executor == "hermes" && att_cfg.hermes_desktop {
            if att_cfg.hermes_session_mode.trim().eq_ignore_ascii_case("bot_chat") {
                format!("Started Attention message #{pid} in Hermes Desktop — watch your bot's Bot Chat window live.")
            } else {
                format!("Started Attention message #{pid} in Hermes Desktop — watch its sidebar for the live named session.")
            }
        } else {
            format!("Started Attention message #{pid} via {}.", att_cfg.executor)
        }
    } else if att_cfg.executor == "hermes" && att_cfg.hermes_desktop {
        if att_cfg.hermes_session_mode.trim().eq_ignore_ascii_case("bot_chat") {
            format!("Processing queued Attention messages (up to {lim}){parallel_note} — watch them stream live in Hermes Desktop.")
        } else {
            format!("Processing queued Attention messages (up to {lim}){parallel_note} — watch them stream live in the Hermes Desktop sidebar.")
        }
    } else {
        format!("Processing queued Attention messages (up to {lim}){parallel_note} via {}.", att_cfg.executor)
    };

    Json(json!({
        "ok": true,
        "started": true,
        "executor": att_cfg.executor,
        "hermes_desktop": att_cfg.hermes_desktop,
        "hermes_session_mode": att_cfg.hermes_session_mode,
        "active_concurrency": eff_conc,
        "message": msg,
    }))
    .into_response()
}

pub(crate) async fn get_attention_poke_log(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let running = st
        .attention_proc
        .read()
        .active_pokes
        .iter()
        .any(|r| r.id == id);
    if let Some((log, updated_at)) = st.poke_logs.read().get(&id).cloned() {
        return Json(json!({
            "poke_id": id,
            "running": running,
            "log": log,
            "updated_at": updated_at,
        }))
        .into_response();
    }
    let fallback = if running {
        ("[Running] Waiting for agent output…".to_string(), now_unix_ts())
    } else {
        match st.resolve_layers(&headers, bq.brain.as_deref()) {
            Ok(layers) => {
                let mut disk_hit: Option<(String, i64)> = None;
                for dir in [
                    layers.base_store.locira_home.join("logs"),
                    layers.effective_store().locira_home.join("logs"),
                ] {
                    let p = dir.join(format!("poke-{id}.log"));
                    if let Ok(content) = std::fs::read_to_string(&p) {
                        if !content.trim().is_empty() {
                            let mtime = std::fs::metadata(&p)
                                .and_then(|m| m.modified())
                                .ok()
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0);
                            disk_hit = Some((content, mtime));
                            break;
                        }
                    }
                }
                if let Some(hit) = disk_hit {
                    hit
                } else {
                    match layers.base_store.get_attention_poke(id).ok().flatten() {
                        Some(it) => {
                            let hist = it.last_dispatch_result.unwrap_or_else(|| {
                                "No dispatch log captured yet for this message.".into()
                            });
                            (hist, it.updated_at)
                        }
                        None => (String::new(), 0),
                    }
                }
            }
            Err(_) => (String::new(), 0),
        }
    };
    Json(json!({
        "poke_id": id,
        "running": running,
        "log": fallback.0,
        "updated_at": fallback.1,
    }))
    .into_response()
}

pub(crate) async fn post_attention_open_desktop(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let att_cfg = store.config.read().attention.clone();
    let res = tokio::task::spawn_blocking(move || launch_hermes_desktop(&att_cfg))
        .await
        .unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }));
    Json(res).into_response()
}

pub(crate) async fn get_harnesses(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let cfg = store.config.read().clone();
    Json(discover_harnesses(&cfg, &user_home_dir())).into_response()
}

pub(crate) async fn get_curiosity_status(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.curiosity_status() {
        Ok(s) => Json(json!(s)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct DiscoveriesQuery {
    pub(crate) limit: Option<usize>,
    pub(crate) unshared_only: Option<String>,
    pub(crate) topic_path: Option<String>,
    pub(crate) include_resolved: Option<String>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn get_curiosity_discoveries(
    State(st): State<ServerState>,
    Query(q): Query<DiscoveriesQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let lim = q.limit.unwrap_or(25).clamp(1, 200);
    let unshared = q.unshared_only.as_deref() == Some("1")
        || q.unshared_only.as_deref() == Some("true");
    let include_resolved = q.include_resolved.as_deref() == Some("1")
        || q.include_resolved.as_deref() == Some("true");
    match store.list_discoveries_filtered(lim, unshared, q.topic_path.as_deref(), include_resolved) {
        Ok(items) => Json(json!({ "discoveries": items })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct CuriositySeedBody {
    pub(crate) question: String,
    pub(crate) topic_path: Option<String>,
    pub(crate) depth: Option<u8>,
    pub(crate) parent_item_id: Option<i64>,
    pub(crate) permanent: Option<bool>,
}

pub(crate) async fn post_curiosity_seed(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<CuriositySeedBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.add_curiosity_seed(
        &body.question,
        body.topic_path.as_deref(),
        body.depth.unwrap_or(0),
        body.parent_item_id,
        body.permanent.unwrap_or(false),
    ) {
        Ok((target, id, uid)) => {
            if store.config.read().curiosity.enabled {
                let _ = store.scan_curiosity_gaps();
            }
            Json(json!({ "id": id, "uid": uid, "store": target.as_str() })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct DiscoveryFeedbackBody {
    pub(crate) outcome: String,
    pub(crate) note: Option<String>,
    pub(crate) session_id: Option<String>,
}

pub(crate) async fn post_curiosity_feedback(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<DiscoveryFeedbackBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let sid = body.session_id.as_deref().unwrap_or("http_ui");
    match store
        .record_discovery_feedback(id, &body.outcome, body.note.as_deref(), sid)
        .await
    {
        Ok(res) => {
            if let Some(t) = res.get("taste_updated") {
                if let (Some(pred), Some(obj), Some(val)) = (
                    t.get("predicate").and_then(|v| v.as_str()),
                    t.get("object_val").and_then(|v| v.as_str()),
                    t.get("valence").and_then(|v| v.as_f64()),
                ) {
                    st.default
                        .telemetry_sink
                        .emit(TelemetryEvent::SelfTasteUpdated {
                            predicate: pred.to_string(),
                            object_val: obj.to_string(),
                            valence: val,
                        })
                        .await;
                }
            }
            Json(res).into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct CuriosityRunBody {
    pub(crate) poke_id: Option<i64>,
    pub(crate) dispatch: Option<bool>,
    pub(crate) question: Option<String>,
    pub(crate) topic_path: Option<String>,
}

pub(crate) async fn post_curiosity_run(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    if !layers.include_permanent && layers.projects.is_empty() {
        return Json(json!({
            "ok": false,
            "mode": "empty",
            "scanned_added": 0,
            "active_gap_count": 0,
            "message": "No brains are turned ON — turn on Permanent or at least one Project Brain first.",
        }))
        .into_response();
    }
    let (store, researcher) = if let Some((_, _, _, ps, pr)) = layers.projects.first() {
        (ps.clone(), pr.clone())
    } else if layers.base_store.project_db.is_some() {
        match st.open_permanent_store(&layers.brain_id, &layers.base_store) {
            Ok((ps, pr)) => (ps, pr),
            Err(_) => (layers.base_store.clone(), layers.base_researcher.clone()),
        }
    } else {
        (layers.base_store.clone(), layers.base_researcher.clone())
    };
    let body: CuriosityRunBody = if raw_body.is_empty() {
        CuriosityRunBody::default()
    } else {
        serde_json::from_slice(&raw_body).unwrap_or_default()
    };

    if let Some(q) = body.question.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let seed_permanent = layers.projects.is_empty();
        let _ = store.add_curiosity_seed(q, body.topic_path.as_deref(), 0, None, seed_permanent);
    }

    let mut new_poke_ids = Vec::new();
    for (_, ps) in layers.active_stores() {
        match ps.scan_curiosity_gaps_manual(true) {
            Ok(ids) => new_poke_ids.extend(ids),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    let layer_filter = AttentionLayerFilter::from_layers(&layers);
    let mut active_pokes: Vec<_> = layers
        .base_store
        .list_open_curiosity_pokes(100)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| layer_filter.matches(p))
        .collect();
    let scanned_added = new_poke_ids.len();

    active_pokes.sort_by(|a, b| {
        let a_req = body.poke_id == Some(a.id);
        let b_req = body.poke_id == Some(b.id);
        b_req
            .cmp(&a_req)
            .then_with(|| new_poke_ids.contains(&b.id).cmp(&new_poke_ids.contains(&a.id)))
            .then_with(|| {
                b.score
                    .partial_cmp(&a.score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    let active_gap_count = active_pokes.len();
    if active_pokes.is_empty() {
        let items_in_brain = store
            .viewer_items(1, 0, true, None)
            .map(|(tot, _)| tot)
            .unwrap_or(0);
        return Json(json!({
            "ok": true,
            "mode": "empty",
            "scanned_added": scanned_added,
            "items_in_brain": items_in_brain,
            "active_gap_count": 0,
            "message": format!("No open curiosity gaps found ({items_in_brain} memories in view, {scanned_added} new gaps) — seed a question or add memories first."),
        }))
        .into_response();
    }

    for item in active_pokes.iter().take(3) {
        st.default
            .telemetry_sink
            .emit(TelemetryEvent::CuriositySpark {
                poke_id: item.id,
                source_item_id: item.source_item_id,
                title: item.title.clone(),
                depth: 0,
            })
            .await;
    }

    let target_poke = active_pokes[0].clone();
    let recall_req = RecallRequest {
        query: format!("{} {}", target_poke.title, target_poke.body),
        image_path: None,
        intent_override: None,
        depth: RecallDepth::Fast,
        token_budget: 1400,
        session_id: Some("curiosity_cycle".into()),
        delta: false,
        include_cross_project: true,
        include_private: false,
        include_history: false,
        source_label: Some("curiosity".into()),
        as_of: None,
        small_model_safe: false,
    };
    let brief_opt = researcher.recall(&recall_req).await.ok();
    let brief_id = brief_opt.as_ref().map(|b| b.brief_id.clone());

    let mut context_snippets: Vec<(i64, String, String)> = Vec::new();
    if let Some(ref brief) = brief_opt {
        for m in &brief.memories {
            if context_snippets.len() >= 6 {
                break;
            }
            let excerpt: String = m.content.chars().take(280).collect();
            context_snippets.push((m.id, m.title.clone(), excerpt));
        }
        for pb in &brief.playbooks_and_rules {
            if context_snippets.len() >= 6 {
                break;
            }
            let excerpt: String = pb.procedure_text.chars().take(280).collect();
            context_snippets.push((pb.id, pb.title.clone(), excerpt));
        }
    }

    let (att_cfg, cur_cfg, sleep_cfg) = {
        let g = store.config.read();
        (g.attention.clone(), g.curiosity.clone(), g.sleep.clone())
    };
    let should_dispatch = body.dispatch.unwrap_or(true);
    let eff_autonomy = target_poke
        .autonomy
        .unwrap_or_else(|| AutonomyLevel::from_str(&cur_cfg.autonomy));

    if should_dispatch
        && !att_cfg.executor.trim().is_empty()
        && att_cfg.executor.trim() != "none"
        && eff_autonomy != AutonomyLevel::Notify
    {
        let max_slots = att_cfg
            .idle_max_concurrent
            .max(att_cfg.max_concurrent)
            .clamp(1, 8);
        let now_ts = now_unix_ts();
        let (idle_detected, idle_reason) = detect_system_idle(
            &user_home_dir(),
            st.sleep_running.load(Ordering::Relaxed),
            st.last_activity_at.load(Ordering::Relaxed),
            now_ts,
        );
        let _slot_guard = try_reserve_attention_slot(
            &st.attention_proc,
            target_poke.id,
            &target_poke.title,
            max_slots,
            false,
            idle_detected,
            &idle_reason,
        )
        .map(|_| SlotGuard {
            proc_state: st.attention_proc.clone(),
            slot_notify: st.attention_slot_notify.clone(),
            item_id: target_poke.id,
        });
        let _ = store.mark_attention_in_flight(target_poke.id);
        let dispatch_res =
            dispatch_and_log_poke(&target_poke, &att_cfg, &st.poke_logs, &store).await;
        let _ = store.finish_attention_dispatch(target_poke.id, &dispatch_res);
        return Json(json!({
            "ok": true,
            "mode": "executor",
            "scanned_added": scanned_added,
            "active_gap_count": active_gap_count,
            "active_poke": target_poke,
            "brief_id": brief_id,
            "dispatch_result": dispatch_res,
        }))
        .into_response();
    }

    if should_dispatch && sleep_cfg.is_llm_enabled() {
        match research_curiosity_gap(
            &sleep_cfg,
            &target_poke.title,
            &target_poke.body,
            &context_snippets,
        )
        .await
        {
            Ok(out) => {
                let embed_input = format!("{} {}", out.title, out.content);
                let vt = researcher
                    .infer
                    .embed_text_batch(&[embed_input.as_str()])
                    .await
                    .ok()
                    .and_then(|mut v| v.pop());
                let meta_json = json!({
                    "novelty_score": out.novelty_score,
                    "relevance_score": out.relevance_score,
                    "cross_topic_bridge": out.cross_topic_bridge,
                    "curiosity_poke_id": target_poke.id,
                    "source_item_id": target_poke.source_item_id,
                    "curiosity_depth": 1,
                    "follow_up_question": out.follow_up_question,
                })
                .to_string();
                let rem_req = RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::SelfResearched,
                    title: out.title.clone(),
                    content: out.content.clone(),
                    permanent: target_poke.source_store.as_deref() == Some("permanent"),
                    topic_path: out.topic_path.clone(),
                    project_uid: target_poke.project_uid.clone(),
                    agent_id: Some("curiosity".into()),
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: Vec::new(),
                    region_override: Some(BrainRegion::Neocortex),
                    metadata_json: Some(meta_json),
                };
                match store.remember(&rem_req, vt.as_ref(), None) {
                    Ok((target, new_id, new_uid, region)) => {
                        if let Some(src_id) = target_poke.source_item_id {
                            let same_store = target_poke.source_store.as_deref()
                                == Some(target.as_str())
                                || (target == StoreTarget::Permanent
                                    && target_poke.source_store.is_none());
                            if same_store {
                                let _ = store.link_items(
                                    target,
                                    new_id,
                                    src_id,
                                    EdgeRel::RelatesTo,
                                    0.85,
                                    "curiosity",
                                );
                                st.default
                                    .telemetry_sink
                                    .emit(TelemetryEvent::SpreadingEdge {
                                        recall_id: brief_id
                                            .clone()
                                            .unwrap_or_else(|| "curiosity_cycle".into()),
                                        edges: vec![(src_id, new_id)],
                                    })
                                    .await;
                            }
                        }
                        let _ = store.resolve_attention_poke(
                            target_poke.id,
                            AttentionStatus::Done,
                            None,
                            Some("Synthesized via manual curiosity cycle"),
                        );
                        let disc_score = score_discovery(
                            out.novelty_score,
                            out.relevance_score,
                            out.cross_topic_bridge,
                        );
                        let shared = cur_cfg.enabled
                            && cur_cfg
                                .share_threshold()
                                .is_some_and(|t| disc_score >= t);
                        st.default
                            .telemetry_sink
                            .emit(TelemetryEvent::DiscoveryReady {
                                item_id: new_id,
                                title: out.title.clone(),
                                discovery_score: disc_score,
                                shared,
                            })
                            .await;
                        return Json(json!({
                            "ok": true,
                            "mode": "sleep_llm",
                            "scanned_added": scanned_added,
                            "active_gap_count": active_gap_count,
                            "active_poke": target_poke,
                            "brief_id": brief_id,
                            "discovery": {
                                "id": new_id,
                                "uid": new_uid,
                                "title": out.title,
                                "content": out.content,
                                "brain_region": region.as_str(),
                                "discovery_score": disc_score,
                                "shared": shared,
                                "follow_up_question": out.follow_up_question,
                            },
                        }))
                        .into_response();
                    }
                    Err(e) => {
                        let _ = store.mark_attention_poked(target_poke.id);
                        return Json(json!({
                            "ok": true,
                            "mode": "scan_only",
                            "warning": format!("Failed to store discovery: {e}"),
                            "scanned_added": scanned_added,
                            "active_gap_count": active_gap_count,
                            "active_poke": target_poke,
                            "brief_id": brief_id,
                        }))
                        .into_response();
                    }
                }
            }
            Err(e) => {
                let _ = store.mark_attention_poked(target_poke.id);
                return Json(json!({
                    "ok": true,
                    "mode": "scan_only",
                    "warning": format!("Sleep LLM research failed: {e}"),
                    "scanned_added": scanned_added,
                    "active_gap_count": active_gap_count,
                    "active_poke": target_poke,
                    "brief_id": brief_id,
                }))
                .into_response();
            }
        }
    }

    let _ = store.mark_attention_poked(target_poke.id);
    Json(json!({
        "ok": true,
        "mode": "scan_only",
        "scanned_added": scanned_added,
        "active_gap_count": active_gap_count,
        "active_poke": target_poke,
        "brief_id": brief_id,
        "message": "Scanned gaps & fired 3D Curiosity Wave. Configure a Sleep Model or Attention Executor to auto-synthesize discoveries.",
    }))
    .into_response()
}

pub(crate) async fn get_self_profile(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.get_self_profile() {
        Ok(prof) => Json(json!(prof)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub(crate) async fn delete_self_trait(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.prune_self_trait(id) {
        Ok(pruned) => Json(json!({ "pruned": pruned, "id": id })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct SimListQuery {
    pub(crate) query: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) limit: Option<usize>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn get_sim_problems(
    State(st): State<ServerState>,
    Query(q): Query<SimListQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.list_sim_problems(
        None,
        q.query.as_deref(),
        q.status.as_deref(),
        q.limit.unwrap_or(50).clamp(1, 200),
    ) {
        Ok(list) => Json(json!({ "problems": list })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct HttpSimOpenBody {
    pub(crate) root_cause: String,
    pub(crate) opened_session: Option<String>,
    pub(crate) failure_class: Option<String>,
    pub(crate) capability_tier: Option<String>,
    pub(crate) store: Option<String>,
}

pub(crate) async fn post_sim_open(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpSimOpenBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let target = if body.store.as_deref() == Some("permanent") || store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match store.open_sim_problem(
        target,
        OpenSimProblemRequest {
            root_cause: body.root_cause,
            opened_session: body.opened_session,
            opened_project: None,
            failure_class: body
                .failure_class
                .as_deref()
                .map(locira_core::types::FailureClass::from_str),
            capability_tier: body
                .capability_tier
                .as_deref()
                .map(locira_core::types::CapabilityTier::from_str),
        },
    ) {
        Ok(rec) => Json(json!(rec)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct HttpSimAttemptBody {
    pub(crate) problem_id: i64,
    pub(crate) lesson_id: Option<i64>,
    pub(crate) session_id: Option<String>,
    pub(crate) model_id: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) domain: Option<String>,
    pub(crate) what: String,
    pub(crate) rationale: String,
    #[serde(default)]
    pub(crate) files: Vec<String>,
    #[serde(default)]
    pub(crate) predicted: Vec<String>,
    pub(crate) store: Option<String>,
}

pub(crate) async fn post_sim_attempt(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpSimAttemptBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let target = if body.store.as_deref() == Some("permanent") || store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match store.record_sim_attempt(
        target,
        RecordSimAttemptRequest {
            problem_id: body.problem_id,
            lesson_id: body.lesson_id,
            session_id: body.session_id,
            model_id: body.model_id,
            provider: body.provider,
            domain: body.domain,
            what: body.what,
            rationale: body.rationale,
            files: body.files,
            predicted: body.predicted,
        },
    ) {
        Ok(att) => Json(json!(att)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct HttpSimVerifyBody {
    pub(crate) attempt_id: i64,
    #[serde(default)]
    pub(crate) fixed: Vec<String>,
    #[serde(default)]
    pub(crate) missed: Vec<String>,
    pub(crate) passed: i64,
    pub(crate) total: i64,
    pub(crate) accepted: bool,
    pub(crate) store: Option<String>,
}

pub(crate) async fn post_sim_verify(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpSimVerifyBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let target = if body.store.as_deref() == Some("permanent") || store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match store.verify_sim_attempt(
        target,
        VerifySimAttemptRequest {
            attempt_id: body.attempt_id,
            fixed: body.fixed,
            missed: body.missed,
            passed: body.passed,
            total: body.total,
            accepted: body.accepted,
        },
    ) {
        Ok((att, p_status)) => Json(json!({ "attempt": att, "problem_status": p_status.as_str() })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub(crate) async fn get_rsi_status(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let profiles = store.list_harness_profiles().unwrap_or_default();
    let runs = store.list_rsi_runs(15).unwrap_or_default();
    let cfg = store.config.read().rsi.clone();
    Json(json!({ "config": cfg, "profiles": profiles, "runs": runs })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct RsiRunsQuery {
    pub(crate) limit: Option<usize>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn get_rsi_runs(
    State(st): State<ServerState>,
    Query(q): Query<RsiRunsQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    match store.list_rsi_runs(limit) {
        Ok(runs) => Json(json!({ "runs": runs })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct RsiTuneBody {
    pub(crate) apply: Option<bool>,
}

pub(crate) async fn post_rsi_tune_recall(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<RsiTuneBody>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let apply = body.apply.unwrap_or(false);
    match store.tune_recall_weights_cpu(apply) {
        Ok((run, proposed)) => {
            let _ = st
                .default
                .telemetry_sink
                .emit(TelemetryEvent::RsiProgress {
                    run_id: run.id,
                    round: 1,
                    message: format!("CPU intern weight tune (apply={apply})"),
                    score: run.final_score,
                })
                .await;
            Json(json!({ "run": run, "proposed_weights": proposed })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub(crate) async fn post_rsi_rollback(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.rollback_rsi_run(id) {
        Ok(run) => Json(json!({ "run": run })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct BeliefsQuery {
    pub(crate) active_only: Option<String>,
    pub(crate) limit: Option<usize>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn get_beliefs(
    State(st): State<ServerState>,
    Query(q): Query<BeliefsQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let active_only = q.active_only.as_deref() == Some("1") || q.active_only.as_deref() == Some("true");
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    match store.list_belief_triples(None, active_only, limit) {
        Ok(triples) => Json(json!({ "triples": triples })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

