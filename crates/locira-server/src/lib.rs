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
    #[serde(skip_serializing)]
    uses_bot_chat: bool,
}

#[derive(Clone, Default, Serialize)]
struct AttentionProcessorState {
    running_now: bool,
    queue_draining: bool,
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
    attention_slot_notify: Arc<Notify>,
    attention_proc: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    poke_logs: Arc<parking_lot::RwLock<HashMap<i64, (String, i64)>>>,
    sleep_log: Arc<parking_lot::RwLock<(String, i64)>>,
    sleep_running: Arc<AtomicBool>,
    last_activity_at: Arc<AtomicI64>,
    auth: auth::AuthState,
}

impl axum::extract::FromRef<ServerState> for auth::AuthState {
    fn from_ref(st: &ServerState) -> Self {
        st.auth.clone()
    }
}

#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub lan: bool,
    pub tls: bool,
    pub tls_port: u16,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            lan: false,
            tls: false,
            tls_port: 8778,
        }
    }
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

fn startup_project_meta(base_store: &DualBrainStore) -> Option<(String, String, String)> {
    let (pdir, suid) = (
        base_store.project_dir.as_ref()?,
        base_store.project_uid.as_ref()?,
    );
    let root_path = if pdir.file_name().and_then(|s| s.to_str()) == Some(".locira") {
        pdir.parent().unwrap_or(pdir)
    } else {
        pdir.as_path()
    };
    let root_str = root_path.to_string_lossy().to_string();
    let cfg_name = base_store.config.read().project.name.clone();
    let display_name = Some(cfg_name)
        .filter(|s| {
            let t = s.trim();
            !t.is_empty() && !t.eq_ignore_ascii_case("default")
        })
        .unwrap_or_else(|| {
            root_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(suid.as_str())
                .to_string()
        });
    Some((suid.clone(), display_name, root_str))
}

#[derive(Clone)]
struct ResolvedLayers {
    brain_id: String,
    include_permanent: bool,
    base_store: Arc<DualBrainStore>,
    base_researcher: Arc<LeadResearcher>,
    projects: Vec<(String, String, String, Arc<DualBrainStore>, Arc<LeadResearcher>)>,
}

impl ResolvedLayers {
    fn active_stores(&self) -> Vec<(Option<&'static str>, &Arc<DualBrainStore>)> {
        let mut out = Vec::new();
        if self.include_permanent {
            out.push((Some("permanent"), &self.base_store));
        }
        for (_, _, _, ps, _) in &self.projects {
            out.push((Some("project"), ps));
        }
        out
    }

    fn effective_store(&self) -> &Arc<DualBrainStore> {
        self.projects
            .first()
            .map(|(_, _, _, ps, _)| ps)
            .unwrap_or(&self.base_store)
    }
}

#[derive(Clone, Default)]
struct AttentionLayerFilter {
    all: bool,
    include_permanent: bool,
    project_uids: Vec<String>,
    project_roots: Vec<String>,
    startup_uid: Option<String>,
}

impl AttentionLayerFilter {
    fn all() -> Self {
        Self {
            all: true,
            ..Default::default()
        }
    }

    fn from_layers(layers: &ResolvedLayers) -> Self {
        let mut roots = Vec::new();
        let mut uids = Vec::new();
        for (uid, _, root, _, _) in &layers.projects {
            uids.push(uid.clone());
            roots.push(root.clone());
            if let Ok(canon) = FsPath::new(root).canonicalize() {
                let cs = canon.to_string_lossy().to_string();
                if !roots.contains(&cs) {
                    roots.push(cs);
                }
            }
        }
        Self {
            all: false,
            include_permanent: layers.include_permanent,
            project_uids: uids,
            project_roots: roots,
            startup_uid: layers.base_store.project_uid.clone(),
        }
    }

    fn matches(&self, item: &AttentionItem) -> bool {
        if self.all {
            return true;
        }
        let is_proj = item.source_store.as_deref() == Some("project")
            || (item.source_store.is_none() && item.project_root.is_some());
        if !is_proj {
            return self.include_permanent;
        }
        if let Some(ref puid) = item.project_uid {
            if self.project_uids.iter().any(|u| u == puid) {
                return true;
            }
        }
        if let Some(ref proot) = item.project_root {
            if self.project_roots.iter().any(|r| r == proot) {
                return true;
            }
            if let Ok(canon) = FsPath::new(proot).canonicalize() {
                let cs = canon.to_string_lossy().to_string();
                if self.project_roots.iter().any(|r| r == &cs) {
                    return true;
                }
            }
            if proot.starts_with("/lab/") {
                if let Some(ref suid) = self.startup_uid {
                    if self.project_uids.iter().any(|u| u == suid) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl ServerState {
    fn new(default: AppState) -> Self {
        Self::with_auth(default, false, false)
    }

    fn with_auth(default: AppState, lan_enabled: bool, tls_enabled: bool) -> Self {
        let primary_home = default.store.locira_home.clone();
        let _ = load_or_init_registry(&primary_home);
        let auth = auth::AuthState::new(&primary_home, lan_enabled, tls_enabled);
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
            attention_slot_notify: Arc::new(Notify::new()),
            attention_proc: Arc::new(parking_lot::RwLock::new(AttentionProcessorState::default())),
            poke_logs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            sleep_log: Arc::new(parking_lot::RwLock::new((String::new(), 0))),
            sleep_running: Arc::new(AtomicBool::new(false)),
            last_activity_at: Arc::new(AtomicI64::new(0)),
            auth,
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

    fn resolve_project_ref(&self, headers: &HeaderMap, project_param: Option<&str>) -> Option<String> {
        let pick = project_param
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                headers
                    .get("x-locira-project")
                    .and_then(|v| v.to_str().ok())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })?;
        if pick.eq_ignore_ascii_case("none") || pick.eq_ignore_ascii_case("permanent") {
            None
        } else {
            Some(pick.to_string())
        }
    }

    fn resolve_base(
        &self,
        headers: &HeaderMap,
        brain_param: Option<&str>,
    ) -> Result<(String, Arc<DualBrainStore>, Arc<LeadResearcher>), Response> {
        let id = self.resolve_id(headers, brain_param);
        if id == "core" {
            return Ok((
                id,
                self.default.store.clone(),
                self.default.researcher.clone(),
            ));
        }
        if let Some(hit) = self.cache.read().get(&id).cloned() {
            return Ok((id, hit.store, hit.researcher));
        }
        if let Some(raw_slug) = id.strip_prefix("trainer:") {
            let slug = slugify_brain_id(raw_slug).map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response()
            })?;
            let Some(trainer_dir) = resolve_trainer_dir(&self.primary_home) else {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": "trainer directory not found" })),
                )
                    .into_response());
            };
            let bdir = trainer_dir.join("brains").join(&slug);
            let lhome = bdir.join("locira_home");
            let ws = bdir.join("workspace");
            if !ws.join(".locira").join("memory.db").is_file() {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": format!("Trainer workspace not initialized for '{slug}'") })),
                )
                    .into_response());
            }
            let (store, researcher) = self.open_trainer_store(&id, &lhome, &ws).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e })),
                )
                    .into_response()
            })?;
            return Ok((id, store, researcher));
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
            id.clone(),
            CachedBrain {
                store: store.clone(),
                researcher: researcher.clone(),
            },
        );
        Ok((id, store, researcher))
    }

    fn open_project_store(
        &self,
        brain_id: &str,
        base_store: &Arc<DualBrainStore>,
        proj: &ProjectEntry,
    ) -> Result<(Arc<DualBrainStore>, Arc<LeadResearcher>), String> {
        let cache_key = format!("{brain_id}::{}", proj.uid);
        if let Some(hit) = self.cache.read().get(&cache_key).cloned() {
            return Ok((hit.store, hit.researcher));
        }
        let proj_path = FsPath::new(&proj.root_path);
        if !proj_path.is_dir() {
            return Err(format!("Project path does not exist: {}", proj.root_path));
        }
        let store = Arc::new(
            DualBrainStore::open(&base_store.locira_home, Some(proj_path))
                .map_err(|e| e.to_string())?,
        );
        let researcher = Arc::new(
            LeadResearcher::new(
                store.clone(),
                self.default.researcher.inference(),
                store.config.read().clone(),
            )
            .with_telemetry(self.default.telemetry_sink.clone()),
        );
        self.cache.write().insert(
            cache_key,
            CachedBrain {
                store: store.clone(),
                researcher: researcher.clone(),
            },
        );
        Ok((store, researcher))
    }

    fn open_permanent_store(
        &self,
        brain_id: &str,
        base_store: &Arc<DualBrainStore>,
    ) -> Result<(Arc<DualBrainStore>, Arc<LeadResearcher>), String> {
        let cache_key = format!("{brain_id}::__permanent__");
        if let Some(hit) = self.cache.read().get(&cache_key).cloned() {
            return Ok((hit.store, hit.researcher));
        }
        let store = Arc::new(
            DualBrainStore::open(&base_store.locira_home, None).map_err(|e| e.to_string())?,
        );
        let researcher = Arc::new(
            LeadResearcher::new(
                store.clone(),
                self.default.researcher.inference(),
                store.config.read().clone(),
            )
            .with_telemetry(self.default.telemetry_sink.clone()),
        );
        self.cache.write().insert(
            cache_key,
            CachedBrain {
                store: store.clone(),
                researcher: researcher.clone(),
            },
        );
        Ok((store, researcher))
    }

    fn resolve(
        &self,
        headers: &HeaderMap,
        brain_param: Option<&str>,
    ) -> Result<(Arc<DualBrainStore>, Arc<LeadResearcher>), Response> {
        let (brain_id, base_store, base_researcher) = self.resolve_base(headers, brain_param)?;
        let raw_proj = headers
            .get("x-locira-project")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(raw) = raw_proj {
            if (raw.eq_ignore_ascii_case("permanent") || raw.eq_ignore_ascii_case("none"))
                && base_store.project_db.is_some()
            {
                if let Ok(pair) = self.open_permanent_store(&brain_id, &base_store) {
                    return Ok(pair);
                }
            }
        }
        let Some(proj_ref) = self.resolve_project_ref(headers, None) else {
            return Ok((base_store, base_researcher));
        };
        if base_store.project_uid.as_deref() == Some(proj_ref.as_str())
            || base_store
                .project_dir
                .as_ref()
                .and_then(|d| {
                    if d.file_name().and_then(|s| s.to_str()) == Some(".locira") {
                        d.parent()
                    } else {
                        Some(d.as_path())
                    }
                })
                .and_then(|p| p.to_str())
                == Some(proj_ref.as_str())
        {
            return Ok((base_store, base_researcher));
        }
        let projects = base_store.list_projects().unwrap_or_default();
        let Some(proj) = projects
            .into_iter()
            .find(|p| p.uid == proj_ref || p.root_path == proj_ref)
        else {
            return Ok((base_store, base_researcher));
        };
        match self.open_project_store(&brain_id, &base_store, &proj) {
            Ok(pair) => Ok(pair),
            Err(_) => Ok((base_store, base_researcher)),
        }
    }

    fn resolve_layers(
        &self,
        headers: &HeaderMap,
        brain_param: Option<&str>,
    ) -> Result<ResolvedLayers, Response> {
        let (brain_id, base_store, base_researcher) = self.resolve_base(headers, brain_param)?;
        let startup_meta = startup_project_meta(&base_store);
        let registered = base_store.list_projects().unwrap_or_default();

        let mut include_permanent = false;
        let mut seen_uids: HashSet<String> = HashSet::new();
        let mut projects: Vec<(String, String, String, Arc<DualBrainStore>, Arc<LeadResearcher>)> =
            Vec::new();

        let push_startup = |projects: &mut Vec<(
            String,
            String,
            String,
            Arc<DualBrainStore>,
            Arc<LeadResearcher>,
        )>,
                            seen_uids: &mut HashSet<String>| {
            if let Some((ref suid, ref sname, ref sroot)) = startup_meta {
                if seen_uids.insert(suid.clone()) {
                    projects.push((
                        suid.clone(),
                        sname.clone(),
                        sroot.clone(),
                        base_store.clone(),
                        base_researcher.clone(),
                    ));
                }
            }
        };

        let raw_layers = headers
            .get("x-locira-layers")
            .and_then(|v| v.to_str().ok())
            .map(str::trim);

        if let Some(raw) = raw_layers {
            if !raw.is_empty() && !raw.eq_ignore_ascii_case("__none__") {
                for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if tok.eq_ignore_ascii_case("permanent") {
                        include_permanent = true;
                        continue;
                    }
                    if let Some((ref suid, _, ref sroot)) = startup_meta {
                        if tok == suid || tok == sroot {
                            push_startup(&mut projects, &mut seen_uids);
                            continue;
                        }
                    }
                    if let Some(proj) = registered
                        .iter()
                        .find(|p| p.uid == tok || p.root_path == tok)
                    {
                        if seen_uids.insert(proj.uid.clone()) {
                            if let Ok((ps, pr)) =
                                self.open_project_store(&brain_id, &base_store, proj)
                            {
                                projects.push((
                                    proj.uid.clone(),
                                    proj.name.clone(),
                                    proj.root_path.clone(),
                                    ps,
                                    pr,
                                ));
                            }
                        }
                    }
                }
            }
        } else {
            include_permanent = true;
            let raw_proj = headers
                .get("x-locira-project")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match raw_proj {
                Some(raw)
                    if raw.eq_ignore_ascii_case("permanent")
                        || raw.eq_ignore_ascii_case("none") => {}
                Some(tok) => {
                    if let Some((ref suid, _, ref sroot)) = startup_meta {
                        if tok == suid || tok == sroot {
                            push_startup(&mut projects, &mut seen_uids);
                        }
                    }
                    if projects.is_empty() {
                        if let Some(proj) = registered
                            .iter()
                            .find(|p| p.uid == tok || p.root_path == tok)
                        {
                            if seen_uids.insert(proj.uid.clone()) {
                                if let Ok((ps, pr)) =
                                    self.open_project_store(&brain_id, &base_store, proj)
                                {
                                    projects.push((
                                        proj.uid.clone(),
                                        proj.name.clone(),
                                        proj.root_path.clone(),
                                        ps,
                                        pr,
                                    ));
                                }
                            }
                        }
                    }
                }
                None => {
                    push_startup(&mut projects, &mut seen_uids);
                }
            }
        }

        if brain_id.starts_with("trainer:") && projects.is_empty() {
            push_startup(&mut projects, &mut seen_uids);
        }

        Ok(ResolvedLayers {
            brain_id,
            include_permanent,
            base_store,
            base_researcher,
            projects,
        })
    }

    fn open_trainer_store(
        &self,
        cache_key: &str,
        locira_home: &FsPath,
        workspace: &FsPath,
    ) -> Result<(Arc<DualBrainStore>, Arc<LeadResearcher>), String> {
        if let Some(hit) = self.cache.read().get(cache_key).cloned() {
            return Ok((hit.store, hit.researcher));
        }
        let store = Arc::new(
            DualBrainStore::open(locira_home, Some(workspace)).map_err(|e| e.to_string())?,
        );
        let researcher = Arc::new(
            LeadResearcher::new(
                store.clone(),
                self.default.researcher.inference(),
                store.config.read().clone(),
            )
            .with_telemetry(self.default.telemetry_sink.clone()),
        );
        self.cache.write().insert(
            cache_key.to_string(),
            CachedBrain {
                store: store.clone(),
                researcher: researcher.clone(),
            },
        );
        Ok((store, researcher))
    }

    fn resolve_base_for_entry(
        &self,
        entry: &BrainEntry,
    ) -> Option<(Arc<DualBrainStore>, Arc<LeadResearcher>)> {
        if entry.id == "core" {
            return Some((
                self.default.store.clone(),
                self.default.researcher.clone(),
            ));
        }
        if let Some(hit) = self.cache.read().get(&entry.id).cloned() {
            return Some((hit.store, hit.researcher));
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
                researcher: researcher.clone(),
            },
        );
        Some((store, researcher))
    }

    fn resolve_store_for_entry(&self, entry: &BrainEntry) -> Option<Arc<DualBrainStore>> {
        self.resolve_base_for_entry(entry).map(|(s, _)| s)
    }
}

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
        .route("/v1/trainer/start", post(post_trainer_start))
        .route("/v1/trainer/stop", post(post_trainer_stop))
        .route("/v1/trainer/log", get(get_trainer_log))
        .route("/v1/trainer/models", post(post_trainer_models))
        .route("/v1/trainer/plug", post(post_trainer_plug))
        .route("/v1/trainer/import-brain", post(post_trainer_import_brain))
        .route("/v1/beliefs", get(get_beliefs))
        .route("/v1/telemetry/event", post(post_telemetry_event))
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
    p.running_now = !p.active_pokes.is_empty() || p.queue_draining;
    if let Some(first) = p.active_pokes.first() {
        p.current_poke_id = Some(first.id);
        p.current_poke_title = Some(first.title.clone());
    } else {
        p.current_poke_id = None;
        p.current_poke_title = None;
    }
}

