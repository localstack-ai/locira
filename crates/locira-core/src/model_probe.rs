use crate::config::{InferenceSection, SleepSection};
use crate::sleep_llm::test_sleep_model;
use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tokio::task::JoinSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetectedModel {
    pub id: String,
    /// `"chat" | "embed" | "rerank"`
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owned_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedEndpoint {
    pub id: String,
    pub label: String,
    pub server_kind: String,
    pub api_type: String,
    pub sleep_provider: String,
    pub inference_provider: String,
    pub api_base: String,
    pub origin: String,
    pub ok: bool,
    pub latency_ms: f64,
    pub capabilities: Vec<String>,
    pub models: Vec<DetectedModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDiscoveryResult {
    pub ok: bool,
    pub scanned_count: usize,
    pub elapsed_ms: f64,
    pub endpoints: Vec<DetectedEndpoint>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelTestRequest {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub api_base: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelTestResult {
    pub ok: bool,
    pub role: String,
    pub provider: String,
    pub api_type: String,
    pub server_kind: String,
    pub model: String,
    pub endpoint: String,
    pub latency_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

const DEFAULT_LOCAL_CANDIDATES: &[(&str, &str)] = &[
    ("http://127.0.0.1:8899/v1", "Switchgear"),
    ("http://127.0.0.1:11434", "Ollama"),
    ("http://127.0.0.1:8000/v1", "Local LLM (8000)"),
    ("http://127.0.0.1:8080/v1", "llama.cpp (8080)"),
    ("http://127.0.0.1:8081/v1", "llama.cpp (8081)"),
    ("http://127.0.0.1:1234/v1", "LM Studio"),
    ("http://127.0.0.1:1337/v1", "Jan"),
    ("http://127.0.0.1:5000/v1", "TabbyAPI / WebUI"),
    ("http://127.0.0.1:30000/v1", "SGLang"),
    ("http://127.0.0.1:7997", "Infinity"),
];

pub fn classify_model_role(model_id: &str, hinted_type: Option<&str>) -> &'static str {
    if let Some(hint) = hinted_type {
        let h = hint.trim().to_ascii_lowercase();
        if h.contains("rerank") || h.contains("cross-encoder") {
            return "rerank";
        }
        if h.contains("embed") {
            return "embed";
        }
    }
    let m = model_id.trim().to_ascii_lowercase();
    if m.contains("rerank")
        || m.contains("bge-reranker")
        || m.contains("ms-marco")
        || m.contains("cross-encoder")
        || m.contains("jina-reranker")
        || m.contains("mxbai-rerank")
    {
        return "rerank";
    }
    if m.contains("embed")
        || m.contains("bge-")
        || m.contains("e5-")
        || m.contains("nomic-embed")
        || m.contains("mxbai-embed")
        || m.contains("snowflake-arctic-embed")
        || m.contains("text-embedding")
        || m.contains("gte-")
        || m.contains("minilm")
        || m.contains("all-mpnet")
    {
        return "embed";
    }
    "chat"
}

fn extract_host_and_port(url: &str) -> (String, Option<u16>) {
    let rest = url
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if let Some(stripped) = authority.strip_prefix('[') {
        if let Some((host, after)) = stripped.split_once(']') {
            let port = after.strip_prefix(':').and_then(|p| p.parse::<u16>().ok());
            return (format!("[{host}]"), port);
        }
        return (authority.to_ascii_lowercase(), None);
    }
    if let Some((host, port_str)) = authority.rsplit_once(':') {
        if let Ok(port) = port_str.parse::<u16>() {
            return (host.to_ascii_lowercase(), Some(port));
        }
    }
    (authority.to_ascii_lowercase(), None)
}

pub fn is_loopback_url(url: &str) -> bool {
    let (host, _) = extract_host_and_port(url.trim());
    matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1" | "0.0.0.0")
}

/// Normalize a user-supplied endpoint URL into `(origin, v1_base)`.
/// Only `http://` and `https://` URLs are accepted.
pub fn normalize_endpoint_url(raw: &str) -> Result<(String, String)> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(anyhow!("Endpoint URL is empty"));
    }
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| anyhow!("Endpoint URL must start with http:// or https://"))?;
    let scheme_low = scheme.to_ascii_lowercase();
    if scheme_low != "http" && scheme_low != "https" {
        return Err(anyhow!("Unsupported URL scheme '{scheme_low}://' (use http:// or https://)"));
    }
    let rest_no_query = rest.split(['?', '#']).next().unwrap_or(rest).trim_end_matches('/');
    let (authority, path_raw) = match rest_no_query.find('/') {
        Some(idx) => (&rest_no_query[..idx], rest_no_query[idx..].trim_end_matches('/')),
        None => (rest_no_query, ""),
    };
    if authority.is_empty() || authority.contains(char::is_whitespace) {
        return Err(anyhow!("Invalid endpoint host in '{raw}'"));
    }
    let origin = format!("{scheme_low}://{authority}");

    let mut path = path_raw.to_string();
    const STRIP_SUFFIXES: &[&str] = &[
        "/chat/completions",
        "/completions",
        "/embeddings",
        "/rerank",
        "/models",
        "/api/tags",
        "/api/chat",
        "/api/embed",
        "/api/embeddings",
        "/api/generate",
        "/v1/messages",
        "/v0/models",
        "/api/v0/models",
    ];
    let mut changed = true;
    while changed {
        changed = false;
        let low = path.to_ascii_lowercase();
        for suf in STRIP_SUFFIXES {
            if low.ends_with(suf) {
                let keep = path.len().saturating_sub(suf.len());
                path.truncate(keep);
                path = path.trim_end_matches('/').to_string();
                changed = true;
                break;
            }
        }
    }

    let v1_base = if path.is_empty() {
        format!("{origin}/v1")
    } else if path.to_ascii_lowercase().ends_with("/v1")
        || path.to_ascii_lowercase().ends_with("/v1beta")
    {
        format!("{origin}{path}")
    } else {
        format!("{origin}{path}/v1")
    };
    Ok((origin, v1_base))
}

fn build_probe_client(timeout_ms: u64, is_loopback: bool) -> Result<Client> {
    let mut builder = Client::builder().timeout(Duration::from_millis(timeout_ms.clamp(250, 30_000)));
    if is_loopback {
        builder = builder.no_proxy();
    }
    builder.build().map_err(Into::into)
}

fn pretty_server_label(server_kind: &str, origin: &str) -> String {
    let (host, port) = extract_host_and_port(origin);
    let addr = match port {
        Some(p) => format!("{host}:{p}"),
        None => host,
    };
    let kind_name = match server_kind {
        "switchgear" => "Switchgear",
        "ollama" => "Ollama",
        "llama.cpp" => "llama.cpp",
        "lmstudio" => "LM Studio",
        "vllm" => "vLLM",
        "sglang" => "SGLang",
        "infinity" => "Infinity",
        "openai" => "OpenAI",
        "anthropic" => "Anthropic",
        "gemini" => "Google Gemini",
        "openrouter" => "OpenRouter",
        _ => "OpenAI-Compatible",
    };
    format!("{kind_name} ({addr})")
}

fn capabilities_from_models(models: &[DetectedModel], default_chat_embed: bool) -> Vec<String> {
    let mut caps = Vec::new();
    for m in models {
        if !caps.contains(&m.role) {
            caps.push(m.role.clone());
        }
    }
    if default_chat_embed {
        if !caps.iter().any(|c| c == "chat") {
            caps.push("chat".into());
        }
        if !caps.iter().any(|c| c == "embed") {
            caps.push("embed".into());
        }
    } else if caps.is_empty() {
        caps.push("chat".into());
    }
    caps
}

fn is_locira_response(resp: &reqwest::Response) -> bool {
    resp.headers()
        .keys()
        .any(|k| k.as_str().to_ascii_lowercase().starts_with("x-locira-"))
}

fn dedup_push_model(out: &mut Vec<DetectedModel>, m: DetectedModel) {
    let id = m.id.trim();
    if id.is_empty() {
        return;
    }
    if let Some(existing) = out.iter_mut().find(|x| x.id == id) {
        if existing.role == "chat" && m.role != "chat" {
            existing.role = m.role;
        }
        if existing.owned_by.is_none() {
            existing.owned_by = m.owned_by;
        }
        if existing.size_bytes.is_none() {
            existing.size_bytes = m.size_bytes;
        }
    } else {
        out.push(m);
    }
}

fn parse_openai_models_json(val: &Value) -> (Vec<DetectedModel>, bool, Vec<String>) {
    let mut models = Vec::new();
    let mut has_infinity_caps = false;
    let mut extra_caps = Vec::new();

    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            let Some(id) = item
                .get("id")
                .or_else(|| item.get("name"))
                .and_then(|s| s.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let owned_by = item
                .get("owned_by")
                .and_then(|s| s.as_str())
                .map(|s| s.to_string());
            let mut hint: Option<String> = item
                .get("type")
                .and_then(|s| s.as_str())
                .map(|s| s.to_string());
            if let Some(caps_arr) = item.get("capabilities").and_then(|v| v.as_array()) {
                has_infinity_caps = true;
                for c in caps_arr.iter().filter_map(|x| x.as_str()) {
                    let cl = c.to_ascii_lowercase();
                    if cl.contains("rerank") {
                        hint = Some("rerank".into());
                        if !extra_caps.iter().any(|x| x == "rerank") {
                            extra_caps.push("rerank".into());
                        }
                    } else if cl.contains("embed") {
                        if hint.is_none() {
                            hint = Some("embed".into());
                        }
                        if !extra_caps.iter().any(|x| x == "embed") {
                            extra_caps.push("embed".into());
                        }
                    }
                }
            }
            let role = classify_model_role(id, hint.as_deref()).to_string();
            dedup_push_model(
                &mut models,
                DetectedModel {
                    id: id.to_string(),
                    role,
                    owned_by,
                    size_bytes: None,
                },
            );
        }
    } else if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            let Some(id) = item
                .get("id")
                .or_else(|| item.get("name"))
                .or_else(|| item.get("model"))
                .and_then(|s| s.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let size_bytes = item.get("size").and_then(|v| v.as_u64());
            let role = classify_model_role(id, None).to_string();
            dedup_push_model(
                &mut models,
                DetectedModel {
                    id: id.to_string(),
                    role,
                    owned_by: None,
                    size_bytes,
                },
            );
        }
    }
    (models, has_infinity_caps, extra_caps)
}

