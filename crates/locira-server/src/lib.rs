use anyhow::Result;
use async_trait::async_trait;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use locira_core::config::SleepSection;
use locira_core::sleep_llm::{fetch_provider_models, test_sleep_model};
use locira_core::types::{RecallDepth, RecallRequest, TelemetryEvent};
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
        .route("/v1/recall", post(post_recall))
        .route("/v1/telemetry/event", post(post_telemetry_event))
        .route("/v1/recall/stream", get(ws_recall_stream))
        .route("/v1/mcp", post(post_mcp))
        .route("/mcp", post(post_mcp))
        .fallback(get(serve_static))
        .with_state(state)
        .layer(cors)
}

pub async fn serve(host: &str, port: u16, state: AppState) -> Result<()> {
    let locira_home = state.store.locira_home.clone();
    let app = build_router(state);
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
        .viewer_items(limit, offset, priv_flag, q.region.as_deref())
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
        Ok(map) => Json(json!(map)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_sleep(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.run_sleep_consolidation_async().await {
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
struct HttpRecallBody {
    query: String,
    depth: Option<String>,
    token_budget: Option<usize>,
    session_id: Option<String>,
    delta: Option<bool>,
    include_cross_project: Option<bool>,
    include_private: Option<bool>,
    source_label: Option<String>,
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
            store,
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

        let _ = std::fs::remove_dir_all(&base);
    }
}