fn try_reserve_attention_slot(
    proc_state: &Arc<parking_lot::RwLock<AttentionProcessorState>>,
    item_id: i64,
    item_title: &str,
    max_slots: usize,
    wants_bot_chat: bool,
    idle_detected: bool,
    idle_reason: &str,
) -> Option<bool> {
    let cap = max_slots.max(1);
    let mut p = proc_state.write();
    if p.active_pokes.iter().any(|r| r.id == item_id) || p.active_pokes.len() >= cap {
        return None;
    }
    let granted_bot_chat = wants_bot_chat && !p.active_pokes.iter().any(|r| r.uses_bot_chat);
    p.active_pokes.push(ActivePokeRun {
        id: item_id,
        title: item_title.to_string(),
        uses_bot_chat: granted_bot_chat,
    });
    p.active_concurrency = cap;
    p.idle_detected = idle_detected;
    p.idle_reason = idle_reason.to_string();
    sync_active_poke_fields(&mut p);
    Some(granted_bot_chat)
}

struct SlotGuard {
    proc_state: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    slot_notify: Arc<Notify>,
    item_id: i64,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        {
            let mut p = self.proc_state.write();
            p.active_pokes.retain(|r| r.id != self.item_id);
            sync_active_poke_fields(&mut p);
        }
        self.slot_notify.notify_waiters();
    }
}

struct QueueDrainGuard {
    proc_state: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    slot_notify: Arc<Notify>,
}

impl Drop for QueueDrainGuard {
    fn drop(&mut self) {
        {
            let mut p = self.proc_state.write();
            p.queue_draining = false;
            sync_active_poke_fields(&mut p);
        }
        self.slot_notify.notify_waiters();
    }
}

const MAX_LIVE_LOG_BYTES: usize = 262_144;

fn append_bounded_log(buf: &mut String, chunk: &str, max_bytes: usize) {
    buf.push_str(chunk);
    if buf.len() > max_bytes {
        let mut drop_idx = buf.len() - max_bytes;
        while drop_idx < buf.len() && !buf.is_char_boundary(drop_idx) {
            drop_idx += 1;
        }
        buf.drain(..drop_idx);
    }
}

fn append_sleep_log(sleep_log: &Arc<parking_lot::RwLock<(String, i64)>>, line: &str) {
    let ts = now_unix_ts();
    let mut g = sleep_log.write();
    append_bounded_log(&mut g.0, line, MAX_LIVE_LOG_BYTES);
    if !line.ends_with('\n') {
        append_bounded_log(&mut g.0, "\n", MAX_LIVE_LOG_BYTES);
    }
    g.1 = ts;
}

fn reset_sleep_log(sleep_log: &Arc<parking_lot::RwLock<(String, i64)>>, header: &str) {
    let ts = now_unix_ts();
    let mut g = sleep_log.write();
    g.0.clear();
    append_bounded_log(&mut g.0, header, MAX_LIVE_LOG_BYTES);
    if !header.ends_with('\n') {
        append_bounded_log(&mut g.0, "\n", MAX_LIVE_LOG_BYTES);
    }
    g.1 = ts;
}

async fn dispatch_and_log_poke(
    item: &locira_core::types::AttentionItem,
    task_cfg: &locira_core::config::AttentionSection,
    poke_logs: &Arc<parking_lot::RwLock<HashMap<i64, (String, i64)>>>,
    store: &DualBrainStore,
) -> locira_core::types::AttentionDispatchResult {
    let item_id = item.id;
    let log_dir = store.locira_home.join("logs");
    let home_str = store.locira_home.to_string_lossy().into_owned();
    let mut extra_env = vec![
        ("LOCIRA_HOME".to_string(), home_str.clone()),
        ("LOCIRA_HOME_OVERRIDE".to_string(), home_str),
    ];
    if let Some(ref pdir) = store.project_dir {
        let proot = if pdir.file_name().and_then(|s| s.to_str()) == Some(".locira") {
            pdir.parent().unwrap_or(pdir)
        } else {
            pdir.as_path()
        };
        let pstr = proot.to_string_lossy().into_owned();
        extra_env.push(("LOCIRA_PROJECT_ROOT".to_string(), pstr.clone()));
        extra_env.push(("LOCIRA_PROJECT_ROOT_OVERRIDE".to_string(), pstr));
    }
    let start_hdr = format!(
        "[Started #{} · executor={}] {}\n\n",
        item.id, task_cfg.executor, item.title
    );
    {
        let mut g = poke_logs.write();
        g.insert(item_id, (start_hdr, now_unix_ts()));
    }
    let logs_cb = poke_logs.clone();
    let cb: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |chunk: &str| {
        let mut g = logs_cb.write();
        let entry = g.entry(item_id).or_insert_with(|| (String::new(), 0));
        append_bounded_log(&mut entry.0, chunk, MAX_LIVE_LOG_BYTES);
        entry.1 = now_unix_ts();
    });
    let res =
        dispatch_poke_with_log_and_env(item, task_cfg, false, Some(cb), Some(&extra_env)).await;
    let snapshot = {
        let mut g = poke_logs.write();
        let entry = g.entry(item_id).or_insert_with(|| (String::new(), 0));
        let footer = match &res.error {
            Some(err) => format!("\n[Finished: launched={}, error={}]\n", res.launched, err),
            None => format!("\n[Finished: launched={}, ok]\n", res.launched),
        };
        append_bounded_log(&mut entry.0, &footer, MAX_LIVE_LOG_BYTES);
        entry.1 = now_unix_ts();
        entry.0.clone()
    };
    if std::fs::create_dir_all(&log_dir).is_ok() {
        let tmp = log_dir.join(format!("poke-{item_id}.log.tmp"));
        let dst = log_dir.join(format!("poke-{item_id}.log"));
        if std::fs::write(&tmp, snapshot.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &dst);
        }
    }
    res
}

