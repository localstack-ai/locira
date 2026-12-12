use anyhow::Result;
use async_trait::async_trait;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use locira_core::attention::{
    detect_system_idle, discover_harnesses, dispatch_poke, effective_attention_concurrency,
    in_quiet_hours, launch_hermes_desktop, local_hour, score_discovery, test_attention_channel,
};
use locira_core::brains::{
    assign_hermes_profiles, create_brain, discover_hermes_profiles_for_registry,
    load_or_init_registry, unregister_brain, user_home_dir, BrainEntry, CreateBrainRequest,
};
use locira_core::config::{SleepSection, TimeWindow};
use locira_core::sleep_llm::{fetch_provider_models, research_curiosity_gap, test_sleep_model};
use locira_core::types::{
    AttentionKind, AttentionStatus, AutonomyLevel, BrainRegion, EdgeRel, ItemKind, Modality,
    OpenSimProblemRequest, Origin, RecallDepth, RecallRequest, RecordSimAttemptRequest,
    RememberRequest, Sensitivity, StoreTarget, TelemetryEvent, VerifySimAttemptRequest,
};
use locira_core::{LeadResearcher, TelemetrySink};
use locira_mcp::{handle_mcp_request, JsonRpcReq};
use locira_store_sqlite::{create_brain_backup, restore_brain_backup, DualBrainStore};
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify, Semaphore};
use tokio::task::JoinSet;
use tower_http::cors::{Any, CorsLayer};

#[derive(Embed)]
#[folder = "ui/"]
struct UiAssets;

pub struct BroadcastTelemetrySink {
    pub tx: broadcast::Sender<String>,
}

#[async_trait]
impl TelemetrySink for BroadcastTelemetrySink {
    async fn emit(&self, event: TelemetryEvent) {
        if let Ok(json) = serde_json::to_string(&event) {
            let _ = self.tx.send(json);
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<DualBrainStore>,
    pub researcher: Arc<LeadResearcher>,
    pub telemetry_tx: broadcast::Sender<String>,
    pub telemetry_sink: Arc<dyn TelemetrySink>,
}

#[derive(Clone)]
struct CachedBrain {
    store: Arc<DualBrainStore>,
    researcher: Arc<LeadResearcher>,
}

#[derive(Clone, Default, Serialize)]
struct ActivePokeRun {
    id: i64,
    title: String,
}

#[derive(Clone, Default, Serialize)]
struct AttentionProcessorState {
    running_now: bool,
    active_pokes: Vec<ActivePokeRun>,
    active_concurrency: usize,
    idle_detected: bool,
    idle_reason: String,
    current_poke_id: Option<i64>,
    current_poke_title: Option<String>,
    last_tick_at: Option<i64>,
    last_summary: String,
    processed_total: u64,
}

#[derive(Clone)]
struct ServerState {
    default: AppState,
    primary_home: PathBuf,
    cache: Arc<parking_lot::RwLock<HashMap<String, CachedBrain>>>,
    attention_wake: Arc<Notify>,
    attention_proc: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    sleep_running: Arc<AtomicBool>,
    last_activity_at: Arc<AtomicI64>,
}

struct BoolResetGuard(Arc<AtomicBool>);

impl Drop for BoolResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn now_unix_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl ServerState {
    fn new(default: AppState) -> Self {
        let primary_home = default.store.locira_home.clone();
        let _ = load_or_init_registry(&primary_home);
        let mut map = HashMap::new();
        map.insert(
            "core".to_string(),
            CachedBrain {
                store: default.store.clone(),
                researcher: default.researcher.clone(),
            },
        );
        Self {
            default,
            primary_home,
            cache: Arc::new(parking_lot::RwLock::new(map)),
            attention_wake: Arc::new(Notify::new()),
            attention_proc: Arc::new(parking_lot::RwLock::new(AttentionProcessorState::default())),
            sleep_running: Arc::new(AtomicBool::new(false)),
            last_activity_at: Arc::new(AtomicI64::new(0)),
        }
    }

    fn resolve_id(&self, headers: &HeaderMap, brain_param: Option<&str>) -> String {
        if let Some(q) = brain_param.map(str::trim).filter(|s| !s.is_empty()) {
            return q.to_string();
        }
        if let Some(h) = headers
            .get("x-locira-brain")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return h.to_string();
        }
        "core".to_string()
    }

    fn resolve(
        &self,
        headers: &HeaderMap,
        brain_param: Option<&str>,
    ) -> Result<(Arc<DualBrainStore>, Arc<LeadResearcher>), Response> {
        let id = self.resolve_id(headers, brain_param);
        if id == "core" {
            return Ok((self.default.store.clone(), self.default.researcher.clone()));
        }
        if let Some(hit) = self.cache.read().get(&id).cloned() {
            return Ok((hit.store, hit.researcher));
        }
        let reg = load_or_init_registry(&self.primary_home).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response()
        })?;
        let entry = reg
            .brains
            .into_iter()
            .find(|b| b.id == id)
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": format!("Unknown brain '{id}'") })),
                )
                    .into_response()
            })?;
        let store = Arc::new(DualBrainStore::open(FsPath::new(&entry.path), None).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response()
        })?);
        let researcher = Arc::new(
            LeadResearcher::new(
                store.clone(),
                self.default.researcher.inference(),
                store.config.read().clone(),
            )
            .with_telemetry(self.default.telemetry_sink.clone()),
        );
        self.cache.write().insert(
            id,
            CachedBrain {
                store: store.clone(),
                researcher: researcher.clone(),
            },
        );
        Ok((store, researcher))
    }

    fn resolve_store_for_entry(&self, entry: &BrainEntry) -> Option<Arc<DualBrainStore>> {
        if entry.id == "core" {
            return Some(self.default.store.clone());
        }
        if let Some(hit) = self.cache.read().get(&entry.id).cloned() {
            return Some(hit.store);
        }
        let store = Arc::new(DualBrainStore::open(FsPath::new(&entry.path), None).ok()?);
        let researcher = Arc::new(
            LeadResearcher::new(
                store.clone(),
                self.default.researcher.inference(),
                store.config.read().clone(),
            )
            .with_telemetry(self.default.telemetry_sink.clone()),
        );
        self.cache.write().insert(
            entry.id.clone(),
            CachedBrain {
                store: store.clone(),
                researcher,
            },
        );
        Some(store)
    }
}

pub fn build_router(state: AppState) -> Router {
    build_router_from_server(ServerState::new(state))
}

