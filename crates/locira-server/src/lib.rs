pub mod auth;
pub mod tls;

use anyhow::Result;
use async_trait::async_trait;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use locira_core::attention::{
    detect_system_idle, discover_harnesses, dispatch_poke, dispatch_poke_with_log_and_env,
    effective_attention_concurrency, in_quiet_hours, launch_hermes_desktop, local_hour,
    score_discovery, test_attention_channel,
};
use locira_core::brains::{
    assign_hermes_profiles, create_brain, delete_brain as delete_brain_entry,
    discover_hermes_profiles_for_registry, load_or_init_registry, rename_brain,
    resolve_brain_identity, set_active_brains, set_brain_active, slugify_brain_id,
    update_brain_guard, user_home_dir, BrainEntry, CreateBrainRequest,
};
use locira_core::contamination::detect_system_contamination;
use locira_core::config::{LociraConfig, SleepSection, TimeWindow};
use locira_core::sleep_llm::{fetch_provider_models, research_curiosity_gap, test_sleep_model};
use locira_core::types::{
    AttentionItem, AttentionKind, AttentionStatus, AutonomyLevel, BrainRegion, EdgeRel, ItemKind,
    Modality, OpenSimProblemRequest, Origin, ProjectEntry, RecallDepth, RecallRequest,
    RecordSimAttemptRequest, RememberRequest, Sensitivity, SleepReport, StoreTarget,
    TelemetryEvent, VerifySimAttemptRequest,
};
use locira_core::{LeadResearcher, TelemetrySink};
use locira_mcp::{handle_mcp_request, JsonRpcReq};
use locira_store_sqlite::{
    create_brain_backup, export_ctxpack_bytes, import_ctxpack_bytes_with_trust,
    inspect_ctxpack_bytes, restore_brain_backup, DualBrainStore, ViewerRegionDto, ViewerStatsDto,
};
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Notify};
use tokio::task::JoinSet;


mod routes;
mod state;
mod watchers;

pub use state::{AppState, BroadcastTelemetrySink, ServeOptions};
pub use watchers::{serve, serve_with_options, should_run_auto_sleep};
pub(crate) use routes::*;
pub(crate) use state::*;
pub(crate) use watchers::*;

pub fn build_router(state: AppState) -> Router {
    build_router_from_server(ServerState::new(state))
}