#[allow(clippy::too_many_arguments)]
async fn run_attention_batch(
    store: Arc<DualBrainStore>,
    telemetry_sink: Arc<dyn TelemetrySink>,
    proc_state: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    poke_logs: Arc<parking_lot::RwLock<HashMap<i64, (String, i64)>>>,
    slot_notify: Arc<Notify>,
    sleep_running: Arc<AtomicBool>,
    last_activity_at: Arc<AtomicI64>,
    limit: usize,
    ignore_quiet_hours: bool,
    specific_poke_id: Option<i64>,
    manual_queue: bool,
    layer_filter: AttentionLayerFilter,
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
    let eff_concurrency = if manual_queue || specific_poke_id.is_some() {
        att_cfg
            .idle_max_concurrent
            .max(att_cfg.max_concurrent)
            .clamp(1, 8)
    } else {
        effective_attention_concurrency(&att_cfg, idle_detected, false)
    };

    let _drain_guard = if specific_poke_id.is_none() {
        let mut p = proc_state.write();
        if p.queue_draining {
            return 0;
        }
        p.queue_draining = true;
        p.active_concurrency = eff_concurrency;
        p.idle_detected = idle_detected;
        p.idle_reason = idle_reason.clone();
        sync_active_poke_fields(&mut p);
        Some(QueueDrainGuard {
            proc_state: proc_state.clone(),
            slot_notify: slot_notify.clone(),
        })
    } else {
        None
    };

    if specific_poke_id.is_none() {
        let _ = store.scan_attention_pokes();
    }
    let default_aut = AutonomyLevel::from_str(&att_cfg.default_autonomy);

    let effective_limit = if specific_poke_id.is_some() {
        1
    } else if manual_queue {
        limit.clamp(1, 200)
    } else {
        limit.clamp(1, 20)
    };
    let due: Vec<_> = if let Some(target_id) = specific_poke_id {
        store
            .get_attention_poke(target_id)
            .ok()
            .flatten()
            .into_iter()
            .filter(|it| it.status != AttentionStatus::Done)
            .collect()
    } else if manual_queue {
        store
            .queued_attention_pokes(effective_limit)
            .unwrap_or_default()
            .into_iter()
            .filter(|it| layer_filter.matches(it))
            .collect()
    } else {
        store
            .pending_attention_pokes(effective_limit, !ignore_quiet_hours, false)
            .unwrap_or_default()
            .into_iter()
            .filter(|it| layer_filter.matches(it))
            .collect()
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

    for mut item in due.into_iter().take(effective_limit) {
        if specific_poke_id.is_some()
            && item.kind != AttentionKind::DiscoveryShare
            && item.autonomy.unwrap_or(default_aut) == AutonomyLevel::Notify
        {
            item.autonomy = Some(AutonomyLevel::Propose);
        }
        let eff_autonomy = item.autonomy.unwrap_or(default_aut);
        if !manual_queue
            && specific_poke_id.is_none()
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
                if p.active_pokes.is_empty() {
                    p.current_poke_id = Some(item.id);
                    p.current_poke_title = Some(item.title.clone());
                }
            }
            let _ = store.mark_attention_poked(item.id);
            handled += 1;
            last_msg = format!("Notified #{}: {}", item.id, item.title);
        }
    }

    if !auto_items.is_empty() {
        let force_in_flight = manual_queue || specific_poke_id.is_some();
        let wants_bot_chat = att_cfg.executor == "hermes"
            && att_cfg.hermes_desktop
            && att_cfg
                .hermes_session_mode
                .trim()
                .eq_ignore_ascii_case("bot_chat");
        let mut join_set = JoinSet::new();
        for item in auto_items {
            let granted_bot_chat = loop {
                let notified = slot_notify.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                if proc_state
                    .read()
                    .active_pokes
                    .iter()
                    .any(|r| r.id == item.id)
                {
                    break None;
                }
                if let Some(granted) = try_reserve_attention_slot(
                    &proc_state,
                    item.id,
                    &item.title,
                    eff_concurrency,
                    wants_bot_chat,
                    idle_detected,
                    &idle_reason,
                ) {
                    break Some(granted);
                }
                notified.await;
            };
            let Some(granted_bot_chat) = granted_bot_chat else {
                continue;
            };
            let store_task = store.clone();
            let proc_task = proc_state.clone();
            let poke_logs_task = poke_logs.clone();
            let slot_notify_task = slot_notify.clone();
            let mut task_cfg = att_cfg.clone();
            if wants_bot_chat && !granted_bot_chat {
                task_cfg.hermes_session_mode = "per_poke".into();
            }
            join_set.spawn(async move {
                let _slot_guard = SlotGuard {
                    proc_state: proc_task,
                    slot_notify: slot_notify_task,
                    item_id: item.id,
                };
                if let Ok(true) =
                    store_task.mark_attention_in_flight_with_options(item.id, force_in_flight)
                {
                    let res =
                        dispatch_and_log_poke(&item, &task_cfg, &poke_logs_task, &store_task)
                            .await;
                    let _ = store_task.finish_attention_dispatch(item.id, &res);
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
    serve_with_options(host, port, state, ServeOptions::default()).await
}

pub async fn serve_with_options(
    host: &str,
    port: u16,
    state: AppState,
    opts: ServeOptions,
) -> Result<()> {
    let locira_home = state.store.locira_home.clone();
    let is_loopback_bind = matches!(host, "127.0.0.1" | "localhost" | "::1");
    let lan_enabled = opts.lan || opts.tls || !is_loopback_bind;
    let bind_host = if opts.lan && is_loopback_bind {
        "0.0.0.0"
    } else {
        host
    };
    let srv = ServerState::with_auth(state.clone(), lan_enabled, opts.tls);
    let app = build_router_from_server(srv.clone());
    let mut listener = None;
    let mut last_err = None;
    for offset in 0..=20u16 {
        let candidate_port = port.saturating_add(offset);
        let addr: SocketAddr = format!("{bind_host}:{candidate_port}").parse()?;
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
        "mcp_url": format!("http://{connect_addr}/mcp"),
        "proxy_token": srv.auth.proxy_token,
        "pid": std::process::id(),
    });
    if let Ok(()) = std::fs::create_dir_all(&locira_home) {
        let tmp_rt = locira_home.join("ui-runtime.json.tmp");
        let rt_path = locira_home.join("ui-runtime.json");
        if let Ok(raw) = serde_json::to_string_pretty(&runtime_info) {
            if std::fs::write(&tmp_rt, raw).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&tmp_rt, std::fs::Permissions::from_mode(0o600));
                }
                let _ = std::fs::rename(&tmp_rt, &rt_path);
            }
        }
    }

    let mut tls_bound_port: Option<u16> = None;
    let lan_ips = if lan_enabled || opts.tls {
        auth::detect_lan_ips()
    } else {
        Vec::new()
    };

    if opts.tls {
        let artifacts = tls::ensure_self_signed_tls(&locira_home, &lan_ips)?;
        let mut tls_listener = None;
        for offset in 0..=20u16 {
            let candidate = opts.tls_port.saturating_add(offset);
            let addr: SocketAddr = format!("0.0.0.0:{candidate}").parse()?;
            if let Ok(l) = tokio::net::TcpListener::bind(addr).await {
                tls_listener = Some(l);
                break;
            }
        }
        if let Some(tl) = tls_listener {
            let tport = tl.local_addr()?.port();
            tls_bound_port = Some(tport);
            for ip in &lan_ips {
                srv.auth.allow_lan_host(&ip.to_string(), actual_addr.port(), Some(tport));
            }
            if !is_loopback_bind {
                srv.auth.allow_lan_host(bind_host, actual_addr.port(), Some(tport));
            }
            let tls_app = app.clone();
            let tls_cfg = artifacts.server_config.clone();
            tokio::spawn(async move {
                if let Err(e) = tls::serve_tls_listener(tl, tls_cfg, tls_app).await {
                    tracing::error!("TLS server exited: {e}");
                }
            });
            for ip in &lan_ips {
                println!("Locira Quest 3 WebXR HTTPS listening on https://{ip}:{tport}");
            }
            println!(
                "TLS cert SHA-256 fingerprint: {}",
                artifacts.fingerprint_sha256
            );
        }
    } else if lan_enabled {
        for ip in &lan_ips {
            srv.auth.allow_lan_host(&ip.to_string(), actual_addr.port(), None);
        }
        if !is_loopback_bind {
            srv.auth.allow_lan_host(bind_host, actual_addr.port(), None);
        }
    }

    if lan_enabled {
        let (code, _) = srv.auth.issue_pairing_code();
        println!("LAN device pairing code (valid 5m): {code}");
        println!(
            "Tip (USB Quest 3, zero-cert & zero LAN exposure): adb reverse tcp:{0} tcp:{0} -> http://localhost:{0}",
            actual_addr.port()
        );
    }

    let _ = tls_bound_port;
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
                srv_tick.poke_logs.clone(),
                srv_tick.attention_slot_notify.clone(),
                srv_tick.sleep_running.clone(),
                srv_tick.last_activity_at.clone(),
                max_now,
                ignore_now,
                None,
                false,
                AttentionLayerFilter::all(),
            )
            .await;
        }
    });

    // Automatic Nightly Sleep & Dreaming Scheduler: checks every 300s and runs once per >=20h inside sleep.window,
    // sweeping every registered Permanent Brain AND every registered Project Brain.
    let sleep_srv = srv.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            let (sleep_cfg, cur_cfg) = {
                let guard = sleep_srv.default.store.config.read();
                (guard.sleep.clone(), guard.curiosity.clone())
            };
            if !(sleep_cfg.is_llm_enabled() || (cur_cfg.enabled && cur_cfg.dream_in_sleep)) {
                continue;
            }
            let now_ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let last_ts = sleep_srv.default.store.get_meta_i64("last_auto_sleep_at");
            if !should_run_auto_sleep(now_ts, last_ts, &sleep_cfg.window) {
                continue;
            }
            if sleep_srv
                .sleep_running
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                continue;
            }
            let _guard = BoolResetGuard(sleep_srv.sleep_running.clone());
            let _ = sleep_srv.default.store.set_meta_i64("last_auto_sleep_at", now_ts);
            reset_sleep_log(
                &sleep_srv.sleep_log,
                "[Auto-Sleep] Overnight sleep sweep started across registered brains & projects...",
            );
            let reg = load_or_init_registry(&sleep_srv.primary_home).unwrap_or_default();
            let active_ids = reg.normalized_active_brains();
            let active_entries: Vec<BrainEntry> = reg
                .brains
                .iter()
                .filter(|e| active_ids.iter().any(|id| id == &e.id))
                .cloned()
                .collect();
            let skipped_inactive = reg.brains.len().saturating_sub(active_entries.len());
            if active_entries.is_empty() {
                append_sleep_log(
                    &sleep_srv.sleep_log,
                    "[Auto-Sleep] Sweeping default core brain (no other active brains configured).",
                );
                let (_, _, _) = sleep_brain_and_projects(
                    &sleep_srv,
                    "core",
                    sleep_srv.default.store.clone(),
                    sleep_srv.default.researcher.clone(),
                )
                .await;
            } else {
                let names: Vec<String> = active_entries.iter().map(|e| e.name.clone()).collect();
                append_sleep_log(
                    &sleep_srv.sleep_log,
                    &format!(
                        "[Auto-Sleep] Sweeping {} active brain(s) ({}); skipping {} inactive brain(s).",
                        active_entries.len(),
                        names.join(", "),
                        skipped_inactive
                    ),
                );
                for entry in active_entries {
                    if let Some((b_store, b_res)) = sleep_srv.resolve_base_for_entry(&entry) {
                        let (_, _, _) = sleep_brain_and_projects(&sleep_srv, &entry.id, b_store, b_res).await;
                    }
                }
            }
            append_sleep_log(&sleep_srv.sleep_log, "[Auto-Sleep] Sweep complete.");
        }
    });

    // Live DB Sync Watcher: polls SQLite every 2s while a browser WebSocket client is connected so
    // external CLI / stdio MCP / Hermes writes and recalls appear automatically with zero page refresh.
    let db_srv = srv.clone();
    tokio::spawn(async move {
        use std::collections::VecDeque;
        let mut rx_seen = db_srv.default.telemetry_tx.subscribe();
        let mut seen_recalls: VecDeque<String> = VecDeque::with_capacity(256);
        let mut seen_items: VecDeque<String> = VecDeque::with_capacity(512);
        let mut baselines: HashMap<
            (PathBuf, Option<PathBuf>),
            (usize, Option<(StoreTarget, i64, String)>, Option<String>),
        > = HashMap::new();

        fn remember_seen<T: PartialEq>(q: &mut VecDeque<T>, val: T) {
            if !q.contains(&val) {
                if q.len() >= 512 {
                    q.pop_front();
                }
                q.push_back(val);
            }
        }

        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;

            // Drain any telemetry already broadcast through WebSocket so we never double-emit.
            loop {
                match rx_seen.try_recv() {
                    Ok(raw) => {
                        if let Ok(ev) = serde_json::from_str::<TelemetryEvent>(&raw) {
                            match ev {
                                TelemetryEvent::RecallStart { recall_id, .. }
                                | TelemetryEvent::BriefReady { recall_id, .. } => {
                                    remember_seen(&mut seen_recalls, recall_id);
                                }
                                TelemetryEvent::MemoryCreated {
                                    item_id,
                                    brain_id,
                                    item_uid,
                                    store_target,
                                    project_uid,
                                    ..
                                } => {
                                    if let Some(uid) = item_uid {
                                        remember_seen(&mut seen_items, uid);
                                    }
                                    let comp = format!(
                                        "{}:{}:{}:{}",
                                        brain_id.as_deref().unwrap_or("core"),
                                        store_target.as_deref().unwrap_or("unknown"),
                                        project_uid.as_deref().unwrap_or(""),
                                        item_id
                                    );
                                    remember_seen(&mut seen_items, comp);
                                }
                                _ => {}
                            }
                        }
                    }
                    Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }

            let mut stores: Vec<Arc<DualBrainStore>> = vec![db_srv.default.store.clone()];
            let push_unique_store =
                |stores: &mut Vec<Arc<DualBrainStore>>, cand: Arc<DualBrainStore>| {
                    if !stores.iter().any(|s| {
                        s.locira_home == cand.locira_home && s.project_dir == cand.project_dir
                    }) {
                        stores.push(cand);
                    }
                };
            {
                let cache_guard = db_srv.cache.read();
                for cached in cache_guard.values() {
                    push_unique_store(&mut stores, cached.store.clone());
                }
            }
            if let Ok(reg) = load_or_init_registry(&db_srv.primary_home) {
                let active_ids = reg.normalized_active_brains();
                for entry in reg.brains {
                    if active_ids.iter().any(|id| id == &entry.id) {
                        if let Some((b_store, _)) = db_srv.resolve_base_for_entry(&entry) {
                            push_unique_store(&mut stores, b_store);
                        }
                    }
                }
            }

            let has_clients = db_srv.default.telemetry_tx.receiver_count() > 1;
            for st in stores {
                let st_bg = st.clone();
                let Ok((total_items, newest_item, latest_recall_id)) =
                    tokio::task::spawn_blocking(move || st_bg.live_change_snapshot()).await
                else {
                    continue;
                };
                let newest_key = newest_item
                    .as_ref()
                    .map(|(target, id, uid, _, _)| (*target, *id, uid.clone()));
                let key = (st.locira_home.clone(), st.project_dir.clone());

                let Some((prev_total, prev_newest_key, prev_recall)) = baselines.get(&key).cloned()
                else {
                    baselines.insert(key, (total_items, newest_key, latest_recall_id));
                    continue;
                };

                baselines.insert(key, (total_items, newest_key.clone(), latest_recall_id.clone()));
                if !has_clients {
                    continue;
                }

                if total_items != prev_total || newest_key != prev_newest_key {
                    let (bid, bname) = resolve_brain_identity(&db_srv.primary_home, &st.locira_home);
                    if let Some((target, item_id, item_uid, brain_region, title)) = newest_item {
                        let proj_uid_str = if target == StoreTarget::Project {
                            st.project_uid.clone()
                        } else {
                            None
                        };
                        let proj_name_str = if target == StoreTarget::Project {
                            st.project_display_name()
                        } else {
                            None
                        };
                        let comp_key = format!(
                            "{}:{}:{}:{}",
                            bid,
                            target.as_str(),
                            proj_uid_str.as_deref().unwrap_or(""),
                            item_id
                        );
                        let already_seen =
                            seen_items.contains(&item_uid) || seen_items.contains(&comp_key);
                        if !already_seen {
                            remember_seen(&mut seen_items, item_uid.clone());
                            remember_seen(&mut seen_items, comp_key);
                            db_srv
                                .default
                                .telemetry_sink
                                .emit(TelemetryEvent::MemoryCreated {
                                    item_id,
                                    brain_region,
                                    title,
                                    brain_id: Some(bid),
                                    brain_name: Some(bname),
                                    item_uid: Some(item_uid),
                                    store_target: Some(target.as_str().to_string()),
                                    project_uid: proj_uid_str,
                                    project_name: proj_name_str,
                                })
                                .await;
                        }
                    } else if total_items < prev_total {
                        db_srv
                            .default
                            .telemetry_sink
                            .emit(TelemetryEvent::MemoryCreated {
                                item_id: 0,
                                brain_region: BrainRegion::Hippocampus,
                                title: "Brain updated".into(),
                                brain_id: Some(bid),
                                brain_name: Some(bname),
                                item_uid: None,
                                store_target: None,
                                project_uid: None,
                                project_name: None,
                            })
                            .await;
                    }
                }

                if let Some(rid) = latest_recall_id {
                    if Some(&rid) != prev_recall.as_ref() && !seen_recalls.contains(&rid) {
                        remember_seen(&mut seen_recalls, rid.clone());
                        let st_tr = st.clone();
                        let rid_q = rid.clone();
                        if let Ok(Ok(Some(trace))) =
                            tokio::task::spawn_blocking(move || st_tr.get_recall_trace(&rid_q))
                                .await
                        {
                            let tel = &db_srv.default.telemetry_sink;
                            tel.emit(TelemetryEvent::RecallStart {
                                recall_id: trace.recall_id.clone(),
                                query: trace.query.clone(),
                                intent: trace.intent.clone(),
                                source: trace.source.clone(),
                            })
                            .await;
                            for ih in &trace.intern_hits {
                                tel.emit(TelemetryEvent::InternHit {
                                    recall_id: trace.recall_id.clone(),
                                    intern: ih.intern.clone(),
                                    color: ih.color.clone(),
                                    node_ids: ih.node_ids.clone(),
                                    t_offset_ms: ih.t_offset_ms,
                                })
                                .await;
                            }
                            if !trace.spreading_edges.is_empty() {
                                tel.emit(TelemetryEvent::SpreadingEdge {
                                    recall_id: trace.recall_id.clone(),
                                    edges: trace.spreading_edges.clone(),
                                })
                                .await;
                            }
                            if !trace.convergence_ids.is_empty() {
                                tel.emit(TelemetryEvent::Convergence {
                                    recall_id: trace.recall_id.clone(),
                                    node_ids: trace.convergence_ids.clone(),
                                    intern_count: trace.intern_hits.len().min(u8::MAX as usize) as u8,
                                })
                                .await;
                            }
                            tel.emit(TelemetryEvent::RerankDone {
                                recall_id: trace.recall_id.clone(),
                                selected_ids: trace.selected_ids.clone(),
                                scores: trace.scores.clone(),
                            })
                            .await;
                            tel.emit(TelemetryEvent::BriefReady {
                                recall_id: trace.recall_id.clone(),
                                total_ms: trace.total_ms,
                                item_count: trace.item_count,
                                query: Some(trace.query.clone()),
                                brief_text: trace.brief_text.clone(),
                            })
                            .await;
                        }
                    }
                }
            }
        }
    });

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn get_health(State(st): State<ServerState>) -> impl IntoResponse {
    let (bwrap_ok, bwrap_reason) = locira_core::dream_sandbox::probe_bwrap();
    Json(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "lan_enabled": st.auth.lan_enabled,
        "tls_enabled": st.auth.tls_enabled,
        "sandbox_bwrap_ok": bwrap_ok,
        "sandbox_reason": bwrap_reason,
    }))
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
    let active_brains = reg.normalized_active_brains();
    let profiles =
        discover_hermes_profiles_for_registry(&st.primary_home, &user_home_dir(), &reg.brains);
    let mut enriched = Vec::with_capacity(reg.brains.len());
    for entry in reg.brains {
        let is_active = active_brains.iter().any(|id| id == &entry.id);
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
            "active": is_active,
            "block_system_noise": entry.block_system_noise,
            "domain_keywords": entry.domain_keywords,
            "created_at": entry.created_at,
            "stats": {
                "items": items_count,
                "links": links_count,
                "due_pokes": due_pokes,
            }
        }));
    }
    let tdir_opt = resolve_trainer_dir(&st.primary_home);
    for (tid, slug, lhome, ws, running) in discover_trainer_brains(&st.primary_home) {
        let mut items_count = 0usize;
        let mut links_count = 0usize;
        let mut due_pokes = 0usize;
        if let Ok((tstore, _)) = st.open_trainer_store(&tid, &lhome, &ws) {
            let (pc, pl) = tstore.project_store_counts();
            items_count = pc;
            links_count = pl;
            if let Ok(pokes) = tstore.pending_attention_pokes(50, false, false) {
                due_pokes = pokes.len();
            }
        }
        let custom_name = tdir_opt
            .as_ref()
            .map(|td| td.join("topics").join(format!("{slug}.json")))
            .and_then(|tp| std::fs::read_to_string(tp).ok())
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| {
                v.get("name")
                    .and_then(|n| n.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| slug.clone());
        enriched.push(json!({
            "id": tid,
            "slug": slug,
            "display_name": custom_name,
            "name": if running {
                format!("🧪 {custom_name} (Training Live)")
            } else {
                format!("🧪 {custom_name} (Trainer)")
            },
            "path": ws.display().to_string(),
            "description": "Brain Trainer workspace",
            "agents": ["trainer"],
            "isolated": true,
            "trainer_slug": slug,
            "trainer_running": running,
            "created_at": 0,
            "stats": {
                "items": items_count,
                "links": links_count,
                "due_pokes": due_pokes,
            }
        }));
    }
    Json(json!({
        "default_brain": "core",
        "active_brains": active_brains,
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

#[derive(Deserialize, Default)]
struct RenameBody {
    name: String,
    description: Option<String>,
}

async fn post_rename_brain(
    State(st): State<ServerState>,
    Path(id): Path<String>,
    Json(body): Json<RenameBody>,
) -> impl IntoResponse {
    let trimmed = body.name.trim().to_string();
    if trimmed.is_empty() || trimmed.chars().count() > 80 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Name must be between 1 and 80 characters" })),
        )
            .into_response();
    }

    if let Some(raw_slug) = id.strip_prefix("trainer:") {
        let slug = match slugify_brain_id(raw_slug) {
            Ok(s) => s,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        };
        let Some(trainer_dir) = resolve_trainer_dir(&st.primary_home) else {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "trainer directory not found" })),
            )
                .into_response();
        };
        let topics_dir = trainer_dir.join("topics");
        let _ = std::fs::create_dir_all(&topics_dir);
        let topic_path = topics_dir.join(format!("{slug}.json"));
        let mut tval: Value = if topic_path.is_file() {
            std::fs::read_to_string(&topic_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({ "slug": slug }))
        } else {
            json!({ "slug": slug })
        };
        if let Some(obj) = tval.as_object_mut() {
            obj.insert("name".to_string(), Value::String(trimmed.clone()));
            if let Some(ref desc) = body.description {
                obj.insert("summary".to_string(), Value::String(desc.trim().to_string()));
            }
        }
        if let Ok(raw) = serde_json::to_string_pretty(&tval) {
            let _ = std::fs::write(&topic_path, raw);
        }
        let meta_path = trainer_dir.join("packs").join(format!("{slug}.meta.json"));
        if meta_path.is_file() {
            if let Ok(mut mval) = std::fs::read_to_string(&meta_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .ok_or(())
            {
                if let Some(obj) = mval.as_object_mut() {
                    obj.insert("name".to_string(), Value::String(trimmed.clone()));
                }
                if let Ok(raw) = serde_json::to_string_pretty(&mval) {
                    let _ = std::fs::write(&meta_path, raw);
                }
            }
        }
        return Json(json!({ "ok": true, "id": id, "name": trimmed })).into_response();
    }

    match rename_brain(&st.primary_home, &id, &trimmed, body.description.as_deref()) {
        Ok(brain) => Json(json!({ "ok": true, "brain": brain })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

fn evict_brain_cache(st: &ServerState, id: &str) {
    let prefix = format!("{id}::");
    let mut guard = st.cache.write();
    guard.retain(|k, _| k != id && !k.starts_with(&prefix));
}

#[derive(Deserialize, Default)]
struct DeleteBrainQuery {
    delete_files: Option<bool>,
}

async fn delete_brain(
    State(st): State<ServerState>,
    Path(id): Path<String>,
    Query(q): Query<DeleteBrainQuery>,
) -> impl IntoResponse {
    evict_brain_cache(&st, &id);
    match delete_brain_entry(&st.primary_home, &id, q.delete_files.unwrap_or(false)) {
        Ok((removed, deleted_files)) => Json(json!({
            "ok": true,
            "removed": removed,
            "deleted_files": deleted_files,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct SetBrainActiveBody {
    active: bool,
}

async fn post_set_brain_active(
    State(st): State<ServerState>,
    Path(id): Path<String>,
    Json(body): Json<SetBrainActiveBody>,
) -> impl IntoResponse {
    match set_brain_active(&st.primary_home, &id, body.active) {
        Ok(active_brains) => Json(json!({
            "ok": true,
            "brain_id": id,
            "active": body.active,
            "active_brains": active_brains,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct PutActiveBrainsBody {
    #[serde(default)]
    active_brains: Vec<String>,
}

async fn put_active_brains(
    State(st): State<ServerState>,
    Json(body): Json<PutActiveBrainsBody>,
) -> impl IntoResponse {
    match set_active_brains(&st.primary_home, &body.active_brains) {
        Ok(active_brains) => Json(json!({
            "ok": true,
            "active_brains": active_brains,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct BrainGuardBody {
    block_system_noise: bool,
    #[serde(default)]
    domain_keywords: Option<Vec<String>>,
}

async fn post_set_brain_guard(
    State(st): State<ServerState>,
    Path(id): Path<String>,
    Json(body): Json<BrainGuardBody>,
) -> impl IntoResponse {
    match update_brain_guard(&st.primary_home, &id, body.block_system_noise, body.domain_keywords) {
        Ok(brain) => Json(json!({ "ok": true, "brain": brain })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct ScanNoiseBody {
    #[serde(default)]
    dry_run: Option<bool>,
}

async fn post_scan_brain_noise(
    State(st): State<ServerState>,
    Path(id): Path<String>,
    body: Option<Json<ScanNoiseBody>>,
) -> impl IntoResponse {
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
    let Some(entry) = reg.brains.into_iter().find(|b| b.id == id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("Unknown brain '{id}'") })),
        )
            .into_response();
    };
    let Some((store, _)) = st.resolve_base_for_entry(&entry) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("Unable to open brain '{id}'") })),
        )
            .into_response();
    };
    let dry_run = body.and_then(|b| b.0.dry_run).unwrap_or(true);
    match store.scan_system_noise(&entry.id, &entry.description, &entry.domain_keywords, dry_run) {
        Ok(matches) => Json(json!({
            "ok": true,
            "brain_id": entry.id,
            "dry_run": dry_run,
            "count": matches.len(),
            "matches": matches,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct MergeBrainsBody {
    #[serde(default)]
    source_brain_ids: Vec<String>,
    #[serde(default)]
    target_brain_id: Option<String>,
    #[serde(default)]
    create_new_name: Option<String>,
    #[serde(default)]
    create_new_description: Option<String>,
    #[serde(default)]
    trust_graduated: Option<bool>,
    #[serde(default)]
    delete_sources: Option<bool>,
}

async fn post_merge_brains(
    State(st): State<ServerState>,
    Json(body): Json<MergeBrainsBody>,
) -> impl IntoResponse {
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

    let new_name = body
        .create_new_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let target_entry = if let Some(ref name) = new_name {
        let slug = match slugify_brain_id(name) {
            Ok(s) => s,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        };
        match create_brain(
            &st.primary_home,
            CreateBrainRequest {
                id: slug,
                name: Some(name.clone()),
                description: body.create_new_description.clone(),
                isolated: Some(true),
                active: Some(true),
                ..Default::default()
            },
        ) {
            Ok(e) => e,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    } else {
        let target_id = body
            .target_brain_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("core");
        let Some(found) = reg.brains.iter().find(|b| b.id == target_id).cloned() else {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": format!("Target brain '{target_id}' not found") })),
            )
                .into_response();
        };
        found
    };

    let mut source_entries: Vec<BrainEntry> = Vec::new();
    for raw_sid in &body.source_brain_ids {
        let sid = raw_sid.trim();
        if sid.is_empty() || sid == target_entry.id {
            continue;
        }
        let Some(src) = reg.brains.iter().find(|b| b.id == sid).cloned() else {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": format!("Source brain '{sid}' not found") })),
            )
                .into_response();
        };
        if !source_entries.iter().any(|e| e.id == src.id) {
            source_entries.push(src);
        }
    }

    if source_entries.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Select at least one source brain different from the target brain" })),
        )
            .into_response();
    }
    if new_name.is_some() && source_entries.len() < 2 && body.source_brain_ids.len() < 2 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Select at least two source brains to merge into a new brain" })),
        )
            .into_response();
    }

    let Some((target_store, _)) = st.resolve_base_for_entry(&target_entry) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("Unable to open target brain '{}'", target_entry.id) })),
        )
            .into_response();
    };

    let trust_graduated = body.trust_graduated.unwrap_or(true);
    let mut total_imported = 0usize;
    let mut total_skipped = 0usize;
    let mut merged_sources: Vec<String> = Vec::new();

    for src in &source_entries {
        let Some((src_store, _)) = st.resolve_base_for_entry(src) else {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": format!("Unable to open source brain '{}'", src.id) })),
            )
                .into_response();
        };
        let (pack_bytes, _) = match export_ctxpack_bytes(
            &src_store,
            None,
            false,
            Some(&src.id),
            None,
            None,
            Vec::new(),
            Vec::new(),
        ) {
            Ok(p) => p,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "ok": false, "error": format!("Export '{}' failed: {e}", src.id) })),
                )
                    .into_response();
            }
        };
        let (imp_res, _) =
            match import_ctxpack_bytes_with_trust(&target_store, &pack_bytes, trust_graduated) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "ok": false, "error": format!("Import '{}' into '{}' failed: {e}", src.id, target_entry.id) })),
                    )
                        .into_response();
                }
            };
        total_imported += imp_res.imported;
        total_skipped += imp_res.skipped;
        merged_sources.push(src.id.clone());
    }

    let mut deleted_sources: Vec<String> = Vec::new();
    if body.delete_sources.unwrap_or(false) {
        for sid in &merged_sources {
            if sid == "core" {
                continue;
            }
            evict_brain_cache(&st, sid);
            if delete_brain_entry(&st.primary_home, sid, true).is_ok() {
                deleted_sources.push(sid.clone());
            }
        }
    }

    Json(json!({
        "ok": true,
        "target_brain_id": target_entry.id,
        "target_brain_name": target_entry.name,
        "merged_sources": merged_sources,
        "imported": total_imported,
        "skipped": total_skipped,
        "deleted_sources": deleted_sources,
    }))
    .into_response()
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
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let stores = layers.active_stores();
    if stores.is_empty() {
        let empty: Vec<ViewerRegionDto> = BrainRegion::ALL
            .iter()
            .map(|r| ViewerRegionDto {
                region: r.as_str().to_string(),
                count: 0,
                avg_trust: 1.0,
                candidate_count: 0,
                quarantined_count: 0,
                active_alerts: 0,
            })
            .collect();
        return Json(json!(empty)).into_response();
    }
    let mut agg: HashMap<String, (usize, f64, usize, usize, usize)> = HashMap::new();
    for (sf, store) in stores {
        match store.viewer_regions_filtered(sf) {
            Ok(regs) => {
                for r in regs {
                    let e = agg.entry(r.region).or_insert((0, 0.0, 0, 0, 0));
                    e.0 += r.count;
                    e.1 += r.avg_trust * (r.count as f64);
                    e.2 += r.candidate_count;
                    e.3 += r.quarantined_count;
                    e.4 += r.active_alerts;
                }
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    let out: Vec<ViewerRegionDto> = BrainRegion::ALL
        .iter()
        .map(|r| {
            let key = r.as_str().to_string();
            let (cnt, trust_sum, cand, quar, alerts) = agg.remove(&key).unwrap_or((0, 0.0, 0, 0, 0));
            ViewerRegionDto {
                region: key,
                count: cnt,
                avg_trust: if cnt > 0 { trust_sum / (cnt as f64) } else { 1.0 },
                candidate_count: cand,
                quarantined_count: quar,
                active_alerts: alerts,
            }
        })
        .collect();
    Json(json!(out)).into_response()
}

#[derive(Deserialize)]
struct ItemsQuery {
    limit: Option<usize>,
    offset: Option<usize>,
    include_private: Option<String>,
    region: Option<String>,
    as_of: Option<i64>,
    brain: Option<String>,
    scope: Option<String>,
}

async fn viewer_items(
    State(st): State<ServerState>,
    Query(q): Query<ItemsQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, q.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let limit = q.limit.unwrap_or(1000).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0);
    let priv_flag = q.include_private.as_deref() == Some("1")
        || q.include_private.as_deref() == Some("true");
    let scope_norm = q.scope.as_deref().map(str::trim);
    let stores: Vec<(Option<&'static str>, &Arc<DualBrainStore>)> = layers
        .active_stores()
        .into_iter()
        .filter(|(sf, _)| match scope_norm {
            Some("project") => *sf == Some("project"),
            Some("permanent") => *sf == Some("permanent"),
            _ => true,
        })
        .collect();
    if stores.is_empty() {
        return Json(json!({ "total": 0, "items": [] })).into_response();
    }
    let multi = stores.len() > 1;
    let fetch_cap = limit.saturating_add(offset).min(5000);
    let mut merged = Vec::new();
    for (idx, (sf, store)) in stores.into_iter().enumerate() {
        let id_off = if multi { (idx as i64) * 1_000_000_000 } else { 0 };
        match store.viewer_items_filtered(
            fetch_cap,
            0,
            priv_flag,
            q.region.as_deref(),
            q.as_of,
            sf,
        ) {
            Ok((_tot, items)) => {
                for mut it in items {
                    it.id += id_off;
                    merged.push(it);
                }
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    if multi {
        merged.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.last_accessed.cmp(&a.last_accessed))
        });
    }
    let total = merged.len();
    let sliced: Vec<_> = merged.into_iter().skip(offset).take(limit).collect();
    Json(json!({ "total": total, "items": sliced })).into_response()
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
    let layers = match st.resolve_layers(&headers, q.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let stores = layers.active_stores();
    if stores.is_empty() {
        return Json(json!({ "edges": [], "links": [] })).into_response();
    }
    let min_s = q.min_strength.unwrap_or(0.15);
    let limit = q.limit.unwrap_or(5000).clamp(1, 20000);
    let multi = stores.len() > 1;
    let mut merged = Vec::new();
    for (idx, (sf, store)) in stores.into_iter().enumerate() {
        let id_off = if multi { (idx as i64) * 1_000_000_000 } else { 0 };
        match store.viewer_edges_filtered(min_s, limit, sf) {
            Ok(edges) => {
                for mut e in edges {
                    e.src += id_off;
                    e.dst += id_off;
                    merged.push(e);
                }
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    if multi {
        merged.sort_by(|a, b| {
            b.strength
                .partial_cmp(&a.strength)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        merged.truncate(limit);
    }
    Json(json!({ "edges": merged, "links": merged })).into_response()
}

async fn viewer_stats(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let stores = layers.active_stores();
    let mut total_stats = ViewerStatsDto {
        items: 0,
        chunks: 0,
        links: 0,
        topics: 0,
        by_tier: HashMap::new(),
        by_region: HashMap::new(),
    };
    for (sf, store) in stores {
        match store.viewer_stats_filtered(sf) {
            Ok(s) => {
                total_stats.items += s.items;
                total_stats.chunks += s.chunks;
                total_stats.links += s.links;
                total_stats.topics += s.topics;
                for (k, v) in s.by_tier {
                    *total_stats.by_tier.entry(k).or_default() += v;
                }
                for (k, v) in s.by_region {
                    *total_stats.by_region.entry(k).or_default() += v;
                }
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    Json(json!(total_stats)).into_response()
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
    if (patch.contains_key("attention.executor_cmd") || patch.contains_key("attention.notify_cmd"))
        && std::env::var("LOCIRA_ALLOW_REMOTE_EXEC_CONFIG").as_deref() != Ok("1")
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Mutating shell command settings over HTTP is disabled; set LOCIRA_ALLOW_REMOTE_EXEC_CONFIG=1 or edit config.toml locally." })),
        )
            .into_response();
    }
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

#[derive(Deserialize, Default)]
struct PackExportQuery {
    brain: Option<String>,
    topic: Option<String>,
    graduated_only: Option<bool>,
    domain: Option<String>,
    name: Option<String>,
    summary: Option<String>,
    tags: Option<String>,
}

fn parse_csv_tags(raw: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(s) = raw else { return out };
    for part in s.split(',') {
        let t = part.trim().to_string();
        if !t.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&t)) {
            out.push(t);
        }
    }
    out
}

async fn get_pack_export(
    State(st): State<ServerState>,
    Query(q): Query<PackExportQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, q.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    let store = layers.effective_store().clone();
    let fallback_name = layers
        .projects
        .first()
        .map(|(_, pname, _, _, _)| pname.clone())
        .unwrap_or_else(|| layers.brain_id.clone());
    let eff_name = q
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback_name);
    let slug = slugify_brain_id(&eff_name).unwrap_or_else(|_| "locira-pack".to_string());
    let tags = parse_csv_tags(q.tags.as_deref());
    let topic = q.topic.clone();
    let graduated_only = q.graduated_only.unwrap_or(false);
    let domain = q.domain.clone();
    let summary = q.summary.clone();
    let slug_for_disp = slug.clone();

    match tokio::task::spawn_blocking(move || {
        export_ctxpack_bytes(
            &store,
            topic.as_deref(),
            graduated_only,
            Some(&slug),
            domain.as_deref(),
            summary.as_deref(),
            tags,
            Vec::new(),
        )
    })
    .await
    {
        Ok(Ok((bytes, res))) => {
            let disp = format!("attachment; filename=\"{}.ctxpack\"", slug_for_disp);
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/gzip")
                .header(header::CONTENT_DISPOSITION, disp)
                .header("x-locira-pack-id", res.pack_id)
                .header("x-locira-pack-items", res.item_count.to_string())
                .body(Body::from(bytes))
                .unwrap()
        }
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Pack export task failed: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct PackImportQuery {
    brain: Option<String>,
    mode: Option<String>,
    name: Option<String>,
    summary: Option<String>,
    tags: Option<String>,
    trust_pack: Option<bool>,
}

#[derive(Deserialize, Default)]
struct PackImportJsonBody {
    source: String,
    mode: Option<String>,
    name: Option<String>,
    summary: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    trust_pack: Option<bool>,
}

async fn post_pack_import(
    State(st): State<ServerState>,
    Query(q): Query<PackImportQuery>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Empty pack import payload" })),
        )
            .into_response();
    }

    let (brain_id, base_store, base_researcher) =
        match st.resolve_base(&headers, q.brain.as_deref()) {
            Ok(triple) => triple,
            Err(resp) => return resp,
        };

    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().contains("application/json"));

    let (bytes, mode, name, summary, tags_vec, trust_pack) = if is_json {
        let req: PackImportJsonBody = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": format!("Invalid JSON body: {e}") })),
                )
                    .into_response();
            }
        };
        let src = req.source.trim().to_string();
        if src.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": "Enter a .ctxpack file path or http(s) URL." })),
            )
                .into_response();
        }
        let fetched = if src.starts_with("http://") || src.starts_with("https://") {
            let client = match reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()
            {
                Ok(c) => c,
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "ok": false, "error": e.to_string() })),
                    )
                        .into_response();
                }
            };
            match client.get(&src).send().await {
                Ok(resp) => match resp.error_for_status() {
                    Ok(ok_resp) => match ok_resp.bytes().await {
                        Ok(b) => b.to_vec(),
                        Err(e) => {
                            return (
                                StatusCode::BAD_GATEWAY,
                                Json(json!({ "ok": false, "error": e.to_string() })),
                            )
                                .into_response();
                        }
                    },
                    Err(e) => {
                        return (
                            StatusCode::BAD_GATEWAY,
                            Json(json!({ "ok": false, "error": e.to_string() })),
                        )
                            .into_response();
                    }
                },
                Err(e) => {
                    return (
                        StatusCode::BAD_GATEWAY,
                        Json(json!({ "ok": false, "error": e.to_string() })),
                    )
                        .into_response();
                }
            }
        } else {
            let expanded = if src == "~" {
                user_home_dir()
            } else if let Some(rest) = src.strip_prefix("~/") {
                user_home_dir().join(rest)
            } else {
                PathBuf::from(&src)
            };
            match tokio::fs::read(&expanded).await {
                Ok(b) => b,
                Err(e) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "ok": false, "error": format!("Cannot read {}: {e}", expanded.display()) })),
                    )
                        .into_response();
                }
            }
        };
        let cleaned_tags: Vec<String> = req
            .tags
            .into_iter()
            .flat_map(|t| parse_csv_tags(Some(&t)))
            .collect();
        (
            fetched,
            req.mode.or(q.mode).unwrap_or_else(|| "sub-brain".into()),
            req.name.or(q.name),
            req.summary.or(q.summary),
            cleaned_tags,
            req.trust_pack.or(q.trust_pack).unwrap_or(false),
        )
    } else {
        (
            body.to_vec(),
            q.mode.unwrap_or_else(|| "sub-brain".into()),
            q.name,
            q.summary,
            parse_csv_tags(q.tags.as_deref()),
            q.trust_pack.unwrap_or(false),
        )
    };

    install_ctxpack_into_brain(
        &st,
        &headers,
        &brain_id,
        q.brain.as_deref(),
        &base_store,
        &base_researcher,
        bytes,
        &mode,
        name,
        summary,
        tags_vec,
        trust_pack,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn install_ctxpack_into_brain(
    st: &ServerState,
    headers: &HeaderMap,
    brain_id: &str,
    brain_query: Option<&str>,
    base_store: &DualBrainStore,
    base_researcher: &LeadResearcher,
    bytes: Vec<u8>,
    mode: &str,
    name: Option<String>,
    summary: Option<String>,
    mut tags_vec: Vec<String>,
    trust_pack: bool,
) -> axum::response::Response {
    let inspected = match inspect_ctxpack_bytes(&bytes) {
        Ok(res) if res.checksum_valid => res,
        Ok(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": "ctxpack checksum mismatch" })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": format!("Invalid .ctxpack archive: {e}") })),
            )
                .into_response();
        }
    };

    let eff_mode = mode.trim().to_ascii_lowercase();
    if eff_mode == "merge" {
        let layers = match st.resolve_layers(headers, brain_query) {
            Ok(l) => l,
            Err(resp) => return resp,
        };
        let target_store = layers.effective_store().clone();
        let bytes_for_import = bytes;
        let import_res = tokio::task::spawn_blocking(move || {
            import_ctxpack_bytes_with_trust(&target_store, &bytes_for_import, trust_pack)
                .map(|r| (r, target_store))
        })
        .await;
        let ((rep, manifest), target_store) = match import_res {
            Ok(Ok(pair)) => pair,
            Ok(Err(e)) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        };

        let mut reindexed = 0usize;
        if rep.imported > 0 {
            let cfg = target_store.config.read().clone();
            let re_target = if target_store.project_db.is_some() {
                Some(StoreTarget::Project)
            } else {
                Some(StoreTarget::Permanent)
            };
            if let Ok(rx) = target_store
                .reindex_embeddings(re_target, &*base_researcher.infer, &cfg.inference.embed_model)
                .await
            {
                reindexed = rx.permanent_reindexed + rx.project_reindexed;
            }
        }
        return Json(json!({
            "ok": true,
            "mode": "merge",
            "pack_id": manifest.pack_id,
            "imported": rep.imported,
            "skipped": rep.skipped,
            "reindexed": reindexed,
            "project_uid": target_store.project_uid,
        }))
        .into_response();
    }

    if eff_mode != "sub-brain" && eff_mode != "subbrain" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": format!("Unsupported mode '{mode}' (expected 'sub-brain' or 'merge')") })),
        )
            .into_response();
    }

    let raw_slug = name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let p = inspected.manifest.pack_id.trim();
            if p.is_empty() { None } else { Some(p) }
        })
        .or(inspected.manifest.domain.as_deref())
        .unwrap_or("sub-brain");
    let slug = match slugify_brain_id(raw_slug) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };

    if tags_vec.is_empty() {
        tags_vec = inspected.manifest.tags.clone();
    }
    if !tags_vec.iter().any(|t| t.eq_ignore_ascii_case(&slug)) {
        tags_vec.insert(0, slug.clone());
    }
    let eff_summary = summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| inspected.manifest.summary.clone())
        .unwrap_or_else(|| format!("Sub-brain plugin: {slug}"));

    let sub_dir = base_store.locira_home.join("sub-brains").join(&slug);
    let locira_home_for_init = base_store.locira_home.clone();
    let slug_clone = slug.clone();
    let tags_clone = tags_vec.clone();
    let sub_dir_clone = sub_dir.clone();
    let init_and_import = tokio::task::spawn_blocking(move || -> Result<_> {
        std::fs::create_dir_all(&sub_dir_clone)?;
        let sub_store = DualBrainStore::init_project_with_tags(
            &locira_home_for_init,
            &sub_dir_clone,
            &slug_clone,
            Some(&eff_summary),
            tags_clone,
        )?;
        let (rep, manifest) = import_ctxpack_bytes_with_trust(&sub_store, &bytes, trust_pack)?;
        Ok((sub_store, rep, manifest))
    })
    .await;

    let (sub_store, rep, manifest) = match init_and_import {
        Ok(Ok(triple)) => triple,
        Ok(Err(e)) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let mut reindexed = 0usize;
    if rep.imported > 0 {
        let cfg = sub_store.config.read().clone();
        if let Ok(rx) = sub_store
            .reindex_embeddings(
                Some(StoreTarget::Project),
                &*base_researcher.infer,
                &cfg.inference.embed_model,
            )
            .await
        {
            reindexed = rx.project_reindexed;
        }
    }
    if let Some(ref puid) = sub_store.project_uid {
        st.cache.write().remove(&format!("{brain_id}::{puid}"));
    }

    Json(json!({
        "ok": true,
        "mode": "sub-brain",
        "pack_id": manifest.pack_id,
        "name": slug,
        "project_uid": sub_store.project_uid,
        "project_root": sub_dir.display().to_string(),
        "tags": tags_vec,
        "imported": rep.imported,
        "skipped": rep.skipped,
        "reindexed": reindexed,
    }))
    .into_response()
}

