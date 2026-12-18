#![recursion_limit = "256"]

use anyhow::Result;
use locira_core::brains::{load_or_init_registry, set_brain_active};
use locira_core::config::LociraConfig;
use locira_core::types::{
    AttentionStatus, EdgeRel, EvidenceRequest, ItemKind, LessonScope, Modality,
    OpenSimProblemRequest, Origin, Outcome, RecallDepth, RecallRequest, RecordLessonRequest,
    RecordSimAttemptRequest, RememberRequest, Sensitivity, StoreTarget, TelemetryEvent,
    VerifySimAttemptRequest,
};
use locira_core::{LeadResearcher, StorageBackend, TelemetrySink};
use locira_store_sqlite::{export_ctxpack, DualBrainStore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonEndpoint {
    pub url: String,
    pub mcp_url: String,
    pub proxy_token: Option<String>,
}

/// Probe `<locira_home>/ui-runtime.json` and check `/v1/health` (300ms timeout) to see if a daemon is running.
pub async fn try_discover_live_daemon(locira_home: &Path) -> Option<DaemonEndpoint> {
    let rt_path = locira_home.join("ui-runtime.json");
    let raw = std::fs::read_to_string(&rt_path).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let url = v
        .get("url")
        .and_then(|s| s.as_str())
        .map(|s| s.trim_end_matches('/').to_string())
        .or_else(|| {
            v.get("port")
                .and_then(|p| p.as_u64())
                .map(|p| format!("http://127.0.0.1:{p}"))
        })?;
    let mcp_url = v
        .get("mcp_url")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{url}/mcp"));
    let proxy_token = v
        .get("proxy_token")
        .and_then(|s| s.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(300))
        .build()
        .ok()?;
    let resp = client.get(format!("{url}/v1/health")).send().await.ok()?;
    if resp.status().is_success() {
        Some(DaemonEndpoint {
            url,
            mcp_url,
            proxy_token,
        })
    } else {
        None
    }
}

pub async fn forward_mcp_jsonrpc_line(
    client: &reqwest::Client,
    mcp_url: &str,
    proxy_token: Option<&str>,
    line: &str,
) -> Result<Option<String>> {
    let mut req = client
        .post(mcp_url)
        .header("content-type", "application/json")
        .body(line.to_string());
    if let Some(tok) = proxy_token {
        req = req.header("x-locira-proxy-token", tok);
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("daemon MCP HTTP status {}", resp.status());
    }
    let text = resp.text().await?;
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() || trimmed == "null" {
        Ok(None)
    } else {
        Ok(Some(trimmed))
    }
}

/// Daemon-first MCP stdio proxy: forwards JSON-RPC requests over HTTP to the running Locira daemon.
pub async fn run_stdio_proxy(mcp_url: &str, proxy_token: Option<&str>) -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()?;
    let stdin = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    let mut lines = stdin.lines();
    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(Some(reply)) =
            forward_mcp_jsonrpc_line(&client, mcp_url, proxy_token, trimmed).await
        {
            stdout.write_all(reply.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct JsonRpcReq {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct JsonRpcResp {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

pub fn mcp_tool_definitions() -> Value {
    json!({
        "tools": [
            {
                "name": "locira_recall",
                "description": "Recall memories, graduated playbooks, warnings, media, and cross-project context using Lead Researcher + 7 parallel Specialist Interns.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "image_path": { "type": "string" },
                        "intent": { "type": "string" },
                        "depth": { "type": "string", "enum": ["fast", "deep"] },
                        "token_budget": { "type": "integer" },
                        "session_id": { "type": "string" },
                        "delta": { "type": "boolean" },
                        "include_cross_project": { "type": "boolean" },
                        "as_of": { "type": "string", "description": "Optional YYYY-MM-DD, RFC3339, or Unix timestamp for bi-temporal time-travel recall." },
                        "small_model_safe": { "type": "boolean", "description": "Compact positive-only mode for <2B edge models (strips anti-patterns, redacts verbose warning bodies, caps episode clutter)." },
                        "brain": { "type": "string", "description": "Optional brain ID (e.g. 'core' or isolated brain slug) to target." }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "locira_remember",
                "description": "Store a typed memory (fact, episode, decision, preference, rule, comet, project_ref, warning) in project or permanent memory.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string" },
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "permanent": { "type": "boolean" },
                        "topic_path": { "type": "string" },
                        "file_anchors": { "type": "array", "items": { "type": "string" } },
                        "pinned": { "type": "boolean" },
                        "ephemeral": { "type": "boolean" },
                        "event_time": { "type": "integer" },
                        "expires_at": { "type": "integer" },
                        "sensitivity": { "type": "string", "enum": ["normal", "private", "secret"] },
                        "origin": { "type": "string", "enum": ["user_explicit", "agent_inferred", "self_researched"] },
                        "sources": { "type": "array", "items": { "type": ["string", "object"] } },
                        "curiosity_seed": { "type": "boolean" },
                        "curiosity_depth": { "type": "integer" },
                        "novelty_score": { "type": "number" },
                        "relevance_score": { "type": "number" },
                        "cross_topic_bridge": { "type": "boolean" },
                        "brain": { "type": "string", "description": "Optional brain ID (e.g. 'core' or isolated brain slug) to store this memory into." }
                    },
                    "required": ["kind", "title", "content"]
                }
            },
            {
                "name": "locira_record_lesson",
                "description": "Record a new procedural lesson or how-to playbook. Starts as candidate (1/3) and only graduates to Permanent Memory after repeated successes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "trigger_pattern": { "type": "string" },
                        "procedure_text": { "type": "string" },
                        "anti_pattern": { "type": "string" },
                        "verification_check": { "type": "string" },
                        "scope": { "type": "string", "enum": ["project", "universal"] },
                        "topic_path": { "type": "string" },
                        "session_id": { "type": "string" }
                    },
                    "required": ["title", "trigger_pattern", "procedure_text", "scope", "session_id"]
                }
            },
            {
                "name": "locira_report_outcome",
                "description": "Report success, failure, or partial outcome for a recalled lesson. Advances Mastery Gate toward Permanent graduation or quarantines on failures.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "item_id": { "type": "integer" },
                        "outcome": { "type": "string", "enum": ["success", "failure", "partial"] },
                        "session_id": { "type": "string" },
                        "store": { "type": "string", "enum": ["project", "permanent"] },
                        "note": { "type": "string" },
                        "verify_output": { "type": "string" }
                    },
                    "required": ["item_id", "outcome", "session_id"]
                }
            },
            {
                "name": "locira_supersede",
                "description": "Mark an outdated memory superseded_by a newer memory while preserving bi-temporal history.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "old_item_id": { "type": "integer" },
                        "new_title": { "type": "string" },
                        "new_content": { "type": "string" },
                        "store": { "type": "string", "enum": ["project", "permanent"] }
                    },
                    "required": ["old_item_id", "new_title", "new_content"]
                }
            },
            {
                "name": "locira_link",
                "description": "Create an associative edge between two memory items.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "src_id": { "type": "integer" },
                        "dst_id": { "type": "integer" },
                        "rel": { "type": "string" },
                        "weight": { "type": "number" },
                        "store": { "type": "string", "enum": ["project", "permanent"] }
                    },
                    "required": ["src_id", "dst_id", "rel"]
                }
            },
            {
                "name": "locira_quarantine",
                "description": "Quarantine or restore a misleading memory item.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "item_id": { "type": "integer" },
                        "quarantined": { "type": "boolean" },
                        "reason": { "type": "string" },
                        "store": { "type": "string", "enum": ["project", "permanent"] }
                    },
                    "required": ["item_id", "quarantined"]
                }
            },
            {
                "name": "locira_register_project",
                "description": "Register or update a project summary in the Permanent Brain cross-project registry.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "root_path": { "type": "string" },
                        "summary": { "type": "string" },
                        "tags": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["name", "root_path"]
                }
            },
            {
                "name": "locira_explain",
                "description": "Explain recall routing, per-Intern traces, convergence, and score breakdown for a query.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "intent": { "type": "string" }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "locira_pack_export",
                "description": "Export curated memories and graduated playbooks into a portable .ctxpack bundle.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "out_path": { "type": "string" },
                        "topic_path": { "type": "string" },
                        "graduated_only": { "type": "boolean" }
                    },
                    "required": ["out_path"]
                }
            },
            {
                "name": "locira_pokes_list",
                "description": "List due or open Attention Layer pokes (deadlines, reminders, stalled projects, unresolved SIM problems, probationary 2/3 lessons).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "scan": { "type": "boolean" },
                        "status": { "type": "string", "enum": ["open", "snoozed", "done", "all"] },
                        "limit": { "type": "integer" }
                    }
                }
            },
            {
                "name": "locira_poke_resolve",
                "description": "Mark an attention poke done, snooze it for N hours, or reopen it.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "status": { "type": "string", "enum": ["done", "snoozed", "open"] },
                        "snooze_hours": { "type": "number" },
                        "note": { "type": "string" }
                    },
                    "required": ["id", "status"]
                }
            },
            {
                "name": "locira_sim_open",
                "description": "Open or reuse a Self-Improvement Memory (SIM) root-cause problem entry.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "root_cause": { "type": "string" },
                        "opened_session": { "type": "string" },
                        "failure_class": { "type": "string", "enum": ["unknown", "retrieval_miss", "context_dilution", "stale_contradiction", "interface_contract", "completion_gate", "policy_ceiling"] },
                        "capability_tier": { "type": "string", "enum": ["tier_small", "tier_mid", "tier_frontier"] },
                        "store": { "type": "string", "enum": ["project", "permanent"] }
                    },
                    "required": ["root_cause"]
                }
            },
            {
                "name": "locira_sim_attempt",
                "description": "Log a candidate edit/playbook attempt with rationale, model provenance, and pre-verification predictions under a SIM problem.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "problem_id": { "type": "integer" },
                        "what": { "type": "string" },
                        "rationale": { "type": "string" },
                        "predicted": { "type": "array", "items": { "type": "string" } },
                        "files": { "type": "array", "items": { "type": "string" } },
                        "model_id": { "type": "string" },
                        "provider": { "type": "string" },
                        "domain": { "type": "string" },
                        "session_id": { "type": "string" },
                        "lesson_id": { "type": "integer" },
                        "store": { "type": "string", "enum": ["project", "permanent"] }
                    },
                    "required": ["problem_id", "what", "rationale"]
                }
            },
            {
                "name": "locira_sim_verify",
                "description": "Record observed verification results (fixed/missed tasks, pass counts) for a SIM attempt. Missed predictions stay tracked and surface as attention pokes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "attempt_id": { "type": "integer" },
                        "fixed": { "type": "array", "items": { "type": "string" } },
                        "missed": { "type": "array", "items": { "type": "string" } },
                        "passed": { "type": "integer" },
                        "total": { "type": "integer" },
                        "accepted": { "type": "boolean" },
                        "store": { "type": "string", "enum": ["project", "permanent"] }
                    },
                    "required": ["attempt_id", "passed", "total", "accepted"]
                }
            },
            {
                "name": "locira_sim_list",
                "description": "List Self-Improvement Memory (SIM) problems, attempt histories, unresolved predictions, and model provenance.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "status": { "type": "string", "enum": ["open", "resolved", "all"] },
                        "limit": { "type": "integer" }
                    }
                }
            },
            {
                "name": "locira_rsi_status",
                "description": "Inspect active model-tiered harness profiles and recent Bounded Continual RSI runs.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "limit": { "type": "integer" }
                    }
                }
            },
            {
                "name": "locira_curiosity_seed",
                "description": "Queue a question or topic for Locira's proactive curiosity research loop.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "question": { "type": "string" },
                        "topic_path": { "type": "string" },
                        "depth": { "type": "integer" },
                        "parent_item_id": { "type": "integer" },
                        "permanent": { "type": "boolean" }
                    },
                    "required": ["question"]
                }
            },
            {
                "name": "locira_discoveries_list",
                "description": "List recent self-researched discoveries gathered proactively by Locira.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "limit": { "type": "integer" },
                        "unshared_only": { "type": "boolean" },
                        "topic_path": { "type": "string" },
                        "include_resolved": { "type": "boolean" }
                    }
                }
            },
            {
                "name": "locira_discovery_verify",
                "description": "Record an empirical verification or refutation for a self-researched discovery, removing it from pending review.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "item_id": { "type": "integer" },
                        "outcome": { "type": "string", "enum": ["verified", "debunked"] },
                        "note": { "type": "string" }
                    },
                    "required": ["item_id", "outcome"]
                }
            },
            {
                "name": "locira_self_profile",
                "description": "Inspect Locira's emergent self-model: starting temperament, earned likes, dislikes, curiosities, and superseded mind-changes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "locira_forget",
                "description": "Forget a memory item by ID or UID (soft-delete to Trash by default, or hard=true to permanently purge from all tables & caches).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "Numeric item ID or UID" },
                        "hard": { "type": "boolean" },
                        "permanent": { "type": "boolean" },
                        "brain": { "type": "string", "description": "Optional brain ID to target." }
                    },
                    "required": ["id"]
                }
            },
            {
                "name": "locira_brains",
                "description": "List brains or enable/disable/toggle an active brain in the registry.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["list", "enable", "disable", "toggle"] },
                        "name": { "type": "string", "description": "Brain ID (e.g. 'core' or isolated slug)" }
                    },
                    "required": ["action"]
                }
            }
        ]
    })
}