fn build_router_from_server(srv: ServerState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/", get(serve_index))
        .route("/v1/brains", get(get_brains).post(post_create_brain))
        .route("/v1/brains/{id}/assign", post(post_assign_brain))
        .route("/v1/brains/{id}", delete(delete_brain))
        .route("/v1/viewer/topics", get(viewer_topics))
        .route("/v1/viewer/regions", get(viewer_regions))
        .route("/v1/viewer/items", get(viewer_items))
        .route("/v1/viewer/edges", get(viewer_edges))
        .route("/v1/viewer/links", get(viewer_edges))
        .route("/v1/viewer/stats", get(viewer_stats))
        .route("/v1/viewer/media/{id}", get(viewer_media))
        .route("/v1/viewer/traces", get(viewer_traces))
        .route("/v1/viewer/traces/{id}", get(viewer_trace_by_id))
        .route("/v1/settings", get(get_settings).post(post_settings))
        .route("/v1/settings/save-default", post(post_settings_save_default))
        .route("/v1/settings/reset", post(post_settings_reset))
        .route("/v1/backup/export", post(post_backup_export))
        .route(
            "/v1/backup/restore",
            post(post_backup_restore)
                .layer(axum::extract::DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route("/v1/sleep", post(post_sleep))
        .route("/v1/sleep/test", post(post_sleep_test))
        .route("/v1/sleep/models", post(post_sleep_models))
        .route("/v1/remember", post(post_remember))
        .route("/v1/remember/batch", post(post_remember_batch))
        .route("/v1/recall", post(post_recall))
        .route("/v1/attention/pokes", get(get_attention_pokes))
        .route("/v1/attention/scan", post(post_attention_scan))
        .route("/v1/attention/pokes/{id}/resolve", post(post_attention_resolve))
        .route("/v1/attention/dispatch", post(post_attention_dispatch))
        .route("/v1/attention/clear", post(post_attention_clear))
        .route("/v1/attention/test", post(post_attention_test))
        .route("/v1/attention/status", get(get_attention_status))
        .route("/v1/attention/process", post(post_attention_process))
        .route("/v1/attention/open-desktop", post(post_attention_open_desktop))
        .route("/v1/harnesses", get(get_harnesses))
        .route("/v1/curiosity/status", get(get_curiosity_status))
        .route("/v1/curiosity/discoveries", get(get_curiosity_discoveries))
        .route("/v1/curiosity/seed", post(post_curiosity_seed))
        .route("/v1/curiosity/run", post(post_curiosity_run))
        .route("/v1/curiosity/discoveries/{id}/feedback", post(post_curiosity_feedback))
        .route("/v1/self/profile", get(get_self_profile))
        .route("/v1/self/traits/{id}", axum::routing::delete(delete_self_trait))
        .route("/v1/sim/problems", get(get_sim_problems))
        .route("/v1/sim/open", post(post_sim_open))
        .route("/v1/sim/attempt", post(post_sim_attempt))
        .route("/v1/sim/verify", post(post_sim_verify))
        .route("/v1/rsi/status", get(get_rsi_status))
        .route("/v1/rsi/runs", get(get_rsi_runs))
        .route("/v1/rsi/tune-recall", post(post_rsi_tune_recall))
        .route("/v1/rsi/rollback/{id}", post(post_rsi_rollback))
        .route("/v1/beliefs", get(get_beliefs))
        .route("/v1/telemetry/event", post(post_telemetry_event))
        .route("/v1/recall/stream", get(ws_recall_stream))
        .route("/v1/mcp", post(post_mcp))
        .route("/mcp", post(post_mcp))
        .fallback(get(serve_static))
        .with_state(srv)
        .layer(cors)
}

pub fn should_run_auto_sleep(now_ts: i64, last_run_ts: Option<i64>, window: &TimeWindow) -> bool {
    let hr = local_hour(now_ts);
    if !in_quiet_hours(hr, window.start_hour, window.end_hour) {
        return false;
    }
    last_run_ts
        .map(|prev| now_ts.saturating_sub(prev) >= 20 * 3600)
        .unwrap_or(true)
}

fn sync_active_poke_fields(p: &mut AttentionProcessorState) {
    if let Some(first) = p.active_pokes.first() {
        p.current_poke_id = Some(first.id);
        p.current_poke_title = Some(first.title.clone());
    } else {
        p.current_poke_id = None;
        p.current_poke_title = None;
    }
}

async fn run_attention_batch(
    store: Arc<DualBrainStore>,
    telemetry_sink: Arc<dyn TelemetrySink>,
    proc_state: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    sleep_running: Arc<AtomicBool>,
    last_activity_at: Arc<AtomicI64>,
    limit: usize,
    ignore_quiet_hours: bool,
    specific_poke_id: Option<i64>,
) -> usize {
    let now_ts = now_unix_ts();
    let (att_cfg, cur_cfg) = {
        let guard = store.config.read();
        (guard.attention.clone(), guard.curiosity.clone())
    };
    let (idle_detected, idle_reason) = detect_system_idle(
        &user_home_dir(),
        sleep_running.load(Ordering::Relaxed),
        last_activity_at.load(Ordering::Relaxed),
        now_ts,
    );
    let eff_concurrency =
        effective_attention_concurrency(&att_cfg, idle_detected, specific_poke_id.is_some());

    {
        let mut p = proc_state.write();
        if p.running_now {
            return 0;
        }
        p.running_now = true;
        p.active_pokes.clear();
        p.active_concurrency = eff_concurrency;
        p.idle_detected = idle_detected;
        p.idle_reason = idle_reason.clone();
        p.current_poke_id = specific_poke_id;
        p.current_poke_title = None;
    }

    let _ = store.scan_attention_pokes();
    let default_aut = AutonomyLevel::from_str(&att_cfg.default_autonomy);

    let effective_limit = if specific_poke_id.is_some() {
        1
    } else {
        limit.clamp(1, 20)
    };
    let due: Vec<_> = if let Some(target_id) = specific_poke_id {
        store
            .list_attention_pokes(None, 200)
            .unwrap_or_default()
            .into_iter()
            .filter(|it| it.id == target_id && it.status != AttentionStatus::Done)
            .collect()
    } else {
        store
            .pending_attention_pokes(effective_limit, !ignore_quiet_hours, false)
            .unwrap_or_default()
    };

    let has_urgent_non_curiosity = due.iter().any(|it| {
        !matches!(
            it.kind,
            AttentionKind::CuriosityGap | AttentionKind::DiscoveryShare
        )
    });

    let mut handled = 0usize;
    let mut dispatched = 0usize;
    let mut last_msg = String::new();
    let mut auto_items = Vec::new();

    for item in due.into_iter().take(effective_limit) {
        let eff_autonomy = item.autonomy.unwrap_or(default_aut);
        if specific_poke_id.is_none()
            && item.kind == AttentionKind::CuriosityGap
            && cur_cfg.idle_only
            && has_urgent_non_curiosity
        {
            continue;
        }

        let item_should_auto = att_cfg.executor != "none"
            && !att_cfg.executor.trim().is_empty()
            && ((specific_poke_id.is_some() && item.kind != AttentionKind::DiscoveryShare)
                || (eff_autonomy != AutonomyLevel::Notify
                    && item.kind != AttentionKind::DiscoveryShare));

        telemetry_sink
            .emit(TelemetryEvent::AttentionPoke {
                poke_id: item.id,
                kind: item.kind.as_str().to_string(),
                title: item.title.clone(),
                score: item.score,
                autonomy: eff_autonomy.as_str().to_string(),
            })
            .await;

        if item.kind == AttentionKind::CuriosityGap {
            telemetry_sink
                .emit(TelemetryEvent::CuriositySpark {
                    poke_id: item.id,
                    source_item_id: item.source_item_id,
                    title: item.title.clone(),
                    depth: 0,
                })
                .await;
        }

        if item_should_auto {
            auto_items.push(item);
        } else {
            {
                let mut p = proc_state.write();
                p.current_poke_id = Some(item.id);
                p.current_poke_title = Some(item.title.clone());
            }
            let _ = store.mark_attention_poked(item.id);
            handled += 1;
            last_msg = format!("Notified #{}: {}", item.id, item.title);
        }
    }

    let parallel_hermes_overflow = auto_items.len() > 1
        && eff_concurrency > 1
        && att_cfg.executor == "hermes"
        && att_cfg.hermes_desktop
        && !att_cfg
            .hermes_session_mode
            .trim()
            .eq_ignore_ascii_case("per_poke");

    if !auto_items.is_empty() {
        let sem = Arc::new(Semaphore::new(eff_concurrency.max(1)));
        let mut join_set = JoinSet::new();
        for (idx, item) in auto_items.into_iter().enumerate() {
            let permit = sem.clone().acquire_owned().await;
            let Ok(permit) = permit else {
                continue;
            };
            let store_task = store.clone();
            let proc_task = proc_state.clone();
            let mut task_cfg = att_cfg.clone();
            if parallel_hermes_overflow && idx > 0 {
                task_cfg.hermes_session_mode = "per_poke".into();
            }
            join_set.spawn(async move {
                let _permit = permit;
                if let Ok(true) = store_task.mark_attention_in_flight(item.id) {
                    {
                        let mut p = proc_task.write();
                        p.active_pokes.push(ActivePokeRun {
                            id: item.id,
                            title: item.title.clone(),
                        });
                        sync_active_poke_fields(&mut p);
                    }
                    let res = dispatch_poke(&item, &task_cfg, false).await;
                    let _ = store_task.finish_attention_dispatch(item.id, &res);
                    {
                        let mut p = proc_task.write();
                        p.active_pokes.retain(|r| r.id != item.id);
                        sync_active_poke_fields(&mut p);
                    }
                    Some((item.id, item.title, res))
                } else {
                    None
                }
            });
        }

        let mut dispatch_errors = 0usize;
        let mut last_ok_msg = String::new();
        while let Some(joined) = join_set.join_next().await {
            if let Ok(Some((poke_id, poke_title, res))) = joined {
                handled += 1;
                if res.launched {
                    dispatched += 1;
                    let desktop_note = if att_cfg.executor == "hermes" && att_cfg.hermes_desktop {
                        if att_cfg.hermes_session_mode.trim().eq_ignore_ascii_case("bot_chat") {
                            " (streamed in Bot Chat in Hermes Desktop)"
                        } else {
                            " (streamed in Hermes Desktop sidebar)"
                        }
                    } else {
                        ""
                    };
                    last_ok_msg = format!(
                        "Dispatched #{} via {}{}: {}",
                        poke_id, res.executor, desktop_note, poke_title
                    );
                } else {
                    dispatch_errors += 1;
                    last_msg = format!(
                        "Dispatch error on #{}: {}",
                        poke_id,
                        res.error.unwrap_or_else(|| "unknown error".into())
                    );
                }
            }
        }
        if dispatched > 1 {
            last_msg = format!(
                "Dispatched {dispatched} messages in parallel ({}): {}",
                att_cfg.executor,
                if dispatch_errors > 0 {
                    format!("{dispatch_errors} error(s)")
                } else {
                    idle_reason
                }
            );
        } else if !last_ok_msg.is_empty() && dispatch_errors == 0 {
            last_msg = last_ok_msg;
        }
    }

    let done_ts = now_unix_ts();
    {
        let mut p = proc_state.write();
        p.running_now = false;
        p.active_pokes.clear();
        p.current_poke_id = None;
        p.current_poke_title = None;
        p.last_tick_at = Some(done_ts);
        p.processed_total += dispatched as u64;
        if !last_msg.is_empty() {
            p.last_summary = last_msg;
        } else if handled == 0 {
            p.last_summary = "No due Attention messages matched right now.".into();
        }
    }
    handled
}

pub async fn serve(host: &str, port: u16, state: AppState) -> Result<()> {
    let locira_home = state.store.locira_home.clone();
    let srv = ServerState::new(state.clone());
    let app = build_router_from_server(srv.clone());
    let mut listener = None;
    let mut last_err = None;
    for offset in 0..=20u16 {
        let candidate_port = port.saturating_add(offset);
        let addr: SocketAddr = format!("{host}:{candidate_port}").parse()?;
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                last_err = Some(e);
            }
            Err(e) => return Err(e.into()),
        }
    }
    let listener = match listener {
        Some(l) => l,
        None => {
            return Err(last_err
                .map(anyhow::Error::from)
                .unwrap_or_else(|| anyhow::anyhow!("Unable to bind port {port}..={}", port + 20)));
        }
    };
    let actual_addr = listener.local_addr()?;
    let connect_host = if actual_addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        actual_addr.ip().to_string()
    };
    let connect_addr = format!("{connect_host}:{}", actual_addr.port());
    let runtime_info = json!({
        "url": format!("http://{connect_addr}"),
        "port": actual_addr.port(),
        "telemetry_url": format!("http://{connect_addr}/v1/telemetry/event"),
        "pid": std::process::id(),
    });
    if let Ok(()) = std::fs::create_dir_all(&locira_home) {
        let tmp_rt = locira_home.join("ui-runtime.json.tmp");
        let rt_path = locira_home.join("ui-runtime.json");
        if let Ok(raw) = serde_json::to_string_pretty(&runtime_info) {
            if std::fs::write(&tmp_rt, raw).is_ok() {
                let _ = std::fs::rename(&tmp_rt, &rt_path);
            }
        }
    }
    println!("Locira 3D Living Brain UI & API listening on http://{actual_addr}");
    tracing::info!("Locira 3D Living Brain UI & API listening on http://{actual_addr}");
    let _ = state.store.recover_stale_in_flight_pokes();

    // Background Attention Layer Ticker: wakes on interval OR immediately when settings change,
    // scans time-bound items / stalled projects / unresolved failure records / curiosity gaps,
    // pulses connected 3D Brain UIs, and dispatches autonomous executors when enabled.
    let srv_tick = srv.clone();
    tokio::spawn(async move {
        loop {
            let (att_enabled, sleep_s, max_per_tick, ignore_quiet) = {
                let guard = srv_tick.default.store.config.read();
                (
                    guard.attention.enabled,
                    guard.attention.tick_secs.clamp(30, 86400),
                    guard.attention.max_per_tick.clamp(1, 20),
                    guard.attention.ignore_quiet_hours,
                )
            };
            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs(sleep_s)) => {}
                _ = srv_tick.attention_wake.notified() => {}
            }

            let (att_enabled_now, max_now, ignore_now) = {
                let guard = srv_tick.default.store.config.read();
                (
                    guard.attention.enabled,
                    guard.attention.max_per_tick.clamp(1, 20),
                    guard.attention.ignore_quiet_hours,
                )
            };
            let _ = (att_enabled, max_per_tick, ignore_quiet);
            if !att_enabled_now {
                continue;
            }
            let _ = run_attention_batch(
                srv_tick.default.store.clone(),
                srv_tick.default.telemetry_sink.clone(),
                srv_tick.attention_proc.clone(),
                srv_tick.sleep_running.clone(),
                srv_tick.last_activity_at.clone(),
                max_now,
                ignore_now,
                None,
            )
            .await;
        }
    });

    // Automatic Nightly Sleep & Dreaming Scheduler: checks every 300s and runs once per >=20h inside sleep.window.
    let sleep_state = state.clone();
    let sleep_flag = srv.sleep_running.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            let (sleep_cfg, cur_cfg) = {
                let guard = sleep_state.store.config.read();
                (guard.sleep.clone(), guard.curiosity.clone())
            };
            if !(sleep_cfg.is_llm_enabled() || (cur_cfg.enabled && cur_cfg.dream_in_sleep)) {
                continue;
            }
            let now_ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let last_ts = sleep_state.store.get_meta_i64("last_auto_sleep_at");
            if !should_run_auto_sleep(now_ts, last_ts, &sleep_cfg.window) {
                continue;
            }
            sleep_flag.store(true, Ordering::SeqCst);
            let _guard = BoolResetGuard(sleep_flag.clone());
            let _ = sleep_state.store.set_meta_i64("last_auto_sleep_at", now_ts);
            let _ = sleep_state
                .store
                .run_sleep_consolidation_with_infer(Some(sleep_state.researcher.infer.as_ref()))
                .await;
        }
    });

    axum::serve(listener, app).await?;
    Ok(())
}