fn resolve_trainer_dir(locira_home: &FsPath) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(env_dir) = std::env::var_os("LOCIRA_TRAINER_DIR") {
        let p = PathBuf::from(env_dir);
        if !p.as_os_str().is_empty() {
            candidates.push(p);
        }
    }
    candidates.push(locira_home.join("trainer"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("trainer"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p1) = exe.parent() {
            candidates.push(p1.join("trainer"));
            if let Some(p2) = p1.parent() {
                candidates.push(p2.join("trainer"));
                if let Some(p3) = p2.parent() {
                    candidates.push(p3.join("trainer"));
                }
            }
        }
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("trainer"),
    );

    candidates
        .into_iter()
        .find(|d| d.join("brain_trainer.py").is_file())
}

fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        if FsPath::new(&format!("/proc/{pid}")).exists() {
            return true;
        }
        std::process::Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn read_trainer_pid(brain_dir: &FsPath) -> (bool, Option<u32>) {
    let pid_path = brain_dir.join("trainer.pid");
    let Ok(raw) = std::fs::read_to_string(&pid_path) else {
        return (false, None);
    };
    let Some(pid) = raw
        .lines()
        .next()
        .and_then(|l| l.trim().parse::<u32>().ok())
    else {
        return (false, None);
    };
    if pid_is_alive(pid) {
        (true, Some(pid))
    } else {
        (false, Some(pid))
    }
}