pub fn mcp_tool_definitions_for_config(cfg: &LociraConfig) -> Value {
    let mut def = mcp_tool_definitions();
    if cfg.mcp.tool_listing.eq_ignore_ascii_case("all") {
        return def;
    }
    let att_on = cfg.attention.enabled;
    let cur_on = cfg.curiosity.enabled;
    let rsi_on = cfg.rsi.enabled;
    if let Some(arr) = def.get_mut("tools").and_then(|t| t.as_array_mut()) {
        arr.retain(|tool| {
            let name = tool.get("name").and_then(|n| n.as_str()).unwrap_or("");
            if !att_on && matches!(name, "locira_pokes_list" | "locira_poke_resolve") {
                return false;
            }
            if !cur_on
                && matches!(
                    name,
                    "locira_curiosity_seed"
                        | "locira_discoveries_list"
                        | "locira_discovery_verify"
                        | "locira_self_profile"
                )
            {
                return false;
            }
            if !rsi_on && name == "locira_rsi_status" {
                return false;
            }
            true
        });
    }
    def
}

fn resolve_target_brain(
    base_store: &Arc<DualBrainStore>,
    base_researcher: &Arc<LeadResearcher>,
    brain_arg: Option<&str>,
) -> Result<(Arc<DualBrainStore>, Arc<LeadResearcher>)> {
    let Some(raw) = brain_arg.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok((base_store.clone(), base_researcher.clone()));
    };
    if raw == "core" {
        return Ok((base_store.clone(), base_researcher.clone()));
    }
    let reg = load_or_init_registry(&base_store.locira_home)?;
    let entry = reg
        .brains
        .into_iter()
        .find(|b| b.id == raw || b.name.eq_ignore_ascii_case(raw))
        .ok_or_else(|| anyhow::anyhow!("Unknown brain '{raw}'"))?;
    let brain_path = std::path::PathBuf::from(&entry.path);
    if locira_core::brains::normalize_path(&brain_path)
        == locira_core::brains::normalize_path(&base_store.locira_home)
    {
        return Ok((base_store.clone(), base_researcher.clone()));
    }
    let alt_store = Arc::new(DualBrainStore::open(&brain_path, None)?);
    let alt_cfg = alt_store.config.read().clone();
    let alt_researcher = Arc::new(
        LeadResearcher::new(alt_store.clone(), base_researcher.infer.clone(), alt_cfg)
            .with_telemetry(base_researcher.telemetry.clone()),
    );
    Ok((alt_store, alt_researcher))
}

