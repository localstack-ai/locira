use crate::*;
use locira_core::brains::user_home_dir;
use locira_setup::{
    apply_setup_plan, build_setup_plan, default_locira_bin, hardware_probe, install_single_agent,
    list_agent_statuses, load_integrations, service, test_single_agent, uninstall_single_agent,
    SetupOptions,
};

#[derive(Debug, Deserialize, Default)]
pub(crate) struct SetupBody {
    pub(crate) profile: Option<String>,
    pub(crate) clients: Option<Vec<String>>,
    #[serde(default = "default_true")]
    pub(crate) all_detected: bool,
    #[serde(default)]
    pub(crate) install_service: bool,
    #[serde(default)]
    pub(crate) enable_service_now: bool,
    #[serde(default)]
    pub(crate) dry_run: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct SetupTestBody {
    pub(crate) client_id: Option<String>,
}

fn setup_opts_from_body(st: &ServerState, body: SetupBody, force_dry: bool) -> SetupOptions {
    let project_root = st
        .default
        .store
        .project_dir
        .as_deref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    SetupOptions {
        locira_home: st.primary_home.clone(),
        user_home: user_home_dir(),
        project_root,
        locira_bin: default_locira_bin(),
        profile: body.profile,
        clients: body.clients,
        all_detected: body.all_detected,
        install_service: body.install_service,
        enable_service_now: body.enable_service_now,
        dry_run: force_dry || body.dry_run,
    }
}

pub(crate) async fn get_setup_status(State(st): State<ServerState>) -> impl IntoResponse {
    let uh = user_home_dir();
    let project_root = st
        .default
        .store
        .project_dir
        .as_deref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    let cfg = st.default.store.config.read().clone();
    let integrations = load_integrations(&st.primary_home);
    let svc = service::service_status(&st.primary_home, &uh);
    let agents = list_agent_statuses(&st.primary_home, &uh, project_root.as_deref())
        .unwrap_or_default();
    let detected_count = agents.iter().filter(|a| a.detected).count();
    let configured_count = agents.iter().filter(|a| a.configured).count();

    Json(json!({
        "ok": true,
        "profile": cfg.inference.profile,
        "embed_model": cfg.inference.embed_model,
        "rerank_model": cfg.inference.rerank_model,
        "visual_model": cfg.inference.visual_model,
        "first_run": integrations.integrations.is_empty() && configured_count == 0,
        "detected_agents": detected_count,
        "configured_agents": configured_count,
        "service": svc,
        "integrations": integrations.integrations,
    }))
}

pub(crate) async fn get_setup_hardware(State(st): State<ServerState>) -> impl IntoResponse {
    Json(hardware_probe(&st.primary_home))
}

pub(crate) async fn post_setup_plan(
    State(st): State<ServerState>,
    Json(body): Json<SetupBody>,
) -> impl IntoResponse {
    let opts = setup_opts_from_body(&st, body, true);
    match build_setup_plan(&opts) {
        Ok(plan) => Json(json!({ "ok": true, "plan": plan })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_setup_apply(
    State(st): State<ServerState>,
    Json(body): Json<SetupBody>,
) -> impl IntoResponse {
    let opts = setup_opts_from_body(&st, body, false);
    match apply_setup_plan(&opts) {
        Ok(rep) => {
            if let Ok(reloaded) = LociraConfig::load_or_default(&st.primary_home.join("config.toml")) {
                st.default.store.config.write().inference = reloaded.inference;
            }
            Json(json!({ "ok": true, "report": rep })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_setup_test(
    State(st): State<ServerState>,
    Json(body): Json<SetupTestBody>,
) -> impl IntoResponse {
    let uh = user_home_dir();
    let project_root = st
        .default
        .store
        .project_dir
        .as_deref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    let bin = default_locira_bin();
    let mut results = Vec::new();
    if let Some(cid) = body.client_id {
        match test_single_agent(&st.primary_home, &uh, project_root.as_deref(), &cid, &bin) {
            Ok(r) => results.push(r),
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    } else if let Ok(all) = list_agent_statuses(&st.primary_home, &uh, project_root.as_deref()) {
        for a in all.into_iter().filter(|a| a.configured) {
            if let Ok(r) =
                test_single_agent(&st.primary_home, &uh, project_root.as_deref(), &a.id, &bin)
            {
                results.push(r);
            }
        }
    }
    let all_ok = results.iter().all(|r| r.ok);
    Json(json!({ "ok": all_ok, "results": results })).into_response()
}

pub(crate) async fn get_agents_list(State(st): State<ServerState>) -> impl IntoResponse {
    let uh = user_home_dir();
    let project_root = st
        .default
        .store
        .project_dir
        .as_deref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    match list_agent_statuses(&st.primary_home, &uh, project_root.as_deref()) {
        Ok(agents) => Json(json!({ "ok": true, "agents": agents })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_agent_install(
    State(st): State<ServerState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let uh = user_home_dir();
    let project_root = st
        .default
        .store
        .project_dir
        .as_deref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    let bin = default_locira_bin();
    match install_single_agent(&st.primary_home, &uh, project_root.as_deref(), &id, &bin) {
        Ok(rep) => Json(json!({ "ok": true, "report": rep })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_agent_uninstall(
    State(st): State<ServerState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let uh = user_home_dir();
    let project_root = st
        .default
        .store
        .project_dir
        .as_deref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    match uninstall_single_agent(&st.primary_home, &uh, project_root.as_deref(), &id) {
        Ok(files) => Json(json!({ "ok": true, "removed": files })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_agent_test(
    State(st): State<ServerState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let uh = user_home_dir();
    let project_root = st
        .default
        .store
        .project_dir
        .as_deref()
        .and_then(|d| d.parent().map(|p| p.to_path_buf()));
    let bin = default_locira_bin();
    match test_single_agent(&st.primary_home, &uh, project_root.as_deref(), &id, &bin) {
        Ok(rep) => Json(json!({ "ok": rep.ok, "report": rep })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}