async fn serve_index() -> Response {
    serve_embedded_path("index.html")
}

async fn serve_static(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    serve_embedded_path(if path.is_empty() { "index.html" } else { path })
}

fn serve_embedded_path(path: &str) -> Response {
    match UiAssets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime.as_ref())
                .header(header::CACHE_CONTROL, "no-store")
                .body(Body::from(content.data.into_owned()))
                .unwrap()
        }
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from("Not found"))
            .unwrap(),
    }
}

#[derive(Deserialize, Default)]
struct BrainOnlyQuery {
    brain: Option<String>,
}

#[derive(Deserialize, Default)]
struct AssignBrainBody {
    #[serde(default)]
    hermes_profiles: Vec<String>,
    #[serde(default)]
    sync_turns: Option<bool>,
}

async fn get_brains(State(st): State<ServerState>) -> impl IntoResponse {
    let reg = match load_or_init_registry(&st.primary_home) {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let profiles =
        discover_hermes_profiles_for_registry(&st.primary_home, &user_home_dir(), &reg.brains);
    let mut enriched = Vec::with_capacity(reg.brains.len());
    for entry in reg.brains {
        let mut items_count = 0usize;
        let mut links_count = 0usize;
        let mut due_pokes = 0usize;
        if let Some(store) = st.resolve_store_for_entry(&entry) {
            if let Ok(stats) = store.viewer_stats() {
                items_count = stats.items;
                links_count = stats.links;
            }
            if let Ok(pokes) = store.pending_attention_pokes(50, false, false) {
                due_pokes = pokes.len();
            }
        }
        enriched.push(json!({
            "id": entry.id,
            "name": entry.name,
            "path": entry.path,
            "description": entry.description,
            "agents": entry.agents,
            "isolated": entry.isolated,
            "created_at": entry.created_at,
            "stats": {
                "items": items_count,
                "links": links_count,
                "due_pokes": due_pokes,
            }
        }));
    }
    Json(json!({
        "default_brain": "core",
        "brains": enriched,
        "hermes_profiles": profiles,
    }))
    .into_response()
}

async fn post_create_brain(
    State(st): State<ServerState>,
    Json(req): Json<CreateBrainRequest>,
) -> impl IntoResponse {
    let entry = match create_brain(&st.primary_home, req) {
        Ok(e) => e,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let _ = st.resolve_store_for_entry(&entry);
    let reg = load_or_init_registry(&st.primary_home).unwrap_or_default();
    let profiles =
        discover_hermes_profiles_for_registry(&st.primary_home, &user_home_dir(), &reg.brains);
    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "brain": entry,
            "mcp_env": { "LOCIRA_HOME": entry.path },
            "brains": reg.brains,
            "hermes_profiles": profiles,
        })),
    )
        .into_response()
}

