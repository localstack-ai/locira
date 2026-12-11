use anyhow::Result;
use async_trait::async_trait;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use locira_core::attention::{dispatch_poke, in_quiet_hours, local_hour};
use locira_core::config::{SleepSection, TimeWindow};
use locira_core::sleep_llm::{fetch_provider_models, test_sleep_model};
use locira_core::types::{
    AttentionKind, AttentionStatus, AutonomyLevel, ItemKind, Modality, OpenSimProblemRequest,
    Origin, RecallDepth, RecallRequest, RecordSimAttemptRequest, RememberRequest, Sensitivity,
    StoreTarget, TelemetryEvent, VerifySimAttemptRequest,
};
use locira_core::{LeadResearcher, TelemetrySink};
use locira_mcp::{handle_mcp_request, JsonRpcReq};
use locira_store_sqlite::DualBrainStore;
use rust_embed::Embed;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::broadcast;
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

pub fn build_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/", get(serve_index))
        .route("/v1/viewer/topics", get(viewer_topics))
        .route("/v1/viewer/regions", get(viewer_regions))
        .route("/v1/viewer/items", get(viewer_items))
        .route("/v1/viewer/edges", get(viewer_edges))
        .route("/v1/viewer/links", get(viewer_edges))
        .route("/v1/viewer/stats", get(viewer_stats))
        .route("/v1/viewer/media/{id}", get(viewer_media))
        .route("/v1/settings", get(get_settings).post(post_settings))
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
        .route("/v1/curiosity/status", get(get_curiosity_status))
        .route("/v1/curiosity/discoveries", get(get_curiosity_discoveries))
        .route("/v1/curiosity/seed", post(post_curiosity_seed))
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
        .with_state(state)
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