fn discover_trainer_brains(primary_home: &FsPath) -> Vec<(String, String, PathBuf, PathBuf, bool)> {
    let Some(trainer_dir) = resolve_trainer_dir(primary_home) else {
        return Vec::new();
    };
    let brains_dir = trainer_dir.join("brains");
    let Ok(entries) = std::fs::read_dir(&brains_dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for bdir in dirs {
        let Some(slug) = bdir.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        let lhome = bdir.join("locira_home");
        let ws = bdir.join("workspace");
        if lhome.is_dir() && ws.join(".locira").join("memory.db").is_file() {
            let (running, _) = read_trainer_pid(&bdir);
            out.push((format!("trainer:{slug}"), slug, lhome, ws, running));
        }
    }
    out
}

fn slugify_question(raw: &str) -> anyhow::Result<String> {
    const STOP: &[&str] = &[
        "what", "why", "how", "when", "where", "who", "which", "does", "do", "did", "is", "are",
        "was", "were", "be", "been", "being", "can", "could", "should", "would", "will", "may",
        "might", "the", "a", "an", "of", "in", "on", "at", "to", "for", "from", "by", "with",
        "about", "into", "through", "over", "between", "and", "or", "but", "if", "as", "that",
        "this", "these", "those", "it", "its", "we", "our", "us", "you", "your", "they", "their",
        "work", "works", "really", "actually",
    ];
    let mut raw_tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            raw_tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        raw_tokens.push(cur);
    }
    if raw_tokens.is_empty() {
        anyhow::bail!("Research question cannot be empty");
    }
    let meaningful: Vec<String> = raw_tokens
        .iter()
        .filter(|t| t.len() >= 2 && !STOP.contains(&t.as_str()))
        .cloned()
        .collect();
    let chosen: Vec<String> = if meaningful.is_empty() {
        raw_tokens.into_iter().take(5).collect()
    } else {
        meaningful.into_iter().take(5).collect()
    };
    let mut trimmed = String::new();
    for tok in chosen {
        let next = if trimmed.is_empty() {
            tok.clone()
        } else {
            format!("{trimmed}-{tok}")
        };
        if next.len() <= 36 {
            trimmed = next;
        } else {
            break;
        }
    }
    if trimmed.is_empty() {
        trimmed = raw.trim().chars().take(36).collect();
    }
    let slug = slugify_brain_id(&trimmed)?;
    Ok(slug.chars().take(36).collect::<String>().trim_matches(|c| c == '-' || c == '_').to_string())
}

fn trainer_defaults_json() -> Value {
    json!({
        "topic": "food",
        "question": "",
        "model": "Qwen4-35B-A3B-Unbound",
        "endpoint": "http://127.0.0.1:8000/v1",
        "reasoning": "max",
        "research_profile": "auto",
        "curiosity_depth": "auto",
        "temperature": null,
        "top_p": null,
        "top_k": null,
        "sleep_temperature": null,
        "study_minutes": 10,
        "max_turns": 40,
        "cooldown_secs": 15,
        "max_cycles": 0,
        "schedule": "",
        "plug_mode": "sub-brain",
        "auto_plug": false,
    })
}