pub async fn handle_mcp_request(
    req: JsonRpcReq,
    store: Arc<DualBrainStore>,
    researcher: Arc<LeadResearcher>,
    telemetry: Arc<dyn TelemetrySink>,
) -> Option<JsonRpcResp> {
    let id = req.id.clone().unwrap_or(Value::Null);
    if req.id.is_none() || req.method == "notifications/initialized" {
        return None;
    }

    let result = match req.method.as_str() {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {}, "resources": {} },
            "serverInfo": { "name": "locira", "version": env!("CARGO_PKG_VERSION") }
        })),
        "tools/list" => {
            let cfg = store.config.read().clone();
            Ok(mcp_tool_definitions_for_config(&cfg))
        }
        "resources/list" => Ok(json!({
            "resources": [
                {
                    "uri": "locira://attention/pending",
                    "name": "Locira Pending Attention Pokes",
                    "description": "Currently due deadlines, stalled projects, unresolved SIM predictions, and 2/3 probationary lessons.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "locira://sim/problems",
                    "name": "Locira Open SIM Problems",
                    "description": "Self-Improvement Memory root causes, attempt histories, model provenance, and unresolved predictions.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "locira://curiosity/discoveries",
                    "name": "Locira Self-Researched Discoveries",
                    "description": "Recent proactive research discoveries with scores, citations, and provisional trust.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "locira://self/profile",
                    "name": "Locira Emergent Self Profile",
                    "description": "Locira's starting temperament, earned likes, dislikes, curiosities, and mind-changes.",
                    "mimeType": "application/json"
                }
            ]
        })),
        "resources/read" => {
            let uri = req.params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            match uri {
                "locira://attention/pending" => {
                    let _ = store.scan_attention_pokes();
                    store
                        .pending_attention_pokes(12, true, false)
                        .and_then(|pokes| {
                            Ok(json!({
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "application/json",
                                    "text": serde_json::to_string_pretty(&pokes)?
                                }]
                            }))
                        })
                }
                "locira://sim/problems" => {
                    store
                        .list_sim_problems(None, None, Some("open"), 20)
                        .and_then(|probs| {
                            Ok(json!({
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "application/json",
                                    "text": serde_json::to_string_pretty(&probs)?
                                }]
                            }))
                        })
                }
                "locira://curiosity/discoveries" => {
                    store
                        .list_discoveries(25, false, None)
                        .and_then(|discs| {
                            Ok(json!({
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "application/json",
                                    "text": serde_json::to_string_pretty(&discs)?
                                }]
                            }))
                        })
                }
                "locira://self/profile" => {
                    store
                        .get_self_profile()
                        .and_then(|prof| {
                            Ok(json!({
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "application/json",
                                    "text": serde_json::to_string_pretty(&prof)?
                                }]
                            }))
                        })
                }
                _ => Err(anyhow::anyhow!("Unknown MCP resource URI: {uri}")),
            }
        }
        "tools/call" => {
            let name = req.params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            call_tool(name, args, store, researcher, telemetry).await
        }
        other => Err(anyhow::anyhow!("Unknown MCP method: {other}")),
    };

    match result {
        Ok(res) => Some(JsonRpcResp {
            jsonrpc: "2.0",
            id,
            result: Some(res),
            error: None,
        }),
        Err(err) => Some(JsonRpcResp {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(json!({ "code": -32000, "message": err.to_string() })),
        }),
    }
}