fn build_router_from_server(srv: ServerState) -> Router {
    let cors = auth::build_cors_layer(srv.auth.clone());
    let auth_state = srv.auth.clone();

    Router::new()
        .route("/", get(serve_index))
        .route("/v1/health", get(get_health))
        .route("/v1/auth/pair", post(auth::post_auth_pair))
        .route("/v1/auth/code", post(auth::post_auth_code))
        .route("/v1/auth/devices", get(auth::get_auth_devices))
        .route("/v1/auth/devices/{id}", delete(auth::delete_auth_device))
        .route("/v1/brains", get(get_brains).post(post_create_brain))
        .route("/v1/brains/active", put(put_active_brains))
        .route("/v1/brains/merge", post(post_merge_brains))
        .route("/v1/brains/{id}/assign", post(post_assign_brain))
        .route("/v1/brains/{id}/active", post(post_set_brain_active))
        .route("/v1/brains/{id}/guard", post(post_set_brain_guard))
        .route("/v1/brains/{id}/scan-noise", post(post_scan_brain_noise))
        .route("/v1/brains/{id}/rename", post(post_rename_brain))
        .route("/v1/brains/{id}", delete(delete_brain))
        .route("/v1/projects", get(get_projects).post(post_register_project))
        .route("/v1/projects/sleep-all", post(post_sleep_all_projects))
        .route("/v1/projects/{uid}/sleep", post(post_sleep_project))
        .route("/v1/projects/{uid}/rename", post(post_rename_project))
        .route("/v1/projects/{uid}", delete(delete_project))
        .route("/v1/viewer/topics", get(viewer_topics))
        .route("/v1/viewer/regions", get(viewer_regions))
        .route("/v1/viewer/items", get(viewer_items))
        .route("/v1/viewer/edges", get(viewer_edges))
        .route("/v1/viewer/links", get(viewer_edges))
        .route("/v1/viewer/stats", get(viewer_stats))
        .route("/v1/viewer/media/{id}", get(viewer_media))
        .route("/v1/viewer/traces", get(viewer_traces))
        .route("/v1/viewer/traces/{id}", get(viewer_trace_by_id))
        .route("/v1/dream/runs", get(dream_runs_list))
        .route("/v1/dream/proposals", get(dream_proposals_list))
        .route("/v1/dream/proposals/reject-all", post(dream_proposal_reject_all))
        .route("/v1/dream/proposals/{id}/approve", post(dream_proposal_approve))
        .route("/v1/dream/proposals/{id}/reject", post(dream_proposal_reject))
        .route("/v1/dream/proposals/{id}/apply-patch", post(dream_proposal_apply_patch))
        .route("/v1/dream/runs/{id}/rollback", post(dream_run_rollback))
        .route("/v1/dream/audit-collisions", post(dream_audit_collisions))
        .route("/v1/dream/run-active", post(post_dream_run_active))
        .route("/v1/settings", get(get_settings).post(post_settings))
        .route("/v1/settings/save-default", post(post_settings_save_default))
        .route("/v1/settings/reset", post(post_settings_reset))
        .route("/v1/backup/export", post(post_backup_export))
        .route(
            "/v1/backup/restore",
            post(post_backup_restore)
                .layer(axum::extract::DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route("/v1/pack/export", get(get_pack_export))
        .route(
            "/v1/pack/import",
            post(post_pack_import)
                .layer(axum::extract::DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route("/v1/sleep", post(post_sleep))
        .route("/v1/sleep/log", get(get_sleep_log))
        .route("/v1/sleep/test", post(post_sleep_test))
        .route("/v1/sleep/models", post(post_sleep_models))
        .route("/v1/remember", post(post_remember))
        .route("/v1/remember/batch", post(post_remember_batch))
        .route("/v1/recall", post(post_recall))
        .route("/v1/memory/trash", get(get_memory_trash))
        .route("/v1/memory/purge", post(post_memory_purge))
        .route("/v1/memory/{id}", axum::routing::delete(delete_memory_item))
        .route("/v1/memory/{id}/restore", post(post_memory_restore))
        .route("/v1/models/recommend", get(get_models_recommend))
        .route(
            "/v1/models/discover",
            get(get_models_discover).post(post_models_discover),
        )
        .route("/v1/models/probe", post(post_models_probe))
        .route("/v1/models/test", post(post_models_test))
        .route("/v1/attention/pokes", get(get_attention_pokes))
        .route("/v1/attention/scan", post(post_attention_scan))
        .route("/v1/attention/pokes/{id}/resolve", post(post_attention_resolve))
        .route("/v1/attention/pokes/{id}/log", get(get_attention_poke_log))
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
        .route("/v1/trainer/status", get(get_trainer_status))
        .route(
            "/v1/trainer/defaults",
            get(get_trainer_defaults)
                .post(post_trainer_defaults)
                .delete(delete_trainer_defaults),
        )
        .route("/v1/trainer/start", post(post_trainer_start))
        .route("/v1/trainer/stop", post(post_trainer_stop))
        .route("/v1/trainer/log", get(get_trainer_log))
        .route("/v1/trainer/models", post(post_trainer_models))
        .route("/v1/trainer/plug", post(post_trainer_plug))
        .route("/v1/trainer/import-brain", post(post_trainer_import_brain))
        .route("/v1/beliefs", get(get_beliefs))
        .route("/v1/telemetry/event", post(post_telemetry_event))
        .route("/v1/setup/status", get(get_setup_status))
        .route("/v1/setup/hardware", get(get_setup_hardware))
        .route("/v1/setup/plan", post(post_setup_plan))
        .route("/v1/setup/apply", post(post_setup_apply))
        .route("/v1/setup/test", post(post_setup_test))
        .route("/v1/agents", get(get_agents_list))
        .route("/v1/agents/{id}/install", post(post_agent_install))
        .route("/v1/agents/{id}/uninstall", post(post_agent_uninstall))
        .route("/v1/agents/{id}/test", post(post_agent_test))
        .route("/v1/recall/stream", get(ws_recall_stream))
        .route("/v1/mcp", post(post_mcp))
        .route("/mcp", post(post_mcp))
        .fallback(get(serve_static))
        .with_state(srv)
        .layer(axum::middleware::from_fn_with_state(
            auth_state,
            auth::security_guard,
        ))
        .layer(cors)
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
        assert_eq!(global_cfg.sleep.api_key, "sk-supersecret1234");
        let raw_cfg = std::fs::read_to_string(home.join("config.toml")).unwrap();
        assert!(!raw_cfg.contains("sk-supersecret1234"), "secret leaked into config.toml");
        let raw_sec = std::fs::read_to_string(home.join("secrets.toml")).unwrap();
        assert!(raw_sec.contains("sk-supersecret1234"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(home.join("secrets.toml")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let bak = locira_store_sqlite::create_brain_backup(&store, "core", None).unwrap();
        let mut gz = flate2::read::GzDecoder::new(&bak.bytes[..]);
        let mut tar_plain = Vec::new();
        std::io::Read::read_to_end(&mut gz, &mut tar_plain).unwrap();
        assert!(
            !String::from_utf8_lossy(&tar_plain).contains("sk-supersecret1234"),
            "secret leaked into backup tar.gz"
        );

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
        assert_eq!(reset_json["recall.default_token_budget"], json!(3500));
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
        assert_eq!(st_json["queue_draining"], json!(false));
        assert_eq!(st_json["max_concurrent"], json!(4));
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

    #[tokio::test]
    async fn manual_process_queue_drains_all_and_runs_four_concurrently() {
        let base = std::env::temp_dir().join(format!("locira_att_4x_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        let probe_dir = base.join("probe");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(probe_dir.join("started")).unwrap();
        std::fs::create_dir_all(probe_dir.join("done")).unwrap();

        let probe_script = probe_dir.join("probe.py");
        std::fs::write(
            &probe_script,
            r#"import fcntl, os, sys, time
probe_dir = sys.argv[1]
target_barrier = int(sys.argv[2])
poke_id = os.environ["LOCIRA_POKE_ID"]
lock_path = os.path.join(probe_dir, "lock")
active_path = os.path.join(probe_dir, "active")
peak_path = os.path.join(probe_dir, "peak")
started_dir = os.path.join(probe_dir, "started")
done_dir = os.path.join(probe_dir, "done")

with open(lock_path, "a+") as lf:
    fcntl.flock(lf, fcntl.LOCK_EX)
    cur = int(open(active_path).read().strip()) if os.path.exists(active_path) else 0
    cur += 1
    with open(active_path, "w") as af:
        af.write(str(cur))
    peak = int(open(peak_path).read().strip()) if os.path.exists(peak_path) else 0
    if cur > peak:
        with open(peak_path, "w") as pf:
            pf.write(str(cur))

open(os.path.join(started_dir, poke_id), "w").write("1")
deadline = time.time() + 5.0
while time.time() < deadline:
    if len(os.listdir(started_dir)) >= target_barrier:
        break
    time.sleep(0.02)

time.sleep(0.05)

with open(lock_path, "a+") as lf:
    fcntl.flock(lf, fcntl.LOCK_EX)
    cur = int(open(active_path).read().strip()) if os.path.exists(active_path) else 1
    cur = max(0, cur - 1)
    with open(active_path, "w") as af:
        af.write(str(cur))

open(os.path.join(done_dir, poke_id), "w").write("1")
"#,
        )
        .unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "att-4x", None).unwrap());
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
        patch.insert("attention.enabled".into(), json!(false));
        patch.insert("attention.executor".into(), json!("custom"));
        patch.insert(
            "attention.executor_cmd".into(),
            json!(format!("python3 '{}' '{}' 4", probe_script.display(), probe_dir.display())),
        );
        patch.insert("attention.default_autonomy".into(), json!("propose"));
        patch.insert("attention.desktop_notify".into(), json!(false));
        patch.insert("attention.threshold".into(), json!(0.80));
        patch.insert("attention.cadence_hours".into(), json!(24.0));
        patch.insert("attention.max_per_tick".into(), json!(2));
        patch.insert("attention.max_attempts".into(), json!(1));
        store.patch_settings(&patch).unwrap();

        let mut ids = Vec::new();
        for idx in 0..5 {
            let score = if idx == 0 { 0.10 } else { 0.40 + idx as f64 * 0.1 };
            let id = store
                .upsert_attention_item(
                    &format!("reminder:batch:{idx}"),
                    AttentionKind::Reminder,
                    BrainRegion::Pfc,
                    &format!("Batch item {idx}"),
                    "Queued for manual drain",
                    None,
                    None,
                    None,
                    None,
                    None,
                    score,
                    false,
                )
                .unwrap();
            ids.push(id);
        }
        // Put id[0] inside cooldown and at max_attempts (failed dispatch) to ensure manual queue drains everything
        store.mark_attention_poked(ids[0]).unwrap();
        assert!(store.mark_attention_in_flight(ids[0]).unwrap());
        store
            .finish_attention_dispatch(
                ids[0],
                &locira_core::types::AttentionDispatchResult {
                    poke_id: ids[0],
                    executor: "custom".into(),
                    autonomy: AutonomyLevel::Propose,
                    dry_run: false,
                    launched: false,
                    command_preview: "err".into(),
                    output_excerpt: None,
                    error: Some("simulated error".into()),
                },
            )
            .unwrap();

        let proc_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/process")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"ignore_quiet_hours":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(proc_res.status(), StatusCode::OK);
        let proc_bytes = axum::body::to_bytes(proc_res.into_body(), 1_000_000).await.unwrap();
        let proc_json: Value = serde_json::from_slice(&proc_bytes).unwrap();
        assert_eq!(proc_json["ok"], json!(true));
        assert_eq!(proc_json["active_concurrency"], json!(4));

        // Wait for all 5 queued items to finish
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let done_count = std::fs::read_dir(probe_dir.join("done"))
                .map(|rd| rd.count())
                .unwrap_or(0);
            let st_res = app
                .clone()
                .oneshot(Request::builder().uri("/v1/attention/status").body(Body::empty()).unwrap())
                .await
                .unwrap();
            let st_bytes = axum::body::to_bytes(st_res.into_body(), 1_000_000).await.unwrap();
            let st_json: Value = serde_json::from_slice(&st_bytes).unwrap();
            if done_count == 5 && st_json["running_now"] == json!(false) {
                assert_eq!(st_json["queue_draining"], json!(false));
                assert_eq!(st_json["processed_total"], json!(5));
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for 5 queued items (done_count={done_count}, status={st_json})"
            );
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        }

        let peak: usize = std::fs::read_to_string(probe_dir.join("peak"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(peak, 4, "expected exactly 4 simultaneous sessions, got {peak}");

        for pid in &ids {
            let item = store.get_attention_poke(*pid).unwrap().unwrap();
            assert_eq!(
                item.status,
                AttentionStatus::Done,
                "expected batch item #{pid} to resolve to Done after clean dispatch"
            );
        }

        // Now verify two back-to-back single-poke manual dispatches also run concurrently
        for sub in ["started", "done"] {
            for e in std::fs::read_dir(probe_dir.join(sub)).unwrap().flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let _ = std::fs::remove_file(probe_dir.join("peak"));
        let _ = std::fs::remove_file(probe_dir.join("active"));
        let mut manual_ids = Vec::new();
        for idx in 0..2 {
            let mid = store
                .upsert_attention_item(
                    &format!("reminder:manual:{idx}"),
                    AttentionKind::Reminder,
                    BrainRegion::Pfc,
                    &format!("Manual item {idx}"),
                    "Single poke concurrency test",
                    None,
                    None,
                    None,
                    None,
                    None,
                    0.50,
                    false,
                )
                .unwrap();
            manual_ids.push(mid);
        }
        let mut patch2 = HashMap::new();
        patch2.insert(
            "attention.executor_cmd".into(),
            json!(format!("python3 '{}' '{}' 2", probe_script.display(), probe_dir.display())),
        );
        store.patch_settings(&patch2).unwrap();

        let r1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/process")
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"poke_id":{}}}"#, manual_ids[0])))
                    .unwrap(),
            )
            .await
            .unwrap();
        let r1_json: Value =
            serde_json::from_slice(&axum::body::to_bytes(r1.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert_eq!(r1_json["ok"], json!(true));
        assert_eq!(r1_json["started"], json!(true));

        let r2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/process")
                    .header("content-type", "application/json")
                    .body(Body::from(format!(r#"{{"poke_id":{}}}"#, manual_ids[1])))
                    .unwrap(),
            )
            .await
            .unwrap();
        let r2_json: Value =
            serde_json::from_slice(&axum::body::to_bytes(r2.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert_eq!(r2_json["ok"], json!(true));
        assert_eq!(r2_json["started"], json!(true));
        assert!(r2_json.get("already_running").is_none());

        let deadline2 = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let done_count = std::fs::read_dir(probe_dir.join("done"))
                .map(|rd| rd.count())
                .unwrap_or(0);
            let st_res = app
                .clone()
                .oneshot(Request::builder().uri("/v1/attention/status").body(Body::empty()).unwrap())
                .await
                .unwrap();
            let st_bytes = axum::body::to_bytes(st_res.into_body(), 1_000_000).await.unwrap();
            let st_json: Value = serde_json::from_slice(&st_bytes).unwrap();
            if done_count == 2 && st_json["running_now"] == json!(false) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline2,
                "timed out waiting for 2 concurrent single pokes (done_count={done_count}, status={st_json})"
            );
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        }
        let peak2: usize = std::fs::read_to_string(probe_dir.join("peak"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(peak2, 2, "expected 2 concurrent single-poke runs, got {peak2}");
        for mid in &manual_ids {
            let item = store.get_attention_poke(*mid).unwrap().unwrap();
            assert_eq!(
                item.status,
                AttentionStatus::Done,
                "expected manual item #{mid} to resolve to Done after clean dispatch"
            );
        }
        let log_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/attention/pokes/{}/log", manual_ids[0]))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(log_res.status(), StatusCode::OK);
        let log_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(log_res.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert!(
            log_json["log"].as_str().unwrap_or("").contains("Started #"),
            "expected poke log header, got {:?}",
            log_json
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn project_brain_register_switch_and_sleep_endpoints() {
        let base = std::env::temp_dir().join(format!("locira_proj_api_{}", uuid::Uuid::now_v7()));
        let lh = base.join("home");
        let proj1 = base.join("repo_alpha");
        std::fs::create_dir_all(&lh).unwrap();
        std::fs::create_dir_all(&proj1).unwrap();

        let store = Arc::new(DualBrainStore::open(&lh, None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&lh));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );
        let app = build_router(AppState {
            store: store.clone(),
            researcher: researcher.clone(),
            telemetry_tx: tx.clone(),
            telemetry_sink: tel.clone(),
        });

        let reg_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/projects")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "path": proj1.to_string_lossy(),
                            "name": "Alpha Repo"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reg_res.status(), StatusCode::CREATED);
        let reg_json: Value =
            serde_json::from_slice(&axum::body::to_bytes(reg_res.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert_eq!(reg_json["ok"], json!(true));
        let proj_uid = reg_json["project"]["uid"].as_str().unwrap().to_string();
        assert!(proj1.join(".locira").is_dir());

        let rem_proj = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("content-type", "application/json")
                    .header("x-locira-project", &proj_uid)
                    .body(Body::from(
                        r#"{"title":"Alpha build rule","content":"Use cargo test -p alpha for verification"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rem_proj.status(), StatusCode::OK);

        let proj_only = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items?scope=project")
                    .header("x-locira-project", &proj_uid)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let proj_bytes = axum::body::to_bytes(proj_only.into_body(), 1_000_000).await.unwrap();
        assert!(String::from_utf8_lossy(&proj_bytes).contains("Alpha build rule"));

        let perm_only = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items?scope=permanent")
                    .header("x-locira-project", &proj_uid)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let perm_bytes = axum::body::to_bytes(perm_only.into_body(), 1_000_000).await.unwrap();
        assert!(!String::from_utf8_lossy(&perm_bytes).contains("Alpha build rule"));

        let list_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/projects").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let list_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(list_res.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        let listed = list_json["projects"].as_array().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["items"], json!(1));
        assert_eq!(listed[0]["exists_on_disk"], json!(true));

        let sleep_one = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/projects/{proj_uid}/sleep"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sleep_one.status(), StatusCode::OK);
        let sleep_one_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(sleep_one.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(sleep_one_json["ok"], json!(true));

        let sleep_all = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/projects/sleep-all")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sleep_all.status(), StatusCode::OK);
        let sleep_all_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(sleep_all.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(sleep_all_json["ok"], json!(true));
        assert_eq!(sleep_all_json["projects_slept"], json!(1));

        let sleep_log_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/sleep/log").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(sleep_log_res.status(), StatusCode::OK);
        let sleep_log_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(sleep_log_res.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert!(
            sleep_log_json["log"].as_str().unwrap_or("").contains("Alpha Repo"),
            "expected sleep log to record project run, got {:?}",
            sleep_log_json
        );

        let del_res = app
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/v1/projects/{proj_uid}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::OK);
        assert!(proj1.join(".locira").is_dir());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn startup_project_listed_and_permanent_toggle_works() {
        let base = std::env::temp_dir().join(format!("locira_startup_proj_{}", uuid::Uuid::now_v7()));
        let lh = base.join("home");
        let proj1 = base.join("lean4");
        std::fs::create_dir_all(&lh).unwrap();
        std::fs::create_dir_all(&proj1).unwrap();

        let _init = DualBrainStore::init_project(&lh, &proj1, "lean4-startup", Some("Startup test")).unwrap();
        // Open directly with --project without registering stale container entries; also simulate a ghost /lab entry.
        let store = Arc::new(DualBrainStore::open(&lh, Some(&proj1)).unwrap());
        let _ = store.register_project(&ProjectEntry {
            uid: uuid::Uuid::now_v7().to_string(),
            name: "lean4-lab".to_string(),
            root_path: "/lab/brain/workspace".to_string(),
            summary: Some("Ghost container entry".to_string()),
            tags: Vec::new(),
            created_at: 1,
            last_active: 1,
        });
        let suid = store.project_uid.clone().unwrap();

        let infer = Arc::new(CpuInferenceProvider::new(&lh));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );
        let app = build_router(AppState {
            store: store.clone(),
            researcher: researcher.clone(),
            telemetry_tx: tx.clone(),
            telemetry_sink: tel.clone(),
        });

        let rem = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"title":"Startup Lean4 Note","content":"Keep lake build fast with targeted imports"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rem.status(), StatusCode::OK);

        let list_res = app
            .clone()
            .oneshot(Request::builder().uri("/v1/projects").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let list_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(list_res.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(list_json["active_startup_project"], json!(suid));
        let listed = list_json["projects"].as_array().unwrap();
        assert!(
            !listed.iter().any(|p| p["root_path"] == json!("/lab/brain/workspace")),
            "stale container /lab path must be filtered out: {:?}",
            listed
        );
        let sp = listed
            .iter()
            .find(|p| p["uid"] == json!(suid))
            .expect("startup project must appear in /v1/projects");
        assert_eq!(sp["exists_on_disk"], json!(true));
        assert_eq!(sp["items"], json!(1));

        let with_proj = app
            .clone()
            .oneshot(Request::builder().uri("/v1/viewer/items").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let with_proj_bytes = axum::body::to_bytes(with_proj.into_body(), 1_000_000).await.unwrap();
        assert!(String::from_utf8_lossy(&with_proj_bytes).contains("Startup Lean4 Note"));

        let perm_only = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items")
                    .header("x-locira-project", "permanent")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let perm_bytes = axum::body::to_bytes(perm_only.into_body(), 1_000_000).await.unwrap();
        assert!(!String::from_utf8_lossy(&perm_bytes).contains("Startup Lean4 Note"));

        let sleep_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/projects/{suid}/sleep"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sleep_res.status(), StatusCode::OK);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn multi_layer_isolation_sleep_attention_and_dispatch_log() {
        let base = std::env::temp_dir().join(format!("locira_layers_{}", uuid::Uuid::now_v7()));
        let lh = base.join("home");
        let proj = base.join("proj_one");
        std::fs::create_dir_all(&lh).unwrap();
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&lh, &proj, "ProjOne", None).unwrap());
        let puid = store.project_uid.clone().unwrap();
        {
            let mut g = store.config.write();
            g.attention.executor = "custom".into();
            g.attention.executor_cmd = "echo dispatch_log_captured_ok".into();
            g.attention.default_autonomy = "propose".into();
        }
        let base_perm_items = store.permanent_store_counts().0;

        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Layer Perm Only Item".into(),
                    content: "Stored inside permanent brain only".into(),
                    permanent: true,
                    topic_path: None,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: None,
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Layer ProjOne Item".into(),
                    content: "Stored inside project one only".into(),
                    permanent: false,
                    topic_path: None,
                    project_uid: Some(puid.clone()),
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: None,
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();

        let poke_perm = store
            .upsert_attention_item(
                "curiosity:layer_perm",
                AttentionKind::CuriosityGap,
                BrainRegion::Neocortex,
                "Perm curiosity item",
                "Perm gap",
                None,
                None,
                Some("permanent"),
                None,
                None,
                0.62,
                false,
            )
            .unwrap();
        let poke_proj = store
            .upsert_attention_item(
                "curiosity:layer_proj",
                AttentionKind::CuriosityGap,
                BrainRegion::Neocortex,
                "Proj curiosity item",
                "Proj gap",
                Some(&puid),
                Some(&proj.to_string_lossy()),
                Some("project"),
                None,
                None,
                0.62,
                false,
            )
            .unwrap();

        let infer = Arc::new(CpuInferenceProvider::new(&lh));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let researcher = Arc::new(
            LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                .with_telemetry(tel.clone()),
        );
        let app = build_router(AppState {
            store: store.clone(),
            researcher: researcher.clone(),
            telemetry_tx: tx.clone(),
            telemetry_sink: tel.clone(),
        });

        // 1. Project-only layer: excludes Permanent
        let st_proj = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/stats")
                    .header("x-locira-layers", &puid)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let st_proj_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(st_proj.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(st_proj_json["items"], json!(1));

        // 2. Permanent-only layer: excludes Project
        let st_perm = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/stats")
                    .header("x-locira-layers", "permanent")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let st_perm_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(st_perm.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(st_perm_json["items"], json!(base_perm_items + 1));

        // 3. Merged permanent + project: non-colliding IDs >= 1_000_000_000
        let both_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items")
                    .header("x-locira-layers", format!("permanent,{puid}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let both_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(both_res.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(both_json["total"], json!(base_perm_items + 2));
        assert!(both_json["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|it| it["id"].as_i64().unwrap_or(0) >= 1_000_000_000));

        // 4. __none__ returns 0 items and 400 on sleep
        let none_sleep = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/sleep")
                    .header("x-locira-layers", "__none__")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(none_sleep.status(), StatusCode::BAD_REQUEST);

        // 5. Targeted sleep on ONLY ProjOne must not run Permanent
        let sleep_proj = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/sleep")
                    .header("x-locira-layers", &puid)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sleep_proj.status(), StatusCode::OK);
        let sleep_proj_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(sleep_proj.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(sleep_proj_json["targets"], json!(["ProjOne"]));

        // 6. Attention pokes filtered by X-Locira-Layers
        let pokes_proj = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/attention/pokes?status=all")
                    .header("x-locira-layers", &puid)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let pokes_proj_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(pokes_proj.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        let ids: Vec<i64> = pokes_proj_json["pokes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["id"].as_i64())
            .collect();
        assert!(ids.contains(&poke_proj));
        assert!(!ids.contains(&poke_perm));

        // 7. Dispatch captures live log in /v1/attention/pokes/{id}/log
        let disp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/attention/dispatch")
                    .header("content-type", "application/json")
                    .header("x-locira-layers", &puid)
                    .body(Body::from(json!({ "id": poke_proj, "dry_run": false }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(disp_res.status(), StatusCode::OK);
        let log_res = app
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/attention/pokes/{poke_proj}/log"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let log_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(log_res.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        let log_txt = log_json["log"].as_str().unwrap_or("");
        assert!(
            log_txt.contains("dispatch_log_captured_ok"),
            "expected dispatch log captured, got {log_txt:?}"
        );
        assert!(lh.join("logs").join(format!("poke-{poke_proj}.log")).is_file());

        // Persisted disk log survives fresh server state (empty in-memory poke_logs).
        let app_restarted = build_router(AppState {
            store,
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        });
        let disk_res = app_restarted
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/attention/pokes/{poke_proj}/log"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let disk_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(disk_res.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        assert!(
            disk_json["log"].as_str().unwrap_or("").contains("dispatch_log_captured_ok"),
            "expected persisted disk log to serve full output after restart"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn http_telemetry_sink_delivers_live_events_to_server_broadcast() {
        let base = std::env::temp_dir().join(format!("locira_tcp_tel_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let store = Arc::new(DualBrainStore::open(&home, None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let (tx, mut rx) = broadcast::channel(64);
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

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let sink = locira_core::HttpTelemetrySink::from_url(&format!(
            "http://{addr}/v1/telemetry/event"
        ));
        sink.emit(TelemetryEvent::RecallStart {
            recall_id: "r-tcp-1".into(),
            query: "live ping test".into(),
            intent: "general".into(),
            source: "cli".into(),
        })
        .await;
        sink.emit(TelemetryEvent::MemoryCreated {
            item_id: 77,
            brain_region: BrainRegion::Hippocampus,
            title: "Auto Refresh Memory".into(),
            brain_id: None,
            brain_name: None,
            item_uid: Some("uid-77".into()),
            store_target: Some("project".into()),
            project_uid: Some("proj-uid-1".into()),
            project_name: Some("Demo Project".into()),
        })
        .await;

        let ev1 = tokio::time::timeout(std::time::Duration::from_secs(1), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let ev2 = tokio::time::timeout(std::time::Duration::from_secs(1), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let v1: Value = serde_json::from_str(&ev1).unwrap();
        let v2: Value = serde_json::from_str(&ev2).unwrap();
        assert_eq!(v1["type"], json!("recall_start"));
        assert_eq!(v1["recall_id"], json!("r-tcp-1"));
        assert_eq!(v2["type"], json!("memory_created"));
        assert_eq!(v2["item_id"], json!(77));
        assert_eq!(v2["item_uid"], json!("uid-77"));
        assert_eq!(v2["store_target"], json!("project"));
        assert_eq!(v2["project_uid"], json!("proj-uid-1"));
        assert_eq!(v2["project_name"], json!("Demo Project"));

        srv_handle.abort();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn pack_export_and_import_subbrain_and_merge_routes_work() {
        let base = std::env::temp_dir().join(format!("locira_srv_pack_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project_with_tags(
                &home,
                &proj,
                "chef-src",
                Some("Chef source"),
                vec!["food".into(), "chef".into()],
            )
            .unwrap(),
        );
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Pan-Sear Rule".into(),
                    content: "Preheat stainless steel until water beads (Leidenfrost effect).".into(),
                    topic_path: Some("food/technique".into()),
                    permanent: false,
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
            )
            .unwrap();

        let (tx, _) = broadcast::channel(16);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let infer = Arc::new(locira_infer_onnx::CpuInferenceProvider::with_config(
            &home,
            store.config.read().inference.clone(),
        ));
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

        let exp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/v1/pack/export?name=food&tags=food,recipe")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(exp_res.status(), StatusCode::OK);
        let pack_bytes = axum::body::to_bytes(exp_res.into_body(), 10 * 1024 * 1024)
            .await
            .unwrap();
        assert!(!pack_bytes.is_empty());

        let imp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pack/import?mode=sub-brain&name=food&tags=food,recipe&trust_pack=true")
                    .header("content-type", "application/octet-stream")
                    .body(Body::from(pack_bytes.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(imp_res.status(), StatusCode::OK);
        let imp_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(imp_res.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(imp_json["ok"], json!(true));
        assert_eq!(imp_json["mode"], json!("sub-brain"));
        assert_eq!(imp_json["name"], json!("food"));
        assert!(imp_json["imported"].as_u64().unwrap() >= 1);

        // Idempotent second install skips duplicates
        let imp_res2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pack/import?mode=sub-brain&name=food&trust_pack=true")
                    .header("content-type", "application/octet-stream")
                    .body(Body::from(pack_bytes.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(imp_res2.status(), StatusCode::OK);
        let imp_json2: Value = serde_json::from_slice(
            &axum::body::to_bytes(imp_res2.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(imp_json2["imported"], json!(0));
        assert!(imp_json2["skipped"].as_u64().unwrap() >= 1);

        // Merge mode merges cleanly
        let merge_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pack/import?mode=merge&trust_pack=true")
                    .header("content-type", "application/octet-stream")
                    .body(Body::from(pack_bytes))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(merge_res.status(), StatusCode::OK);
        let merge_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(merge_res.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(merge_json["mode"], json!("merge"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn trainer_status_and_log_endpoints_work() {
        let base = std::env::temp_dir().join(format!("locira_srv_trainer_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();

        let store = Arc::new(DualBrainStore::open(&home, None).unwrap());
        let (tx, _) = broadcast::channel(16);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let infer = Arc::new(locira_infer_onnx::CpuInferenceProvider::with_config(
            &home,
            store.config.read().inference.clone(),
        ));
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

        let st_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/v1/trainer/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(st_res.status(), StatusCode::OK);
        let st_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(st_res.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(st_json["ok"], json!(true));
        assert_eq!(st_json["available"], json!(true));
        assert!(st_json["defaults"].get("top_k").is_some());
        assert!(st_json["topics"].as_array().is_some_and(|a| !a.is_empty()));

        let log_res = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/v1/trainer/log?topic=food&lines=50")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(log_res.status(), StatusCode::OK);
        let log_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(log_res.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(log_json["ok"], json!(true));
        assert_eq!(log_json["slug"], json!("food"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn trainer_slugify_question_extracts_clean_slug() {
        let s1 = slugify_question("How might quantum gravity reconcile black hole information with spacetime emergence?")
            .unwrap();
        assert_eq!(s1, "quantum-gravity-reconcile-black-hole");
        assert!(s1.len() <= 36);

        let s2 = slugify_question("Why do things work?").unwrap();
        assert_eq!(s2, "things");

        assert!(slugify_question("   ???   ").is_err());
    }

    #[tokio::test]
    async fn test_trainer_import_brain_endpoint() {
        let base = std::env::temp_dir().join(format!("locira_srv_tr_imp_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let trainer_dir = home.join("trainer");
        std::fs::create_dir_all(trainer_dir.join("topics")).unwrap();
        std::fs::write(trainer_dir.join("brain_trainer.py"), "# dummy trainer\n").unwrap();

        let store = Arc::new(DualBrainStore::open(&home, None).unwrap());
        store
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Ito Lemma Core".into(),
                    content: "Stochastic Ito lemma includes a second-order quadratic variation drift term.".into(),
                    topic_path: Some("math/sde".into()),
                    permanent: true,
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
            )
            .unwrap();

        let (tx, _) = broadcast::channel(16);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let infer = Arc::new(locira_infer_onnx::CpuInferenceProvider::with_config(
            &home,
            store.config.read().inference.clone(),
        ));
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

        let resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/trainer/import-brain")
                    .header("Content-Type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "source_brain_id": "core",
                            "target_slug": "pulled-core-study",
                            "focus_question": "Expand Stratonovich midpoint limits"
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let val: Value = serde_json::from_slice(
            &axum::body::to_bytes(resp.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(val["ok"], json!(true));
        assert_eq!(val["slug"], json!("pulled-core-study"));
        assert_eq!(val["in_place"], json!(true));
        assert_eq!(val["continued"], json!(true));
        assert_eq!(val["target_locira_home"], json!(home.display().to_string()));
        assert!(val["total_items"].as_u64().unwrap_or(0) >= 1);
        assert_eq!(val["focus_added"], json!(true));
        assert!(!trainer_dir
            .join("brains")
            .join("pulled-core-study")
            .join("workspace")
            .join(".locira")
            .join("memory.db")
            .is_file());
        let topic_written: Value = serde_json::from_str(
            &std::fs::read_to_string(trainer_dir.join("topics").join("pulled-core-study.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(topic_written["in_place"], json!(true));
        assert_eq!(
            topic_written["target_locira_home"],
            json!(home.display().to_string())
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn test_rename_brain_and_project_endpoints() {
        let base = std::env::temp_dir().join(format!("locira_srv_rename_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let trainer_dir = home.join("trainer");
        let t_ws = trainer_dir.join("brains").join("math-test").join("workspace");
        let t_lhome = trainer_dir.join("brains").join("math-test").join("locira_home");
        std::fs::create_dir_all(trainer_dir.join("topics")).unwrap();
        std::fs::write(trainer_dir.join("brain_trainer.py"), "# dummy trainer\n").unwrap();
        let _ = DualBrainStore::init_project_with_tags(
            &t_lhome,
            &t_ws,
            "math-test",
            Some("Math test"),
            vec!["math".into()],
        )
        .unwrap();

        let proj_ws = base.join("proj_one");
        std::fs::create_dir_all(&proj_ws).unwrap();
        let store = Arc::new(
            DualBrainStore::init_project_with_tags(
                &home,
                &proj_ws,
                "Original Project",
                Some("Proj summary"),
                vec!["proj".into()],
            )
            .unwrap(),
        );
        let proj_uid = store.list_projects().unwrap()[0].uid.clone();

        let (tx, _) = broadcast::channel(16);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
        let infer = Arc::new(locira_infer_onnx::CpuInferenceProvider::with_config(
            &home,
            store.config.read().inference.clone(),
        ));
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

        let r_core = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/brains/core/rename")
                    .header("Content-Type", "application/json")
                    .body(Body::from(json!({ "name": "My Primary Brain" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_core.status(), StatusCode::OK);

        let r_trainer = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/brains/trainer:math-test/rename")
                    .header("Content-Type", "application/json")
                    .body(Body::from(json!({ "name": "Stochastic Mastery" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_trainer.status(), StatusCode::OK);

        let r_proj = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/projects/{proj_uid}/rename"))
                    .header("Content-Type", "application/json")
                    .body(Body::from(json!({ "name": "Renamed Project" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r_proj.status(), StatusCode::OK);

        let list_res = app
            .oneshot(
                Request::builder()
                    .uri("/v1/brains")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_res.status(), StatusCode::OK);
        let b_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(list_res.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        let brains_arr = b_json["brains"].as_array().unwrap();
        assert!(brains_arr
            .iter()
            .any(|b| b["id"] == json!("core") && b["name"] == json!("My Primary Brain")));
        assert!(brains_arr
            .iter()
            .any(|b| b["id"] == json!("trainer:math-test") && b["display_name"] == json!("Stochastic Mastery")));
        let updated_projs = store.list_projects().unwrap();
        assert_eq!(updated_projs[0].name, "Renamed Project");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn server_multi_brain_active_merge_guard_delete_and_dream_active() {
        let base = std::env::temp_dir().join(format!("locira_mb_ops_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "mb-proj", None).unwrap());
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

        let cad_path = base.join(".locira-cad");
        let bio_path = base.join(".locira-bio");
        for (id, name, desc, path, active) in [
            ("cad", "CAD Brain", "CadQuery & OCCT topology", &cad_path, true),
            ("bio", "Bio Brain", "Molecular biology", &bio_path, false),
        ] {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/v1/brains")
                        .header("Content-Type", "application/json")
                        .body(Body::from(
                            json!({
                                "id": id,
                                "name": name,
                                "description": desc,
                                "path": path.to_string_lossy(),
                                "isolated": true,
                                "active": active,
                                "block_system_noise": true
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::CREATED);
        }

        // Contamination guard blocks system noise on guarded domain brain (422), allows with force=true, and allows clean CAD fact
        let blocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("Content-Type", "application/json")
                    .header("x-locira-brain", "cad")
                    .body(Body::from(
                        json!({
                            "title": "AMDMIGraphX 2.12.0 GPU hang",
                            "content": "ROCm gfx1201 kernel hang on host"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let clean_cad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("Content-Type", "application/json")
                    .header("x-locira-brain", "cad")
                    .body(Body::from(
                        json!({
                            "title": "CadQuery face selector",
                            "content": "Use tag/select on flat sketches instead of >Z."
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(clean_cad.status(), StatusCode::OK);
        let clean_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(clean_cad.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(clean_json["brain_id"], json!("cad"));
        assert_eq!(clean_json["brain_name"], json!("CAD Brain"));

        let forced = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("Content-Type", "application/json")
                    .header("x-locira-brain", "cad")
                    .body(Body::from(
                        json!({
                            "title": "PROBE: target test",
                            "content": "testing brain targeting",
                            "force": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forced.status(), StatusCode::OK);

        // Scan noise dry-run finds PROBE: target test, then clean removes it
        let dry_scan = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/brains/cad/scan-noise")
                    .header("Content-Type", "application/json")
                    .body(Body::from(json!({ "dry_run": true }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dry_scan.status(), StatusCode::OK);
        let dry_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(dry_scan.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(dry_json["count"], json!(1));

        let clean_scan = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/brains/cad/scan-noise")
                    .header("Content-Type", "application/json")
                    .body(Body::from(json!({ "dry_run": false }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(clean_scan.status(), StatusCode::OK);

        // Remember a bio fact in inactive brain
        let bio_rem = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("Content-Type", "application/json")
                    .header("x-locira-brain", "bio")
                    .body(Body::from(
                        json!({
                            "title": "PCR annealing temperature",
                            "content": "Typically 55-65C depending on primer Tm."
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bio_rem.status(), StatusCode::OK);

        // Dream active brains ONLY: bio is inactive so must NOT be in active_brains and skipped_inactive >= 1
        let dream_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/dream/run-active")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dream_res.status(), StatusCode::OK);
        let dream_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(dream_res.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        let active_arr = dream_json["active_brains"].as_array().unwrap();
        assert!(active_arr.contains(&json!("cad")));
        assert!(!active_arr.contains(&json!("bio")));
        assert!(dream_json["skipped_inactive"].as_u64().unwrap() >= 1);

        // Merge cad + bio into a new brain "combined-lab"
        let merge_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/brains/merge")
                    .header("Content-Type", "application/json")
                    .body(Body::from(
                        json!({
                            "source_brain_ids": ["cad", "bio"],
                            "create_new_name": "Combined Lab",
                            "create_new_description": "Merged CAD + Bio",
                            "trust_graduated": true,
                            "delete_sources": false
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(merge_res.status(), StatusCode::OK);
        let merge_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(merge_res.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(merge_json["target_brain_id"], json!("combined-lab"));
        assert_eq!(merge_json["imported"], json!(2));

        // Delete bio permanently (delete_files=true)
        let del_perm = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/v1/brains/bio?delete_files=true")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_perm.status(), StatusCode::OK);
        assert!(!bio_path.exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn post_remember_emits_memory_created_with_layer_metadata() {
        let base = std::env::temp_dir().join(format!("locira_rem_tel_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj_alpha");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(
            DualBrainStore::init_project(&home, &proj, "Alpha Project", None).unwrap(),
        );
        let puid = store.project_uid.clone().unwrap();
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let (tx, mut rx) = broadcast::channel(64);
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

        // 1. Project-scoped remember
        let res_proj = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("Content-Type", "application/json")
                    .body(Body::from(
                        json!({
                            "title": "Alpha Rule",
                            "content": "Always verify layer metadata.",
                            "permanent": false
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_proj.status(), StatusCode::OK);
        let body_proj: Value = serde_json::from_slice(
            &axum::body::to_bytes(res_proj.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        let ev_proj_raw = tokio::time::timeout(std::time::Duration::from_secs(1), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let ev_proj: Value = serde_json::from_str(&ev_proj_raw).unwrap();
        assert_eq!(ev_proj["type"], json!("memory_created"));
        assert_eq!(ev_proj["item_id"], body_proj["id"]);
        assert_eq!(ev_proj["item_uid"], body_proj["uid"]);
        assert_eq!(ev_proj["store_target"], json!("project"));
        assert_eq!(ev_proj["project_uid"], json!(puid));
        assert_eq!(ev_proj["project_name"], json!("Alpha Project"));

        // 2. Permanent-scoped remember
        let res_perm = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/remember")
                    .header("Content-Type", "application/json")
                    .body(Body::from(
                        json!({
                            "title": "Global Fact",
                            "content": "Permanent layer test.",
                            "permanent": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_perm.status(), StatusCode::OK);
        let body_perm: Value = serde_json::from_slice(
            &axum::body::to_bytes(res_perm.into_body(), 1_000_000).await.unwrap(),
        )
        .unwrap();
        let ev_perm_raw = tokio::time::timeout(std::time::Duration::from_secs(1), rx.recv())
            .await
            .unwrap()
            .unwrap();
        let ev_perm: Value = serde_json::from_str(&ev_perm_raw).unwrap();
        assert_eq!(ev_perm["type"], json!("memory_created"));
        assert_eq!(ev_perm["item_id"], body_perm["id"]);
        assert_eq!(ev_perm["item_uid"], body_perm["uid"]);
        assert_eq!(ev_perm["store_target"], json!("permanent"));
        assert!(ev_perm.get("project_uid").is_none());
        assert!(ev_perm.get("project_name").is_none());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn p0_security_cors_host_lan_pairing_and_tls() {
        let base = std::env::temp_dir().join(format!("locira_p0_sec_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj, "sec-proj", None).unwrap());
        let infer = Arc::new(locira_infer_onnx::CpuInferenceProvider::new(&home));
        let researcher = Arc::new(LeadResearcher::new(store.clone(), infer, store.config.read().clone()));
        let (tx, _rx) = broadcast::channel(64);
        let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });

        let app_state = AppState {
            store,
            researcher,
            telemetry_tx: tx,
            telemetry_sink: tel,
        };

        // 1. Default loopback server blocks cross-origin GET & POST + DNS rebinding Host
        let app = build_router(app_state.clone());

        let evil_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items")
                    .header("origin", "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(evil_get.status(), StatusCode::FORBIDDEN);
        assert!(evil_get.headers().get("access-control-allow-origin").is_none());

        let evil_post = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/recall")
                    .header("origin", "https://evil.example")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"query":"hi"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(evil_post.status(), StatusCode::FORBIDDEN);

        let evil_host = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items")
                    .header("host", "rebind.attacker.example:8777")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(evil_host.status(), StatusCode::FORBIDDEN);

        // 2. LAN mode: unpaired non-loopback fails 401, pairing unlocks, rate-limit works, admin remains loopback-only
        let srv_lan = ServerState::with_auth(app_state, true, true);
        srv_lan.auth.allow_lan_host("192.168.1.50", 8777, Some(8778));
        let lan_app = build_router_from_server(srv_lan.clone());

        let lan_peer: SocketAddr = "192.168.1.50:54321".parse().unwrap();
        let brute_peer: SocketAddr = "192.168.1.99:54321".parse().unwrap();

        let mut req_unauth = Request::builder()
            .uri("/v1/viewer/items")
            .header("host", "192.168.1.50:8778")
            .body(Body::empty())
            .unwrap();
        req_unauth.extensions_mut().insert(axum::extract::ConnectInfo(lan_peer));
        assert_eq!(lan_app.clone().oneshot(req_unauth).await.unwrap().status(), StatusCode::UNAUTHORIZED);

        // Loopback-only /v1/auth/code blocked from LAN
        let mut req_code_lan = Request::builder()
            .method("POST")
            .uri("/v1/auth/code")
            .header("host", "192.168.1.50:8778")
            .body(Body::empty())
            .unwrap();
        req_code_lan.extensions_mut().insert(axum::extract::ConnectInfo(lan_peer));
        assert_eq!(lan_app.clone().oneshot(req_code_lan).await.unwrap().status(), StatusCode::FORBIDDEN);

        // Public /v1/health succeeds from LAN
        let mut req_health = Request::builder()
            .uri("/v1/health")
            .header("host", "192.168.1.50:8778")
            .body(Body::empty())
            .unwrap();
        req_health.extensions_mut().insert(axum::extract::ConnectInfo(lan_peer));
        assert_eq!(lan_app.clone().oneshot(req_health).await.unwrap().status(), StatusCode::OK);

        // Issue code from loopback
        let code_res = lan_app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/auth/code")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(code_res.status(), StatusCode::OK);
        let code_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(code_res.into_body(), 100_000).await.unwrap(),
        )
        .unwrap();
        let code = code_json["code"].as_str().unwrap().to_string();

        // 5 bad attempts -> 6th returns 429 Too Many Requests
        for _ in 0..5 {
            let mut bad = Request::builder()
                .method("POST")
                .uri("/v1/auth/pair")
                .header("host", "192.168.1.50:8778")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"code":"000000"}"#))
                .unwrap();
            bad.extensions_mut().insert(axum::extract::ConnectInfo(brute_peer));
            let st = lan_app.clone().oneshot(bad).await.unwrap().status();
            assert_eq!(st, StatusCode::UNAUTHORIZED);
        }
        let mut locked = Request::builder()
            .method("POST")
            .uri("/v1/auth/pair")
            .header("host", "192.168.1.50:8778")
            .header("content-type", "application/json")
            .body(Body::from(json!({"code": code}).to_string()))
            .unwrap();
        locked.extensions_mut().insert(axum::extract::ConnectInfo(brute_peer));
        assert_eq!(lan_app.clone().oneshot(locked).await.unwrap().status(), StatusCode::TOO_MANY_REQUESTS);

        // Valid pair from Quest LAN IP succeeds and sets cookie + bearer token
        let mut pair_req = Request::builder()
            .method("POST")
            .uri("/v1/auth/pair")
            .header("host", "192.168.1.50:8778")
            .header("content-type", "application/json")
            .body(Body::from(json!({"code": code, "name": "Quest 3"}).to_string()))
            .unwrap();
        pair_req.extensions_mut().insert(axum::extract::ConnectInfo(lan_peer));
        let pair_res = lan_app.clone().oneshot(pair_req).await.unwrap();
        assert_eq!(pair_res.status(), StatusCode::OK);
        let pair_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(pair_res.into_body(), 100_000).await.unwrap(),
        )
        .unwrap();
        let tok = pair_json["token"].as_str().unwrap().to_string();
        let dev_id = pair_json["device_id"].as_str().unwrap().to_string();

        // Authenticated LAN request succeeds
        let mut authed = Request::builder()
            .uri("/v1/viewer/items")
            .header("host", "192.168.1.50:8778")
            .header("authorization", format!("Bearer {tok}"))
            .body(Body::empty())
            .unwrap();
        authed.extensions_mut().insert(axum::extract::ConnectInfo(lan_peer));
        assert_eq!(lan_app.clone().oneshot(authed).await.unwrap().status(), StatusCode::OK);

        // Apply-patch remains loopback-only even when authenticated from LAN
        let mut lan_patch = Request::builder()
            .method("POST")
            .uri("/v1/dream/proposals/1/apply-patch")
            .header("host", "192.168.1.50:8778")
            .header("authorization", format!("Bearer {tok}"))
            .body(Body::empty())
            .unwrap();
        lan_patch.extensions_mut().insert(axum::extract::ConnectInfo(lan_peer));
        assert_eq!(lan_app.clone().oneshot(lan_patch).await.unwrap().status(), StatusCode::FORBIDDEN);

        // Revoking device immediately rejects further LAN requests
        let rev = lan_app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/v1/auth/devices/{dev_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rev.status(), StatusCode::OK);

        let mut after_rev = Request::builder()
            .uri("/v1/viewer/items")
            .header("host", "192.168.1.50:8778")
            .header("authorization", format!("Bearer {tok}"))
            .body(Body::empty())
            .unwrap();
        after_rev.extensions_mut().insert(axum::extract::ConnectInfo(lan_peer));
        assert_eq!(lan_app.clone().oneshot(after_rev).await.unwrap().status(), StatusCode::UNAUTHORIZED);

        // 3. Self-signed TLS cert generation produces valid rustls ServerConfig and 0600 key
        let tls_art = tls::ensure_self_signed_tls(&home, &["192.168.1.50".parse().unwrap()]).unwrap();
        assert_eq!(tls_art.fingerprint_sha256.len(), 64);
        assert!(home.join("tls/cert.pem").exists());
        assert!(home.join("tls/key.pem").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn models_discover_probe_test_and_multilayer_memory_delete_restore() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        // 1. Spawn a mock Ollama-compatible server on an ephemeral loopback port
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_port = listener.local_addr().unwrap().port();
        let mock_origin = format!("http://127.0.0.1:{mock_port}");
        let mock_handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let Ok(n) = sock.read(&mut buf).await else { return; };
                    if n == 0 { return; }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first = req.lines().next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let path = parts.next().unwrap_or("/");
                    let (status, body) = match (method, path) {
                        ("GET", "/api/tags") => (
                            200,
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
                            json!({ "data": [{ "id": "qwen2.5:7b", "owned_by": "library" }] }).to_string(),
                        ),
                        ("POST", "/v1/chat/completions") => (
                            200,
                            json!({ "choices": [{ "message": { "content": "OK" } }] }).to_string(),
                        ),
                        ("POST", "/v1/embeddings") => (
                            200,
                            json!({ "data": [{ "embedding": [0.1, 0.2, 0.3] }] }).to_string(),
                        ),
                        ("POST", "/v1/rerank") => (
                            200,
                            json!({ "results": [{ "index": 0, "relevance_score": 0.91 }] }).to_string(),
                        ),
                        _ => (404, "{}".to_string()),
                    };
                    let reason = if status == 200 { "OK" } else { "Not Found" };
                    let raw = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(raw.as_bytes()).await;
                });
            }
        });

        let base = std::env::temp_dir().join(format!("locira_models_del_test_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let proj_a = base.join("proj-a");
        let proj_b = base.join("proj-b");
        std::fs::create_dir_all(&proj_a).unwrap();
        std::fs::create_dir_all(&proj_b).unwrap();

        let store = Arc::new(DualBrainStore::init_project(&home, &proj_a, "proj-a", None).unwrap());
        let infer = Arc::new(CpuInferenceProvider::new(&home));
        let researcher = Arc::new(LeadResearcher::new(store.clone(), infer.clone(), store.config.read().clone()));
        let (tx, _) = broadcast::channel(64);
        let app = build_router(AppState {
            store: store.clone(),
            researcher,
            telemetry_tx: tx.clone(),
            telemetry_sink: Arc::new(BroadcastTelemetrySink { tx }),
        });

        // 2. Register secondary project layer proj-b and store a memory inside it
        let store_b = DualBrainStore::init_project(&home, &proj_b, "proj-b", None).unwrap();
        let proj_b_uid = store_b.project_uid.clone().unwrap();
        let (_t_b, _id_b, uid_b, _r_b) = store_b
            .remember(
                &RememberRequest {
                    kind: ItemKind::Fact,
                    modality: Modality::Text,
                    origin: Origin::UserExplicit,
                    title: "Secondary Layer Secret Note".into(),
                    content: "Stored inside proj-b.".into(),
                    permanent: false,
                    topic_path: None,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: false,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: vec![],
                    region_override: None,
                    metadata_json: None,
                },
                None,
                None,
            )
            .unwrap();
        drop(store_b);
        store
            .register_project(&ProjectEntry {
                uid: proj_b_uid.clone(),
                name: "proj-b".to_string(),
                root_path: proj_b.to_string_lossy().to_string(),
                summary: None,
                tags: Vec::new(),
                created_at: 1,
                last_active: 1,
            })
            .unwrap();

        // 3. Test /v1/models/discover with extra_endpoints pointing to mock server
        let disc_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/models/discover")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "extra_endpoints": [mock_origin] }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(disc_res.status(), StatusCode::OK);
        let disc_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(disc_res.into_body(), 200_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(disc_json["ok"], json!(true));
        let found = disc_json["endpoints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["origin"] == json!(mock_origin))
            .expect("mock Ollama endpoint should be discovered");
        assert_eq!(found["server_kind"], json!("ollama"));
        assert_eq!(found["api_type"], json!("ollama_openai_compatible"));

        // 4. Test /v1/models/probe
        let probe_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/models/probe")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "endpoint": format!("{mock_origin}/v1") }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(probe_res.status(), StatusCode::OK);
        let probe_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(probe_res.into_body(), 200_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(probe_json["ok"], json!(true));
        assert_eq!(probe_json["server_kind"], json!("ollama"));

        // 5. Test /v1/models/test for chat, embed, rerank
        for (role, model, expected_substr) in [
            ("chat", "qwen2.5:7b", "OK"),
            ("embed", "nomic-embed-text:latest", "3d vector"),
            ("rerank", "bge-reranker-v2-m3", "0.910"),
        ] {
            let tst_res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/v1/models/test")
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({
                                "role": role,
                                "provider": "auto",
                                "api_base": format!("{mock_origin}/v1"),
                                "model": model
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(tst_res.status(), StatusCode::OK);
            let tst_json: Value = serde_json::from_slice(
                &axum::body::to_bytes(tst_res.into_body(), 200_000).await.unwrap(),
            )
            .unwrap();
            assert_eq!(tst_json["ok"], json!(true), "role={role} failed: {tst_json}");
            assert!(
                tst_json["sample"]
                    .as_str()
                    .unwrap_or("")
                    .contains(expected_substr),
                "role={role} sample mismatch: {tst_json}"
            );
        }

        // 6. Test multi-layer DELETE (soft) -> RESTORE -> DELETE (hard) on secondary layer proj-b
        let layers_hdr = format!("permanent,{proj_b_uid}");
        let del_soft = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/v1/memory/{uid_b}"))
                    .header("x-locira-layers", &layers_hdr)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_soft.status(), StatusCode::OK);
        let del_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(del_soft.into_body(), 100_000).await.unwrap(),
        )
        .unwrap();
        assert_eq!(del_json["ok"], json!(true));
        assert_eq!(del_json["report"]["uid"], json!(uid_b));

        // Confirm it is gone from viewer/items with those layers
        let items_after = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/viewer/items?limit=100")
                    .header("x-locira-layers", &layers_hdr)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let items_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(items_after.into_body(), 200_000).await.unwrap(),
        )
        .unwrap();
        assert!(
            !items_json["items"].as_array().unwrap().iter().any(|i| i["uid"] == json!(uid_b)),
            "soft-deleted item should not appear in viewer/items"
        );

        // Restore via multi-layer POST /v1/memory/{uid}/restore
        let restore_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/memory/{uid_b}/restore"))
                    .header("x-locira-layers", &layers_hdr)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(restore_res.status(), StatusCode::OK);

        // Hard delete permanently
        let del_hard = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/v1/memory/{uid_b}?hard=true"))
                    .header("x-locira-layers", &layers_hdr)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_hard.status(), StatusCode::OK);
        let hard_restore = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/v1/memory/{uid_b}/restore"))
                    .header("x-locira-layers", &layers_hdr)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(hard_restore.status(), StatusCode::NOT_FOUND);

        // 7. Verify UI assets are embedded & served cleanly
        let idx_res = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(idx_res.status(), StatusCode::OK);
        let idx_html = String::from_utf8(
            axum::body::to_bytes(idx_res.into_body(), 200_000).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(idx_html.contains("js/hud/model_picker.js"));
        assert!(idx_html.contains("popDeleteQuick"));

        let mp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/js/hud/model_picker.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mp_res.status(), StatusCode::OK);

        mock_handle.abort();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn saved_defaults_survive_factory_reset_and_trainer_defaults_roundtrip() {
        let base = std::env::temp_dir().join(format!(
            "locira_srv_saved_defaults_{}",
            uuid::Uuid::now_v7()
        ));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store =
            Arc::new(DualBrainStore::init_project(&home, &proj, "saved-def", None).unwrap());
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

        // Patch settings and save as persistent user default template
        let patch_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"recall.default_token_budget":4750,"sleep.provider":"switchgear","sleep.model":"qwen-local","sleep.api_base":"http://127.0.0.1:8899/v1"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(patch_res.status(), StatusCode::OK);

        let save_res = app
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
        assert_eq!(save_res.status(), StatusCode::OK);
        let save_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(save_res.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(save_json["_saved_as_default"], json!(true));
        assert_eq!(save_json["_has_saved_default"], json!(true));
        assert!(home.join("defaults").join("config.toml").is_file());

        // Factory reset clears active config but preserves saved default template
        let reset_factory_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings/reset")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reset_factory_res.status(), StatusCode::OK);
        let rf_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(reset_factory_res.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(rf_json["_reset_mode"], json!("factory"));
        assert_eq!(rf_json["_has_saved_default"], json!(true));
        assert_eq!(rf_json["recall.default_token_budget"], json!(3500));

        // Reset mode="saved" restores from defaults/config.toml
        let reset_saved_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/settings/reset")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"mode":"saved"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reset_saved_res.status(), StatusCode::OK);
        let rs_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(reset_saved_res.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(rs_json["_reset_mode"], json!("saved"));
        assert_eq!(rs_json["recall.default_token_budget"], json!(4750));
        assert_eq!(rs_json["sleep.model"], json!("qwen-local"));

        // Trainer defaults GET (pre-populated from saved sleep loopback model), POST, DELETE
        let tr_get_init = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/trainer/defaults")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tr_get_init.status(), StatusCode::OK);
        let tr_init_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(tr_get_init.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(tr_init_json["has_saved_defaults"], json!(false));
        assert_eq!(tr_init_json["defaults"]["endpoint"], json!("http://127.0.0.1:8899/v1"));
        assert_eq!(tr_init_json["defaults"]["model"], json!("qwen-local"));

        let tr_post = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/trainer/defaults")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"endpoint":"http://127.0.0.1:11434/v1","model":"qwen3:8b","research_profile":"creative","temperature":0.7,"top_k":64,"study_minutes":15}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tr_post.status(), StatusCode::OK);
        let tr_post_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(tr_post.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(tr_post_json["saved"], json!(true));
        assert_eq!(tr_post_json["defaults"]["model"], json!("qwen3:8b"));
        assert_eq!(tr_post_json["defaults"]["top_k"], json!(64));

        // Clear optional sampling field back to null (Auto)
        let tr_clear = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/trainer/defaults")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"top_k":null}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tr_clear.status(), StatusCode::OK);
        let tr_clear_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(tr_clear.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert!(tr_clear_json["defaults"]["top_k"].is_null());

        let tr_status = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/trainer/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tr_status.status(), StatusCode::OK);
        let tr_st_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(tr_status.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(tr_st_json["has_saved_defaults"], json!(true));
        assert_eq!(tr_st_json["defaults"]["model"], json!("qwen3:8b"));

        let tr_del = app
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/v1/trainer/defaults")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tr_del.status(), StatusCode::OK);
        let tr_del_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(tr_del.into_body(), 1_000_000)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(tr_del_json["reset"], json!(true));
        assert_eq!(tr_del_json["has_saved_defaults"], json!(false));

        let _ = std::fs::remove_dir_all(&base);
    }
}