async fn get_trainer_status(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return Json(json!({
            "ok": true,
            "available": false,
            "trainer_dir": null,
            "topics": [],
            "trainers": [],
            "defaults": trainer_defaults_json(),
        }))
        .into_response();
    };

    let tdir_clone = trainer_dir.clone();
    let st_for_block = st.clone();
    let payload = tokio::task::spawn_blocking(move || {
        let mut topics: Vec<Value> = Vec::new();
        let topics_dir = tdir_clone.join("topics");
        if let Ok(entries) = std::fs::read_dir(&topics_dir) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().and_then(|s| s.to_str()) == Some("json")
                        && !p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .ends_with(".eval.json")
                })
                .collect();
            paths.sort();
            for p in paths {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                        let slug = v
                            .get("slug")
                            .and_then(|s| s.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                p.file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("topic")
                                    .to_string()
                            });
                        let name = v
                            .get("name")
                            .and_then(|s| s.as_str())
                            .unwrap_or(&slug)
                            .to_string();
                        let summary = v
                            .get("summary")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        let module_count = v
                            .get("modules")
                            .and_then(|m| m.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        let tags = v.get("tags").cloned().unwrap_or_else(|| json!([]));
                        let question = v
                            .get("question")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        let research_profile = v
                            .get("research_profile")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        let curiosity_depth = v
                            .get("curiosity_depth")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        let temperature = v.get("temperature").and_then(|x| x.as_f64());
                        let top_p = v.get("top_p").and_then(|x| x.as_f64());
                        let top_k = v.get("top_k").and_then(|x| x.as_u64());
                        let sleep_temperature = v.get("sleep_temperature").and_then(|x| x.as_f64());
                        let initial_seeds_count = v
                            .get("initial_seeds")
                            .and_then(|a| a.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        let in_place = v
                            .get("in_place")
                            .and_then(|x| x.as_bool())
                            .unwrap_or(false);
                        let target_locira_home = v
                            .get("target_locira_home")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        let target_workspace = v
                            .get("target_workspace")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        topics.push(json!({
                            "slug": slug,
                            "name": name,
                            "summary": summary,
                            "question": question,
                            "research_profile": research_profile,
                            "curiosity_depth": curiosity_depth,
                            "temperature": temperature,
                            "top_p": top_p,
                            "top_k": top_k,
                            "sleep_temperature": sleep_temperature,
                            "initial_seeds_count": initial_seeds_count,
                            "module_count": module_count,
                            "tags": tags,
                            "in_place": in_place,
                            "target_locira_home": target_locira_home,
                            "target_workspace": target_workspace,
                        }));
                    }
                }
            }
        }

        let mut trainers: Vec<Value> = Vec::new();
        let brains_dir = tdir_clone.join("brains");
        let packs_dir = tdir_clone.join("packs");
        if let Ok(entries) = std::fs::read_dir(&brains_dir) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for bdir in dirs {
                let slug = bdir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown")
                    .to_string();
                let topic_match = topics
                    .iter()
                    .find(|t| t.get("slug").and_then(|v| v.as_str()) == Some(slug.as_str()));
                let is_in_place = topic_match
                    .and_then(|t| t.get("in_place").and_then(|b| b.as_bool()))
                    .unwrap_or(false);
                let t_home_str = topic_match
                    .and_then(|t| t.get("target_locira_home").and_then(|s| s.as_str()))
                    .map(str::to_string);
                let t_ws_str = topic_match
                    .and_then(|t| t.get("target_workspace").and_then(|s| s.as_str()))
                    .map(str::to_string);
                let ws_dir = bdir.join("workspace");
                let has_ws_db = ws_dir.join(".locira").join("memory.db").is_file();
                let has_any_artifact = is_in_place
                    || has_ws_db
                    || bdir.join("state.json").is_file()
                    || bdir.join("trainer.log").is_file()
                    || bdir.join("trainer.pid").is_file();
                if !has_any_artifact {
                    continue;
                }
                let (running, pid) = read_trainer_pid(&bdir);
                let state_val: Value = std::fs::read_to_string(bdir.join("state.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(|| json!({}));
                let mut last_stats = state_val
                    .get("last_stats")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let recorded_items = last_stats
                    .get("items")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                if is_in_place {
                    if let Some(ref th) = t_home_str {
                        let ws_opt = t_ws_str.as_deref().map(FsPath::new);
                        if let Ok(tstore) = DualBrainStore::open(FsPath::new(th), ws_opt) {
                            let (live_items, live_links) = if ws_opt.is_some() {
                                tstore.project_store_counts()
                            } else if let Ok(st_v) = tstore.viewer_stats() {
                                (st_v.items, st_v.links)
                            } else {
                                (0, 0)
                            };
                            if !last_stats.is_object() {
                                last_stats = json!({});
                            }
                            if let Some(obj) = last_stats.as_object_mut() {
                                obj.insert("items".to_string(), json!(live_items));
                                obj.insert("links".to_string(), json!(live_links));
                            }
                        }
                    }
                } else if (running || recorded_items == 0) && has_ws_db {
                    let lhome = bdir.join("locira_home");
                    if let Ok((tstore, _)) =
                        st_for_block.open_trainer_store(&format!("trainer:{slug}"), &lhome, &ws_dir)
                    {
                        let (live_items, live_links) = tstore.project_store_counts();
                        if live_items > 0 || recorded_items == 0 {
                            if !last_stats.is_object() {
                                last_stats = json!({});
                            }
                            if let Some(obj) = last_stats.as_object_mut() {
                                obj.insert("items".to_string(), json!(live_items));
                                obj.insert("links".to_string(), json!(live_links));
                            }
                        }
                    }
                }
                let meta_val: Value =
                    std::fs::read_to_string(packs_dir.join(format!("{slug}.meta.json")))
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_else(|| json!({}));
                let pack_path = packs_dir.join(format!("{slug}.ctxpack"));
                let pack_bytes = std::fs::metadata(&pack_path).map(|m| m.len()).unwrap_or(0);
                let covered_count = state_val
                    .get("covered_modules")
                    .and_then(|a| a.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                let last_eval: Value = std::fs::read_to_string(bdir.join("eval_scorecard.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .map(|ev| {
                        json!({
                            "verdict": ev.get("verdict").cloned().unwrap_or(Value::Null),
                            "mode": ev.get("mode").cloned().unwrap_or(Value::Null),
                            "updated_at": ev.get("updated_at").cloned().unwrap_or(Value::Null),
                            "metrics": ev.get("metrics").cloned().unwrap_or_else(|| json!({})),
                            "coverage_health": ev.get("coverage_health").cloned().unwrap_or_else(|| json!({})),
                            "reasons": ev.get("reasons").cloned().unwrap_or_else(|| json!([])),
                        })
                    })
                    .unwrap_or(Value::Null);
                trainers.push(json!({
                    "slug": slug.clone(),
                    "in_place": is_in_place,
                    "target_locira_home": t_home_str,
                    "target_workspace": t_ws_str,
                    "running": running,
                    "pid": pid,
                    "cycle": state_val.get("cycle").and_then(|v| v.as_u64()).unwrap_or(0),
                    "covered_modules": covered_count,
                    "total_study_secs": state_val.get("total_study_secs").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    "last_updated": state_val.get("last_updated").cloned().unwrap_or(Value::Null),
                    "last_stats": last_stats,
                    "last_plug": state_val.get("last_plug").cloned().unwrap_or_else(|| json!({})),
                    "coverage_health": state_val.get("coverage_health").cloned().unwrap_or_else(|| json!({})),
                    "last_eval": last_eval,
                    "active_settings": state_val.get("active_settings").cloned().unwrap_or(Value::Null),
                    "history": state_val.get("history").cloned().unwrap_or_else(|| json!([])),
                    "pack_bytes": pack_bytes,
                    "meta": meta_val,
                }));
                if !topics.iter().any(|t| t.get("slug").and_then(|v| v.as_str()) == Some(slug.as_str())) {
                    topics.push(json!({
                        "slug": slug,
                        "name": slug,
                        "summary": "Pulled or standalone trainer workspace",
                        "question": state_val.get("active_settings").and_then(|a| a.get("question")).and_then(|v| v.as_str()).unwrap_or(""),
                        "research_profile": "auto",
                        "curiosity_depth": "deep",
                        "module_count": 0,
                        "tags": [slug],
                        "in_place": is_in_place,
                        "target_locira_home": Value::Null,
                        "target_workspace": Value::Null,
                    }));
                }
            }
        }
        for t in &topics {
            let Some(slug_str) = t.get("slug").and_then(|s| s.as_str()) else {
                continue;
            };
            let is_ip = t.get("in_place").and_then(|b| b.as_bool()).unwrap_or(false);
            if !is_ip || trainers.iter().any(|tr| tr.get("slug").and_then(|s| s.as_str()) == Some(slug_str)) {
                continue;
            }
            let th = t.get("target_locira_home").and_then(|s| s.as_str()).map(str::to_string);
            let tw = t.get("target_workspace").and_then(|s| s.as_str()).map(str::to_string);
            let mut live_items = 0usize;
            let mut live_links = 0usize;
            if let Some(ref th_p) = th {
                let ws_opt = tw.as_deref().map(FsPath::new);
                if let Ok(tstore) = DualBrainStore::open(FsPath::new(th_p), ws_opt) {
                    (live_items, live_links) = if ws_opt.is_some() {
                        tstore.project_store_counts()
                    } else if let Ok(st_v) = tstore.viewer_stats() {
                        (st_v.items, st_v.links)
                    } else {
                        (0, 0)
                    };
                }
            }
            trainers.push(json!({
                "slug": slug_str,
                "in_place": true,
                "target_locira_home": th,
                "target_workspace": tw,
                "running": false,
                "pid": Value::Null,
                "cycle": 0,
                "covered_modules": 0,
                "total_study_secs": 0.0,
                "last_updated": Value::Null,
                "last_stats": { "items": live_items, "links": live_links },
                "last_plug": {},
                "coverage_health": {},
                "last_eval": Value::Null,
                "active_settings": Value::Null,
                "history": [],
                "pack_bytes": 0,
                "meta": {},
            }));
        }

        json!({
            "ok": true,
            "available": true,
            "trainer_dir": tdir_clone.display().to_string(),
            "topics": topics,
            "trainers": trainers,
            "defaults": trainer_defaults_json(),
        })
    })
    .await;

    match payload {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct TrainerStartBody {
    topic: Option<String>,
    question: Option<String>,
    model: Option<String>,
    endpoint: Option<String>,
    reasoning: Option<String>,
    research_profile: Option<String>,
    curiosity_depth: Option<String>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    top_k: Option<u32>,
    sleep_temperature: Option<f64>,
    rebuild_curriculum: Option<bool>,
    plan_only: Option<bool>,
    seeds: Option<Vec<String>>,
    study_minutes: Option<f64>,
    max_turns: Option<u32>,
    cooldown_secs: Option<u32>,
    max_cycles: Option<u32>,
    schedule: Option<String>,
    plug_mode: Option<String>,
    auto_plug: Option<bool>,
}

async fn post_trainer_start(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerStartBody>,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer/brain_trainer.py not found" })),
        )
            .into_response();
    };
    let question = body
        .question
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let topic_opt = body
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "__question__");
    let (raw_topic, slug) = if let Some(t) = topic_opt {
        match slugify_brain_id(t) {
            Ok(s) => (t.to_string(), s),
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    } else if !question.is_empty() {
        match slugify_question(&question) {
            Ok(s) => (s.clone(), s),
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    } else {
        ("food".to_string(), "food".to_string())
    };

    let model = body
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Qwen4-35B-A3B-Unbound")
        .to_string();
    let endpoint = body
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("http://127.0.0.1:8000/v1")
        .to_string();
    let reasoning = body
        .reasoning
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("max")
        .to_string();
    let research_profile = match body
        .research_profile
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("exact") => "exact".to_string(),
        Some("balanced") => "balanced".to_string(),
        Some("creative") => "creative".to_string(),
        Some("frontier") => "frontier".to_string(),
        _ => "auto".to_string(),
    };
    let explicit_depth = match body
        .curiosity_depth
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("practical") => Some("practical".to_string()),
        Some("deep") => Some("deep".to_string()),
        Some("unlimited") => Some("unlimited".to_string()),
        _ => None,
    };
    let study_minutes = body.study_minutes.unwrap_or(10.0).clamp(0.5, 240.0);
    let max_turns = body.max_turns.unwrap_or(40).clamp(1, 200);
    let cooldown_secs = body.cooldown_secs.unwrap_or(15).min(3600);
    let max_cycles = body.max_cycles.unwrap_or(0);
    let schedule = body.schedule.unwrap_or_default().trim().to_string();
    let plug_mode = match body.plug_mode.as_deref().map(str::trim) {
        Some("merge") => "merge".to_string(),
        _ => "sub-brain".to_string(),
    };
    let auto_plug = body.auto_plug.unwrap_or(false);
    let main_home = base_store.locira_home.display().to_string();
    let script_path = trainer_dir.join("brain_trainer.py");

    let mut args = vec![
        script_path.display().to_string(),
        raw_topic.clone(),
        "--daemon".to_string(),
        "--model".to_string(),
        model,
        "--endpoint".to_string(),
        endpoint,
        "--reasoning".to_string(),
        reasoning,
        "--research-profile".to_string(),
        research_profile,
        "--study-minutes".to_string(),
        format!("{study_minutes}"),
        "--max-turns".to_string(),
        max_turns.to_string(),
        "--cooldown-secs".to_string(),
        cooldown_secs.to_string(),
        "--max-cycles".to_string(),
        max_cycles.to_string(),
        "--plug-mode".to_string(),
        plug_mode,
        "--main-locira-home".to_string(),
        main_home,
    ];
    if !question.is_empty() {
        args.push("--question".to_string());
        args.push(question.clone());
    }
    if let Some(depth) = explicit_depth {
        args.push("--curiosity-depth".to_string());
        args.push(depth);
    }
    if let Some(t) = body.temperature.filter(|x| x.is_finite()) {
        args.push("--temperature".to_string());
        args.push(format!("{:.3}", t.clamp(0.0, 2.0)));
    }
    if let Some(tp) = body.top_p.filter(|x| x.is_finite()) {
        args.push("--top-p".to_string());
        args.push(format!("{:.3}", tp.clamp(0.05, 1.0)));
    }
    if let Some(tk) = body.top_k {
        args.push("--top-k".to_string());
        args.push(tk.min(500).to_string());
    }
    if let Some(st_temp) = body.sleep_temperature.filter(|x| x.is_finite()) {
        args.push("--sleep-temperature".to_string());
        args.push(format!("{:.3}", st_temp.clamp(0.0, 1.5)));
    }
    if body.rebuild_curriculum == Some(true) {
        args.push("--rebuild-curriculum".to_string());
    }
    if body.plan_only == Some(true) {
        args.push("--plan-only".to_string());
    }
    if let Some(seeds) = body.seeds.as_ref() {
        for seed in seeds
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .take(12)
        {
            args.push("--seed".to_string());
            args.push(seed.to_string());
        }
    }
    if !schedule.is_empty() {
        args.push("--schedule".to_string());
        args.push(schedule);
    }
    if auto_plug {
        args.push("--auto-plug".to_string());
    } else {
        args.push("--no-auto-plug".to_string());
    }

    let topic_cfg_path = trainer_dir.join("topics").join(format!("{slug}.json"));
    if let Ok(raw_topic_cfg) = std::fs::read_to_string(&topic_cfg_path) {
        if let Ok(tval) = serde_json::from_str::<Value>(&raw_topic_cfg) {
            if let Some(th) = tval
                .get("target_locira_home")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                args.push("--target-locira-home".to_string());
                args.push(th.to_string());
            }
            if let Some(tw) = tval
                .get("target_workspace")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                args.push("--target-workspace".to_string());
                args.push(tw.to_string());
            }
        }
    }

    let run = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::task::spawn_blocking(move || {
            std::process::Command::new("python3")
                .args(&args)
                .output()
        }),
    )
    .await;

    match run {
        Ok(Ok(Ok(out))) => {
            let stdout_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr_s = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Json(json!({
                    "ok": true,
                    "topic": raw_topic,
                    "slug": slug,
                    "question": question,
                    "output": stdout_s,
                }))
                .into_response()
            } else {
                let err_msg = if stderr_s.is_empty() {
                    stdout_s
                } else {
                    stderr_s
                };
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": err_msg })),
                )
                    .into_response()
            }
        }
        Ok(Ok(Err(e))) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("Failed to spawn python3: {e}") })),
        )
            .into_response(),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(json!({ "ok": false, "error": "Trainer launcher timed out after 30s" })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct TrainerPlugBody {
    topic: Option<String>,
    mode: Option<String>,
    trust_pack: Option<bool>,
}

async fn post_trainer_plug(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerPlugBody>,
) -> impl IntoResponse {
    let (brain_id, base_store, base_researcher) =
        match st.resolve_base(&headers, bq.brain.as_deref()) {
            Ok(triple) => triple,
            Err(resp) => return resp,
        };
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer/packs not found" })),
        )
            .into_response();
    };
    let raw_topic = body
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("food");
    let slug = match slugify_brain_id(raw_topic) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let packs_dir = trainer_dir.join("packs");
    let pack_path = packs_dir.join(format!("{slug}.ctxpack"));
    let bytes = match tokio::fs::read(&pack_path).await {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "ok": false,
                    "error": format!("No exported pack found at {} ({e}). Train '{slug}' first.", pack_path.display())
                })),
            )
                .into_response();
        }
    };

    let meta_path = packs_dir.join(format!("{slug}.meta.json"));
    let meta: Option<Value> = tokio::fs::read_to_string(&meta_path)
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let summary = meta
        .as_ref()
        .and_then(|m| m.get("summary"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let tags: Vec<String> = meta
        .as_ref()
        .and_then(|m| m.get("tags"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let mode = body.mode.as_deref().unwrap_or("sub-brain");
    let trust_pack = body.trust_pack.unwrap_or(true);

    install_ctxpack_into_brain(
        &st,
        &headers,
        &brain_id,
        bq.brain.as_deref(),
        &base_store,
        &base_researcher,
        bytes,
        mode,
        Some(slug),
        summary,
        tags,
        trust_pack,
    )
    .await
}

#[derive(Deserialize, Default)]
struct TrainerImportBrainBody {
    source_brain_id: String,
    source_project: Option<String>,
    target_slug: Option<String>,
    focus_question: Option<String>,
    clone_sandbox: Option<bool>,
}

async fn post_trainer_import_brain(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerImportBrainBody>,
) -> impl IntoResponse {
    let (_, caller_base, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let Some(trainer_dir) = resolve_trainer_dir(&caller_base.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer directory not found" })),
        )
            .into_response();
    };

    let src_brain_id = body.source_brain_id.trim().to_string();
    if src_brain_id.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "source_brain_id is required" })),
        )
            .into_response();
    }
    let src_project = body
        .source_project
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "__all__" && *s != "permanent")
        .map(str::to_string);
    let focus_q = body
        .focus_question
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clone_sandbox = body.clone_sandbox.unwrap_or(false);

    let (_, src_store_resolved, _) = match st.resolve_base(&headers, Some(&src_brain_id)) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };

    let explicit_target_slug = body
        .target_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let tdir_clone = trainer_dir.clone();
    let src_brain_clone = src_brain_id.clone();
    let src_home_clone = src_store_resolved.locira_home.clone();
    let src_proj_clone = src_project.clone();
    let focus_clone = focus_q.clone();

    let work = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let mut target_locira_home = src_home_clone.clone();
        let mut target_workspace: Option<PathBuf> = None;
        let mut resolved_project_name: Option<String> = None;
        let mut source_summary = String::new();

        if let Some(ref proj_key) = src_proj_clone {
            let reg = DualBrainStore::open(&src_home_clone, None)?;
            let projects = reg.list_projects()?;
            let matched = projects
                .into_iter()
                .find(|p| p.name == *proj_key || p.uid == *proj_key)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "Registered project '{}' not found in {}",
                        proj_key,
                        src_brain_clone
                    )
                })?;
            target_locira_home = src_home_clone.clone();
            target_workspace = Some(PathBuf::from(&matched.root_path));
            resolved_project_name = Some(matched.name.clone());
            if let Some(sum) = matched.summary.filter(|s| !s.trim().is_empty()) {
                source_summary = sum;
            }
        } else if let Some(raw_src_slug) = src_brain_clone.strip_prefix("trainer:") {
            let src_slug = slugify_brain_id(raw_src_slug)?;
            let src_bdir = tdir_clone.join("brains").join(&src_slug);
            target_locira_home = src_bdir.join("locira_home");
            target_workspace = Some(src_bdir.join("workspace"));
            resolved_project_name = Some(src_slug);
        }

        let raw_target = explicit_target_slug
            .or(resolved_project_name)
            .unwrap_or_else(|| src_brain_clone.trim_start_matches("trainer:").to_string());
        let slug_clone = slugify_brain_id(&raw_target)?;
        if source_summary.is_empty() {
            source_summary = format!("Continuing direct retraining on {slug_clone}.");
        }

        let is_same_trainer =
            src_proj_clone.is_none() && src_brain_clone == format!("trainer:{slug_clone}");

        let (total_items, total_links, imported, skipped) = if !clone_sandbox {
            let real_store = DualBrainStore::open(&target_locira_home, target_workspace.as_deref())?;
            let (ti, tl) = if target_workspace.is_some() {
                real_store.project_store_counts()
            } else {
                let st_v = real_store.viewer_stats()?;
                (st_v.items, st_v.links)
            };
            (ti, tl, 0usize, 0usize)
        } else {
            let brain_dir = tdir_clone.join("brains").join(&slug_clone);
            let target_home = brain_dir.join("locira_home");
            let target_ws = brain_dir.join("workspace");
            std::fs::create_dir_all(&target_home)?;
            std::fs::create_dir_all(&target_ws)?;

            let mut imp = 0usize;
            let mut skp = 0usize;

            if !is_same_trainer {
                let pack_bytes: Vec<u8> = if let Some(ref ws_path) = target_workspace {
                    let uniq_ns = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    let tmp_home = std::env::temp_dir()
                        .join(format!("locira_tr_imp_{}_{}", std::process::id(), uniq_ns));
                    std::fs::create_dir_all(&tmp_home)?;
                    let p_store = DualBrainStore::open(&tmp_home, Some(ws_path));
                    let exp = p_store.and_then(|s| {
                        export_ctxpack_bytes(
                            &s,
                            None,
                            false,
                            Some(&slug_clone),
                            None,
                            Some(&source_summary),
                            Vec::new(),
                            Vec::new(),
                        )
                    });
                    let _ = std::fs::remove_dir_all(&tmp_home);
                    let (bytes, _) = exp?;
                    bytes
                } else {
                    let s_store = DualBrainStore::open(&target_locira_home, None)?;
                    let (bytes, _) = export_ctxpack_bytes(
                        &s_store,
                        None,
                        false,
                        Some(&slug_clone),
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    )?;
                    bytes
                };

                let target_store = if target_ws.join(".locira").is_dir() {
                    DualBrainStore::open(&target_home, Some(&target_ws))?
                } else {
                    DualBrainStore::init_project_with_tags(
                        &target_home,
                        &target_ws,
                        &slug_clone,
                        Some(&source_summary),
                        vec![slug_clone.clone()],
                    )?
                };
                let (rep, _) = import_ctxpack_bytes_with_trust(&target_store, &pack_bytes, true)?;
                imp = rep.imported;
                skp = rep.skipped;
            }

            let final_store = if target_ws.join(".locira").is_dir() {
                DualBrainStore::open(&target_home, Some(&target_ws))?
            } else {
                DualBrainStore::init_project_with_tags(
                    &target_home,
                    &target_ws,
                    &slug_clone,
                    Some(&source_summary),
                    vec![slug_clone.clone()],
                )?
            };
            let (ti, tl) = final_store.project_store_counts();
            (ti, tl, imp, skp)
        };

        let topics_dir = tdir_clone.join("topics");
        std::fs::create_dir_all(&topics_dir)?;
        let topic_path = topics_dir.join(format!("{slug_clone}.json"));
        let mut topic_val: Value = if topic_path.is_file() {
            std::fs::read_to_string(&topic_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({}))
        } else {
            json!({
                "slug": slug_clone,
                "name": slug_clone.replace('-', " "),
                "persona": format!("Deep domain specialist continuing & expanding {slug_clone}."),
                "summary": source_summary,
                "curiosity_depth": "deep",
                "research_profile": "auto",
                "tags": [slug_clone],
                "initial_seeds": [],
                "modules": [
                    {
                        "id": "m01_consolidate_gaps",
                        "title": format!("Audit & Expand {} Knowledge", slug_clone),
                        "topic": format!("{slug_clone}/core"),
                        "goal": format!("Recall existing knowledge in {slug_clone}, verify formulas/facts, resolve contradictions, and deepen thin areas.")
                    }
                ]
            })
        };

        if let Some(obj) = topic_val.as_object_mut() {
            if !clone_sandbox {
                obj.insert("in_place".to_string(), json!(true));
                obj.insert(
                    "target_locira_home".to_string(),
                    json!(target_locira_home.display().to_string()),
                );
                obj.insert(
                    "target_workspace".to_string(),
                    target_workspace
                        .as_ref()
                        .map(|p| json!(p.display().to_string()))
                        .unwrap_or(Value::Null),
                );
                obj.insert("source_brain_id".to_string(), json!(src_brain_clone));
                obj.insert(
                    "source_project".to_string(),
                    src_proj_clone
                        .as_ref()
                        .map(|s| json!(s))
                        .unwrap_or(Value::Null),
                );
            } else {
                obj.insert("in_place".to_string(), json!(false));
                obj.remove("target_locira_home");
                obj.remove("target_workspace");
            }
        }

        let mut focus_added = false;
        if let Some(ref fq) = focus_clone {
            if let Some(obj) = topic_val.as_object_mut() {
                let now_ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                let mods = obj
                    .entry("modules")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| anyhow::anyhow!("invalid modules array"))?;
                let short: String = fq.chars().take(64).collect();
                mods.push(json!({
                    "id": format!("m_add_{now_ts}"),
                    "title": format!("Expand: {short}"),
                    "topic": format!("{slug_clone}/extension"),
                    "goal": fq,
                }));
                let seeds = obj
                    .entry("initial_seeds")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| anyhow::anyhow!("invalid initial_seeds array"))?;
                seeds.push(json!(fq));
                if obj.get("question").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    obj.insert("question".to_string(), json!(fq));
                }
                focus_added = true;
            }
        }
        std::fs::write(&topic_path, serde_json::to_string_pretty(&topic_val)?)?;

        Ok(json!({
            "ok": true,
            "slug": slug_clone,
            "in_place": !clone_sandbox,
            "continued": !clone_sandbox || is_same_trainer,
            "imported": imported,
            "skipped": skipped,
            "target_locira_home": target_locira_home.display().to_string(),
            "target_workspace": target_workspace.as_ref().map(|p| p.display().to_string()),
            "total_items": total_items,
            "total_links": total_links,
            "focus_added": focus_added,
        }))
    })
    .await;

    match work {
        Ok(Ok(v)) => {
            if let Some(s) = v.get("slug").and_then(|x| x.as_str()) {
                st.cache.write().remove(&format!("trainer:{s}"));
            }
            Json(v).into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct TrainerStopBody {
    topic: Option<String>,
}

async fn post_trainer_stop(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerStopBody>,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer directory not found" })),
        )
            .into_response();
    };
    let slug_opt = body
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| slugify_brain_id(s).ok());
    let stop_script = trainer_dir.join("stop.sh");
    let slug_for_cmd = slug_opt.clone();

    let run = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        tokio::task::spawn_blocking(move || {
            let mut cmd = std::process::Command::new("bash");
            cmd.arg(stop_script);
            if let Some(ref slug) = slug_for_cmd {
                cmd.arg(slug);
            }
            cmd.output()
        }),
    )
    .await;

    match run {
        Ok(Ok(Ok(out))) => {
            let stdout_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr_s = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Json(json!({
                    "ok": true,
                    "topic": slug_opt,
                    "output": stdout_s,
                }))
                .into_response()
            } else {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "ok": false, "error": if stderr_s.is_empty() { stdout_s } else { stderr_s } })),
                )
                    .into_response()
            }
        }
        Ok(Ok(Err(e))) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(json!({ "ok": false, "error": "Trainer stop timed out after 15s" })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
struct TrainerLogQuery {
    brain: Option<String>,
    topic: Option<String>,
    lines: Option<usize>,
}

async fn get_trainer_log(
    State(st): State<ServerState>,
    Query(q): Query<TrainerLogQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, q.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let raw_topic = q
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("food");
    let slug = slugify_brain_id(raw_topic).unwrap_or_else(|_| "food".to_string());
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return Json(json!({
            "ok": true,
            "slug": slug,
            "running": false,
            "pid": null,
            "log": "",
        }))
        .into_response();
    };
    let max_lines = q.lines.unwrap_or(400).clamp(20, 2000);
    let brain_dir = trainer_dir.join("brains").join(&slug);
    let (running, pid) = read_trainer_pid(&brain_dir);
    let log_path = brain_dir.join("trainer.log");

    let log_text = tokio::task::spawn_blocking(move || -> String {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut f) = std::fs::File::open(&log_path) else {
            return String::new();
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let tail_bytes: u64 = 65536;
        if len > tail_bytes {
            let _ = f.seek(SeekFrom::Start(len - tail_bytes));
        }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() {
            return String::new();
        }
        let raw = String::from_utf8_lossy(&buf);
        let mut lines: Vec<&str> = raw.lines().collect();
        if len > tail_bytes && !lines.is_empty() {
            lines.remove(0);
        }
        if lines.len() > max_lines {
            let start = lines.len() - max_lines;
            lines = lines[start..].to_vec();
        }
        lines.join("\n")
    })
    .await
    .unwrap_or_default();

    Json(json!({
        "ok": true,
        "slug": slug,
        "running": running,
        "pid": pid,
        "log": log_text,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
struct TrainerModelsBody {
    endpoint: Option<String>,
}

async fn post_trainer_models(Json(body): Json<TrainerModelsBody>) -> impl IntoResponse {
    let endpoint = body
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("http://127.0.0.1:8000/v1")
        .trim_end_matches('/')
        .to_string();
    let url = format!("{endpoint}/models");
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e.to_string(), "models": [] })),
            )
                .into_response();
        }
    };

    match client.get(&url).send().await {
        Ok(resp) => match resp.error_for_status() {
            Ok(ok_resp) => match ok_resp.json::<Value>().await {
                Ok(v) => {
                    let mut models: Vec<String> = Vec::new();
                    if let Some(arr) = v.get("data").and_then(|d| d.as_array()) {
                        for item in arr {
                            if let Some(id) = item.get("id").and_then(|s| s.as_str()) {
                                let t = id.trim();
                                if !t.is_empty() && !models.iter().any(|m| m == t) {
                                    models.push(t.to_string());
                                }
                            }
                        }
                    }
                    Json(json!({
                        "ok": true,
                        "endpoint": endpoint,
                        "models": models,
                    }))
                    .into_response()
                }
                Err(e) => (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "ok": false, "error": e.to_string(), "models": [] })),
                )
                    .into_response(),
            },
            Err(e) => (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "ok": false, "error": e.to_string(), "models": [] })),
            )
                .into_response(),
        },
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string(), "models": [] })),
        )
            .into_response(),
    }
}