pub async fn serve(host: &str, port: u16, state: AppState) -> Result<()> {
    let locira_home = state.store.locira_home.clone();
    let app = build_router(state.clone());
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

    // Background Attention Layer Ticker: scans time-bound items / stalled projects / unresolved SIM / curiosity gaps,
    // pulses connected 3D Brain UIs, and dispatches autonomous executors if opted-in (per-item autonomy).
    let ticker_state = state.clone();
    tokio::spawn(async move {
        loop {
            let (att_cfg, cur_cfg) = {
                let guard = ticker_state.store.config.read();
                (guard.attention.clone(), guard.curiosity.clone())
            };
            let sleep_s = att_cfg.tick_secs.clamp(30, 86400);
            tokio::time::sleep(std::time::Duration::from_secs(sleep_s)).await;

            if !att_cfg.enabled {
                continue;
            }
            let _ = ticker_state.store.scan_attention_pokes();
            let default_aut = AutonomyLevel::from_str(&att_cfg.default_autonomy);
            if let Ok(due) = ticker_state.store.pending_attention_pokes(6, true, false) {
                let has_urgent_non_curiosity = due.iter().any(|it| {
                    !matches!(
                        it.kind,
                        AttentionKind::CuriosityGap | AttentionKind::DiscoveryShare
                    )
                });
                for item in due.into_iter().take(3) {
                    let eff_autonomy = item.autonomy.unwrap_or(default_aut);
                    let item_should_auto = att_cfg.executor != "none"
                        && eff_autonomy != AutonomyLevel::Notify
                        && item.kind != AttentionKind::DiscoveryShare;

                    if item.kind == AttentionKind::CuriosityGap
                        && cur_cfg.idle_only
                        && has_urgent_non_curiosity
                    {
                        continue;
                    }

                    ticker_state
                        .telemetry_sink
                        .emit(TelemetryEvent::AttentionPoke {
                            poke_id: item.id,
                            kind: item.kind.as_str().to_string(),
                            title: item.title.clone(),
                            score: item.score,
                            autonomy: eff_autonomy.as_str().to_string(),
                        })
                        .await;

                    if item.kind == AttentionKind::CuriosityGap {
                        ticker_state
                            .telemetry_sink
                            .emit(TelemetryEvent::CuriositySpark {
                                poke_id: item.id,
                                source_item_id: item.source_item_id,
                                title: item.title.clone(),
                                depth: 0,
                            })
                            .await;
                    }

                    if item_should_auto {
                        if let Ok(true) = ticker_state.store.mark_attention_in_flight(item.id) {
                            let res = dispatch_poke(&item, &att_cfg, false).await;
                            let _ = ticker_state.store.finish_attention_dispatch(item.id, &res);
                        }
                    } else {
                        let _ = ticker_state.store.mark_attention_poked(item.id);
                    }
                }
            }
        }
    });

    // Automatic Nightly Sleep & Dreaming Scheduler: checks every 300s and runs once per >=20h inside sleep.window.
    let sleep_state = state.clone();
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

async fn viewer_topics(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.viewer_topics() {
        Ok(t) => Json(json!(t)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn viewer_regions(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.viewer_regions() {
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
}

async fn viewer_items(
    State(st): State<AppState>,
    Query(q): Query<ItemsQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(1000).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0);
    let priv_flag = q.include_private.as_deref() == Some("1")
        || q.include_private.as_deref() == Some("true");
    match st
        .store
        .viewer_items_as_of(limit, offset, priv_flag, q.region.as_deref(), q.as_of)
    {
        Ok((total, items)) => Json(json!({ "total": total, "items": items })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct EdgesQuery {
    min_strength: Option<f64>,
    limit: Option<usize>,
}

async fn viewer_edges(
    State(st): State<AppState>,
    Query(q): Query<EdgesQuery>,
) -> impl IntoResponse {
    let min_s = q.min_strength.unwrap_or(0.15);
    let limit = q.limit.unwrap_or(5000).clamp(1, 20000);
    match st.store.viewer_edges(min_s, limit) {
        Ok(edges) => Json(json!({ "edges": edges, "links": edges })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn viewer_stats(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.viewer_stats() {
        Ok(stats) => Json(json!(stats)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct MediaQuery {
    thumb: Option<String>,
}

async fn viewer_media(
    State(st): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<MediaQuery>,
    headers: HeaderMap,
) -> Response {
    let want_thumb = q.thumb.as_deref() == Some("1");
    let Ok(Some((path, mime))) = st.store.get_media_path(id, want_thumb) else {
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

async fn get_settings(State(st): State<AppState>) -> impl IntoResponse {
    Json(st.store.get_settings_map())
}

async fn post_settings(
    State(st): State<AppState>,
    Json(patch): Json<HashMap<String, Value>>,
) -> impl IntoResponse {
    match st.store.patch_settings(&patch) {
        Ok(map) => {
            if patch.contains_key("curiosity.self_model_enabled")
                || patch.contains_key("curiosity.base_temperament")
            {
                let _ = st.store.ensure_self_temperament();
            }
            Json(json!(map)).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_sleep(State(st): State<AppState>) -> impl IntoResponse {
    match st
        .store
        .run_sleep_consolidation_with_infer(Some(st.researcher.infer.as_ref()))
        .await
    {
        Ok((rep, nodes, edges)) => {
            let sid = "sleep_wave".to_string();
            st.telemetry_sink
                .emit(TelemetryEvent::RecallStart {
                    recall_id: sid.clone(),
                    query: "Sleep Consolidation".into(),
                    intent: "sleep_consolidation".into(),
                    source: "sleep".into(),
                })
                .await;
            if !nodes.is_empty() {
                st.telemetry_sink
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
                st.telemetry_sink
                    .emit(TelemetryEvent::SpreadingEdge {
                        recall_id: sid.clone(),
                        edges,
                    })
                    .await;
            }
            st.telemetry_sink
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
    State(st): State<AppState>,
    Json(body): Json<SleepOverrideBody>,
) -> impl IntoResponse {
    let base_sleep = st.store.config.read().sleep.clone();
    let eff = merge_sleep_override(&base_sleep, &body);
    let res = test_sleep_model(&eff).await;
    Json(json!(res))
}

async fn post_sleep_models(
    State(st): State<AppState>,
    Json(body): Json<SleepOverrideBody>,
) -> impl IntoResponse {
    let base_sleep = st.store.config.read().sleep.clone();
    let eff = merge_sleep_override(&base_sleep, &body);
    let res = fetch_provider_models(&eff).await;
    Json(json!(res))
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
    State(st): State<AppState>,
    Json(body): Json<HttpRememberBody>,
) -> impl IntoResponse {
    let req = build_remember_request(body);
    let embed_input = format!("{} {}", req.title, req.content);
    let vt = st
        .researcher
        .infer
        .embed_text_batch(&[embed_input.as_str()])
        .await
        .ok()
        .and_then(|mut v| v.pop());
    match st.store.remember(&req, vt.as_ref(), None) {
        Ok((target, id, uid, region)) => {
            st.telemetry_sink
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
    State(st): State<AppState>,
    Json(body): Json<HttpRememberBatchBody>,
) -> impl IntoResponse {
    if body.items.is_empty() {
        return Json(json!({ "inserted": 0, "ids": [] })).into_response();
    }
    let reqs: Vec<RememberRequest> = body.items.into_iter().map(build_remember_request).collect();
    let embed_texts: Vec<String> = reqs
        .iter()
        .map(|r| format!("{} {}", r.title, r.content))
        .collect();
    let embed_refs: Vec<&str> = embed_texts.iter().map(|s| s.as_str()).collect();
    let vecs = st
        .researcher
        .infer
        .embed_text_batch(&embed_refs)
        .await
        .ok();

    let mut ids = Vec::with_capacity(reqs.len());
    for (idx, req) in reqs.iter().enumerate() {
        let vt = vecs.as_ref().and_then(|v| v.get(idx));
        match st.store.remember(req, vt, None) {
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
    State(st): State<AppState>,
    Json(body): Json<HttpRecallBody>,
) -> impl IntoResponse {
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
    match st.researcher.recall(&req).await {
        Ok(brief) => Json(json!(brief)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_telemetry_event(
    State(st): State<AppState>,
    Json(ev): Json<TelemetryEvent>,
) -> impl IntoResponse {
    if let Ok(json_str) = serde_json::to_string(&ev) {
        let _ = st.telemetry_tx.send(json_str);
    }
    Json(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct PokesQuery {
    scan: Option<String>,
    status: Option<String>,
    limit: Option<usize>,
}

async fn get_attention_pokes(
    State(st): State<AppState>,
    Query(q): Query<PokesQuery>,
) -> impl IntoResponse {
    if q.scan.as_deref() == Some("1") || q.scan.as_deref() == Some("true") {
        let _ = st.store.scan_attention_pokes();
    }
    let lim = q.limit.unwrap_or(50).clamp(1, 200);
    let res = if q.status.is_none() || q.status.as_deref() == Some("due") {
        st.store.pending_attention_pokes(lim, false, false)
    } else {
        st.store.list_attention_pokes(q.status.as_deref(), lim)
    };
    match res {
        Ok(items) => Json(json!({ "pokes": items })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_attention_scan(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.scan_attention_pokes() {
        Ok(n) => {
            let due = st.store.pending_attention_pokes(12, false, false).unwrap_or_default();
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
    State(st): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<ResolvePokeBody>,
) -> impl IntoResponse {
    match st.store.resolve_attention_poke(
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
    State(st): State<AppState>,
    Json(body): Json<DispatchPokeBody>,
) -> impl IntoResponse {
    let dry_run = body.dry_run.unwrap_or(false);
    let _ = st.store.scan_attention_pokes();
    let cfg = st.store.config.read().attention.clone();

    let target = if let Some(pid) = body.id {
        st.store
            .list_attention_pokes(Some("all"), 200)
            .ok()
            .and_then(|v| v.into_iter().find(|p| p.id == pid))
    } else {
        st.store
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
        match st.store.mark_attention_in_flight(item.id) {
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
        let _ = st.store.finish_attention_dispatch(item.id, &res);
    }
    Json(json!(res)).into_response()
}

async fn get_curiosity_status(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.curiosity_status() {
        Ok(s) => Json(json!(s)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct DiscoveriesQuery {
    limit: Option<usize>,
    unshared_only: Option<String>,
    topic_path: Option<String>,
}

async fn get_curiosity_discoveries(
    State(st): State<AppState>,
    Query(q): Query<DiscoveriesQuery>,
) -> impl IntoResponse {
    let lim = q.limit.unwrap_or(25).clamp(1, 200);
    let unshared = q.unshared_only.as_deref() == Some("1")
        || q.unshared_only.as_deref() == Some("true");
    match st
        .store
        .list_discoveries(lim, unshared, q.topic_path.as_deref())
    {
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
    State(st): State<AppState>,
    Json(body): Json<CuriositySeedBody>,
) -> impl IntoResponse {
    match st.store.add_curiosity_seed(
        &body.question,
        body.topic_path.as_deref(),
        body.depth.unwrap_or(0),
        body.parent_item_id,
        body.permanent.unwrap_or(false),
    ) {
        Ok((target, id, uid)) => {
            if st.store.config.read().curiosity.enabled {
                let _ = st.store.scan_curiosity_gaps();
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
    State(st): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<DiscoveryFeedbackBody>,
) -> impl IntoResponse {
    let sid = body.session_id.as_deref().unwrap_or("http_ui");
    match st
        .store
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
                    st.telemetry_sink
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

async fn get_self_profile(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.get_self_profile() {
        Ok(prof) => Json(json!(prof)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn delete_self_trait(
    State(st): State<AppState>,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    match st.store.prune_self_trait(id) {
        Ok(pruned) => Json(json!({ "pruned": pruned, "id": id })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct SimListQuery {
    query: Option<String>,
    status: Option<String>,
    limit: Option<usize>,
}

async fn get_sim_problems(
    State(st): State<AppState>,
    Query(q): Query<SimListQuery>,
) -> impl IntoResponse {
    match st.store.list_sim_problems(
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
    State(st): State<AppState>,
    Json(body): Json<HttpSimOpenBody>,
) -> impl IntoResponse {
    let target = if body.store.as_deref() == Some("permanent") || st.store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match st.store.open_sim_problem(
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
    State(st): State<AppState>,
    Json(body): Json<HttpSimAttemptBody>,
) -> impl IntoResponse {
    let target = if body.store.as_deref() == Some("permanent") || st.store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match st.store.record_sim_attempt(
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
    State(st): State<AppState>,
    Json(body): Json<HttpSimVerifyBody>,
) -> impl IntoResponse {
    let target = if body.store.as_deref() == Some("permanent") || st.store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match st.store.verify_sim_attempt(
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

async fn get_rsi_status(State(st): State<AppState>) -> impl IntoResponse {
    let profiles = st.store.list_harness_profiles().unwrap_or_default();
    let runs = st.store.list_rsi_runs(15).unwrap_or_default();
    let cfg = st.store.config.read().rsi.clone();
    Json(json!({ "config": cfg, "profiles": profiles, "runs": runs }))
}

#[derive(Deserialize)]
struct RsiRunsQuery {
    limit: Option<usize>,
}

async fn get_rsi_runs(
    State(st): State<AppState>,
    Query(q): Query<RsiRunsQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    match st.store.list_rsi_runs(limit) {
        Ok(runs) => Json(json!({ "runs": runs })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct RsiTuneBody {
    apply: Option<bool>,
}

async fn post_rsi_tune_recall(
    State(st): State<AppState>,
    Json(body): Json<RsiTuneBody>,
) -> impl IntoResponse {
    let apply = body.apply.unwrap_or(false);
    match st.store.tune_recall_weights_cpu(apply) {
        Ok((run, proposed)) => {
            let _ = st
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
    State(st): State<AppState>,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    match st.store.rollback_rsi_run(id) {
        Ok(run) => Json(json!({ "run": run })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct BeliefsQuery {
    active_only: Option<String>,
    limit: Option<usize>,
}

async fn get_beliefs(
    State(st): State<AppState>,
    Query(q): Query<BeliefsQuery>,
) -> impl IntoResponse {
    let active_only = q.active_only.as_deref() == Some("1") || q.active_only.as_deref() == Some("true");
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    match st.store.list_belief_triples(None, active_only, limit) {
        Ok(triples) => Json(json!({ "triples": triples })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn ws_recall_stream(
    State(st): State<AppState>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    let rx = st.telemetry_tx.subscribe();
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
    State(st): State<AppState>,
    Json(req): Json<JsonRpcReq>,
) -> impl IntoResponse {
    match handle_mcp_request(req, st.store, st.researcher, st.telemetry_sink).await {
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
}