fn empty_failed_endpoint(raw: &str, origin: String, v1_base: String, latency_ms: f64, err: String) -> DetectedEndpoint {
    DetectedEndpoint {
        id: origin.clone(),
        label: if raw.trim().is_empty() { "Unknown".into() } else { raw.trim().to_string() },
        server_kind: "unknown".into(),
        api_type: "unknown".into(),
        sleep_provider: "openai_compatible".into(),
        inference_provider: "openai_compatible".into(),
        api_base: v1_base,
        origin,
        ok: false,
        latency_ms,
        capabilities: vec![],
        models: vec![],
        error: Some(err),
    }
}

pub async fn probe_endpoint(raw_url: &str, api_key: Option<&str>, timeout_ms: u64) -> DetectedEndpoint {
    let t0 = Instant::now();
    let (origin, v1_base) = match normalize_endpoint_url(raw_url) {
        Ok(pair) => pair,
        Err(e) => return empty_failed_endpoint(raw_url, String::new(), String::new(), t0.elapsed().as_secs_f64() * 1000.0, e.to_string()),
    };
    let loopback = is_loopback_url(&origin);
    let client = match build_probe_client(timeout_ms, loopback) {
        Ok(c) => c,
        Err(e) => return empty_failed_endpoint(raw_url, origin, v1_base, t0.elapsed().as_secs_f64() * 1000.0, e.to_string()),
    };
    let key_opt = api_key.map(str::trim).filter(|s| !s.is_empty());
    let (host, port) = extract_host_and_port(&origin);

    // 1. Known cloud API hosts: Anthropic & Google Gemini
    if host == "api.anthropic.com" {
        let url = format!("{origin}/v1/models");
        let mut req = client
            .get(&url)
            .header("anthropic-version", "2023-06-01");
        if let Some(k) = key_opt {
            req = req.header("x-api-key", k);
        }
        return match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                let val: Value = resp.json().await.unwrap_or_default();
                let (models, _, _) = parse_openai_models_json(&val);
                DetectedEndpoint {
                    id: origin.clone(),
                    label: pretty_server_label("anthropic", &origin),
                    server_kind: "anthropic".into(),
                    api_type: "anthropic".into(),
                    sleep_provider: "anthropic".into(),
                    inference_provider: "cpu_builtin".into(),
                    api_base: origin.clone(),
                    origin,
                    ok: true,
                    latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    capabilities: vec!["chat".into()],
                    models,
                    error: None,
                }
            }
            Ok(resp) if matches!(resp.status().as_u16(), 401 | 403) => DetectedEndpoint {
                id: origin.clone(),
                label: pretty_server_label("anthropic", &origin),
                server_kind: "anthropic".into(),
                api_type: "anthropic".into(),
                sleep_provider: "anthropic".into(),
                inference_provider: "cpu_builtin".into(),
                api_base: origin.clone(),
                origin,
                ok: false,
                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                capabilities: vec!["chat".into()],
                models: vec![],
                error: Some(format!("Authentication required (HTTP {})", resp.status().as_u16())),
            },
            Ok(resp) => empty_failed_endpoint(
                raw_url,
                origin,
                v1_base,
                t0.elapsed().as_secs_f64() * 1000.0,
                format!("Anthropic HTTP {}", resp.status()),
            ),
            Err(e) => empty_failed_endpoint(raw_url, origin, v1_base, t0.elapsed().as_secs_f64() * 1000.0, e.to_string()),
        };
    }

    if host == "generativelanguage.googleapis.com" {
        let url = format!("{origin}/v1beta/models");
        let mut req = client.get(&url);
        if let Some(k) = key_opt {
            req = req.header("x-goog-api-key", k);
        }
        return match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                let val: Value = resp.json().await.unwrap_or_default();
                let mut models = Vec::new();
                if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(name) = item.get("name").and_then(|s| s.as_str()) {
                            let id = name.trim_start_matches("models/").trim();
                            if id.is_empty() || !id.contains("gemini") {
                                continue;
                            }
                            let role = classify_model_role(id, None).to_string();
                            dedup_push_model(
                                &mut models,
                                DetectedModel {
                                    id: id.to_string(),
                                    role,
                                    owned_by: Some("google".into()),
                                    size_bytes: None,
                                },
                            );
                        }
                    }
                }
                DetectedEndpoint {
                    id: origin.clone(),
                    label: pretty_server_label("gemini", &origin),
                    server_kind: "gemini".into(),
                    api_type: "gemini".into(),
                    sleep_provider: "gemini".into(),
                    inference_provider: "cpu_builtin".into(),
                    api_base: origin.clone(),
                    origin,
                    ok: true,
                    latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    capabilities: vec!["chat".into()],
                    models,
                    error: None,
                }
            }
            Ok(resp) if matches!(resp.status().as_u16(), 401 | 403) => DetectedEndpoint {
                id: origin.clone(),
                label: pretty_server_label("gemini", &origin),
                server_kind: "gemini".into(),
                api_type: "gemini".into(),
                sleep_provider: "gemini".into(),
                inference_provider: "cpu_builtin".into(),
                api_base: origin.clone(),
                origin,
                ok: false,
                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                capabilities: vec!["chat".into()],
                models: vec![],
                error: Some(format!("Authentication required (HTTP {})", resp.status().as_u16())),
            },
            Ok(resp) => empty_failed_endpoint(
                raw_url,
                origin,
                v1_base,
                t0.elapsed().as_secs_f64() * 1000.0,
                format!("Gemini HTTP {}", resp.status()),
            ),
            Err(e) => empty_failed_endpoint(raw_url, origin, v1_base, t0.elapsed().as_secs_f64() * 1000.0, e.to_string()),
        };
    }

    // Reject Locira's own server immediately if loopback
    if loopback {
        let health_url = format!("{origin}/v1/health");
        if let Ok(resp) = client.get(&health_url).send().await {
            if is_locira_response(&resp) {
                return empty_failed_endpoint(
                    raw_url,
                    origin,
                    v1_base,
                    t0.elapsed().as_secs_f64() * 1000.0,
                    "Skipped Locira's own HTTP server".into(),
                );
            }
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if val.get("service").and_then(|s| s.as_str()) == Some("locira")
                        || (val.get("ok").and_then(|b| b.as_bool()) == Some(true)
                            && val.get("version").is_some()
                            && val.get("items").is_some())
                    {
                        return empty_failed_endpoint(
                            raw_url,
                            origin,
                            v1_base,
                            t0.elapsed().as_secs_f64() * 1000.0,
                            "Skipped Locira's own HTTP server".into(),
                        );
                    }
                }
            }
        }
    }

    // 2. Check Ollama native `/api/tags` on local or explicit Ollama endpoints
    if loopback || port == Some(11434) {
        let tags_url = format!("{origin}/api/tags");
        if let Ok(resp) = client.get(&tags_url).send().await {
            if is_locira_response(&resp) {
                return empty_failed_endpoint(
                    raw_url,
                    origin,
                    v1_base,
                    t0.elapsed().as_secs_f64() * 1000.0,
                    "Skipped Locira's own HTTP server".into(),
                );
            }
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if val.get("models").and_then(|v| v.as_array()).is_some() {
                        let (mut models, _, _) = parse_openai_models_json(&val);
                        // Check whether Ollama's OpenAI-compat /v1/models endpoint is active
                        let mut oai_req = client.get(format!("{origin}/v1/models"));
                        if let Some(k) = key_opt {
                            oai_req = oai_req.bearer_auth(k);
                        }
                        let mut oai_active = false;
                        if let Ok(oai_resp) = oai_req.send().await {
                            if oai_resp.status().is_success() {
                                if let Ok(oai_val) = oai_resp.json::<Value>().await {
                                    if oai_val.get("data").and_then(|v| v.as_array()).is_some() {
                                        oai_active = true;
                                        let (oai_models, _, _) = parse_openai_models_json(&oai_val);
                                        for om in oai_models {
                                            dedup_push_model(&mut models, om);
                                        }
                                    }
                                }
                            }
                        }
                        let (api_type, api_base) = if oai_active {
                            ("ollama_openai_compatible".into(), format!("{origin}/v1"))
                        } else {
                            ("ollama_native".into(), origin.clone())
                        };
                        let capabilities = capabilities_from_models(&models, true);
                        return DetectedEndpoint {
                            id: origin.clone(),
                            label: pretty_server_label("ollama", &origin),
                            server_kind: "ollama".into(),
                            api_type,
                            sleep_provider: "ollama".into(),
                            inference_provider: "ollama".into(),
                            api_base,
                            origin,
                            ok: true,
                            latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                            capabilities,
                            models,
                            error: None,
                        };
                    }
                }
            }
        }
    }

    // 3. Check OpenAI-compatible `/v1/models` (fallback to `/models` if 404)
    let models_url = format!("{v1_base}/models");
    let mut req = client.get(&models_url);
    if let Some(k) = key_opt {
        req = req.bearer_auth(k);
    }

    let mut models_status: Option<u16> = None;
    let mut models_json: Option<Value> = None;
    let mut chosen_api_base = v1_base.clone();
    let mut last_err: Option<String> = None;

    match req.send().await {
        Ok(resp) => {
            if is_locira_response(&resp) {
                return empty_failed_endpoint(
                    raw_url,
                    origin,
                    v1_base,
                    t0.elapsed().as_secs_f64() * 1000.0,
                    "Skipped Locira's own HTTP server".into(),
                );
            }
            let status = resp.status();
            models_status = Some(status.as_u16());
            if status.is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if val.get("data").and_then(|v| v.as_array()).is_some()
                        || val.get("models").and_then(|v| v.as_array()).is_some()
                    {
                        models_json = Some(val);
                    }
                }
            } else if status.as_u16() == 404 && v1_base != origin {
                let alt_url = format!("{origin}/models");
                let mut alt_req = client.get(&alt_url);
                if let Some(k) = key_opt {
                    alt_req = alt_req.bearer_auth(k);
                }
                if let Ok(alt_resp) = alt_req.send().await {
                    if alt_resp.status().is_success() {
                        if let Ok(val) = alt_resp.json::<Value>().await {
                            if val.get("data").and_then(|v| v.as_array()).is_some()
                                || val.get("models").and_then(|v| v.as_array()).is_some()
                            {
                                chosen_api_base = origin.clone();
                                models_status = Some(200);
                                models_json = Some(val);
                            }
                        }
                    } else if matches!(alt_resp.status().as_u16(), 401 | 403) {
                        models_status = Some(alt_resp.status().as_u16());
                    }
                }
            } else {
                last_err = Some(format!("HTTP {status} from {models_url}"));
            }
        }
        Err(e) => {
            last_err = Some(e.to_string());
        }
    }

    // Handle auth-required live servers cleanly
    if matches!(models_status, Some(401 | 403)) {
        let (server_kind, api_type, sleep_provider, infer_provider) = if host == "api.openai.com" {
            ("openai", "openai", "openai", "openai")
        } else if host == "openrouter.ai" {
            ("openrouter", "openai_compatible", "openrouter", "cpu_builtin")
        } else if port == Some(8899) {
            ("switchgear", "openai_compatible", "switchgear", "switchgear")
        } else {
            ("openai_compatible", "openai_compatible", "openai_compatible", "openai_compatible")
        };
        return DetectedEndpoint {
            id: origin.clone(),
            label: pretty_server_label(server_kind, &origin),
            server_kind: server_kind.into(),
            api_type: api_type.into(),
            sleep_provider: sleep_provider.into(),
            inference_provider: infer_provider.into(),
            api_base: chosen_api_base,
            origin,
            ok: false,
            latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
            capabilities: vec!["chat".into()],
            models: vec![],
            error: Some(format!("Authentication required (HTTP {})", models_status.unwrap())),
        };
    }

    let mut models = Vec::new();
    let mut has_infinity_caps = false;
    let mut extra_caps = Vec::new();
    if let Some(ref val) = models_json {
        let (parsed, inf_caps, ec) = parse_openai_models_json(val);
        models = parsed;
        has_infinity_caps = inf_caps;
        extra_caps = ec;
    }

    // Secondary fingerprinting on loopback or when /v1/models responded.
    // Check Switchgear before generic Infinity `capabilities` arrays since Switchgear
    // exposes `capabilities` on its OpenAI-compatible `/v1/models` responses.
    let mut server_kind: Option<&'static str> = if host == "api.openai.com" {
        Some("openai")
    } else if host == "openrouter.ai" {
        Some("openrouter")
    } else if models.iter().any(|m| {
        m.owned_by
            .as_deref()
            .map(|o| o.to_ascii_lowercase().contains("switchgear") || o.to_ascii_lowercase().contains("switchyard"))
            .unwrap_or(false)
    }) || port == Some(8899)
    {
        Some("switchgear")
    } else if has_infinity_caps || port == Some(7997) {
        Some("infinity")
    } else if models.iter().any(|m| {
        m.owned_by
            .as_deref()
            .map(|o| o.to_ascii_lowercase().contains("vllm"))
            .unwrap_or(false)
    }) {
        Some("vllm")
    } else if models.iter().any(|m| {
        m.owned_by
            .as_deref()
            .map(|o| o.to_ascii_lowercase().contains("sglang"))
            .unwrap_or(false)
    }) {
        Some("sglang")
    } else {
        None
    };

    let mut alive_via_secondary = false;
    if loopback && (models_json.is_some() || last_err.is_none() || models_status.is_some()) {
        // llama.cpp `/props` check
        if server_kind.is_none() || server_kind == Some("llama.cpp") {
            if let Ok(resp) = client.get(format!("{origin}/props")).send().await {
                if resp.status().is_success() {
                    if let Ok(props) = resp.json::<Value>().await {
                        if props.get("default_generation_settings").is_some()
                            || props.get("model_path").is_some()
                            || props.get("build_info").is_some()
                        {
                            server_kind = Some("llama.cpp");
                            alive_via_secondary = true;
                            if models.is_empty() {
                                let name = props
                                    .get("model_alias")
                                    .and_then(|s| s.as_str())
                                    .filter(|s| !s.trim().is_empty())
                                    .map(|s| s.to_string())
                                    .or_else(|| {
                                        props
                                            .get("model_path")
                                            .and_then(|s| s.as_str())
                                            .and_then(|p| p.rsplit('/').next())
                                            .filter(|s| !s.trim().is_empty())
                                            .map(|s| s.to_string())
                                    });
                                if let Some(id) = name {
                                    let role = classify_model_role(&id, None).to_string();
                                    dedup_push_model(
                                        &mut models,
                                        DetectedModel {
                                            id,
                                            role,
                                            owned_by: Some("llama.cpp".into()),
                                            size_bytes: None,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // LM Studio `/api/v0/models` check
        if server_kind.is_none() || port == Some(1234) {
            if let Ok(resp) = client.get(format!("{origin}/api/v0/models")).send().await {
                if resp.status().is_success() {
                    if let Ok(lm_val) = resp.json::<Value>().await {
                        if lm_val.get("data").and_then(|v| v.as_array()).is_some() {
                            server_kind = Some("lmstudio");
                            alive_via_secondary = true;
                            let (lm_models, _, _) = parse_openai_models_json(&lm_val);
                            for lm in lm_models {
                                dedup_push_model(&mut models, lm);
                            }
                        }
                    }
                }
            }
        }

        // vLLM `/version` check
        if server_kind.is_none() {
            if let Ok(resp) = client.get(format!("{origin}/version")).send().await {
                if resp.status().is_success() {
                    if let Ok(ver_val) = resp.json::<Value>().await {
                        if ver_val.get("version").and_then(|s| s.as_str()).is_some()
                            && models_json.is_some()
                        {
                            server_kind = Some("vllm");
                        }
                    }
                }
            }
        }
    }

    if models_json.is_some() || alive_via_secondary {
        let kind = server_kind.unwrap_or("openai_compatible");
        let (api_type, sleep_provider, infer_provider) = match kind {
            "openai" => ("openai", "openai", "openai"),
            "openrouter" => ("openai_compatible", "openrouter", "cpu_builtin"),
            "switchgear" => ("openai_compatible", "switchgear", "switchgear"),
            _ => ("openai_compatible", "openai_compatible", "openai_compatible"),
        };
        let mut capabilities = capabilities_from_models(&models, false);
        for c in extra_caps {
            if !capabilities.contains(&c) {
                capabilities.push(c);
            }
        }
        return DetectedEndpoint {
            id: origin.clone(),
            label: pretty_server_label(kind, &origin),
            server_kind: kind.into(),
            api_type: api_type.into(),
            sleep_provider: sleep_provider.into(),
            inference_provider: infer_provider.into(),
            api_base: chosen_api_base,
            origin,
            ok: true,
            latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
            capabilities,
            models,
            error: None,
        };
    }

    empty_failed_endpoint(
        raw_url,
        origin,
        v1_base,
        t0.elapsed().as_secs_f64() * 1000.0,
        last_err.unwrap_or_else(|| "Endpoint did not respond with a recognized model API".into()),
    )
}

pub async fn discover_local_endpoints(extra_endpoints: &[String]) -> LocalDiscoveryResult {
    let t0 = Instant::now();
    let mut seen_origins: HashSet<String> = HashSet::new();
    let mut candidates: Vec<String> = Vec::new();

    // Explicit caller-supplied local endpoints first (even if custom port)
    for raw in extra_endpoints {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok((origin, _)) = normalize_endpoint_url(trimmed) {
            if is_loopback_url(&origin) && seen_origins.insert(origin) {
                candidates.push(trimmed.to_string());
            }
        }
    }

    for (url, _) in DEFAULT_LOCAL_CANDIDATES {
        if let Ok((origin, _)) = normalize_endpoint_url(url) {
            let (_, port) = extract_host_and_port(&origin);
            if matches!(port, Some(8777 | 8778)) {
                continue;
            }
            if seen_origins.insert(origin) {
                candidates.push((*url).to_string());
            }
        }
    }

    let scanned_count = candidates.len();
    let mut set = JoinSet::new();
    for url in candidates {
        set.spawn(async move { probe_endpoint(&url, None, 1200).await });
    }

    let mut endpoints = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok(ep) = res {
            let auth_live = ep
                .error
                .as_deref()
                .map(|e| e.contains("Authentication required"))
                .unwrap_or(false);
            if ep.ok || auth_live {
                endpoints.push(ep);
            }
        }
    }

    endpoints.sort_by(|a, b| {
        let a_has = !a.models.is_empty();
        let b_has = !b.models.is_empty();
        b_has
            .cmp(&a_has)
            .then_with(|| {
                a.latency_ms
                    .partial_cmp(&b.latency_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    LocalDiscoveryResult {
        ok: true,
        scanned_count,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        endpoints,
    }
}

pub async fn test_model_connection(
    req: &ModelTestRequest,
    fallback_sleep: &SleepSection,
    fallback_infer: &InferenceSection,
) -> ModelTestResult {
    let t0 = Instant::now();
    let role = req
        .role
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "chat" | "embed" | "rerank"))
        .unwrap_or_else(|| "chat".into());

    let raw_provider = req
        .provider
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let raw_base = req
        .api_base
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let raw_model = req
        .model
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let raw_key = req
        .api_key
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let timeout_secs = req.timeout_secs.unwrap_or(20).clamp(5, 120);

    match role.as_str() {
        "embed" => {
            let eff_provider = if raw_provider.is_empty() {
                if !raw_base.is_empty() {
                    "auto".into()
                } else {
                    fallback_infer.provider.clone()
                }
            } else {
                raw_provider
            };
            if eff_provider == "cpu_builtin" {
                return ModelTestResult {
                    ok: true,
                    role,
                    provider: "cpu_builtin".into(),
                    api_type: "local_onnx".into(),
                    server_kind: "cpu_builtin".into(),
                    model: if raw_model.is_empty() {
                        fallback_infer.embed_model.clone()
                    } else {
                        raw_model
                    },
                    endpoint: "local://cpu_builtin".into(),
                    latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    sample: Some("Built-in local CPU embedder active (no network required).".into()),
                    error: None,
                };
            }

            let target_base = if !raw_base.is_empty() {
                raw_base
            } else {
                let mut tmp = fallback_infer.clone();
                if eff_provider != "auto" {
                    tmp.provider = eff_provider.clone();
                }
                tmp.effective_api_base()
            };
            let api_key = raw_key.or_else(|| fallback_infer.resolve_api_key());
            let probed = probe_endpoint(&target_base, api_key.as_deref(), 2500).await;
            let (origin, v1_base) = match normalize_endpoint_url(&target_base) {
                Ok(p) => p,
                Err(e) => {
                    return ModelTestResult {
                        ok: false,
                        role,
                        provider: eff_provider,
                        api_type: "unknown".into(),
                        server_kind: "unknown".into(),
                        model: raw_model,
                        endpoint: target_base,
                        latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        sample: None,
                        error: Some(e.to_string()),
                    };
                }
            };
            let model_id = if !raw_model.is_empty() {
                raw_model
            } else {
                probed
                    .models
                    .iter()
                    .find(|m| m.role == "embed")
                    .or_else(|| probed.models.first())
                    .map(|m| m.id.clone())
                    .unwrap_or_else(|| fallback_infer.embed_model.clone())
            };
            let resolved_provider = if eff_provider == "auto" {
                probed.inference_provider.clone()
            } else {
                eff_provider
            };
            let client = match build_probe_client(timeout_secs * 1000, is_loopback_url(&origin)) {
                Ok(c) => c,
                Err(e) => {
                    return ModelTestResult {
                        ok: false,
                        role,
                        provider: resolved_provider,
                        api_type: probed.api_type,
                        server_kind: probed.server_kind,
                        model: model_id,
                        endpoint: format!("{v1_base}/embeddings"),
                        latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        sample: None,
                        error: Some(e.to_string()),
                    };
                }
            };

            let emb_url = format!("{v1_base}/embeddings");
            let mut r = client.post(&emb_url).json(&json!({
                "model": model_id,
                "input": ["Locira health check"],
            }));
            if let Some(ref k) = api_key {
                r = r.bearer_auth(k);
            }
            if let Ok(resp) = r.send().await {
                let status = resp.status();
                if status.is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(dims) = val
                            .pointer("/data/0/embedding")
                            .and_then(|v| v.as_array())
                            .map(|a| a.len())
                            .filter(|&d| d > 0)
                        {
                            return ModelTestResult {
                                ok: true,
                                role,
                                provider: resolved_provider,
                                api_type: probed.api_type,
                                server_kind: probed.server_kind,
                                model: model_id,
                                endpoint: emb_url,
                                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                                sample: Some(format!("OK — {dims}d vector")),
                                error: None,
                            };
                        }
                    }
                } else if !(resolved_provider == "ollama" || probed.server_kind == "ollama") {
                    let body_txt = resp.text().await.unwrap_or_default();
                    return ModelTestResult {
                        ok: false,
                        role,
                        provider: resolved_provider,
                        api_type: probed.api_type,
                        server_kind: probed.server_kind,
                        model: model_id,
                        endpoint: emb_url,
                        latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        sample: None,
                        error: Some(format!("HTTP {status}: {}", body_txt.chars().take(180).collect::<String>())),
                    };
                }
            }

            // Fallback to Ollama native /api/embed then /api/embeddings
            let ollama_embed_url = format!("{origin}/api/embed");
            if let Ok(resp) = client
                .post(&ollama_embed_url)
                .json(&json!({ "model": model_id, "input": "Locira health check" }))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(dims) = val
                            .pointer("/embeddings/0")
                            .and_then(|v| v.as_array())
                            .map(|a| a.len())
                            .filter(|&d| d > 0)
                        {
                            return ModelTestResult {
                                ok: true,
                                role,
                                provider: "ollama".into(),
                                api_type: "ollama_native".into(),
                                server_kind: "ollama".into(),
                                model: model_id,
                                endpoint: ollama_embed_url,
                                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                                sample: Some(format!("OK — {dims}d vector")),
                                error: None,
                            };
                        }
                    }
                }
            }
            let legacy_url = format!("{origin}/api/embeddings");
            let legacy_err = match client
                .post(&legacy_url)
                .json(&json!({ "model": model_id, "prompt": "Locira health check" }))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(dims) = val
                            .get("embedding")
                            .and_then(|v| v.as_array())
                            .map(|a| a.len())
                            .filter(|&d| d > 0)
                        {
                            return ModelTestResult {
                                ok: true,
                                role,
                                provider: "ollama".into(),
                                api_type: "ollama_native".into(),
                                server_kind: "ollama".into(),
                                model: model_id,
                                endpoint: legacy_url,
                                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                                sample: Some(format!("OK — {dims}d vector")),
                                error: None,
                            };
                        }
                    }
                    "Embedding response did not contain vector data".into()
                }
                Ok(resp) => format!("HTTP {} from {emb_url}", resp.status()),
                Err(e) => e.to_string(),
            };
            ModelTestResult {
                ok: false,
                role,
                provider: resolved_provider,
                api_type: probed.api_type,
                server_kind: probed.server_kind,
                model: model_id,
                endpoint: emb_url,
                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                sample: None,
                error: Some(legacy_err),
            }
        }
        "rerank" => {
            let eff_provider = if raw_provider.is_empty() {
                if !raw_base.is_empty() {
                    "auto".into()
                } else {
                    fallback_infer.provider.clone()
                }
            } else {
                raw_provider
            };
            if eff_provider == "cpu_builtin" {
                return ModelTestResult {
                    ok: true,
                    role,
                    provider: "cpu_builtin".into(),
                    api_type: "local_onnx".into(),
                    server_kind: "cpu_builtin".into(),
                    model: if raw_model.is_empty() {
                        fallback_infer.rerank_model.clone()
                    } else {
                        raw_model
                    },
                    endpoint: "local://cpu_builtin".into(),
                    latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    sample: Some("Built-in local CPU reranker active (no network required).".into()),
                    error: None,
                };
            }

            let target_base = if !raw_base.is_empty() {
                raw_base
            } else {
                let mut tmp = fallback_infer.clone();
                if eff_provider != "auto" {
                    tmp.provider = eff_provider.clone();
                }
                tmp.effective_api_base()
            };
            let api_key = raw_key.or_else(|| fallback_infer.resolve_api_key());
            let probed = probe_endpoint(&target_base, api_key.as_deref(), 2500).await;
            let (origin, v1_base) = match normalize_endpoint_url(&target_base) {
                Ok(p) => p,
                Err(e) => {
                    return ModelTestResult {
                        ok: false,
                        role,
                        provider: eff_provider,
                        api_type: "unknown".into(),
                        server_kind: "unknown".into(),
                        model: raw_model,
                        endpoint: target_base,
                        latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        sample: None,
                        error: Some(e.to_string()),
                    };
                }
            };
            let model_id = if !raw_model.is_empty() {
                raw_model
            } else {
                probed
                    .models
                    .iter()
                    .find(|m| m.role == "rerank")
                    .or_else(|| probed.models.first())
                    .map(|m| m.id.clone())
                    .unwrap_or_else(|| fallback_infer.rerank_model.clone())
            };
            let resolved_provider = if eff_provider == "auto" {
                probed.inference_provider.clone()
            } else {
                eff_provider
            };
            let client = match build_probe_client(timeout_secs * 1000, is_loopback_url(&origin)) {
                Ok(c) => c,
                Err(e) => {
                    return ModelTestResult {
                        ok: false,
                        role,
                        provider: resolved_provider,
                        api_type: probed.api_type,
                        server_kind: probed.server_kind,
                        model: model_id,
                        endpoint: format!("{v1_base}/rerank"),
                        latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                        sample: None,
                        error: Some(e.to_string()),
                    };
                }
            };

            let mut urls = vec![format!("{v1_base}/rerank")];
            let alt = format!("{origin}/rerank");
            if !urls.contains(&alt) {
                urls.push(alt);
            }
            let payload = json!({
                "model": model_id,
                "query": "hello",
                "documents": ["hello world", "unrelated banana"],
            });
            let mut last_err = String::from("Rerank endpoint did not return scores");
            for url in &urls {
                let mut r = client.post(url).json(&payload);
                if let Some(ref k) = api_key {
                    r = r.bearer_auth(k);
                }
                match r.send().await {
                    Ok(resp) if resp.status().is_success() => {
                        if let Ok(val) = resp.json::<Value>().await {
                            let top_score = val
                                .get("results")
                                .and_then(|v| v.as_array())
                                .and_then(|arr| {
                                    arr.iter()
                                        .filter_map(|x| {
                                            x.get("relevance_score")
                                                .or_else(|| x.get("score"))
                                                .and_then(|s| s.as_f64())
                                        })
                                        .fold(None, |acc: Option<f64>, s| {
                                            Some(acc.map_or(s, |cur| cur.max(s)))
                                        })
                                })
                                .or_else(|| {
                                    val.get("scores")
                                        .and_then(|v| v.as_array())
                                        .and_then(|arr| {
                                            arr.iter()
                                                .filter_map(|x| x.as_f64())
                                                .fold(None, |acc: Option<f64>, s| {
                                                    Some(acc.map_or(s, |cur| cur.max(s)))
                                                })
                                        })
                                });
                            if let Some(score) = top_score {
                                return ModelTestResult {
                                    ok: true,
                                    role,
                                    provider: resolved_provider,
                                    api_type: probed.api_type,
                                    server_kind: probed.server_kind,
                                    model: model_id,
                                    endpoint: url.clone(),
                                    latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                                    sample: Some(format!("OK — top score {score:.3}")),
                                    error: None,
                                };
                            }
                        }
                        last_err = format!("Unexpected rerank JSON from {url}");
                    }
                    Ok(resp) => {
                        last_err = format!("HTTP {} from {url}", resp.status());
                    }
                    Err(e) => {
                        last_err = e.to_string();
                    }
                }
            }
            ModelTestResult {
                ok: false,
                role,
                provider: resolved_provider,
                api_type: probed.api_type,
                server_kind: probed.server_kind,
                model: model_id,
                endpoint: urls[0].clone(),
                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                sample: None,
                error: Some(last_err),
            }
        }
        _ => {
            // chat
            let mut eff = fallback_sleep.clone();
            eff.timeout_secs = timeout_secs;
            if let Some(ref k) = raw_key {
                eff.api_key = k.clone();
            }

            let want_cpu = raw_provider == "cpu_default"
                || (raw_provider.is_empty() && raw_base.is_empty() && fallback_sleep.provider == "cpu_default");
            if want_cpu {
                eff.provider = "cpu_default".into();
                if !raw_model.is_empty() {
                    eff.model = raw_model;
                }
                let res = test_sleep_model(&eff).await;
                return ModelTestResult {
                    ok: res.ok,
                    role,
                    provider: res.provider,
                    api_type: "local_cpu".into(),
                    server_kind: "cpu_default".into(),
                    model: res.model,
                    endpoint: res.endpoint,
                    latency_ms: res.latency_ms,
                    sample: res.sample,
                    error: res.error,
                };
            }

            let mut detected_api_type = if raw_provider == "anthropic" {
                "anthropic".to_string()
            } else if raw_provider == "gemini" {
                "gemini".to_string()
            } else if raw_provider == "openai" {
                "openai".to_string()
            } else if raw_provider == "ollama" {
                "ollama_openai_compatible".to_string()
            } else {
                "openai_compatible".to_string()
            };
            let mut detected_kind = if !raw_provider.is_empty() && raw_provider != "auto" {
                raw_provider.clone()
            } else {
                fallback_sleep.provider.clone()
            };

            let target_base = if !raw_base.is_empty() {
                raw_base.clone()
            } else if !raw_provider.is_empty() && raw_provider != "auto" {
                SleepSection::default_api_base_for(&raw_provider).to_string()
            } else {
                fallback_sleep.effective_api_base()
            };

            if raw_provider.is_empty() || raw_provider == "auto" {
                let probed = probe_endpoint(&target_base, eff.resolve_api_key().as_deref(), 2500).await;
                if probed.ok || probed.server_kind != "unknown" {
                    eff.provider = probed.sleep_provider.clone();
                    eff.api_base = probed.api_base.clone();
                    detected_api_type = probed.api_type.clone();
                    detected_kind = probed.server_kind.clone();
                    if raw_model.is_empty() {
                        if let Some(m) = probed
                            .models
                            .iter()
                            .find(|m| m.role == "chat")
                            .or_else(|| probed.models.first())
                        {
                            eff.model = m.id.clone();
                        }
                    } else {
                        eff.model = raw_model.clone();
                    }
                } else {
                    eff.provider = "openai_compatible".into();
                    eff.api_base = target_base;
                    if !raw_model.is_empty() {
                        eff.model = raw_model.clone();
                    }
                }
            } else {
                if SleepSection::is_valid_provider(&raw_provider) {
                    eff.provider = raw_provider.clone();
                }
                if !raw_base.is_empty() {
                    eff.api_base = raw_base.clone();
                }
                if !raw_model.is_empty() {
                    eff.model = raw_model.clone();
                }
                // Enrich server_kind/api_type quickly for loopback endpoints
                let check_base = eff.effective_api_base();
                if !check_base.is_empty() && is_loopback_url(&check_base) {
                    let probed = probe_endpoint(&check_base, eff.resolve_api_key().as_deref(), 1500).await;
                    if probed.ok {
                        detected_api_type = probed.api_type;
                        detected_kind = probed.server_kind;
                    }
                }
            }

            let res = test_sleep_model(&eff).await;
            ModelTestResult {
                ok: res.ok,
                role,
                provider: res.provider,
                api_type: detected_api_type,
                server_kind: detected_kind,
                model: res.model,
                endpoint: res.endpoint,
                latency_ms: res.latency_ms,
                sample: res.sample,
                error: res.error,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_server<F>(handler: F) -> (String, tokio::task::JoinHandle<()>)
    where
        F: Fn(&str, &str, &str) -> (u16, &'static str, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}", addr.port());
        let handler = std::sync::Arc::new(handler);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let h = handler.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let Ok(n) = sock.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let path = parts.next().unwrap_or("/");
                    let body = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
                    let (status, ctype, resp_body) = h(method, path, body);
                    let reason = if status == 200 { "OK" } else { "Not Found" };
                    let raw = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                        resp_body.len()
                    );
                    let _ = sock.write_all(raw.as_bytes()).await;
                });
            }
        });
        (url, handle)
    }

    #[test]
    fn normalizes_urls_and_rejects_bad_schemes() {
        let (orig, v1) = normalize_endpoint_url("http://127.0.0.1:11434/v1/chat/completions").unwrap();
        assert_eq!(orig, "http://127.0.0.1:11434");
        assert_eq!(v1, "http://127.0.0.1:11434/v1");

        let (orig2, v1_2) = normalize_endpoint_url("http://localhost:8080/api/tags").unwrap();
        assert_eq!(orig2, "http://localhost:8080");
        assert_eq!(v1_2, "http://localhost:8080/v1");

        assert!(normalize_endpoint_url("file:///etc/passwd").is_err());
        assert!(normalize_endpoint_url("").is_err());
    }

    #[test]
    fn classifies_model_roles() {
        assert_eq!(classify_model_role("qwen2.5:7b", None), "chat");
        assert_eq!(classify_model_role("nomic-embed-text:latest", None), "embed");
        assert_eq!(classify_model_role("BAAI/bge-small-en-v1.5", None), "embed");
        assert_eq!(classify_model_role("bge-reranker-v2-m3", None), "rerank");
        assert_eq!(classify_model_role("ms-marco-MiniLM-L-6-v2", None), "rerank");
        assert_eq!(classify_model_role("custom-model", Some("embeddings")), "embed");
    }

    #[tokio::test]
    async fn probes_and_tests_ollama_server() {
        let (url, handle) = spawn_mock_server(|method, path, _body| match (method, path) {
            ("GET", "/api/tags") => (
                200,
                "application/json",
                json!({
                    "models": [
                        { "name": "qwen2.5:7b", "size": 4500000000u64 },
                        { "name": "nomic-embed-text:latest", "size": 274000000u64 }
                    ]
                })
                .to_string(),
            ),
            ("GET", "/v1/models") => (
                200,
                "application/json",
                json!({
                    "data": [
                        { "id": "qwen2.5:7b", "owned_by": "library" }
                    ]
                })
                .to_string(),
            ),
            ("POST", "/v1/chat/completions") => (
                200,
                "application/json",
                json!({
                    "choices": [{ "message": { "content": "OK" } }]
                })
                .to_string(),
            ),
            ("POST", "/api/embed") => (
                200,
                "application/json",
                json!({
                    "embeddings": [[0.1, 0.2, 0.3, 0.4]]
                })
                .to_string(),
            ),
            _ => (404, "application/json", json!({"error": "not found"}).to_string()),
        })
        .await;

        let ep = probe_endpoint(&url, None, 2000).await;
        assert!(ep.ok);
        assert_eq!(ep.server_kind, "ollama");
        assert_eq!(ep.api_type, "ollama_openai_compatible");
        assert_eq!(ep.sleep_provider, "ollama");
        assert_eq!(ep.inference_provider, "ollama");
        assert!(ep.models.iter().any(|m| m.id == "qwen2.5:7b" && m.role == "chat"));
        assert!(ep.models.iter().any(|m| m.id == "nomic-embed-text:latest" && m.role == "embed"));

        let chat_res = test_model_connection(
            &ModelTestRequest {
                role: Some("chat".into()),
                provider: Some("ollama".into()),
                api_base: Some(format!("{url}/v1")),
                model: Some("qwen2.5:7b".into()),
                ..Default::default()
            },
            &SleepSection::default(),
            &InferenceSection::default(),
        )
        .await;
        assert!(chat_res.ok, "chat test failed: {:?}", chat_res.error);
        assert_eq!(chat_res.sample.as_deref(), Some("OK"));

        let emb_res = test_model_connection(
            &ModelTestRequest {
                role: Some("embed".into()),
                provider: Some("ollama".into()),
                api_base: Some(url.clone()),
                model: Some("nomic-embed-text:latest".into()),
                ..Default::default()
            },
            &SleepSection::default(),
            &InferenceSection::default(),
        )
        .await;
        assert!(emb_res.ok, "embed test failed: {:?}", emb_res.error);
        assert!(emb_res.sample.unwrap_or_default().contains("4d vector"));

        handle.abort();
    }

    #[tokio::test]
    async fn probes_llama_cpp_props_server() {
        let (url, handle) = spawn_mock_server(|method, path, _body| match (method, path) {
            ("GET", "/v1/models") => (200, "application/json", json!({ "data": [] }).to_string()),
            ("GET", "/props") => (
                200,
                "application/json",
                json!({
                    "default_generation_settings": { "n_ctx": 8192 },
                    "model_alias": "Qwen3-8B-Q4_K_M"
                })
                .to_string(),
            ),
            _ => (404, "application/json", "{}".to_string()),
        })
        .await;

        let ep = probe_endpoint(&url, None, 2000).await;
        assert!(ep.ok);
        assert_eq!(ep.server_kind, "llama.cpp");
        assert_eq!(ep.api_type, "openai_compatible");
        assert_eq!(ep.models.len(), 1);
        assert_eq!(ep.models[0].id, "Qwen3-8B-Q4_K_M");

        handle.abort();
    }

    #[tokio::test]
    async fn probes_and_tests_vllm_embed_and_rerank() {
        let (url, handle) = spawn_mock_server(|method, path, _body| match (method, path) {
            ("GET", "/v1/models") => (
                200,
                "application/json",
                json!({
                    "data": [
                        { "id": "Qwen/Qwen2.5-7B", "owned_by": "vllm" },
                        { "id": "BAAI/bge-m3", "owned_by": "vllm" },
                        { "id": "BAAI/bge-reranker-v2-m3", "owned_by": "vllm" }
                    ]
                })
                .to_string(),
            ),
            ("POST", "/v1/embeddings") => (
                200,
                "application/json",
                json!({
                    "data": [{ "embedding": [0.5, 0.5, 0.0] }]
                })
                .to_string(),
            ),
            ("POST", "/v1/rerank") => (
                200,
                "application/json",
                json!({
                    "results": [
                        { "index": 0, "relevance_score": 0.942 },
                        { "index": 1, "relevance_score": 0.013 }
                    ]
                })
                .to_string(),
            ),
            _ => (404, "application/json", "{}".to_string()),
        })
        .await;

        let ep = probe_endpoint(&url, None, 2000).await;
        assert!(ep.ok);
        assert_eq!(ep.server_kind, "vllm");
        assert!(ep.models.iter().any(|m| m.id == "BAAI/bge-reranker-v2-m3" && m.role == "rerank"));

        let emb = test_model_connection(
            &ModelTestRequest {
                role: Some("embed".into()),
                provider: Some("auto".into()),
                api_base: Some(format!("{url}/v1")),
                model: Some("BAAI/bge-m3".into()),
                ..Default::default()
            },
            &SleepSection::default(),
            &InferenceSection::default(),
        )
        .await;
        assert!(emb.ok);
        assert!(emb.sample.unwrap_or_default().contains("3d vector"));

        let rr = test_model_connection(
            &ModelTestRequest {
                role: Some("rerank".into()),
                provider: Some("auto".into()),
                api_base: Some(format!("{url}/v1")),
                model: Some("BAAI/bge-reranker-v2-m3".into()),
                ..Default::default()
            },
            &SleepSection::default(),
            &InferenceSection::default(),
        )
        .await;
        assert!(rr.ok);
        assert!(rr.sample.unwrap_or_default().contains("0.942"));

        handle.abort();
    }

    #[tokio::test]
    async fn fingerprints_switchgear_even_when_models_include_capabilities() {
        let (url, handle) = spawn_mock_server(|method, path, _body| match (method, path) {
            ("GET", "/v1/models") => (
                200,
                "application/json",
                json!({
                    "data": [
                        { "id": "Qwen4-35B-A3B-Unbound", "owned_by": "switchgear", "capabilities": ["chat"] },
                        { "id": "bge-m3-vllm", "owned_by": "switchgear", "capabilities": ["embed"] }
                    ]
                })
                .to_string(),
            ),
            _ => (404, "application/json", "{}".to_string()),
        })
        .await;

        let ep = probe_endpoint(&url, None, 2000).await;
        assert!(ep.ok);
        assert_eq!(ep.server_kind, "switchgear");
        assert_eq!(ep.sleep_provider, "switchgear");
        assert_eq!(ep.inference_provider, "switchgear");
        assert!(ep.models.iter().any(|m| m.id == "bge-m3-vllm" && m.role == "embed"));

        handle.abort();
    }
}