async fn emit_sleep_telemetry(
    tel: &Arc<dyn TelemetrySink>,
    nodes: &[i64],
    edges: &[(i64, i64)],
) {
    let sid = "sleep_wave".to_string();
    tel.emit(TelemetryEvent::RecallStart {
        recall_id: sid.clone(),
        query: "Sleep Consolidation".into(),
        intent: "sleep_consolidation".into(),
        source: "sleep".into(),
    })
    .await;
    if !nodes.is_empty() {
        tel.emit(TelemetryEvent::InternHit {
            recall_id: sid.clone(),
            intern: "sleep".into(),
            color: "#facc15".into(),
            node_ids: nodes.to_vec(),
            t_offset_ms: 10,
        })
        .await;
    }
    if !edges.is_empty() {
        tel.emit(TelemetryEvent::SpreadingEdge {
            recall_id: sid.clone(),
            edges: edges.to_vec(),
        })
        .await;
    }
    tel.emit(TelemetryEvent::BriefReady {
        recall_id: sid,
        total_ms: 0.0,
        item_count: nodes.len(),
        query: None,
        brief_text: None,
    })
    .await;
}

async fn sleep_brain_and_projects(
    srv: &ServerState,
    brain_id: &str,
    base_store: Arc<DualBrainStore>,
    base_researcher: Arc<LeadResearcher>,
) -> (Value, Vec<i64>, Vec<(i64, i64)>) {
    append_sleep_log(
        &srv.sleep_log,
        &format!("[Sleep] Running consolidation & dreaming on Permanent Brain '{brain_id}'..."),
    );
    let perm_res = base_store
        .run_sleep_consolidation_with_infer(Some(base_researcher.infer.as_ref()))
        .await;
    let mut all_nodes = Vec::new();
    let mut all_edges = Vec::new();
    let perm_json = match perm_res {
        Ok((rep, nodes, edges)) => {
            append_sleep_log(
                &srv.sleep_log,
                &format!(
                    "[Sleep] Permanent '{brain_id}': sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                    rep.items_reclassified,
                    rep.links_created,
                    rep.llm_items_processed,
                    rep.llm_lessons_extracted,
                    rep.llm_curiosity_seeds,
                    rep.lessons_graduated,
                    rep.sleep_warning
                        .as_ref()
                        .map(|w| format!(" (warning: {w})"))
                        .unwrap_or_default()
                ),
            );
            all_nodes.extend(nodes);
            all_edges.extend(edges);
            json!({ "ok": true, "report": rep })
        }
        Err(e) => {
            append_sleep_log(
                &srv.sleep_log,
                &format!("[Sleep] Permanent '{brain_id}' error: {e}"),
            );
            json!({ "ok": false, "error": e.to_string() })
        }
    };

    let startup_proj_canon = base_store
        .project_dir
        .as_ref()
        .and_then(|d| d.parent())
        .and_then(|p| p.canonicalize().ok());
    let mut project_reports = Vec::new();
    let mut projects_slept = 0usize;

    for proj in base_store.list_projects().unwrap_or_default() {
        let proj_path = FsPath::new(&proj.root_path);
        let dot = proj_path.join(".locira");
        let has_db = dot.join("memory.db").is_file() || dot.join("project.db").is_file();
        if !proj_path.is_dir() || !has_db {
            continue;
        }
        if startup_proj_canon
            .as_ref()
            .is_some_and(|sp| proj_path.canonicalize().ok().as_ref() == Some(sp))
        {
            continue;
        }
        append_sleep_log(
            &srv.sleep_log,
            &format!("[Sleep] Running Project Brain '{}' ({})...", proj.name, proj.root_path),
        );
        match srv.open_project_store(brain_id, &base_store, &proj) {
            Ok((p_store, p_res)) => {
                match p_store
                    .run_sleep_consolidation_with_infer(Some(p_res.infer.as_ref()))
                    .await
                {
                    Ok((rep, nodes, edges)) => {
                        projects_slept += 1;
                        append_sleep_log(
                            &srv.sleep_log,
                            &format!(
                                "[Sleep] Project '{}': sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                                proj.name,
                                rep.items_reclassified,
                                rep.links_created,
                                rep.llm_items_processed,
                                rep.llm_lessons_extracted,
                                rep.llm_curiosity_seeds,
                                rep.lessons_graduated,
                                rep.sleep_warning
                                    .as_ref()
                                    .map(|w| format!(" (warning: {w})"))
                                    .unwrap_or_default()
                            ),
                        );
                        all_nodes.extend(nodes);
                        all_edges.extend(edges);
                        project_reports.push(json!({
                            "uid": proj.uid,
                            "name": proj.name,
                            "root_path": proj.root_path,
                            "ok": true,
                            "report": rep,
                        }));
                    }
                    Err(e) => {
                        append_sleep_log(
                            &srv.sleep_log,
                            &format!("[Sleep] Project '{}' error: {e}", proj.name),
                        );
                        project_reports.push(json!({
                            "uid": proj.uid,
                            "name": proj.name,
                            "root_path": proj.root_path,
                            "ok": false,
                            "error": e.to_string(),
                        }));
                    }
                }
            }
            Err(err) => {
                append_sleep_log(
                    &srv.sleep_log,
                    &format!("[Sleep] Project '{}' open error: {err}", proj.name),
                );
                project_reports.push(json!({
                    "uid": proj.uid,
                    "name": proj.name,
                    "root_path": proj.root_path,
                    "ok": false,
                    "error": err,
                }));
            }
        }
    }

    (
        json!({
            "ok": true,
            "brain_id": brain_id,
            "permanent": perm_json,
            "projects": project_reports,
            "projects_slept": projects_slept,
        }),
        all_nodes,
        all_edges,
    )
}

async fn get_projects(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (brain_id, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let list = match base_store.list_projects() {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let mut enriched = Vec::with_capacity(list.len() + 1);
    for proj in list {
        let proj_path = FsPath::new(&proj.root_path);
        let dot = proj_path.join(".locira");
        let exists_on_disk = proj_path.is_dir() && dot.is_dir();
        if !exists_on_disk && proj.root_path.starts_with("/lab/") {
            continue;
        }
        let (items, links) = if exists_on_disk {
            st.open_project_store(&brain_id, &base_store, &proj)
                .map(|(ps, _)| ps.project_store_counts())
                .unwrap_or((0, 0))
        } else {
            (0, 0)
        };
        enriched.push(json!({
            "uid": proj.uid,
            "name": proj.name,
            "root_path": proj.root_path,
            "summary": proj.summary,
            "created_at": proj.created_at,
            "last_active": proj.last_active,
            "exists_on_disk": exists_on_disk,
            "items": items,
            "links": links,
        }));
    }
    if let Some((suid, startup_name, startup_root)) = startup_project_meta(&base_store) {
        let (s_items, s_links) = base_store.project_store_counts();
        let now_ts = now_unix_ts();
        if let Some(pos) = enriched
            .iter()
            .position(|e| e.get("uid").and_then(|v| v.as_str()) == Some(suid.as_str()))
        {
            enriched[pos]["name"] = json!(startup_name);
            enriched[pos]["root_path"] = json!(startup_root);
            enriched[pos]["exists_on_disk"] = json!(true);
            enriched[pos]["items"] = json!(s_items);
            enriched[pos]["links"] = json!(s_links);
        } else {
            enriched.insert(
                0,
                json!({
                    "uid": suid,
                    "name": startup_name,
                    "root_path": startup_root,
                    "summary": "Active startup project store",
                    "created_at": now_ts,
                    "last_active": now_ts,
                    "exists_on_disk": true,
                    "items": s_items,
                    "links": s_links,
                }),
            );
        }
    }
    let (perm_items, perm_links) = base_store.permanent_store_counts();
    Json(json!({
        "brain_id": brain_id,
        "active_startup_project": base_store.project_uid,
        "permanent": { "items": perm_items, "links": perm_links },
        "projects": enriched,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
struct RegisterProjectBody {
    path: String,
    name: Option<String>,
    summary: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

async fn post_register_project(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<RegisterProjectBody>,
) -> impl IntoResponse {
    let (brain_id, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let raw_path = body.path.trim();
    if raw_path.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Enter a project folder path." })),
        )
            .into_response();
    }
    let expanded = if raw_path == "~" {
        user_home_dir()
    } else if let Some(rest) = raw_path.strip_prefix("~/") {
        user_home_dir().join(rest)
    } else {
        PathBuf::from(raw_path)
    };
    if !expanded.is_dir() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": format!("Directory does not exist: {}", expanded.display()) })),
        )
            .into_response();
    }
    let resolved_dir = if !expanded.join(".locira").join("memory.db").is_file()
        && expanded
            .join("workspace")
            .join(".locira")
            .join("memory.db")
            .is_file()
    {
        expanded.join("workspace")
    } else {
        expanded
    };
    let canon = resolved_dir.canonicalize().unwrap_or(resolved_dir);
    let existing_name = {
        let cfg_path = canon.join(".locira").join("config.toml");
        if cfg_path.is_file() {
            LociraConfig::load_or_default(&cfg_path)
                .ok()
                .map(|c| c.project.name)
                .filter(|n| !n.trim().is_empty())
        } else {
            None
        }
    };
    let eff_name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(existing_name)
        .unwrap_or_else(|| {
            canon
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "project".into())
        });

    let tags: Vec<String> = body
        .tags
        .unwrap_or_default()
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    let p_store = match DualBrainStore::init_project_with_tags(
        &base_store.locira_home,
        &canon,
        &eff_name,
        body.summary.as_deref(),
        tags.clone(),
    ) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let uid = p_store.project_uid.clone().unwrap_or_default();
    let (items, links) = p_store.project_store_counts();
    st.cache.write().remove(&format!("{brain_id}::{uid}"));

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "brain_id": brain_id,
            "project": {
                "uid": uid,
                "name": eff_name,
                "root_path": canon.display().to_string(),
                "exists_on_disk": true,
                "tags": tags,
                "items": items,
                "links": links,
            }
        })),
    )
        .into_response()
}

async fn post_rename_project(
    State(st): State<ServerState>,
    Path(uid): Path<String>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<RenameBody>,
) -> impl IntoResponse {
    let trimmed = body.name.trim().to_string();
    if trimmed.is_empty() || trimmed.chars().count() > 80 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Name must be between 1 and 80 characters" })),
        )
            .into_response();
    }
    let (_, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let root_path_opt = base_store
        .list_projects()
        .ok()
        .and_then(|ps| ps.into_iter().find(|p| p.uid == uid).map(|p| p.root_path));
    match base_store.rename_project(&uid, &trimmed) {
        Ok(true) => {
            if let Some(root_p) = root_path_opt {
                let cfg_path = FsPath::new(&root_p).join(".locira").join("config.toml");
                if let Ok(raw) = std::fs::read_to_string(&cfg_path) {
                    let mut in_project = false;
                    let mut updated_lines = Vec::new();
                    let escaped = serde_json::to_string(&trimmed).unwrap_or_else(|_| format!("\"{trimmed}\""));
                    for line in raw.lines() {
                        let t = line.trim();
                        if t.starts_with('[') && t.ends_with(']') {
                            in_project = t == "[project]";
                            updated_lines.push(line.to_string());
                        } else if in_project && t.starts_with("name") && t[4..].trim_start().starts_with('=') {
                            updated_lines.push(format!("name = {escaped}"));
                        } else {
                            updated_lines.push(line.to_string());
                        }
                    }
                    let _ = std::fs::write(&cfg_path, updated_lines.join("\n") + "\n");
                }
            }
            Json(json!({ "ok": true, "uid": uid, "name": trimmed })).into_response()
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("Project '{uid}' not found") })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn delete_project(
    State(st): State<ServerState>,
    Path(uid): Path<String>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (brain_id, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    match base_store.unregister_project(&uid) {
        Ok(removed) => {
            st.cache.write().remove(&format!("{brain_id}::{uid}"));
            Json(json!({ "ok": true, "removed": removed })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn get_sleep_log(State(st): State<ServerState>) -> impl IntoResponse {
    let running = st.sleep_running.load(Ordering::Relaxed);
    let (log, updated_at) = st.sleep_log.read().clone();
    Json(json!({
        "running": running,
        "log": log,
        "updated_at": updated_at,
    }))
    .into_response()
}

async fn post_sleep_project(
    State(st): State<ServerState>,
    Path(uid): Path<String>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (brain_id, base_store, base_researcher) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let (proj_name, proj_root, p_store, p_res) =
        if base_store.project_uid.as_deref() == Some(uid.as_str()) {
            let root = base_store
                .project_dir
                .as_deref()
                .map(|d| {
                    if d.file_name().and_then(|s| s.to_str()) == Some(".locira") {
                        d.parent().unwrap_or(d)
                    } else {
                        d
                    }
                    .to_string_lossy()
                    .to_string()
                })
                .unwrap_or_default();
            let pname = Some(base_store.config.read().project.name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| uid.clone());
            (pname, root, base_store.clone(), base_researcher.clone())
        } else {
            let Some(proj) = base_store
                .list_projects()
                .unwrap_or_default()
                .into_iter()
                .find(|p| p.uid == uid)
            else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "ok": false, "error": format!("Project '{uid}' not found") })),
                )
                    .into_response();
            };
            let (ps, pr) = match st.open_project_store(&brain_id, &base_store, &proj) {
                Ok(pair) => pair,
                Err(e) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "ok": false, "error": e })),
                    )
                        .into_response();
                }
            };
            (proj.name, proj.root_path, ps, pr)
        };
    if st
        .sleep_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "Sleep consolidation is already running" })),
        )
            .into_response();
    }
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());
    reset_sleep_log(
        &st.sleep_log,
        &format!("[Sleep] Starting sleep consolidation for Project '{proj_name}' ({proj_root})..."),
    );
    match p_store
        .run_sleep_consolidation_with_infer(Some(p_res.infer.as_ref()))
        .await
    {
        Ok((rep, nodes, edges)) => {
            append_sleep_log(
                &st.sleep_log,
                &format!(
                    "[Sleep] Finished '{proj_name}': sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                    rep.items_reclassified,
                    rep.links_created,
                    rep.llm_items_processed,
                    rep.llm_lessons_extracted,
                    rep.llm_curiosity_seeds,
                    rep.lessons_graduated,
                    rep.sleep_warning
                        .as_ref()
                        .map(|w| format!(" (warning: {w})"))
                        .unwrap_or_default()
                ),
            );
            emit_sleep_telemetry(&st.default.telemetry_sink, &nodes, &edges).await;
            Json(json!({
                "ok": true,
                "project": { "uid": uid, "name": proj_name, "root_path": proj_root },
                "report": rep,
            }))
            .into_response()
        }
        Err(e) => {
            append_sleep_log(&st.sleep_log, &format!("[Sleep] Error: {e}"));
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response()
        }
    }
}

async fn post_sleep_all_projects(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (brain_id, base_store, base_researcher) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    if st
        .sleep_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "Sleep consolidation is already running" })),
        )
            .into_response();
    }
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());
    reset_sleep_log(
        &st.sleep_log,
        &format!("[Sleep All] Sleeping Permanent Brain '{brain_id}' + all registered projects..."),
    );
    let (summary, nodes, edges) =
        sleep_brain_and_projects(&st, &brain_id, base_store, base_researcher).await;
    append_sleep_log(&st.sleep_log, "[Sleep All] Sweep finished.");
    emit_sleep_telemetry(&st.default.telemetry_sink, &nodes, &edges).await;
    Json(summary).into_response()
}

