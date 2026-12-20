use crate::*;
use locira_core::model_probe::{
    discover_local_endpoints, is_loopback_url, probe_endpoint, test_model_connection,
    ModelTestRequest,
};

#[derive(Debug, Deserialize, Default)]
pub(crate) struct ModelsDiscoverBody {
    #[serde(default)]
    pub(crate) extra_endpoints: Vec<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct ModelsProbeBody {
    pub(crate) endpoint: String,
    #[serde(default)]
    pub(crate) provider: Option<String>,
    #[serde(default)]
    pub(crate) api_key: Option<String>,
}

fn collect_configured_local_endpoints(store: &DualBrainStore, extras: &[String]) -> Vec<String> {
    let mut out: Vec<String> = extras
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let cfg = store.config.read();
    for raw in [cfg.sleep.api_base.as_str(), cfg.inference.api_base.as_str()] {
        let t = raw.trim();
        if !t.is_empty() && is_loopback_url(t) && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    out
}

pub(crate) async fn get_models_discover(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let extras = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok((store, _)) => collect_configured_local_endpoints(&store, &[]),
        Err(_) => Vec::new(),
    };
    let res = discover_local_endpoints(&extras).await;
    Json(json!(res)).into_response()
}

pub(crate) async fn post_models_discover(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<ModelsDiscoverBody>,
) -> impl IntoResponse {
    let extras = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok((store, _)) => collect_configured_local_endpoints(&store, &body.extra_endpoints),
        Err(_) => body.extra_endpoints,
    };
    let res = discover_local_endpoints(&extras).await;
    Json(json!(res)).into_response()
}

fn resolve_saved_key_for_probe(
    store: &DualBrainStore,
    endpoint: &str,
    provider_hint: Option<&str>,
) -> Option<String> {
    let cfg = store.config.read();
    let ep_low = endpoint.trim().to_ascii_lowercase();
    let hint_low = provider_hint
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    let sleep_base = cfg.sleep.effective_api_base().to_ascii_lowercase();
    if (!hint_low.is_empty() && hint_low == cfg.sleep.provider.to_ascii_lowercase())
        || (!sleep_base.is_empty()
            && !ep_low.is_empty()
            && (ep_low.starts_with(sleep_base.trim_end_matches('/'))
                || sleep_base.starts_with(ep_low.trim_end_matches('/'))))
    {
        if let Some(k) = cfg.sleep.resolve_api_key() {
            return Some(k);
        }
    }

    let infer_base = cfg.inference.effective_api_base().to_ascii_lowercase();
    if (!hint_low.is_empty() && hint_low == cfg.inference.provider.to_ascii_lowercase())
        || (!infer_base.is_empty()
            && !ep_low.is_empty()
            && (ep_low.starts_with(infer_base.trim_end_matches('/'))
                || infer_base.starts_with(ep_low.trim_end_matches('/'))))
    {
        if let Some(k) = cfg.inference.resolve_api_key() {
            return Some(k);
        }
    }

    // Standard cloud env-var fallback based on host
    if ep_low.contains("api.openai.com") {
        std::env::var("OPENAI_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty())
    } else if ep_low.contains("api.anthropic.com") {
        std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty())
    } else if ep_low.contains("generativelanguage.googleapis.com") {
        std::env::var("GEMINI_API_KEY")
            .or_else(|_| std::env::var("GOOGLE_API_KEY"))
            .ok()
            .filter(|v| !v.trim().is_empty())
    } else if ep_low.contains("openrouter.ai") {
        std::env::var("OPENROUTER_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty())
    } else {
        None
    }
}

pub(crate) async fn post_models_probe(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<ModelsProbeBody>,
) -> impl IntoResponse {
    let endpoint = body.endpoint.trim();
    if endpoint.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "endpoint is required" })),
        )
            .into_response();
    }
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let api_key = body
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| resolve_saved_key_for_probe(&store, endpoint, body.provider.as_deref()));

    let res = probe_endpoint(endpoint, api_key.as_deref(), 5000).await;
    Json(json!(res)).into_response()
}

pub(crate) async fn post_models_test(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<ModelTestRequest>,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let (sleep_cfg, infer_cfg) = {
        let cfg = store.config.read();
        (cfg.sleep.clone(), cfg.inference.clone())
    };
    let res = test_model_connection(&body, &sleep_cfg, &infer_cfg).await;
    Json(json!(res)).into_response()
}