async fn call_tool(
    name: &str,
    args: Value,
    store: Arc<DualBrainStore>,
    researcher: Arc<LeadResearcher>,
    telemetry: Arc<dyn TelemetrySink>,
) -> Result<Value> {
    let out = match name {
        "locira_recall" | "locira_explain" => {
            let (t_store, t_researcher) = resolve_target_brain(
                &store,
                &researcher,
                args.get("brain").and_then(|v| v.as_str()),
            )?;
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let depth = if args.get("depth").and_then(|v| v.as_str()) == Some("deep") {
                RecallDepth::Deep
            } else {
                RecallDepth::Fast
            };
            let req = RecallRequest {
                query: query.clone(),
                image_path: args
                    .get("image_path")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                intent_override: args
                    .get("intent")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                depth,
                token_budget: args
                    .get("token_budget")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1500) as usize,
                session_id: args
                    .get("session_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                delta: args.get("delta").and_then(|v| v.as_bool()).unwrap_or(false),
                include_cross_project: args
                    .get("include_cross_project")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                include_private: false,
                include_history: false,
                source_label: Some("mcp".into()),
                as_of: args
                    .get("as_of")
                    .and_then(|v| v.as_str())
                    .and_then(|s| locira_core::belief::parse_as_of_timestamp(s).ok()),
                small_model_safe: args
                    .get("small_model_safe")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            let mut brief = t_researcher.recall(&req).await?;
            brief.attention_pokes = t_store.pending_attention_pokes(3, true, false).unwrap_or_default();
            brief.sim_context = t_store
                .list_sim_problems(None, Some(&query), None, 4)
                .unwrap_or_default();
            serde_json::to_value(brief)?
        }
        "locira_remember" => {
            let (t_store, t_researcher) = resolve_target_brain(
                &store,
                &researcher,
                args.get("brain").and_then(|v| v.as_str()),
            )?;
            let kind_s = args.get("kind").and_then(|v| v.as_str()).unwrap_or("fact");
            let kind = ItemKind::from_str(kind_s).unwrap_or(ItemKind::Fact);
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Memory")
                .to_string();
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let vt = t_researcher
                .infer
                .embed_text_batch(&[format!("{title} {content}").as_str()])
                .await
                .ok()
                .and_then(|mut v| v.pop());
            let anchors = args
                .get("file_anchors")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let sens = args
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .and_then(Sensitivity::from_str)
                .unwrap_or(Sensitivity::Normal);
            let origin = args
                .get("origin")
                .and_then(|v| v.as_str())
                .and_then(Origin::from_str)
                .unwrap_or(Origin::UserExplicit);
            let mut meta_obj = serde_json::Map::new();
            if let Some(srcs) = args.get("sources").and_then(|v| v.as_array()) {
                meta_obj.insert("sources".into(), Value::Array(srcs.clone()));
            }
            if let Some(seed) = args.get("curiosity_seed").and_then(|v| v.as_bool()) {
                meta_obj.insert("curiosity_seed".into(), json!(seed));
            }
            if let Some(depth) = args.get("curiosity_depth").and_then(|v| v.as_u64()) {
                meta_obj.insert("curiosity_depth".into(), json!(depth));
            }
            if let Some(nov) = args.get("novelty_score").and_then(|v| v.as_f64()) {
                meta_obj.insert("novelty_score".into(), json!(nov));
            }
            if let Some(rel) = args.get("relevance_score").and_then(|v| v.as_f64()) {
                meta_obj.insert("relevance_score".into(), json!(rel));
            }
            if let Some(bridge) = args.get("cross_topic_bridge").and_then(|v| v.as_bool()) {
                meta_obj.insert("cross_topic_bridge".into(), json!(bridge));
            }
            let meta_json = if meta_obj.is_empty() {
                None
            } else {
                Some(Value::Object(meta_obj).to_string())
            };
            let (target, id, uid, region) = t_store.remember(
                &RememberRequest {
                    kind,
                    modality: Modality::Text,
                    origin,
                    title: title.clone(),
                    content,
                    permanent: args
                        .get("permanent")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    topic_path: args
                        .get("topic_path")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: args.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false),
                    ephemeral: args
                        .get("ephemeral")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    event_time: args.get("event_time").and_then(|v| v.as_i64()),
                    expires_at: args.get("expires_at").and_then(|v| v.as_i64()),
                    sensitivity: sens,
                    file_anchors: anchors,
                    region_override: None,
                    metadata_json: meta_json,
                },
                vt.as_ref(),
                None,
            )?;
            let primary_home = locira_core::brains::user_home_dir().join(".locira");
            let (brain_id, brain_name) =
                locira_core::brains::resolve_brain_identity(&primary_home, &t_store.locira_home);
            let proj_uid = if target == StoreTarget::Project {
                t_store.project_uid.clone()
            } else {
                None
            };
            let proj_name = if target == StoreTarget::Project {
                t_store.project_display_name()
            } else {
                None
            };
            telemetry
                .emit(TelemetryEvent::MemoryCreated {
                    item_id: id,
                    brain_region: region,
                    title: title.clone(),
                    brain_id: Some(brain_id),
                    brain_name: Some(brain_name),
                    item_uid: Some(uid.clone()),
                    store_target: Some(target.as_str().to_string()),
                    project_uid: proj_uid,
                    project_name: proj_name,
                })
                .await;
            if origin == Origin::SelfResearched {
                let nov = args.get("novelty_score").and_then(|v| v.as_f64()).unwrap_or(0.68);
                let rel = args.get("relevance_score").and_then(|v| v.as_f64()).unwrap_or(0.68);
                let br = args.get("cross_topic_bridge").and_then(|v| v.as_bool()).unwrap_or(false);
                let dscore = locira_core::attention::score_discovery(nov, rel, br);
                let shared = store
                    .config
                    .read()
                    .curiosity
                    .share_threshold()
                    .is_some_and(|t| dscore >= t);
                telemetry
                    .emit(TelemetryEvent::DiscoveryReady {
                        item_id: id,
                        title,
                        discovery_score: dscore,
                        shared,
                    })
                    .await;
            }
            if kind == ItemKind::Comet || args.get("event_time").is_some() || args.get("ephemeral").and_then(|v| v.as_bool()).unwrap_or(false) {
                let _ = store.scan_attention_pokes();
            }
            let due_pokes = store.pending_attention_pokes(3, true, false).unwrap_or_default();
            json!({ "id": id, "uid": uid, "brain_region": region.as_str(), "store": target, "origin": origin.as_str(), "attention_pokes": due_pokes })
        }
        "locira_record_lesson" => {
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Lesson")
                .to_string();
            let trigger = args
                .get("trigger_pattern")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let proc_text = args
                .get("procedure_text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let scope = if args.get("scope").and_then(|v| v.as_str()) == Some("universal") {
                LessonScope::Universal
            } else {
                LessonScope::Project
            };
            let vt = researcher
                .infer
                .embed_text_batch(&[format!("{title} {trigger} {proc_text}").as_str()])
                .await
                .ok()
                .and_then(|mut v| v.pop());
            let (_, id, uid, stage) = store.record_lesson(
                &RecordLessonRequest {
                    title,
                    trigger_pattern: trigger,
                    procedure_text: proc_text,
                    anti_pattern: args
                        .get("anti_pattern")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    verification_check: args
                        .get("verification_check")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    scope,
                    topic_path: args
                        .get("topic_path")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    session_id: args
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("mcp_session")
                        .to_string(),
                    initial_outcome: Outcome::Success,
                },
                vt.as_ref(),
            )?;
            let req_n = store.config.read().mastery.min_successes;
            telemetry
                .emit(TelemetryEvent::LessonProgress {
                    item_id: id,
                    stage,
                    success_count: 1,
                    required: req_n,
                })
                .await;
            json!({ "item_id": id, "uid": uid, "stage": stage.as_str(), "success_count": 1, "required": req_n })
        }
        "locira_report_outcome" => {
            let item_id = args.get("item_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let out_s = args
                .get("outcome")
                .and_then(|v| v.as_str())
                .unwrap_or("success");
            let outcome = Outcome::from_str(out_s).unwrap_or(Outcome::Success);
            let store_target = if args.get("store").and_then(|v| v.as_str()) == Some("permanent")
                || store.project_db.is_none()
            {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let tr = store
                .record_evidence(EvidenceRequest {
                    item_id,
                    store: store_target,
                    session_id: args
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("mcp_session")
                        .to_string(),
                    outcome,
                    note: args
                        .get("note")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    verify_output: args
                        .get("verify_output")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                })
                .await?;
            if tr.graduated_to_permanent {
                telemetry
                    .emit(TelemetryEvent::ConsolidationMigrate {
                        item_id: tr.item_id,
                        from_region: locira_core::types::BrainRegion::Hippocampus,
                        to_region: tr.brain_region,
                        stage: tr.new_stage,
                    })
                    .await;
            } else if tr.quarantined {
                telemetry
                    .emit(TelemetryEvent::MemoryQuarantined {
                        item_id: tr.item_id,
                        reason: "Repeated failures dropped trust below threshold".into(),
                    })
                    .await;
            }
            serde_json::to_value(tr)?
        }
        "locira_supersede" => {
            let old_id = args.get("old_item_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let new_title = args
                .get("new_title")
                .and_then(|v| v.as_str())
                .unwrap_or("Updated");
            let new_content = args
                .get("new_content")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target = if args.get("store").and_then(|v| v.as_str()) == Some("permanent")
                || store.project_db.is_none()
            {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let vt = researcher
                .infer
                .embed_text_batch(&[format!("{new_title} {new_content}").as_str()])
                .await
                .ok()
                .and_then(|mut v| v.pop());
            let new_id = store.supersede(target, old_id, new_title, new_content, vt.as_ref())?;
            json!({ "old_id": old_id, "new_id": new_id })
        }
        "locira_link" => {
            let src = args.get("src_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let dst = args.get("dst_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let rel_s = args
                .get("rel")
                .and_then(|v| v.as_str())
                .unwrap_or("relates_to");
            let rel = EdgeRel::from_str(rel_s).unwrap_or(EdgeRel::RelatesTo);
            let w = args.get("weight").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let target = if args.get("store").and_then(|v| v.as_str()) == Some("permanent")
                || store.project_db.is_none()
            {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let edge_id = store.link_items(target, src, dst, rel, w, "curated")?;
            json!({ "edge_id": edge_id })
        }
        "locira_quarantine" => {
            let id = args.get("item_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let q = args
                .get("quarantined")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let target = if args.get("store").and_then(|v| v.as_str()) == Some("permanent")
                || store.project_db.is_none()
            {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let region = store.set_quarantine(target, id, q)?;
            json!({ "item_id": id, "quarantined": q, "brain_region": region.as_str() })
        }
        "locira_register_project" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("project")
                .to_string();
            let root_path = args
                .get("root_path")
                .and_then(|v| v.as_str())
                .unwrap_or(".")
                .to_string();
            let summary = args
                .get("summary")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let tags = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let uid = uuid::Uuid::now_v7().to_string();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            store.register_project(&locira_core::types::ProjectEntry {
                uid: uid.clone(),
                name,
                root_path,
                summary,
                tags,
                created_at: now,
                last_active: now,
            })?;
            json!({ "project_uid": uid })
        }
        "locira_pack_export" => {
            let out_path = args
                .get("out_path")
                .and_then(|v| v.as_str())
                .unwrap_or("locira-export.ctxpack");
            let topic = args.get("topic_path").and_then(|v| v.as_str());
            let grad_only = args
                .get("graduated_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let rep = export_ctxpack(&store, Path::new(out_path), topic, grad_only)?;
            serde_json::to_value(rep)?
        }
        "locira_pokes_list" => {
            if args.get("scan").and_then(|v| v.as_bool()).unwrap_or(true) {
                let _ = store.scan_attention_pokes();
            }
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            let status = args.get("status").and_then(|v| v.as_str());
            let items = if matches!(status, None | Some("open")) {
                store.pending_attention_pokes(limit, true, false)?
            } else {
                store.list_attention_pokes(status, limit)?
            };
            serde_json::to_value(items)?
        }
        "locira_poke_resolve" => {
            let id = args
                .get("id")
                .or_else(|| args.get("poke_id"))
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_f64().map(|f| f as i64))
                        .or_else(|| v.as_str().and_then(|s| s.trim().trim_start_matches('#').parse::<i64>().ok()))
                })
                .unwrap_or(0);
            let st_s = args.get("status").and_then(|v| v.as_str()).unwrap_or("done");
            let snooze_h = args.get("snooze_hours").and_then(|v| v.as_f64());
            let note = args.get("note").and_then(|v| v.as_str());
            let updated = store.resolve_attention_poke(id, AttentionStatus::from_str(st_s), snooze_h, note)?;
            serde_json::to_value(updated)?
        }
        "locira_sim_open" => {
            let target = if args.get("store").and_then(|v| v.as_str()) == Some("permanent")
                || store.project_db.is_none()
            {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let rec = store.open_sim_problem(
                target,
                OpenSimProblemRequest {
                    root_cause: args.get("root_cause").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    opened_session: args.get("opened_session").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    opened_project: None,
                    failure_class: args
                        .get("failure_class")
                        .and_then(|v| v.as_str())
                        .map(locira_core::types::FailureClass::from_str),
                    capability_tier: args
                        .get("capability_tier")
                        .and_then(|v| v.as_str())
                        .map(locira_core::types::CapabilityTier::from_str),
                },
            )?;
            serde_json::to_value(rec)?
        }
        "locira_sim_attempt" => {
            let target = if args.get("store").and_then(|v| v.as_str()) == Some("permanent")
                || store.project_db.is_none()
            {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let str_vec = |k: &str| -> Vec<String> {
                args.get(k)
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default()
            };
            let att = store.record_sim_attempt(
                target,
                RecordSimAttemptRequest {
                    problem_id: args.get("problem_id").and_then(|v| v.as_i64()).unwrap_or(0),
                    lesson_id: args.get("lesson_id").and_then(|v| v.as_i64()),
                    session_id: args.get("session_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    model_id: args.get("model_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    provider: args.get("provider").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    domain: args.get("domain").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    what: args.get("what").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    rationale: args.get("rationale").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    files: str_vec("files"),
                    predicted: str_vec("predicted"),
                },
            )?;
            serde_json::to_value(att)?
        }
        "locira_sim_verify" => {
            let target = if args.get("store").and_then(|v| v.as_str()) == Some("permanent")
                || store.project_db.is_none()
            {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let str_vec = |k: &str| -> Vec<String> {
                args.get(k)
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default()
            };
            let (att, st) = store.verify_sim_attempt(
                target,
                VerifySimAttemptRequest {
                    attempt_id: args.get("attempt_id").and_then(|v| v.as_i64()).unwrap_or(0),
                    fixed: str_vec("fixed"),
                    missed: str_vec("missed"),
                    passed: args.get("passed").and_then(|v| v.as_i64()).unwrap_or(0),
                    total: args.get("total").and_then(|v| v.as_i64()).unwrap_or(0),
                    accepted: args.get("accepted").and_then(|v| v.as_bool()).unwrap_or(false),
                },
            )?;
            json!({ "attempt": att, "problem_status": st.as_str() })
        }
        "locira_sim_list" => {
            let query = args.get("query").and_then(|v| v.as_str());
            let status = args.get("status").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            let list = store.list_sim_problems(None, query, status, limit)?;
            serde_json::to_value(list)?
        }
        "locira_rsi_status" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let profiles = store.list_harness_profiles()?;
            let runs = store.list_rsi_runs(limit)?;
            json!({ "profiles": profiles, "runs": runs })
        }
        "locira_curiosity_seed" => {
            let question = args.get("question").and_then(|v| v.as_str()).unwrap_or("");
            let topic_path = args.get("topic_path").and_then(|v| v.as_str());
            let depth = args.get("depth").and_then(|v| v.as_u64()).unwrap_or(0) as u8;
            let parent_id = args.get("parent_item_id").and_then(|v| v.as_i64());
            let permanent = args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false);
            let (target, id, uid) =
                store.add_curiosity_seed(question, topic_path, depth, parent_id, permanent)?;
            if store.config.read().curiosity.enabled {
                let _ = store.scan_curiosity_gaps();
            }
            json!({ "id": id, "uid": uid, "store": target.as_str() })
        }
        "locira_discoveries_list" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            let unshared = args
                .get("unshared_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let include_resolved = args
                .get("include_resolved")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let topic = args.get("topic_path").and_then(|v| v.as_str());
            let items = store.list_discoveries_filtered(limit, unshared, topic, include_resolved)?;
            serde_json::to_value(items)?
        }
        "locira_discovery_verify" => {
            let item_id = args
                .get("item_id")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| anyhow::anyhow!("Missing required integer field: item_id"))?;
            let outcome = args
                .get("outcome")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("Missing required string field: outcome"))?;
            let note = args.get("note").and_then(|v| v.as_str());
            store
                .record_discovery_feedback(item_id, outcome, note, "mcp_agent")
                .await?
        }
        "locira_self_profile" => {
            let prof = store.get_self_profile()?;
            serde_json::to_value(prof)?
        }
        "locira_forget" => {
            let (t_store, _) = resolve_target_brain(
                &store,
                &researcher,
                args.get("brain").and_then(|v| v.as_str()),
            )?;
            let id_str = args
                .get("id")
                .and_then(|v| {
                    v.as_str()
                        .map(|s| s.to_string())
                        .or_else(|| v.as_i64().map(|n| n.to_string()))
                })
                .ok_or_else(|| anyhow::anyhow!("Missing required field: id"))?;
            let hard = args.get("hard").and_then(|v| v.as_bool()).unwrap_or(false);
            let perm = args.get("permanent").and_then(|v| v.as_bool());
            let target_order = match perm {
                Some(true) => vec![StoreTarget::Permanent],
                Some(false) => vec![StoreTarget::Project],
                None if t_store.project_db.is_some() => {
                    vec![StoreTarget::Project, StoreTarget::Permanent]
                }
                None => vec![StoreTarget::Permanent],
            };
            let mut report = None;
            for t in target_order {
                if let Some(r) = t_store.forget_item(t, &id_str, hard)? {
                    report = Some(r);
                    break;
                }
            }
            match report {
                Some(r) => serde_json::to_value(r)?,
                None => anyhow::bail!("Memory item '{id_str}' not found"),
            }
        }
        "locira_brains" => {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("list")
                .trim()
                .to_ascii_lowercase();
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match action.as_str() {
                "list" => {
                    let reg = load_or_init_registry(&store.locira_home)?;
                    let active = reg.normalized_active_brains();
                    json!({
                        "brains": reg.brains,
                        "active_brains": active,
                    })
                }
                "enable" | "disable" | "toggle" => {
                    let bid = name
                        .ok_or_else(|| anyhow::anyhow!("Missing required string field: name"))?;
                    let want_active = if action == "enable" {
                        true
                    } else if action == "disable" {
                        false
                    } else {
                        let reg = load_or_init_registry(&store.locira_home)?;
                        !reg.normalized_active_brains().iter().any(|x| x == bid)
                    };
                    let active_brains = set_brain_active(&store.locira_home, bid, want_active)?;
                    json!({ "ok": true, "brain": bid, "active": want_active, "active_brains": active_brains })
                }
                other => anyhow::bail!("Unknown locira_brains action: {other}"),
            }
        }
        _ => anyhow::bail!("Unknown MCP tool: {name}"),
    };

    Ok(json!({
        "content": [
            { "type": "text", "text": serde_json::to_string_pretty(&out)? }
        ]
    }))
}

pub async fn run_stdio_server(
    store: Arc<DualBrainStore>,
    researcher: Arc<LeadResearcher>,
    telemetry: Arc<dyn TelemetrySink>,
) -> Result<()> {
    let stdin = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    let mut lines = stdin.lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<JsonRpcReq>(trimmed) else {
            continue;
        };
        if let Some(resp) =
            handle_mcp_request(req, store.clone(), researcher.clone(), telemetry.clone()).await
        {
            let json_line = serde_json::to_string(&resp)?;
            stdout.write_all(json_line.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use locira_core::NoopTelemetry;
    use locira_infer_onnx::CpuInferenceProvider;

    #[tokio::test]
    async fn mcp_tools_list_and_mastery_graduation_flow() {
        let base = std::env::temp_dir().join(format!("locira_mcp_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "mcp-test", None).unwrap());
        let mut quiet_off = std::collections::HashMap::new();
        quiet_off.insert(
            "attention.quiet_hours".to_string(),
            json!({ "start_hour": 0, "end_hour": 0 }),
        );
        quiet_off.insert("mcp.tool_listing".to_string(), json!("all"));
        store.patch_settings(&quiet_off).unwrap();
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let researcher = Arc::new(LeadResearcher::new(
            store.clone(),
            infer,
            store.config.read().clone(),
        ));
        let tel = Arc::new(NoopTelemetry);

        // Verify "auto" filtering omits disabled subsystems (curiosity is off by default)
        let mut auto_cfg = store.config.read().clone();
        auto_cfg.mcp.tool_listing = "auto".into();
        auto_cfg.curiosity.enabled = false;
        let auto_tools = mcp_tool_definitions_for_config(&auto_cfg)["tools"]
            .as_array()
            .unwrap()
            .clone();
        assert!(!auto_tools.iter().any(|t| t["name"] == "locira_curiosity_seed"));
        assert!(auto_tools.iter().any(|t| t["name"] == "locira_brains"));

        // Verify tool name regex ^[A-Za-z0-9_-]{1,64}$ and full listing count (23 tools)
        let list_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(1)),
                method: "tools/list".into(),
                params: json!({}),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let tools = list_resp.result.unwrap()["tools"].as_array().unwrap().clone();
        assert_eq!(tools.len(), 23);
        for t in &tools {
            let name = t["name"].as_str().unwrap();
            assert!(!name.is_empty() && name.len() <= 64);
            assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        }

        // Record lesson + 2 additional outcomes via MCP tools
        let rec_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(2)),
                method: "tools/call".into(),
                params: json!({
                    "name": "locira_record_lesson",
                    "arguments": {
                        "title": "Run cargo test after edits",
                        "trigger_pattern": "modifying rust files",
                        "procedure_text": "run cargo test --workspace",
                        "scope": "universal",
                        "session_id": "s1"
                    }
                }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let payload_txt = rec_resp.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        let payload: Value = serde_json::from_str(&payload_txt).unwrap();
        let item_id = payload["item_id"].as_i64().unwrap();
        assert_eq!(payload["stage"], "candidate");

        for (i, sess) in ["s2", "s3"].iter().enumerate() {
            let r = handle_mcp_request(
                JsonRpcReq {
                    jsonrpc: Some("2.0".into()),
                    id: Some(json!(3 + i)),
                    method: "tools/call".into(),
                    params: json!({
                        "name": "locira_report_outcome",
                        "arguments": { "item_id": item_id, "outcome": "success", "session_id": sess }
                    }),
                },
                store.clone(),
                researcher.clone(),
                tel.clone(),
            )
            .await
            .unwrap();
            let txt = r.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
            let tr: Value = serde_json::from_str(&txt).unwrap();
            if i == 1 {
                assert_eq!(tr["new_stage"], "graduated");
                assert_eq!(tr["graduated_to_permanent"], true);
            }
        }

        // Verify SIM open -> attempt -> verify -> unresolved poke -> MCP resources/read -> poke resolve
        let sim_open_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(10)),
                method: "tools/call".into(),
                params: json!({
                    "name": "locira_sim_open",
                    "arguments": { "root_cause": "Missing test verification gate", "opened_session": "s1" }
                }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let sim_rec: Value = serde_json::from_str(
            sim_open_resp.result.unwrap()["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        let prob_id = sim_rec["problem"]["id"].as_i64().unwrap();

        let sim_att_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(11)),
                method: "tools/call".into(),
                params: json!({
                    "name": "locira_sim_attempt",
                    "arguments": {
                        "problem_id": prob_id,
                        "what": "Added unit gate",
                        "rationale": "Prevent false pass",
                        "predicted": ["case1", "case2"],
                        "model_id": "qwen4"
                    }
                }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let sim_att: Value = serde_json::from_str(
            sim_att_resp.result.unwrap()["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        let att_id = sim_att["id"].as_i64().unwrap();

        let _ = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(12)),
                method: "tools/call".into(),
                params: json!({
                    "name": "locira_sim_verify",
                    "arguments": {
                        "attempt_id": att_id,
                        "fixed": ["case1"],
                        "missed": ["case2"],
                        "passed": 1,
                        "total": 2,
                        "accepted": true
                    }
                }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();

        let res_read = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(13)),
                method: "resources/read".into(),
                params: json!({ "uri": "locira://attention/pending" }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let res_txt = res_read.result.unwrap()["contents"][0]["text"].as_str().unwrap().to_string();
        assert!(res_txt.contains("unresolved_sim"));

        // Verify Curiosity Seed + SelfResearched Remember + Discoveries + Self Profile MCP tools/resources
        let seed_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(20)),
                method: "tools/call".into(),
                params: json!({
                    "name": "locira_curiosity_seed",
                    "arguments": { "question": "Why does cold butter emulsify pan sauces?" }
                }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        assert!(seed_resp.error.is_none());

        let rem_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(21)),
                method: "tools/call".into(),
                params: json!({
                    "name": "locira_remember",
                    "arguments": {
                        "kind": "fact",
                        "title": "Cold butter pan sauce emulsion",
                        "content": "Milk proteins stabilize fat droplets in reduced stock.",
                        "origin": "self_researched",
                        "permanent": true,
                        "novelty_score": 0.85,
                        "relevance_score": 0.85,
                        "sources": ["Serious Eats"]
                    }
                }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        assert!(rem_resp.error.is_none());

        let discs_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(22)),
                method: "tools/call".into(),
                params: json!({ "name": "locira_discoveries_list", "arguments": { "limit": 5 } }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let discs_txt = discs_resp.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        assert!(discs_txt.contains("Cold butter pan sauce emulsion"));

        let self_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(23)),
                method: "resources/read".into(),
                params: json!({ "uri": "locira://self/profile" }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let self_txt = self_resp.result.unwrap()["contents"][0]["text"].as_str().unwrap().to_string();
        assert!(self_txt.contains("curious"));

        // Verify locira_brains tool lists at least 'core'
        let brains_resp = handle_mcp_request(
            JsonRpcReq {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(24)),
                method: "tools/call".into(),
                params: json!({ "name": "locira_brains", "arguments": { "action": "list" } }),
            },
            store.clone(),
            researcher.clone(),
            tel.clone(),
        )
        .await
        .unwrap();
        let brains_txt = brains_resp.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        assert!(brains_txt.contains("\"core\""));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn daemon_discovery_and_mcp_proxy_roundtrip() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let tmp = std::env::temp_dir().join(format!("locira_proxy_{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&tmp).unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://127.0.0.1:{}", addr.port());

        std::fs::write(
            tmp.join("ui-runtime.json"),
            serde_json::to_string_pretty(&json!({
                "port": addr.port(),
                "url": base_url,
                "mcp_url": format!("{base_url}/mcp"),
                "proxy_token": "tok_test_123"
            }))
            .unwrap(),
        )
        .unwrap();

        let server_task = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("GET /v1/health") {
                    let body = r#"{"ok":true}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    sock.write_all(resp.as_bytes()).await.unwrap();
                } else {
                    assert!(req.to_ascii_lowercase().contains("x-locira-proxy-token: tok_test_123"));
                    let body = r#"{"jsonrpc":"2.0","id":7,"result":{"ok":true}}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    sock.write_all(resp.as_bytes()).await.unwrap();
                }
            }
        });

        let ep = try_discover_live_daemon(&tmp).await.expect("daemon should be discovered");
        let client = reqwest::Client::new();
        let reply = forward_mcp_jsonrpc_line(
            &client,
            &ep.mcp_url,
            ep.proxy_token.as_deref(),
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/list","params":{}}"#,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(reply.contains(r#""id":7"#));
        server_task.await.unwrap();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