async fn post_sleep(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    if !layers.include_permanent && layers.projects.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": "No brains are turned ON — turn on Permanent or at least one Project Brain first."
            })),
        )
            .into_response();
    }
    if st
        .sleep_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "Sleep consolidation is already running" })),
        )
            .into_response();
    }
    let _sleep_guard = BoolResetGuard(st.sleep_running.clone());

    let mut target_names: Vec<String> = Vec::new();
    if layers.include_permanent {
        target_names.push(format!("Permanent ({})", layers.brain_id));
    }
    for (_, pname, _, _, _) in &layers.projects {
        target_names.push(pname.clone());
    }
    reset_sleep_log(
        &st.sleep_log,
        &format!(
            "[Sleep] Starting sleep consolidation on selected layer(s): {}...",
            target_names.join(", ")
        ),
    );

    let cfg_sleep = layers.base_store.config.read().sleep.clone();
    let mut agg = SleepReport {
        duplicates_merged: 0,
        links_created: 0,
        links_pruned: 0,
        lessons_graduated: 0,
        items_reclassified: 0,
        anchors_checked: 0,
        anchors_changed: 0,
        items_pruned: 0,
        proposed_weights: None,
        llm_items_processed: 0,
        llm_lessons_extracted: 0,
        llm_facts_extracted: 0,
        llm_curiosity_seeds: 0,
        llm_self_reflections: 0,
        sleep_provider: cfg_sleep.provider,
        sleep_model: cfg_sleep.model,
        sleep_warning: None,
        topic_coverage_entropy: 1.0,
        max_topic_share: 0.0,
        top_topic_path: None,
    };
    let mut all_nodes: Vec<i64> = Vec::new();
    let mut all_edges: Vec<(i64, i64)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut any_ok = false;
    let mut last_err: Option<String> = None;

    let mut merge_report = |rep: SleepReport, nodes: Vec<i64>, edges: Vec<(i64, i64)>| {
        any_ok = true;
        agg.duplicates_merged += rep.duplicates_merged;
        agg.links_created += rep.links_created;
        agg.links_pruned += rep.links_pruned;
        agg.lessons_graduated += rep.lessons_graduated;
        agg.items_reclassified += rep.items_reclassified;
        agg.anchors_checked += rep.anchors_checked;
        agg.anchors_changed += rep.anchors_changed;
        agg.items_pruned += rep.items_pruned;
        if agg.proposed_weights.is_none() {
            agg.proposed_weights = rep.proposed_weights;
        }
        agg.llm_items_processed += rep.llm_items_processed;
        agg.llm_lessons_extracted += rep.llm_lessons_extracted;
        agg.llm_facts_extracted += rep.llm_facts_extracted;
        agg.llm_curiosity_seeds += rep.llm_curiosity_seeds;
        agg.llm_self_reflections += rep.llm_self_reflections;
        if !rep.sleep_provider.is_empty() {
            agg.sleep_provider = rep.sleep_provider;
        }
        if !rep.sleep_model.is_empty() {
            agg.sleep_model = rep.sleep_model;
        }
        if let Some(w) = rep.sleep_warning {
            warnings.push(w);
        }
        if rep.top_topic_path.is_some() && agg.top_topic_path.is_none() {
            agg.topic_coverage_entropy = rep.topic_coverage_entropy;
            agg.max_topic_share = rep.max_topic_share;
            agg.top_topic_path = rep.top_topic_path;
        }
        all_nodes.extend(nodes);
        all_edges.extend(edges);
    };

    if layers.include_permanent {
        append_sleep_log(
            &st.sleep_log,
            &format!("[Sleep] Consolidating Permanent Brain '{}'...", layers.brain_id),
        );
        match layers
            .base_store
            .run_sleep_consolidation_with_infer_targets(
                Some(layers.base_researcher.infer.as_ref()),
                &[StoreTarget::Permanent],
            )
            .await
        {
            Ok((rep, nodes, edges)) => {
                append_sleep_log(
                    &st.sleep_log,
                    &format!(
                        "[Sleep] Permanent '{}' done: sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds{}",
                        layers.brain_id,
                        rep.items_reclassified,
                        rep.links_created,
                        rep.llm_items_processed,
                        rep.llm_lessons_extracted,
                        rep.llm_curiosity_seeds,
                        rep.sleep_warning
                            .as_ref()
                            .map(|w| format!(" (warning: {w})"))
                            .unwrap_or_default()
                    ),
                );
                merge_report(rep, nodes, edges);
            }
            Err(e) => {
                let es = e.to_string();
                append_sleep_log(&st.sleep_log, &format!("[Sleep] Permanent error: {es}"));
                last_err = Some(es);
            }
        }
    }

    for (_, pname, proot, pstore, pres) in &layers.projects {
        append_sleep_log(
            &st.sleep_log,
            &format!("[Sleep] Consolidating Project '{}' ({})...", pname, proot),
        );
        match pstore
            .run_sleep_consolidation_with_infer_targets(
                Some(pres.infer.as_ref()),
                &[StoreTarget::Project],
            )
            .await
        {
            Ok((rep, nodes, edges)) => {
                append_sleep_log(
                    &st.sleep_log,
                    &format!(
                        "[Sleep] Project '{}' done: sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
                        pname,
                        rep.items_reclassified,
                        rep.links_created,
                        rep.llm_items_processed,
                        rep.llm_lessons_extracted,
                        rep.llm_curiosity_seeds,
                        rep.lessons_graduated,
                        rep.sleep_warning
                            .as_ref()
                            .map(|w| format!(" (warning: {w})"))
                            .unwrap_or_default()
                    ),
                );
                merge_report(rep, nodes, edges);
            }
            Err(e) => {
                let es = e.to_string();
                append_sleep_log(&st.sleep_log, &format!("[Sleep] Project '{}' error: {es}", pname));
                last_err = Some(es);
            }
        }
    }

    if !any_ok {
        let err_msg = last_err.unwrap_or_else(|| "Sleep failed on all selected layers".into());
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err_msg })),
        )
            .into_response();
    }

    if !warnings.is_empty() {
        agg.sleep_warning = Some(warnings.join("; "));
    }
    append_sleep_log(
        &st.sleep_log,
        &format!(
            "[Sleep] Done ({}/{} on {}): sorted={}, +{} links, {} LLM items, +{} lessons, +{} seeds, {} graduated{}",
            agg.sleep_provider,
            agg.sleep_model,
            target_names.join(" + "),
            agg.items_reclassified,
            agg.links_created,
            agg.llm_items_processed,
            agg.llm_lessons_extracted,
            agg.llm_curiosity_seeds,
            agg.lessons_graduated,
            agg.sleep_warning
                .as_ref()
                .map(|w| format!(" (warning: {w})"))
                .unwrap_or_default()
        ),
    );
    emit_sleep_telemetry(&st.default.telemetry_sink, &all_nodes, &all_edges).await;
    let mut payload = serde_json::to_value(&agg).unwrap_or_else(|_| json!({}));
    if let Some(map) = payload.as_object_mut() {
        map.insert("ok".into(), json!(true));
        map.insert("targets".into(), json!(target_names));
    }
    Json(payload).into_response()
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
    #[serde(default)]
    force: Option<bool>,
}

fn check_brain_contamination(
    st: &ServerState,
    brain_id: &str,
    title: &str,
    content: &str,
    force: bool,
) -> Result<(), Response> {
    if force {
        return Ok(());
    }
    let Ok(reg) = load_or_init_registry(&st.primary_home) else {
        return Ok(());
    };
    let Some(entry) = reg.brains.into_iter().find(|b| b.id == brain_id) else {
        return Ok(());
    };
    if !entry.block_system_noise {
        return Ok(());
    }
    if let Some(reason) = detect_system_contamination(
        title,
        content,
        &entry.id,
        &entry.description,
        &entry.domain_keywords,
    ) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "ok": false,
                "blocked": true,
                "brain_id": entry.id,
                "reason": reason,
            })),
        )
            .into_response());
    }
    Ok(())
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

#[derive(Debug, Deserialize)]
struct ForgetQuery {
    #[serde(default)]
    hard: bool,
    permanent: Option<bool>,
    brain: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TrashQuery {
    #[serde(default = "default_trash_limit")]
    limit: usize,
    permanent: Option<bool>,
    brain: Option<String>,
}

fn default_trash_limit() -> usize {
    50
}

#[derive(Debug, Deserialize)]
struct PurgeBody {
    #[serde(default = "default_purge_days")]
    older_than_days: u64,
    permanent: Option<bool>,
    brain: Option<String>,
}

fn default_purge_days() -> u64 {
    30
}

async fn delete_memory_item(
    State(st): State<ServerState>,
    Path(id_or_uid): Path<String>,
    Query(q): Query<ForgetQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _researcher) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let targets = match q.permanent {
        Some(true) => vec![StoreTarget::Permanent],
        Some(false) => vec![StoreTarget::Project],
        None if store.project_db.is_some() => vec![StoreTarget::Project, StoreTarget::Permanent],
        None => vec![StoreTarget::Permanent],
    };
    for t in targets {
        match store.forget_item(t, &id_or_uid, q.hard) {
            Ok(Some(rep)) => {
                return Json(json!({ "ok": true, "report": rep })).into_response();
            }
            Ok(None) => continue,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("Memory '{id_or_uid}' not found") })),
    )
        .into_response()
}

async fn get_memory_trash(
    State(st): State<ServerState>,
    Query(q): Query<TrashQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _researcher) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let target = q.permanent.map(|p| {
        if p {
            StoreTarget::Permanent
        } else {
            StoreTarget::Project
        }
    });
    match store.list_trash(target, q.limit.clamp(1, 500)) {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn post_memory_restore(
    State(st): State<ServerState>,
    Path(id_or_uid): Path<String>,
    Query(q): Query<ForgetQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _researcher) = match st.resolve(&headers, q.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let targets = match q.permanent {
        Some(true) => vec![StoreTarget::Permanent],
        Some(false) => vec![StoreTarget::Project],
        None if store.project_db.is_some() => vec![StoreTarget::Project, StoreTarget::Permanent],
        None => vec![StoreTarget::Permanent],
    };
    for t in targets {
        match store.restore_item(t, &id_or_uid) {
            Ok(true) => {
                return Json(json!({ "ok": true, "store": t.as_str(), "id": id_or_uid }))
                    .into_response();
            }
            Ok(false) => continue,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("Trashed memory '{id_or_uid}' not found") })),
    )
        .into_response()
}

async fn post_memory_purge(
    State(st): State<ServerState>,
    headers: HeaderMap,
    Json(body): Json<PurgeBody>,
) -> impl IntoResponse {
    let (store, _researcher) = match st.resolve(&headers, body.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let target = if body.permanent.unwrap_or(false) || store.project_db.is_none() {
        StoreTarget::Permanent
    } else {
        StoreTarget::Project
    };
    match store.purge_trash(target, body.older_than_days) {
        Ok(purged) => Json(json!({
            "ok": true,
            "store": target.as_str(),
            "purged": purged,
            "older_than_days": body.older_than_days,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn get_models_recommend(State(st): State<ServerState>) -> impl IntoResponse {
    let models_dir = st.primary_home.join("models");
    let rec = locira_infer_onnx::recommend_hardware_profile(&models_dir);
    let profiles = locira_infer_onnx::hardware_profiles();
    let catalog = locira_infer_onnx::vetted_custom_models();
    Json(json!({
        "recommendation": rec,
        "profiles": profiles,
        "catalog": catalog,
    }))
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
    let force = body.force.unwrap_or(false);
    let req = build_remember_request(body);
    let (brain_id, brain_name) = resolve_brain_identity(&st.primary_home, &store.locira_home);
    if let Err(resp) = check_brain_contamination(&st, &brain_id, &req.title, &req.content, force) {
        return resp;
    }
    let embed_input = format!(
        "{} {}",
        locira_core::scrubber::scrub_secrets(&req.title),
        locira_core::scrubber::scrub_secrets(&req.content)
    );
    let vt = researcher
        .infer
        .embed_text_batch(&[embed_input.as_str()])
        .await
        .ok()
        .and_then(|mut v| v.pop());
    match store.remember(&req, vt.as_ref(), None) {
        Ok((target, id, uid, region)) => {
            let proj_uid = if target == StoreTarget::Project {
                store.project_uid.clone()
            } else {
                None
            };
            let proj_name = if target == StoreTarget::Project {
                store.project_display_name()
            } else {
                None
            };
            st.default
                .telemetry_sink
                .emit(TelemetryEvent::MemoryCreated {
                    item_id: id,
                    brain_region: region,
                    title: req.title,
                    brain_id: Some(brain_id.clone()),
                    brain_name: Some(brain_name.clone()),
                    item_uid: Some(uid.clone()),
                    store_target: Some(target.as_str().to_string()),
                    project_uid: proj_uid.clone(),
                    project_name: proj_name.clone(),
                })
                .await;
            Json(json!({
                "id": id,
                "uid": uid,
                "store": target,
                "brain_region": region.as_str(),
                "brain_id": brain_id,
                "brain_name": brain_name,
                "project_uid": proj_uid,
                "project_name": proj_name,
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
    let (brain_id, brain_name) = resolve_brain_identity(&st.primary_home, &store.locira_home);
    let forces: Vec<bool> = body.items.iter().map(|b| b.force.unwrap_or(false)).collect();
    let reqs: Vec<RememberRequest> = body.items.into_iter().map(build_remember_request).collect();
    for (req, force) in reqs.iter().zip(forces.iter()) {
        if let Err(resp) = check_brain_contamination(&st, &brain_id, &req.title, &req.content, *force) {
            return resp;
        }
    }
    let embed_texts: Vec<String> = reqs
        .iter()
        .map(|r| format!("{} {}", r.title, r.content))
        .collect();
    let embed_refs: Vec<&str> = embed_texts.iter().map(|s| s.as_str()).collect();
    let vecs = researcher.infer.embed_text_batch(&embed_refs).await.ok();

    let mut ids = Vec::with_capacity(reqs.len());
    let mut last_created: Option<(StoreTarget, i64, String, BrainRegion, String)> = None;
    for (idx, req) in reqs.iter().enumerate() {
        let vt = vecs.as_ref().and_then(|v| v.get(idx));
        match store.remember(req, vt, None) {
            Ok((target, id, uid, region)) => {
                ids.push(id);
                last_created = Some((target, id, uid, region, req.title.clone()));
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string(), "inserted": ids.len() })),
                )
                    .into_response();
            }
        }
    }
    if let Some((target, item_id, item_uid, brain_region, title)) = last_created {
        let proj_uid = if target == StoreTarget::Project {
            store.project_uid.clone()
        } else {
            None
        };
        let proj_name = if target == StoreTarget::Project {
            store.project_display_name()
        } else {
            None
        };
        st.default
            .telemetry_sink
            .emit(TelemetryEvent::MemoryCreated {
                item_id,
                brain_region,
                title,
                brain_id: Some(brain_id),
                brain_name: Some(brain_name),
                item_uid: Some(item_uid),
                store_target: Some(target.as_str().to_string()),
                project_uid: proj_uid,
                project_name: proj_name,
            })
            .await;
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
    let layers = match st.resolve_layers(&headers, bq.brain.as_deref()) {
        Ok(l) => l,
        Err(resp) => return resp,
    };
    if !layers.include_permanent && layers.projects.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "No brains are turned ON — turn on Permanent or at least one Project Brain first." })),
        )
            .into_response();
    }
    let researcher = if let Some((_, _, _, _, pr)) = layers.projects.first() {
        pr.clone()
    } else if layers.base_store.project_db.is_some() {
        match st.open_permanent_store(&layers.brain_id, &layers.base_store) {
            Ok((_, r)) => r,
            Err(_) => layers.base_researcher.clone(),
        }
    } else {
        layers.base_researcher.clone()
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
        token_budget: body
            .token_budget
            .unwrap_or_else(|| layers.base_store.config.read().recall.default_token_budget),
        session_id: body.session_id,
        delta: body.delta.unwrap_or(false),
        include_cross_project: body.include_cross_project.unwrap_or(true) && layers.include_permanent,
        include_private: body.include_private.unwrap_or(false),
        include_history: false,
        source_label: body.source_label.or_else(|| Some("http".into())),
        as_of: body.as_of,
        small_model_safe: body.small_model_safe.unwrap_or(false),
    };
    match researcher.recall(&req).await {
        Ok(brief) => {
            let preview = brief.format_llm_brief_preview(6000);
            let mut val = json!(brief);
            if let Some(obj) = val.as_object_mut() {
                obj.insert("brief_text".to_string(), Value::String(preview));
            }
            Json(val).into_response()
        }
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

async fn get_attention_poke_log(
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
    include_resolved: Option<String>,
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
    let include_resolved = q.include_resolved.as_deref() == Some("1")
        || q.include_resolved.as_deref() == Some("true");
    match store.list_discoveries_filtered(lim, unshared, q.topic_path.as_deref(), include_resolved) {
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
    let mut ping_interval = tokio::time::interval(std::time::Duration::from_secs(25));
    ping_interval.tick().await;
    loop {
        tokio::select! {
            recv = rx.recv() => {
                match recv {
                    Ok(msg) => {
                        if socket.send(Message::Text(msg.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Ping(payload))) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
            _ = ping_interval.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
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

static DREAM_AUDIT_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn resolve_dream_stores(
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

async fn dream_runs_list(State(st): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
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
struct DreamProposalsQuery {
    status: Option<String>,
}

async fn dream_proposals_list(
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

async fn dream_proposal_approve(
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

async fn dream_proposal_reject(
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

async fn dream_proposal_reject_all(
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

async fn dream_proposal_apply_patch(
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
struct DreamRollbackBody {
    target: Option<String>,
}

async fn dream_run_rollback(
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
struct DreamAuditQuery {
    scope: Option<String>,
}

async fn dream_audit_collisions(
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

async fn post_dream_run_active(State(st): State<ServerState>) -> impl IntoResponse {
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
}