async fn post_assign_brain(
    State(st): State<ServerState>,
    Path(id): Path<String>,
    Json(body): Json<AssignBrainBody>,
) -> impl IntoResponse {
    match assign_hermes_profiles(&st.primary_home, &id, &body.hermes_profiles, body.sync_turns) {
        Ok(brain) => {
            let reg = load_or_init_registry(&st.primary_home).unwrap_or_default();
            let profiles = discover_hermes_profiles_for_registry(
                &st.primary_home,
                &user_home_dir(),
                &reg.brains,
            );
            Json(json!({
                "ok": true,
                "brain": brain,
                "hermes_profiles": profiles,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn delete_brain(State(st): State<ServerState>, Path(id): Path<String>) -> impl IntoResponse {
    match unregister_brain(&st.primary_home, &id) {
        Ok(removed) => {
            st.cache.write().remove(&id);
            Json(json!({ "ok": true, "removed": removed })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn viewer_topics(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.viewer_topics() {
        Ok(t) => Json(json!(t)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn viewer_regions(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.viewer_regions() {
        Ok(r) => Json(json!(r)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct ItemsQuery {
    limit: Option<usize>,
    offset: Option<usize>,
    include_private: Option<String>,
    region: Option<String>,
    as_of: Option<i64>,
    brain: Option<String>,
}

async fn viewer_items(
    State(st): State<ServerState>,
    Query(q): Query<ItemsQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let limit = q.limit.unwrap_or(1000).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0);
    let priv_flag = q.include_private.as_deref() == Some("1")
        || q.include_private.as_deref() == Some("true");
    match store.viewer_items_as_of(limit, offset, priv_flag, q.region.as_deref(), q.as_of) {
        Ok((total, items)) => Json(json!({ "total": total, "items": items })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct EdgesQuery {
    min_strength: Option<f64>,
    limit: Option<usize>,
    brain: Option<String>,
}

async fn viewer_edges(
    State(st): State<ServerState>,
    Query(q): Query<EdgesQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let min_s = q.min_strength.unwrap_or(0.15);
    let limit = q.limit.unwrap_or(5000).clamp(1, 20000);
    match store.viewer_edges(min_s, limit) {
        Ok(edges) => Json(json!({ "edges": edges, "links": edges })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn viewer_stats(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.viewer_stats() {
        Ok(stats) => Json(json!(stats)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct MediaQuery {
    thumb: Option<String>,
    brain: Option<String>,
}

async fn viewer_media(
    State(st): State<ServerState>,
    Path(id): Path<i64>,
    Query(q): Query<MediaQuery>,
    headers: HeaderMap,
) -> Response {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let want_thumb = q.thumb.as_deref() == Some("1");
    let Ok(Some((path, mime))) = store.get_media_path(id, want_thumb) else {
        return (StatusCode::NOT_FOUND, "Media not found").into_response();
    };
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return (StatusCode::NOT_FOUND, "Media file missing").into_response();
    };
    let total = bytes.len();

    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some(spec) = range_val.strip_prefix("bytes=") {
            let mut parts = spec.split('-');
            let start = parts.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let end = parts
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or_else(|| total.saturating_sub(1))
                .min(total.saturating_sub(1));
            if start <= end && end < total {
                let slice = bytes[start..=end].to_vec();
                return Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total}"),
                    )
                    .body(Body::from(slice))
                    .unwrap();
            }
        }
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .body(Body::from(bytes))
        .unwrap()
}

#[derive(Deserialize)]
struct TracesQuery {
    limit: Option<usize>,
    brain: Option<String>,
}

async fn viewer_traces(
    State(st): State<ServerState>,
    Query(q): Query<TracesQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    match store.list_recall_traces(limit) {
        Ok(traces) => Json(json!({ "traces": traces })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn viewer_trace_by_id(
    State(st): State<ServerState>,
    Path(id): Path<String>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.get_recall_trace(&id) {
        Ok(Some(trace)) => Json(json!(trace)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Trace not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn get_settings(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    Json(store.get_settings_map()).into_response()
}

async fn post_settings(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(patch): Json<HashMap<String, Value>>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.patch_settings(&patch) {
        Ok(map) => {
            if patch.contains_key("curiosity.self_model_enabled")
                || patch.contains_key("curiosity.base_temperament")
            {
                let _ = store.ensure_self_temperament();
            }
            if patch.keys().any(|k| k.starts_with("attention.")) {
                st.attention_wake.notify_one();
            }
            let mut resp = json!(map);
            if patch.contains_key("media.link_threshold") {
                if let Ok((added, pruned)) = store.sync_similarity_edges() {
                    if let Some(obj) = resp.as_object_mut() {
                        obj.insert("_links_created".into(), json!(added));
                        obj.insert("_links_pruned".into(), json!(pruned));
                    }
                }
            }
            Json(resp).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_settings_save_default(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.save_current_as_global_default() {
        Ok(map) => {
            let mut resp = json!(map);
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("_saved_as_default".into(), json!(true));
            }
            Json(resp).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn post_settings_reset(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match store.reset_settings_to_factory_defaults() {
        Ok(map) => {
            let mut resp = json!(map);
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("_reset".into(), json!(true));
            }
            Json(resp).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct BackupExportReq {
    #[serde(default)]
    viewer_settings: Option<Value>,
}

async fn post_backup_export(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    let brain_id = st.resolve_id(&headers, bq.brain.as_deref());
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let viewer_settings = if body.trim_ascii().is_empty() {
        None
    } else {
        serde_json::from_slice::<BackupExportReq>(&body)
            .ok()
            .and_then(|r| r.viewer_settings)
    };
    match tokio::task::spawn_blocking(move || {
        create_brain_backup(&store, &brain_id, viewer_settings)
    })
    .await
    {
        Ok(Ok(res)) => {
            let disp = format!("attachment; filename=\"{}\"", res.filename);
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/gzip")
                .header(header::CONTENT_DISPOSITION, disp)
                .header("x-locira-backup-filename", res.filename)
                .header(
                    "x-locira-backup-items",
                    res.manifest.item_count.to_string(),
                )
                .body(Body::from(res.bytes))
                .unwrap()
        }
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Backup task failed: {e}") })),
        )
            .into_response(),
    }
}

async fn post_backup_restore(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Empty backup archive upload" })),
        )
            .into_response();
    }
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let raw = body.to_vec();
    match tokio::task::spawn_blocking(move || restore_brain_backup(&store, &raw, true)).await {
        Ok(Ok(report)) => {
            st.cache.write().retain(|id, _| id == "core");
            st.attention_wake.notify_one();
            Json(json!(report)).into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Restore task failed: {e}") })),
        )
            .into_response(),
    }
}

async fn post_sleep(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, researcher) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    st.sleep_running.store(true, Ordering::SeqCst);
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());
    match store
        .run_sleep_consolidation_with_infer(Some(researcher.infer.as_ref()))
        .await
    {
        Ok((rep, nodes, edges)) => {
            let sid = "sleep_wave".to_string();
            st.default
                .telemetry_sink
                .emit(TelemetryEvent::RecallStart {
                    recall_id: sid.clone(),
                    query: "Sleep Consolidation".into(),
                    intent: "sleep_consolidation".into(),
                    source: "sleep".into(),
                })
                .await;
            if !nodes.is_empty() {
                st.default
                    .telemetry_sink
                    .emit(TelemetryEvent::InternHit {
                        recall_id: sid.clone(),
                        intern: "sleep".into(),
                        color: "#facc15".into(),
                        node_ids: nodes.clone(),
                        t_offset_ms: 10,
                    })
                    .await;
            }
            if !edges.is_empty() {
                st.default
                    .telemetry_sink
                    .emit(TelemetryEvent::SpreadingEdge {
                        recall_id: sid.clone(),
                        edges,
                    })
                    .await;
            }
            st.default
                .telemetry_sink
                .emit(TelemetryEvent::BriefReady {
                    recall_id: sid,
                    total_ms: 0.0,
                    item_count: nodes.len(),
                })
                .await;
            Json(json!(rep)).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct SleepOverrideBody {
    provider: Option<String>,
    model: Option<String>,
    api_base: Option<String>,
    api_key: Option<String>,
    timeout_secs: Option<u64>,
}

fn merge_sleep_override(base: &SleepSection, body: &SleepOverrideBody) -> SleepSection {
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

async fn post_sleep_test(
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

async fn post_sleep_models(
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
struct HttpRememberBody {
    content: String,
    title: Option<String>,
    kind: Option<String>,
    origin: Option<String>,
    permanent: Option<bool>,
    topic: Option<String>,
    pinned: Option<bool>,
    ephemeral: Option<bool>,
    event_time: Option<i64>,
    expires_at: Option<i64>,
    sensitivity: Option<String>,
    file_anchors: Option<Vec<String>>,
    metadata_json: Option<Value>,
}

#[derive(Deserialize)]
struct HttpRememberBatchBody {
    items: Vec<HttpRememberBody>,
}

fn build_remember_request(body: HttpRememberBody) -> RememberRequest {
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

async fn post_remember(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpRememberBody>,
) -> impl IntoResponse {
    let (store, researcher) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let req = build_remember_request(body);
    let embed_input = format!("{} {}", req.title, req.content);
    let vt = researcher
        .infer
        .embed_text_batch(&[embed_input.as_str()])
        .await
        .ok()
        .and_then(|mut v| v.pop());
    match store.remember(&req, vt.as_ref(), None) {
        Ok((target, id, uid, region)) => {
            st.default
                .telemetry_sink
                .emit(TelemetryEvent::MemoryCreated {
                    item_id: id,
                    brain_region: region,
                    title: req.title,
                })
                .await;
            Json(json!({
                "id": id,
                "uid": uid,
                "store": target,
                "brain_region": region.as_str(),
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

async fn post_remember_batch(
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
    let reqs: Vec<RememberRequest> = body.items.into_iter().map(build_remember_request).collect();
    let embed_texts: Vec<String> = reqs
        .iter()
        .map(|r| format!("{} {}", r.title, r.content))
        .collect();
    let embed_refs: Vec<&str> = embed_texts.iter().map(|s| s.as_str()).collect();
    let vecs = researcher.infer.embed_text_batch(&embed_refs).await.ok();

    let mut ids = Vec::with_capacity(reqs.len());
    for (idx, req) in reqs.iter().enumerate() {
        let vt = vecs.as_ref().and_then(|v| v.get(idx));
        match store.remember(req, vt, None) {
            Ok((_target, id, _uid, _region)) => ids.push(id),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string(), "inserted": ids.len() })),
                )
                    .into_response();
            }
        }
    }
    Json(json!({ "inserted": ids.len(), "ids": ids })).into_response()
}

#[derive(Deserialize)]
struct HttpRecallBody {
    query: String,
    depth: Option<String>,
    token_budget: Option<usize>,
    session_id: Option<String>,
    delta: Option<bool>,
    include_cross_project: Option<bool>,
    include_private: Option<bool>,
    source_label: Option<String>,
    as_of: Option<i64>,
    small_model_safe: Option<bool>,
}

async fn post_recall(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<HttpRecallBody>,
) -> impl IntoResponse {
    st.last_activity_at.store(now_unix_ts(), Ordering::Relaxed);
    let (_, researcher) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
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
        token_budget: body.token_budget.unwrap_or(1500),
        session_id: body.session_id,
        delta: body.delta.unwrap_or(false),
        include_cross_project: body.include_cross_project.unwrap_or(true),
        include_private: body.include_private.unwrap_or(false),
        include_history: false,
        source_label: body.source_label.or_else(|| Some("http".into())),
        as_of: body.as_of,
        small_model_safe: body.small_model_safe.unwrap_or(false),
    };
    match researcher.recall(&req).await {
        Ok(brief) => Json(json!(brief)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_telemetry_event(
    State(st): State<ServerState>,
    Json(ev): Json<TelemetryEvent>,
) -> impl IntoResponse {
    if let Ok(json_str) = serde_json::to_string(&ev) {
        let _ = st.default.telemetry_tx.send(json_str);
    }
    Json(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct PokesQuery {
    scan: Option<String>,
    status: Option<String>,
    limit: Option<usize>,
    brain: Option<String>,
}

async fn get_attention_pokes(
    State(st): State<ServerState>,
    Query(q): Query<PokesQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    if q.scan.as_deref() == Some("1") || q.scan.as_deref() == Some("true") {
        let _ = store.scan_attention_pokes();
    }
    let lim = q.limit.unwrap_or(50).clamp(1, 200);
    let res = if q.status.is_none() || q.status.as_deref() == Some("due") {
        store.pending_attention_pokes(lim, false, false)
    } else {
        store.list_attention_pokes(q.status.as_deref(), lim)
    };
    match res {
        Ok(items) => Json(json!({ "pokes": items })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_attention_scan(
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
struct ResolvePokeBody {
    status: String,
    snooze_hours: Option<f64>,
    note: Option<String>,
}

async fn post_attention_resolve(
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
struct DispatchPokeBody {
    id: Option<i64>,
    dry_run: Option<bool>,
}

async fn post_attention_dispatch(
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

    if !dry_run {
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
    }

    let res = dispatch_poke(&item, &cfg, dry_run).await;
    if !dry_run {
        let _ = store.finish_attention_dispatch(item.id, &res);
    }
    Json(json!(res)).into_response()
}

async fn post_attention_clear(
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
struct AttentionTestBody {
    mode: Option<String>,
}

async fn post_attention_test(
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

async fn get_attention_status(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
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
    let open_count = store
        .list_attention_pokes(Some("active"), 200)
        .map(|v| v.len())
        .unwrap_or(0);
    let due_count = store
        .pending_attention_pokes(50, !att_cfg.ignore_quiet_hours, false)
        .map(|v| v.len())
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
struct AttentionProcessBody {
    limit: Option<usize>,
    ignore_quiet_hours: Option<bool>,
    poke_id: Option<i64>,
}

async fn post_attention_process(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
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
        return Json(json!({
            "ok": false,
            "error": "Default Autonomy Level is Notify Only — change Default Autonomy to Propose First or Automatic Action in Settings → Attention and Alerts."
        }))
        .into_response();
    }
    if st.attention_proc.read().running_now {
        return Json(json!({
            "ok": true,
            "already_running": true,
            "executor": att_cfg.executor,
            "hermes_desktop": att_cfg.hermes_desktop,
            "message": "Queue processor is already running."
        }))
        .into_response();
    }

    let lim = body.limit.unwrap_or(att_cfg.max_per_tick).clamp(1, 20);
    let ignore_quiet = body.ignore_quiet_hours.unwrap_or(true);
    let specific_id = body.poke_id;
    let (idle_now, _) = detect_system_idle(
        &user_home_dir(),
        st.sleep_running.load(Ordering::Relaxed),
        st.last_activity_at.load(Ordering::Relaxed),
        now_unix_ts(),
    );
    let eff_conc = effective_attention_concurrency(&att_cfg, idle_now, specific_id.is_some());
    let tel = st.default.telemetry_sink.clone();
    let proc_state = st.attention_proc.clone();
    let sleep_flag = st.sleep_running.clone();
    let act_ts = st.last_activity_at.clone();
    let store_run = store.clone();
    tokio::spawn(async move {
        let _ = run_attention_batch(
            store_run,
            tel,
            proc_state,
            sleep_flag,
            act_ts,
            lim,
            ignore_quiet,
            specific_id,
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
            format!("Processing up to {lim} Attention message(s){parallel_note} — watch them stream live in Hermes Desktop.")
        } else {
            format!("Processing up to {lim} Attention message(s){parallel_note} — watch them stream live in the Hermes Desktop sidebar.")
        }
    } else {
        format!("Processing up to {lim} Attention message(s){parallel_note} via {}.", att_cfg.executor)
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

async fn post_attention_open_desktop(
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

async fn get_harnesses(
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

async fn get_curiosity_status(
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
struct DiscoveriesQuery {
    limit: Option<usize>,
    unshared_only: Option<String>,
    topic_path: Option<String>,
    brain: Option<String>,
}

async fn get_curiosity_discoveries(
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
    match store.list_discoveries(lim, unshared, q.topic_path.as_deref()) {
        Ok(items) => Json(json!({ "discoveries": items })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct CuriositySeedBody {
    question: String,
    topic_path: Option<String>,
    depth: Option<u8>,
    parent_item_id: Option<i64>,
    permanent: Option<bool>,
}

async fn post_curiosity_seed(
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
struct DiscoveryFeedbackBody {
    outcome: String,
    note: Option<String>,
    session_id: Option<String>,
}

async fn post_curiosity_feedback(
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
struct CuriosityRunBody {
    poke_id: Option<i64>,
    dispatch: Option<bool>,
    question: Option<String>,
    topic_path: Option<String>,
}

async fn post_curiosity_run(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> impl IntoResponse {
    let (store, researcher) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let body: CuriosityRunBody = if raw_body.is_empty() {
        CuriosityRunBody::default()
    } else {
        serde_json::from_slice(&raw_body).unwrap_or_default()
    };

    if let Some(q) = body.question.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = store.add_curiosity_seed(q, body.topic_path.as_deref(), 0, None, false);
    }

    let new_poke_ids = match store.scan_curiosity_gaps_manual(true) {
        Ok(ids) => ids,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let scanned_added = new_poke_ids.len();

    let mut active_pokes = store.list_open_curiosity_pokes(50).unwrap_or_default();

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
        let _ = store.mark_attention_in_flight(target_poke.id);
        let dispatch_res = dispatch_poke(&target_poke, &att_cfg, false).await;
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

async fn get_self_profile(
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

async fn delete_self_trait(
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
struct SimListQuery {
    query: Option<String>,
    status: Option<String>,
    limit: Option<usize>,
    brain: Option<String>,
}

async fn get_sim_problems(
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
struct HttpSimOpenBody {
    root_cause: String,
    opened_session: Option<String>,
    failure_class: Option<String>,
    capability_tier: Option<String>,
    store: Option<String>,
}

async fn post_sim_open(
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
struct HttpSimAttemptBody {
    problem_id: i64,
    lesson_id: Option<i64>,
    session_id: Option<String>,
    model_id: Option<String>,
    provider: Option<String>,
    domain: Option<String>,
    what: String,
    rationale: String,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    predicted: Vec<String>,
    store: Option<String>,
}

async fn post_sim_attempt(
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
struct HttpSimVerifyBody {
    attempt_id: i64,
    #[serde(default)]
    fixed: Vec<String>,
    #[serde(default)]
    missed: Vec<String>,
    passed: i64,
    total: i64,
    accepted: bool,
    store: Option<String>,
}

async fn post_sim_verify(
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

async fn get_rsi_status(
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
struct RsiRunsQuery {
    limit: Option<usize>,
    brain: Option<String>,
}

async fn get_rsi_runs(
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
struct RsiTuneBody {
    apply: Option<bool>,
}

async fn post_rsi_tune_recall(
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

async fn post_rsi_rollback(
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
struct BeliefsQuery {
    active_only: Option<String>,
    limit: Option<usize>,
    brain: Option<String>,
}

async fn get_beliefs(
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

async fn ws_recall_stream(
    State(st): State<ServerState>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    let rx = st.default.telemetry_tx.subscribe();
    ws.on_upgrade(move |socket| handle_ws(socket, rx))
}

async fn handle_ws(mut socket: WebSocket, mut rx: broadcast::Receiver<String>) {
    while let Ok(msg) = rx.recv().await {
        if socket.send(Message::Text(msg.into())).await.is_err() {
            break;
        }
    }
}

async fn post_mcp(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(req): Json<JsonRpcReq>,
) -> impl IntoResponse {
    st.last_activity_at.store(now_unix_ts(), Ordering::Relaxed);
    let (store, researcher) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    match handle_mcp_request(req, store, researcher, st.default.telemetry_sink.clone()).await {
        Some(resp) => Json(json!(resp)).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use locira_infer_onnx::CpuInferenceProvider;
    use tower::ServiceExt;

    #[tokio::test]
    async fn server_endpoints_serve_brain_ui_regions_items_and_recall() {
        let base = std::env::temp_dir().join(format!("locira_srv_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "srv-proj", None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );

        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });

        let root_res = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(root_res.status(), StatusCode::OK);

        let js_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/js/brain-atlas.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(js_res.status(), StatusCode::OK);
        let js_bytes = axum::body::to_bytes(js_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let js_str = std::str::from_utf8(&js_bytes).unwrap();
        assert!(js_str.contains("buildAnatomicalBrain"));
        assert!(js_str.contains("computeBrainScale"));
        assert!(js_str.contains("createBiologicalNeuronGeometry"));
        assert!(js_str.contains("buildResearchTeam"));
        assert!(js_str.contains("beginSearchFocus"));

        let syn_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/js/synapse-fx.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(syn_res.status(), StatusCode::OK);
        let syn_bytes = axum::body::to_bytes(syn_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        assert!(std::str::from_utf8(&syn_bytes)
            .unwrap()
            .contains("createAxonTubeMaterial"));

        let reg_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/regions")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg_res.status(), StatusCode::OK);

        let rec_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/recall")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"query":"test brain"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rec_res.status(), StatusCode::OK);
        let rec_bytes = axum::body::to_bytes(rec_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let rec_json: Value = serde_json::from_slice(&rec_bytes).unwrap();
        let brief_id = rec_json["brief_id"].as_str().unwrap().to_string();

        // Retrace endpoint should list the persisted recall trace (last 50)
        let traces_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/traces?limit=50")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(traces_res.status(), StatusCode::OK);
        let traces_bytes = axum::body::to_bytes(traces_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let traces_json: Value = serde_json::from_slice(&traces_bytes).unwrap();
        let traces_arr = traces_json["traces"].as_array().unwrap();
        assert!(!traces_arr.is_empty());
        assert_eq!(traces_arr[0]["recall_id"], json!(brief_id));
        assert_eq!(traces_arr[0]["query"], json!("test brain"));

        let trace_one_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/viewer/traces/{brief_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(trace_one_res.status(), StatusCode::OK);
        let trace_one_bytes = axum::body::to_bytes(trace_one_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let trace_one_json: Value = serde_json::from_slice(&trace_one_bytes).unwrap();
        assert_eq!(trace_one_json["recall_id"], json!(brief_id));
        assert!(trace_one_json["intern_hits"].is_array());
        assert!(trace_one_json["selected_ids"].is_array());
        assert!(trace_one_json["scores"].is_object());

        let retrace_js_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/js/retrace.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(retrace_js_res.status(), StatusCode::OK);
        let retrace_js_bytes = axum::body::to_bytes(retrace_js_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        assert!(std::str::from_utf8(&retrace_js_bytes)
            .unwrap()
            .contains("FG.retrace"));

        let sleep_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/sleep")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sleep_res.status(), StatusCode::OK);

        // Settings should store sleep.api_key securely without echoing raw key
        let save_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"sleep.provider":"openai","sleep.model":"gpt-4o-mini","sleep.api_key":"sk-supersecret1234"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_res.status(), StatusCode::OK);
        let save_bytes = axum::body::to_bytes(save_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let save_str = std::str::from_utf8(&save_bytes).unwrap();
        assert!(!save_str.contains("sk-supersecret1234"));
        let save_json: Value = serde_json::from_str(save_str).unwrap();
        assert_eq!(save_json["sleep.api_key_set"], json!(true));
        assert_eq!(save_json["sleep.provider"], json!("openai"));

        // GET /v1/settings also masks api_key and persists in global config.toml
        let get_set_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/settings")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_set_res.status(), StatusCode::OK);
        let get_set_bytes = axum::body::to_bytes(get_set_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        assert!(!std::str::from_utf8(&get_set_bytes)
            .unwrap()
            .contains("sk-supersecret1234"));
        let global_cfg = locira_core::LociraConfig::load_or_default(&home.join("config.toml")).unwrap();
        assert_eq!(global_cfg.sleep.provider, "openai");
        assert_eq!(global_cfg.sleep.model, "gpt-4o-mini");

        // POST /v1/sleep/test works cleanly for cpu_default override
        let test_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/sleep/test")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"provider":"cpu_default","model":"cpu_default"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(test_res.status(), StatusCode::OK);
        let test_bytes = axum::body::to_bytes(test_res.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let test_json: Value = serde_json::from_slice(&test_bytes).unwrap();
        assert_eq!(test_json["ok"], json!(true));

        // SIM + Attention HTTP endpoints
        let sim_open = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/sim/open")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"root_cause":"Test root cause","opened_session":"s1"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sim_open.status(), StatusCode::OK);

        let sim_list = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/sim/problems")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sim_list.status(), StatusCode::OK);

        // Remember a due deadline and check /v1/attention/pokes + dry-run dispatch
        let _ = store.remember(
            &locira_core::types::RememberRequest {
                kind: locira_core::types::ItemKind::Comet,
                modality: locira_core::types::Modality::Text,
                origin: locira_core::types::Origin::UserExplicit,
                title: "Deadline tomorrow".into(),
                content: "Check dry-run dispatch".into(),
                permanent: false,
                topic_path: None,
                project_uid: None,
                agent_id: None,
                branch: None,
                pinned: true,
                ephemeral: true,
                event_time: Some(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_secs() as i64
                        + 1800,
                ),
                expires_at: None,
                sensitivity: locira_core::types::Sensitivity::Normal,
                file_anchors: vec![],
                region_override: None,
                metadata_json: None,
            },
            None,
            None,
        );
        let pokes_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/attention/pokes?scan=1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pokes_res.status(), StatusCode::OK);

        let disp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/dispatch")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"dry_run":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(disp_res.status(), StatusCode::OK);

        let clear_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/clear")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(clear_res.status(), StatusCode::OK);
        let clear_bytes = axum::body::to_bytes(clear_res.into_body(), 1_000_000).await.unwrap();
        let clear_json: Value = serde_json::from_slice(&clear_bytes).unwrap();
        assert_eq!(clear_json.get("ok").and_then(|v| v.as_bool()), Some(true));

        let after_clear = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/attention/pokes?scan=1&status=open")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(after_clear.status(), StatusCode::OK);
        let after_bytes = axum::body::to_bytes(after_clear.into_body(), 1_000_000).await.unwrap();
        let after_json: Value = serde_json::from_slice(&after_bytes).unwrap();
        assert_eq!(
            after_json.get("pokes").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(0)
        );

        let test_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/test")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"mode":"dry_run"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(test_res.status(), StatusCode::OK);
        let test_bytes = axum::body::to_bytes(test_res.into_body(), 1_000_000).await.unwrap();
        let test_json: Value = serde_json::from_slice(&test_bytes).unwrap();
        assert_eq!(test_json.get("mode").and_then(|v| v.as_str()), Some("dry_run"));

        let h_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/harnesses").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(h_res.status(), StatusCode::OK);
        let h_bytes = axum::body::to_bytes(h_res.into_body(), 1_000_000).await.unwrap();
        let h_str = String::from_utf8_lossy(&h_bytes);
        for id in ["hermes", "claude-code", "codex", "openclaw"] {
            assert!(h_str.contains(id), "missing harness {id} in /v1/harnesses");
        }

        // Curiosity & Self-Model HTTP endpoints
        let cur_cfg_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"curiosity.enabled":true,"curiosity.proactivity":0.8}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cur_cfg_res.status(), StatusCode::OK);

        let cur_status = app
            .clone()
            .oneshot(Request::builder().uri("/v1/curiosity/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(cur_status.status(), StatusCode::OK);

        let seed_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/curiosity/seed")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"question":"Why do anchovies melt into olive oil?"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(seed_res.status(), StatusCode::OK);

        let rem_disc = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"title":"Anchovy umami melt","content":"Slow warmth dissolves fillets into oil.","origin":"self_researched","permanent":true,"metadata_json":{"novelty_score":0.9,"relevance_score":0.9}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rem_disc.status(), StatusCode::OK);
        let rem_bytes = axum::body::to_bytes(rem_disc.into_body(), 1_000_000).await.unwrap();
        let rem_json: serde_json::Value = serde_json::from_slice(&rem_bytes).unwrap();
        let disc_id = rem_json["id"].as_i64().unwrap();

        let discs_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/curiosity/discoveries").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(discs_res.status(), StatusCode::OK);

        let fb_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/curiosity/discoveries/{disc_id}/feedback"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"outcome":"loved","note":"Depth without fishiness"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(fb_res.status(), StatusCode::OK);

        let self_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/self/profile").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(self_res.status(), StatusCode::OK);
        let self_bytes = axum::body::to_bytes(self_res.into_body(), 1_000_000).await.unwrap();
        let self_json: serde_json::Value = serde_json::from_slice(&self_bytes).unwrap();
        let like_id = self_json["likes"][0]["id"].as_i64().unwrap();

        let del_res = app
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/v1/self/traits/{like_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::OK);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn auto_sleep_scheduler_respects_window_and_cooldown() {
        let win = TimeWindow {
            start_hour: 22,
            end_hour: 8,
        };
        // Find a timestamp guaranteed inside 22..8 local and another inside 10..20 local
        let base_ts = 1_797_000_000_i64;
        let mut inside_ts = None;
        let mut outside_ts = None;
        for h in 0..24_i64 {
            let cand = base_ts + h * 3600;
            let hr = local_hour(cand);
            if in_quiet_hours(hr, win.start_hour, win.end_hour) && inside_ts.is_none() {
                inside_ts = Some(cand);
            }
            if !in_quiet_hours(hr, win.start_hour, win.end_hour) && outside_ts.is_none() {
                outside_ts = Some(cand);
            }
        }
        let in_t = inside_ts.unwrap();
        let out_t = outside_ts.unwrap();

        assert!(!should_run_auto_sleep(out_t, None, &win));
        assert!(should_run_auto_sleep(in_t, None, &win));
        // Within 20h cooldown -> blocked
        assert!(!should_run_auto_sleep(in_t, Some(in_t - 6 * 3600), &win));
        // Past 20h cooldown -> allowed
        assert!(should_run_auto_sleep(in_t, Some(in_t - 21 * 3600), &win));
    }

    #[tokio::test]
    async fn multi_brain_endpoints_isolate_memories_and_create_brains() {
        let base = std::env::temp_dir().join(format!("locira_mb_srv_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "srv-mb", None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );

        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });

        let list_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/brains").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(list_res.status(), StatusCode::OK);

        let health_path = base.join("health_brain");
        let create_body = json!({
            "id": "health",
            "name": "Health Vault",
            "path": health_path.to_string_lossy(),
            "isolated": true,
            "hermes_profiles": []
        });
        let create_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/brains")
                    .header("content-type", "application/json")
                    .body(Body::from(create_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_res.status(), StatusCode::CREATED);

        let rem_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("content-type", "application/json")
                    .header("x-locira-brain", "health")
                    .body(Body::from(r#"{"title":"Allergy","content":"Penicillin allergy verified"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rem_res.status(), StatusCode::OK);

        let health_items = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items")
                    .header("x-locira-brain", "health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health_items.status(), StatusCode::OK);
        let hbytes = axum::body::to_bytes(health_items.into_body(), 1_000_000).await.unwrap();
        assert!(String::from_utf8_lossy(&hbytes).contains("Penicillin allergy verified"));

        let core_items = app
            .clone()
            .oneshot(Request::builder().uri("/v1/viewer/items").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(core_items.status(), StatusCode::OK);
        let cbytes = axum::body::to_bytes(core_items.into_body(), 1_000_000).await.unwrap();
        assert!(!String::from_utf8_lossy(&cbytes).contains("Penicillin allergy verified"));

        let del_res = app
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/v1/brains/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::OK);
        assert!(health_path.is_dir());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn manual_curiosity_run_endpoint_scans_and_records_curiosity_trace() {
        let base = std::env::temp_dir().join(format!("locira_curiosity_run_{}", uuid::Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&lh, &proj, "cur-run", None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&lh));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );
        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });

        let seed_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/curiosity/seed")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"question":"Why do white miso and brown butter pair cleanly?"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(seed_res.status(), StatusCode::OK);

        let run_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/curiosity/run")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(run_res.status(), StatusCode::OK);
        let run_bytes = axum::body::to_bytes(run_res.into_body(), 1_000_000).await.unwrap();
        let run_json: Value = serde_json::from_slice(&run_bytes).unwrap();
        assert_eq!(run_json.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert!(run_json.get("active_gap_count").and_then(|v| v.as_u64()).unwrap_or(0) >= 1);

        let traces_res = app
            .oneshot(Request::builder().uri("/v1/viewer/traces").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(traces_res.status(), StatusCode::OK);
        let tbytes = axum::body::to_bytes(traces_res.into_body(), 1_000_000).await.unwrap();
        assert!(String::from_utf8_lossy(&tbytes).contains("\"source\":\"curiosity\""));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn manual_curiosity_run_finds_curiosity_pokes_even_with_220_high_score_other_pokes() {
        let base = std::env::temp_dir().join(format!("locira_curiosity_220_{}", uuid::Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&lh, &proj, "cur-220", None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&lh));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );

        // Insert 2 regular memories + 220 higher-scoring non-curiosity attention pokes
        for title in ["Alpha Kernel", "Beta Index"] {
            let _ = store.remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: title.into(),
                    content: format!("{title} technical overview"),
                    permanent: false,
                    topic_path: Some("sys/core".into()),
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: Vec::new(),
                    region_override: None,
                    metadata_json: None,
                },
                None,
                None,
            );
        }
        for idx in 0..220 {
            let _ = store.upsert_attention_item(
                &format!("deadline:bulk:{idx}"),
                AttentionKind::Deadline,
                BrainRegion::Pfc,
                &format!("Deadline #{idx}"),
                "High priority attention item",
                None,
                None,
                None,
                None,
                None,
                0.95,
                false,
            );
        }

        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });

        let run_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/curiosity/run")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(run_res.status(), StatusCode::OK);
        let run_bytes = axum::body::to_bytes(run_res.into_body(), 1_000_000).await.unwrap();
        let run_json: Value = serde_json::from_slice(&run_bytes).unwrap();
        assert_eq!(run_json.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert_ne!(run_json.get("mode").and_then(|v| v.as_str()), Some("empty"));
        assert!(run_json.get("active_gap_count").and_then(|v| v.as_u64()).unwrap_or(0) >= 1);

        let seed_run_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/curiosity/run")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"question":"How does WAL mode interact with RO pools?"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(seed_run_res.status(), StatusCode::OK);
        let seed_bytes = axum::body::to_bytes(seed_run_res.into_body(), 1_000_000).await.unwrap();
        let seed_json: Value = serde_json::from_slice(&seed_bytes).unwrap();
        let title = seed_json
            .get("active_poke")
            .and_then(|p| p.get("title"))
            .and_then(|t| t.as_str())
            .unwrap_or("");
        assert!(title.contains("WAL mode"), "expected active_poke title to include seeded question, got {title}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn settings_save_default_and_reset_endpoints_roundtrip() {
        let base = std::env::temp_dir().join(format!("locira_srv_settings_def_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&home, &proj, "srv-def", None).unwrap(),
        );
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );
        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });

        let patch_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"recall.default_token_budget":3200,"recall.default_depth":"deep"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(patch_res.status(), StatusCode::OK);

        let save_def_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings/save-default")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_def_res.status(), StatusCode::OK);
        let save_def_bytes = axum::body::to_bytes(save_def_res.into_body(), 1_000_000)
            .await
            .unwrap();
        let save_def_json: Value = serde_json::from_slice(&save_def_bytes).unwrap();
        assert_eq!(save_def_json["_saved_as_default"], json!(true));
        assert_eq!(save_def_json["recall.default_token_budget"], json!(3200));

        let reset_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings/reset")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reset_res.status(), StatusCode::OK);
        let reset_bytes = axum::body::to_bytes(reset_res.into_body(), 1_000_000)
            .await
            .unwrap();
        let reset_json: Value = serde_json::from_slice(&reset_bytes).unwrap();
        assert_eq!(reset_json["_reset"], json!(true));
        assert_eq!(reset_json["recall.default_token_budget"], json!(1500));
        assert_eq!(reset_json["recall.default_depth"], json!("fast"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn attention_status_and_process_validation_endpoints() {
        let base = std::env::temp_dir().join(format!("locira_att_proc_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "att-proc", None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );
        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });

        let st_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/attention/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(st_res.status(), StatusCode::OK);
        let st_bytes = axum::body::to_bytes(st_res.into_body(), 1_000_000).await.unwrap();
        let st_json: Value = serde_json::from_slice(&st_bytes).unwrap();
        assert_eq!(st_json["hermes_desktop"], json!(true));
        assert_eq!(st_json["max_concurrent"], json!(1));
        assert_eq!(st_json["idle_max_concurrent"], json!(4));
        assert!(st_json["active_pokes"].is_array());
        assert!(st_json["idle_detected"].is_boolean());
        assert!(st_json["idle_reason"].as_str().is_some());
        assert_eq!(st_json["ready_to_auto_dispatch"], json!(false));
        assert!(st_json["block_reason"].as_str().is_some());

        let proc_none = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/process")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(proc_none.status(), StatusCode::OK);
        let p_bytes = axum::body::to_bytes(proc_none.into_body(), 1_000_000).await.unwrap();
        let p_json: Value = serde_json::from_slice(&p_bytes).unwrap();
        assert_eq!(p_json["ok"], json!(false));

        let mut patch = HashMap::new();
        patch.insert("attention.executor".into(), json!("hermes"));
        patch.insert("attention.default_autonomy".into(), json!("notify"));
        store.patch_settings(&patch).unwrap();

        let proc_notify = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/process")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let pn_bytes = axum::body::to_bytes(proc_notify.into_body(), 1_000_000).await.unwrap();
        let pn_json: Value = serde_json::from_slice(&pn_bytes).unwrap();
        assert_eq!(pn_json["ok"], json!(false));
        assert!(pn_json["error"].as_str().unwrap_or("").contains("Notify Only"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn backup_export_and_restore_roundtrip_via_http() {
        let base = std::env::temp_dir().join(format!("locira_http_bk_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "bk-http", None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );
        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });

        let mut patch = HashMap::new();
        patch.insert("attention.idle_max_concurrent".into(), json!(5));
        store.patch_settings(&patch).unwrap();
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Rule,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "HTTP Backup Memory".into(),
                    content: "Must survive HTTP export and restore roundtrip.".into(),
                    permanent: true,
                    topic_path: None,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: true,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: Vec::new(),
                    region_override: None,
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();

        let exp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/backup/export")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"viewer_settings":{"autoRotate":false}}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(exp_res.status(), StatusCode::OK);
        let archive_bytes = axum::body::to_bytes(exp_res.into_body(), 10 * 1024 * 1024)
            .await
            .unwrap();
        assert!(!archive_bytes.is_empty());

        store.reset_settings_to_factory_defaults().unwrap();
        store
            .permanent_db
            .write(|conn| {
                conn.execute("DELETE FROM items", [])?;
                Ok(())
            })
            .unwrap();

        let rst_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/backup/restore")
                    .header("content-type", "application/gzip")
                    .body(Body::from(archive_bytes))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rst_res.status(), StatusCode::OK);
        let rst_bytes = axum::body::to_bytes(rst_res.into_body(), 1_000_000)
            .await
            .unwrap();
        let rst_json: Value = serde_json::from_slice(&rst_bytes).unwrap();
        assert_eq!(
            rst_json["settings"]["attention.idle_max_concurrent"],
            json!(5)
        );
        assert_eq!(rst_json["viewer_settings"]["autoRotate"], json!(false));
        let (_, items) = store.viewer_items(50, 0, true, None).unwrap();
        assert!(items.iter().any(|it| it.title == "HTTP Backup Memory"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
