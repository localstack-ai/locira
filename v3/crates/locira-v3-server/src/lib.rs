use anyhow::Result;
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        Html, IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures::stream::Stream;
use locira_v3_dream::{
    compile_or_repair_bond_graph_json, compile_thought_to_model, detect_tier2_backends,
    distill_tier2_finding_to_store, escalate_bond_graph_rk4, escalate_thermal_pde,
    execute_v3_verb, extract_matched_physical_terms, parse_v3_verb, run_dream_discovery,
    run_modeling_drift_benchmark, scan_clause_for_physical_risk, sleep_discover_analogies,
    CompiledThought, DreamDiscoveryRequest, ThalamusScanInput, V3VerbCall,
};
use locira_v3_physics::{
    build_automatic_transmission, build_heui_injector, build_heui_injector_graph,
    build_hydraulic_press, build_manual_parallel_gearbox, build_novel_coaxial_torque_splitter,
    build_perpetual_motion_fault, build_snubber_bond_graph, build_steak_bond_graph,
    build_transmission_bond_graph, check_mental_model, simulate_bond_graph, AutoTransMode,
    BondGraph, HeuiMode, MentalModel, SteakMode,
};
pub use locira_v3_schema::V3Store;
use locira_v3_schema::{
    deduce_from_boundaries, parse_boundary_spec, Archetype, PhysicalDomain,
};
use locira_v3_spatial::{
    build_scene_snapshot, check_spatial_assembly, expand_mental_model_to_3d, render_bond_graph_png,
    render_cutaway_png, render_isometric_png,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, StreamExt};
use tower_http::cors::CorsLayer;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MindEvent {
    ThoughtClause { clause: String, step: usize },
    PartSpawned { label: String, domain: String },
    ModelUpdated { model_id: String, name: String, valid: bool, part_count: usize },
    SimulationUpdated { scenario: String, valid: bool, summary: String },
    FaultTriggered { code: String, message: String },
    FaultResolved { message: String },
    ThalamusNudge { rho: f64, intuition: String },
    DreamComplete { total: usize, rejected: usize, winners: usize },
}

pub struct V3State {
    pub store: Mutex<V3Store>,
    pub active_model: Mutex<Option<MentalModel>>,
    pub active_bond_graph: Mutex<Option<(BondGraph, f64)>>,
    pub active_kind: Mutex<String>,
    pub recent_events: Mutex<std::collections::VecDeque<MindEvent>>,
    pub last_active_key: Mutex<String>,
    pub recent_spawned: Mutex<std::collections::VecDeque<String>>,
    pub tx: broadcast::Sender<MindEvent>,
}

impl V3State {
    pub fn new(store: V3Store) -> Result<Self> {
        Self::new_with_packs(store, None)
    }

    pub fn new_with_packs(store: V3Store, pack_dir: Option<&std::path::Path>) -> Result<Self> {
        let (_, _, _, changed) = store.seed_core_library_with_status()?;
        let mut ext_loaded = 0usize;
        if let Some(dir) = pack_dir {
            if let Ok(n) = store.load_pack_dir(dir) {
                ext_loaded = n;
            }
        }
        if changed || ext_loaded > 0 || store.count_analogies().unwrap_or(0) == 0 {
            let _ = sleep_discover_analogies(&store, 0.50);
        }
        let default_model = build_automatic_transmission(AutoTransMode::FirstGear);
        let default_bg = build_steak_bond_graph(SteakMode::DryCastIron);
        let (tx, _rx) = broadcast::channel(256);
        Ok(Self {
            store: Mutex::new(store),
            active_model: Mutex::new(Some(default_model)),
            active_bond_graph: Mutex::new(Some(default_bg)),
            active_kind: Mutex::new("model".into()),
            recent_events: Mutex::new(std::collections::VecDeque::with_capacity(64)),
            last_active_key: Mutex::new(String::new()),
            recent_spawned: Mutex::new(std::collections::VecDeque::with_capacity(12)),
            tx,
        })
    }

    pub fn in_memory() -> Result<Self> {
        let store = V3Store::open_in_memory()?;
        Self::new(store)
    }

    pub fn emit(&self, ev: MindEvent) {
        if let Ok(mut buf) = self.recent_events.lock() {
            if buf.len() >= 60 {
                buf.pop_front();
            }
            buf.push_back(ev.clone());
        }
        let _ = self.tx.send(ev);
    }
}

pub fn demo_model_by_name(name: &str) -> Option<MentalModel> {
    match name {
        "transmission-1st" | "first" => Some(build_automatic_transmission(AutoTransMode::FirstGear)),
        "transmission-direct" | "direct" => Some(build_automatic_transmission(AutoTransMode::DirectDrive)),
        "transmission-reverse" | "reverse" => Some(build_automatic_transmission(AutoTransMode::Reverse)),
        "transmission-slip" | "slip" => Some(build_automatic_transmission(AutoTransMode::ShiftSlipping)),
        "transmission-bindup" | "bindup" => Some(build_automatic_transmission(AutoTransMode::BindUpFault)),
        "transmission-freewheel" | "freewheel" => Some(build_automatic_transmission(AutoTransMode::FreewheelFault)),
        "transmission-uncooled" => Some(build_automatic_transmission(AutoTransMode::MissingCoolerFault)),
        "transmission-unsealed" => Some(build_automatic_transmission(AutoTransMode::MissingSealBearingFault)),
        "manual-gearbox" | "manual" => Some(build_manual_parallel_gearbox()),
        "novel-splitter" | "splitter" => Some(build_novel_coaxial_torque_splitter()),
        "hydraulic-press" | "press" => Some(build_hydraulic_press()),
        "heui-injector" | "heui" => Some(build_heui_injector(HeuiMode::NormalInjection)),
        "heui-fault" => Some(build_heui_injector(HeuiMode::LowIcpFault)),
        _ => None,
    }
}

pub fn universal_scenario_by_name(name: &str) -> Option<(BondGraph, f64)> {
    match name {
        "heui-normal" => Some(build_heui_injector_graph(false)),
        "heui-low-icp" => Some(build_heui_injector_graph(true)),
        "steak-dry" => Some(build_steak_bond_graph(SteakMode::DryCastIron)),
        "steak-wet" => Some(build_steak_bond_graph(SteakMode::WetSurfaceFault)),
        "steak-thin-pan" => Some(build_steak_bond_graph(SteakMode::ThinPanCollapse)),
        "steak-gray-band" => Some(build_steak_bond_graph(SteakMode::ThickGrayBandFault)),
        "trans-universal" => Some(build_transmission_bond_graph(false, true)),
        "trans-bindup" => Some(build_transmission_bond_graph(true, true)),
        "trans-uncooled" => Some(build_transmission_bond_graph(false, false)),
        "hyd-snubber" => Some(build_snubber_bond_graph(PhysicalDomain::Hydraulic, true)),
        "hyd-raw" => Some(build_snubber_bond_graph(PhysicalDomain::Hydraulic, false)),
        "rc-snubber" => Some(build_snubber_bond_graph(PhysicalDomain::Electrical, true)),
        "rc-raw" => Some(build_snubber_bond_graph(PhysicalDomain::Electrical, false)),
        "perpetual-fault" => Some(build_perpetual_motion_fault()),
        _ => None,
    }
}

fn v3_api_routes(state: Arc<V3State>) -> Router {
    Router::new()
        .route("/v3/health", get(get_health))
        .route("/v3/stream", get(get_stream))
        .route("/v3/stream/recent", get(get_stream_recent))
        .route("/v3/active/state", get(get_active_state))
        .route("/v3/active/picture", get(get_active_picture))
        .route("/v3/archetypes", get(get_archetypes).post(post_archetype))
        .route("/v3/archetypes/stats", get(get_archetype_stats))
        .route("/v3/archetypes/bulk", post(post_archetypes_bulk))
        .route("/v3/deduce", post(post_deduce))
        .route("/v3/model/check", post(post_model_check))
        .route("/v3/model/picture", post(post_model_picture))
        .route("/v3/universal/simulate", post(post_universal_simulate))
        .route("/v3/universal/picture", post(post_universal_picture))
        .route("/v3/compile", post(post_compile))
        .route("/v3/drift-bench", get(get_drift_bench))
        .route("/v3/session/thought", post(post_session_thought))
        .route("/v3/session/replay/{scenario}", post(post_session_replay))
        .route("/v3/analogies", get(get_analogies))
        .route("/v3/sleep/analogies", post(post_sleep_analogies))
        .route("/v3/dream/discover", post(post_dream_discover))
        .route("/v3/hypotheses", get(get_hypotheses))
        .route("/v3/tier2/backends", get(get_tier2_backends))
        .route("/v3/tier2/escalate", post(post_tier2_escalate))
        .route("/v3/tier2/rk4", post(post_tier2_rk4))
        .route("/v3/suite", get(get_suite))
        .route("/v3/thalamus/scan", post(post_thalamus_scan))
        .route("/v3/verb", post(post_verb))
        .route("/v3/demos/{name}", get(get_demo))
        .with_state(state)
}

/// Embedded Mind's Eye router mounted inside Locira v2's `locira-server` at `/minds-eye` and `/v3/*`
/// (reuses `locira-server`'s own CORS, Host/Origin guard, and `/vendor/three.min.js`).
pub fn v3_embedded_router(state: Arc<V3State>) -> Router {
    Router::new()
        .route("/minds-eye", get(serve_index))
        .route("/minds-eye/", get(serve_index))
        .route("/minds-eye/assets/app.js", get(serve_js))
        .route("/minds-eye/assets/styles.css", get(serve_css))
        .merge(v3_api_routes(state))
}

/// Standalone Mind's Eye Studio router for running `locira-v3` directly.
pub fn v3_router(state: Arc<V3State>) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/minds-eye", get(serve_index))
        .route("/minds-eye/", get(serve_index))
        .route("/assets/app.js", get(serve_js))
        .route("/assets/styles.css", get(serve_css))
        .route("/minds-eye/assets/app.js", get(serve_js))
        .route("/minds-eye/assets/styles.css", get(serve_css))
        .route("/vendor/three.min.js", get(serve_three_js))
        .merge(v3_api_routes(state))
        .layer(CorsLayer::permissive())
}

async fn serve_index() -> Html<&'static str> {
    Html(include_str!("../ui/index.html"))
}

async fn serve_js() -> Response {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        include_str!("../ui/app.js"),
    )
        .into_response()
}

async fn serve_css() -> Response {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../ui/styles.css"),
    )
        .into_response()
}

async fn serve_three_js() -> Response {
    let candidates = [
        "../../crates/locira-server/ui/vendor/three.min.js",
        "../../../crates/locira-server/ui/vendor/three.min.js",
        "/home/ai/Projects/Context engine/crates/locira-server/ui/vendor/three.min.js",
    ];
    for p in candidates {
        if let Ok(bytes) = std::fs::read(p) {
            return (
                [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
                bytes,
            )
                .into_response();
        }
    }
    (StatusCode::NOT_FOUND, "three.min.js not found").into_response()
}

async fn get_health(State(state): State<Arc<V3State>>) -> Json<Value> {
    let store = state.store.lock().unwrap();
    let arch_count = store.count_archetypes().unwrap_or(0);
    let edge_count = store.count_edges().unwrap_or(0);
    let analogy_count = store.count_analogies().unwrap_or(0);
    let hyp_count = store.count_hypotheses().unwrap_or(0);
    Json(json!({
        "status": "ok",
        "version": "3.1.0-alpha.1",
        "archetypes": arch_count,
        "edges": edge_count,
        "analogies": analogy_count,
        "hypotheses": hyp_count,
        "gpu_vram_mb": 0,
    }))
}

async fn get_stream(
    State(state): State<Arc<V3State>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|res| match res {
        Ok(ev) => {
            let payload = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into());
            Some(Ok(Event::default().data(payload)))
        }
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(10)).text("ping"))
}

async fn get_stream_recent(State(state): State<Arc<V3State>>) -> Json<Vec<MindEvent>> {
    let events: Vec<MindEvent> = state
        .recent_events
        .lock()
        .map(|buf| buf.iter().cloned().collect())
        .unwrap_or_default();
    Json(events)
}

#[derive(Deserialize)]
struct ArchQuery {
    q: Option<String>,
    category: Option<String>,
    domain: Option<String>,
    bond_class: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}

async fn get_archetypes(
    State(state): State<Arc<V3State>>,
    Query(q): Query<ArchQuery>,
) -> Response {
    let store = state.store.lock().unwrap();
    let limit = q.limit.unwrap_or(60).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0);
    match store.list_archetypes_filtered(
        q.q.as_deref(),
        q.category.as_deref(),
        q.domain.as_deref(),
        q.bond_class.as_deref(),
        limit,
        offset,
    ) {
        Ok(list) => Json(list).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn get_archetype_stats(State(state): State<Arc<V3State>>) -> Response {
    let store = state.store.lock().unwrap();
    match store.archetype_stats() {
        Ok(stats) => Json(stats).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_archetype(
    State(state): State<Arc<V3State>>,
    Json(arch): Json<Archetype>,
) -> Response {
    let store = state.store.lock().unwrap();
    match store.upsert_archetype(&arch) {
        Ok(()) => (StatusCode::CREATED, Json(json!({ "ok": true, "id": arch.id }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_archetypes_bulk(
    State(state): State<Arc<V3State>>,
    body: String,
) -> Response {
    let parsed = match locira_v3_schema::parse_pack_str(&body) {
        Ok(items) => items,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response();
        }
    };
    let store = state.store.lock().unwrap();
    match store.upsert_archetypes_batch(&parsed) {
        Ok(count) => (StatusCode::CREATED, Json(json!({ "ok": true, "upserted": count }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct DeduceReq {
    description: String,
}

async fn post_deduce(
    State(state): State<Arc<V3State>>,
    Json(req): Json<DeduceReq>,
) -> Response {
    let spec = parse_boundary_spec(&req.description);
    let store = state.store.lock().unwrap();
    match deduce_from_boundaries(&store, &spec) {
        Ok(rep) => Json(rep).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_model_check(
    State(state): State<Arc<V3State>>,
    Json(model): Json<MentalModel>,
) -> Json<Value> {
    let phys = check_mental_model(&model);
    let asm = expand_mental_model_to_3d(&model);
    let spat = check_spatial_assembly(&model, &asm);
    let scene = build_scene_snapshot(&asm, Some(&phys), Some(&spat));
    *state.active_model.lock().unwrap() = Some(model.clone());
    *state.active_kind.lock().unwrap() = "model".into();
    state.emit(MindEvent::ModelUpdated {
        model_id: model.id.clone(),
        name: model.name.clone(),
        valid: phys.valid && spat.valid,
        part_count: model.parts.len(),
    });
    if let Some(v) = phys.violations.first() {
        state.emit(MindEvent::FaultTriggered {
            code: format!("{:?}", v.code),
            message: v.message.clone(),
        });
    } else {
        state.emit(MindEvent::FaultResolved {
            message: format!("{} passed physics & spatial checks.", model.name),
        });
    }
    Json(json!({
        "model": model,
        "valid": phys.valid && spat.valid,
        "physics": phys,
        "spatial": spat,
        "scene": scene,
    }))
}

#[derive(Deserialize)]
struct PictureQuery {
    view: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

async fn post_model_picture(
    Query(q): Query<PictureQuery>,
    Json(model): Json<MentalModel>,
) -> Response {
    let view = q.view.as_deref().unwrap_or("cutaway");
    let w = q.width.unwrap_or(800).clamp(160, 1920);
    let h = q.height.unwrap_or(450).clamp(120, 1080);
    let phys = check_mental_model(&model);
    let asm = expand_mental_model_to_3d(&model);
    let spat = check_spatial_assembly(&model, &asm);
    let bytes_res = if view.eq_ignore_ascii_case("isometric") || view.eq_ignore_ascii_case("iso") {
        render_isometric_png(&asm, Some(&phys), Some(&spat), w, h)
    } else {
        render_cutaway_png(&asm, Some(&phys), Some(&spat), w, h)
    };
    match bytes_res {
        Ok(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct UniversalSimReq {
    scenario: Option<String>,
    graph: Option<BondGraph>,
    duration_s: Option<f64>,
    steps: Option<usize>,
}

async fn post_universal_simulate(
    State(state): State<Arc<V3State>>,
    Json(req): Json<UniversalSimReq>,
) -> Response {
    let (graph, dur) = match (req.graph, req.scenario.as_deref().and_then(universal_scenario_by_name)) {
        (Some(g), _) => (g, req.duration_s.unwrap_or(10.0)),
        (None, Some((g, d))) => (g, req.duration_s.unwrap_or(d)),
        (None, None) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Provide a valid `scenario` or `graph` BondGraph." })),
            )
                .into_response()
        }
    };
    let trace = simulate_bond_graph(&graph, dur, req.steps.unwrap_or(500));
    *state.active_bond_graph.lock().unwrap() = Some((graph.clone(), dur));
    *state.active_kind.lock().unwrap() = "bond_graph".into();

    let exergy_issues = trace
        .exergy
        .violations
        .iter()
        .filter(|v| {
            matches!(
                v.severity,
                locira_v3_physics::ViolationSeverity::Fatal
                    | locira_v3_physics::ViolationSeverity::Warning
            )
        })
        .count();
    state.emit(MindEvent::SimulationUpdated {
        scenario: graph.id.clone(),
        valid: trace.valid,
        summary: format!(
            "{} | valid={} | scap_issues={} | exergy_issues={} | {} us",
            graph.name,
            trace.valid,
            trace.scap.violations.len(),
            exergy_issues,
            trace.latency_us
        ),
    });
    if let Some(sv) = trace.scap.violations.first() {
        state.emit(MindEvent::FaultTriggered {
            code: format!("{:?}", sv.code),
            message: sv.message.clone(),
        });
    } else if let Some(ev) = trace.exergy.violations.first() {
        if matches!(
            ev.severity,
            locira_v3_physics::ViolationSeverity::Fatal
                | locira_v3_physics::ViolationSeverity::Warning
        ) {
            state.emit(MindEvent::FaultTriggered {
                code: format!("{:?}", ev.code),
                message: ev.message.clone(),
            });
        }
    }

    Json(json!({
        "graph": graph,
        "trace": trace,
    }))
    .into_response()
}

async fn post_universal_picture(
    Query(q): Query<PictureQuery>,
    Json(req): Json<UniversalSimReq>,
) -> Response {
    let w = q.width.unwrap_or(820).clamp(160, 1920);
    let h = q.height.unwrap_or(430).clamp(120, 1080);
    let Some((graph, dur)) = req
        .graph
        .map(|g| (g, req.duration_s.unwrap_or(10.0)))
        .or_else(|| req.scenario.as_deref().and_then(universal_scenario_by_name))
    else {
        return (StatusCode::BAD_REQUEST, "Provide scenario or graph").into_response();
    };
    let trace = simulate_bond_graph(&graph, dur, req.steps.unwrap_or(500));
    match render_bond_graph_png(&graph, &trace, w, h) {
        Ok(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct CompileReq {
    text: Option<String>,
    graph_json: Option<String>,
}

async fn post_compile(
    State(state): State<Arc<V3State>>,
    Json(req): Json<CompileReq>,
) -> Response {
    let compiled = match (req.graph_json, req.text) {
        (Some(raw), _) => match compile_or_repair_bond_graph_json(&raw) {
            Ok(c) => c,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response()
            }
        },
        (None, Some(txt)) => compile_thought_to_model(&txt),
        (None, None) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Provide `text` or `graph_json`." })),
            )
                .into_response()
        }
    };
    *state.active_bond_graph.lock().unwrap() = Some((compiled.graph.clone(), compiled.duration_s));
    *state.active_kind.lock().unwrap() = "bond_graph".into();
    state.emit(MindEvent::ThoughtClause {
        clause: compiled.input_text.clone(),
        step: 1,
    });
    state.emit(MindEvent::SimulationUpdated {
        scenario: compiled.matched_scenario.clone(),
        valid: !compiled.fault_detected,
        summary: format!(
            "{} -> {} ({} us)",
            compiled.matched_domain, compiled.matched_scenario, compiled.compile_latency_us
        ),
    });
    if compiled.fault_detected {
        state.emit(MindEvent::FaultTriggered {
            code: compiled.fault_codes.join(","),
            message: compiled.intuition_block.clone(),
        });
    } else {
        state.emit(MindEvent::FaultResolved {
            message: compiled.intuition_block.clone(),
        });
    }
    Json(compiled).into_response()
}

async fn get_drift_bench() -> Json<Value> {
    Json(serde_json::to_value(run_modeling_drift_benchmark()).unwrap_or_default())
}

#[derive(Deserialize)]
struct ThoughtReq {
    clause: String,
    #[serde(default)]
    task_goal: Option<String>,
    step: Option<usize>,
}

fn maybe_build_3d_model_for_thought(text: &str, compiled: &CompiledThought) -> Option<MentalModel> {
    let low = text.to_ascii_lowercase();
    if compiled.matched_domain == "diesel_injection" {
        return Some(build_heui_injector(if compiled.fault_detected {
            HeuiMode::LowIcpFault
        } else {
            HeuiMode::NormalInjection
        }));
    }
    if matches!(
        compiled.matched_domain.as_str(),
        "automotive_drivetrain" | "mechanical_rotation"
    ) {
        if compiled.fault_detected
            || low.contains("bind-up")
            || low.contains("bind up")
            || low.contains("lockup")
            || low.contains("lock up")
            || low.contains("simultaneous")
            || (low.contains("brake") && low.contains("clutch") && low.contains("both"))
        {
            return Some(build_automatic_transmission(AutoTransMode::BindUpFault));
        }
        if low.contains("splitter") || low.contains("2-stage") || low.contains("two-stage") {
            return Some(build_novel_coaxial_torque_splitter());
        }
        if low.contains("manual") || low.contains("countershaft") {
            return Some(build_manual_parallel_gearbox());
        }
        if low.contains("direct drive") || low.contains("overdrive") || low.contains("1:1") {
            return Some(build_automatic_transmission(AutoTransMode::DirectDrive));
        }
        if low.contains("slip") {
            return Some(build_automatic_transmission(AutoTransMode::ShiftSlipping));
        }
        if low.contains("reverse") {
            return Some(build_automatic_transmission(AutoTransMode::Reverse));
        }
        return Some(build_automatic_transmission(AutoTransMode::FirstGear));
    }
    if low.contains("hydraulic press") {
        return Some(build_hydraulic_press());
    }
    None
}

fn format_natural_inner_voice(compiled: &CompiledThought) -> String {
    let mut cleaned = String::with_capacity(compiled.intuition_block.len());
    let mut in_tag = false;
    for ch in compiled.intuition_block.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                cleaned.push(' ');
            }
            _ if !in_tag => cleaned.push(ch),
            _ => {}
        }
    }
    let body = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let clipped: String = if body.chars().count() > 280 {
        let mut s: String = body.chars().take(277).collect();
        s.push_str("...");
        s
    } else {
        body
    };
    if compiled.fault_detected {
        format!("Wait — mentally simulating that setup shows a physical fault: {clipped}")
    } else {
        format!("Quick mental physics check confirms: {clipped}")
    }
}

fn domain_filter_for_compiled(domain: &str) -> Option<&'static str> {
    match domain {
        "rf_antenna" | "electronics" | "electromechanical" | "ev_battery" => Some("electrical"),
        "diesel_injection" | "hydraulics" => Some("hydraulic"),
        "automotive_drivetrain" | "mechanical_rotation" => Some("mechanical_rotation"),
        "culinary_thermal" | "metallurgy" | "building_hvac" | "cnc_machining"
        | "aerospace_rocket" => Some("thermal"),
        "suspension" => Some("mechanical_translation"),
        _ => None,
    }
}

fn sanitize_task_goal(goal: Option<&str>) -> Option<String> {
    let raw = goal?.trim();
    if raw.is_empty() || raw.to_ascii_lowercase().starts_with("[kanban]") {
        return None;
    }
    let cut = raw
        .find("<memory-context>")
        .unwrap_or(raw.len());
    let s = raw[..cut].trim();
    if s.is_empty() {
        return None;
    }
    Some(s.chars().take(160).collect())
}

async fn post_session_thought(
    State(state): State<Arc<V3State>>,
    Json(req): Json<ThoughtReq>,
) -> Json<Value> {
    let step = req.step.unwrap_or(1);
    let clause_sig = scan_clause_for_physical_risk(&ThalamusScanInput {
        clause: req.clause.clone(),
        recent_verbs: Vec::new(),
        active_model_checked: false,
    });

    // Gate strictly on the clause itself first: if zero physical terms appear in this clause,
    // never inherit a stale task_goal, never touch FTS5, and never overwrite active model/stream.
    if clause_sig.rho == 0.0 {
        if step > 0 {
            state.emit(MindEvent::ThoughtClause {
                clause: req.clause.clone(),
                step,
            });
        }
        return Json(json!({
            "step": step,
            "thalamus": clause_sig,
            "compiled": Value::Null,
            "inner_voice": Value::Null,
            "active_kind": Value::Null,
            "matched_components": [],
        }));
    }

    state.emit(MindEvent::ThoughtClause {
        clause: req.clause.clone(),
        step,
    });

    let clean_goal = sanitize_task_goal(req.task_goal.as_deref());
    let compile_input = if clause_sig.rho >= 0.56 {
        match clean_goal.as_deref() {
            Some(goal) if goal != req.clause.trim() => format!("{goal}\n{}", req.clause),
            _ => req.clause.clone(),
        }
    } else {
        req.clause.clone()
    };

    let mut compiled_opt = None;
    let mut inner_voice: Option<String> = None;
    let mut active_kind: Option<String> = None;
    let mut domain_filter: Option<&'static str> = None;

    if clause_sig.fire {
        let compiled = compile_thought_to_model(&compile_input);
        if compiled.matched_domain != "unmatched" {
            domain_filter = domain_filter_for_compiled(&compiled.matched_domain);
            let iv = format_natural_inner_voice(&compiled);
            if let Some(model) = maybe_build_3d_model_for_thought(&compile_input, &compiled) {
                let phys = check_mental_model(&model);
                let asm = expand_mental_model_to_3d(&model);
                let spat = check_spatial_assembly(&model, &asm);
                let valid = phys.valid && spat.valid;
                let active_key = format!("model:{}:{valid}", model.id);
                *state.active_model.lock().unwrap() = Some(model.clone());
                *state.active_kind.lock().unwrap() = "model".into();
                active_kind = Some("model".into());
                let changed = {
                    let mut lk = state.last_active_key.lock().unwrap();
                    if *lk != active_key {
                        *lk = active_key;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    state.emit(MindEvent::ModelUpdated {
                        model_id: model.id.clone(),
                        name: model.name.clone(),
                        valid,
                        part_count: model.parts.len(),
                    });
                }
            } else {
                let valid = !compiled.fault_detected;
                let active_key = format!("bg:{}:{valid}", compiled.matched_scenario);
                *state.active_bond_graph.lock().unwrap() = Some((compiled.graph.clone(), compiled.duration_s));
                *state.active_kind.lock().unwrap() = "bond_graph".into();
                active_kind = Some("bond_graph".into());
                let changed = {
                    let mut lk = state.last_active_key.lock().unwrap();
                    if *lk != active_key {
                        *lk = active_key;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    state.emit(MindEvent::SimulationUpdated {
                        scenario: compiled.matched_scenario.clone(),
                        valid,
                        summary: format!("{} ({})", compiled.matched_domain, compiled.matched_scenario),
                    });
                }
            }
            state.emit(MindEvent::ThalamusNudge {
                rho: clause_sig.rho,
                intuition: iv.clone(),
            });
            if compiled.fault_detected {
                state.emit(MindEvent::FaultTriggered {
                    code: compiled.fault_codes.join(","),
                    message: compiled.intuition_block.clone(),
                });
            }
            inner_voice = Some(iv);
            compiled_opt = Some(compiled);
        }
    }

    // Fast, domain-accurate catalog lookup using ONLY extracted physical terms (<= 6 terms).
    let mut phys_terms = extract_matched_physical_terms(&req.clause);
    phys_terms.truncate(6);
    let mut matched_components: Vec<Value> = Vec::new();
    if !phys_terms.is_empty() {
        let fts_query = phys_terms.join(" ");
        let hits_res = state.store.lock().unwrap().list_archetypes_filtered(
            Some(&fts_query),
            None,
            domain_filter,
            None,
            4,
            0,
        );
        let hits = match hits_res {
            Ok(v) if !v.is_empty() || domain_filter.is_none() => v,
            _ => state
                .store
                .lock()
                .unwrap()
                .list_archetypes_filtered(Some(&fts_query), None, None, None, 4, 0)
                .unwrap_or_default(),
        };
        for a in hits.iter().take(2) {
            let should_emit = {
                let mut rs = state.recent_spawned.lock().unwrap();
                if rs.iter().any(|x| x == &a.name) {
                    false
                } else {
                    if rs.len() >= 8 {
                        rs.pop_front();
                    }
                    rs.push_back(a.name.clone());
                    true
                }
            };
            if should_emit {
                state.emit(MindEvent::PartSpawned {
                    label: a.name.clone(),
                    domain: a.primary_domain.as_str().into(),
                });
            }
        }
        matched_components = hits
            .into_iter()
            .map(|a| {
                let fw = a
                    .failure_loops
                    .first()
                    .map(|f| f.amygdala_warning.clone())
                    .unwrap_or_default();
                json!({
                    "id": a.id,
                    "name": a.name,
                    "category": a.category,
                    "domain": a.primary_domain.as_str(),
                    "bond_class": a.bond_class.as_str(),
                    "failure_warning": fw,
                })
            })
            .collect();
    }

    Json(json!({
        "step": step,
        "thalamus": clause_sig,
        "compiled": compiled_opt,
        "inner_voice": inner_voice,
        "active_kind": active_kind,
        "matched_components": matched_components,
    }))
}

async fn get_active_state(State(state): State<Arc<V3State>>) -> Response {
    let kind = state.active_kind.lock().unwrap().clone();
    if kind == "bond_graph" {
        let bg_opt = state.active_bond_graph.lock().unwrap().clone();
        if let Some((graph, dur)) = bg_opt {
            let trace = simulate_bond_graph(&graph, dur, 400);
            return Json(json!({
                "kind": "univ",
                "name": graph.id,
                "graph": graph,
                "duration_s": dur,
                "trace": trace,
            }))
            .into_response();
        }
    }
    let model = state
        .active_model
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| build_automatic_transmission(AutoTransMode::FirstGear));
    let phys = check_mental_model(&model);
    let asm = expand_mental_model_to_3d(&model);
    let spat = check_spatial_assembly(&model, &asm);
    let scene = build_scene_snapshot(&asm, Some(&phys), Some(&spat));
    Json(json!({
        "kind": "model",
        "name": model.id,
        "model": model,
        "valid": phys.valid && spat.valid,
        "physics": phys,
        "spatial": spat,
        "scene": scene,
    }))
    .into_response()
}

async fn get_active_picture(
    State(state): State<Arc<V3State>>,
    Query(q): Query<PictureQuery>,
) -> Response {
    let view = q.view.as_deref().unwrap_or("cutaway");
    let w = q.width.unwrap_or(820).clamp(160, 1920);
    let h = q.height.unwrap_or(430).clamp(120, 1080);
    let kind = state.active_kind.lock().unwrap().clone();
    if kind == "bond_graph" {
        let bg_opt = state.active_bond_graph.lock().unwrap().clone();
        if let Some((graph, dur)) = bg_opt {
            let trace = simulate_bond_graph(&graph, dur, 400);
            return match render_bond_graph_png(&graph, &trace, w, h) {
                Ok(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
            };
        }
    }
    let model = state
        .active_model
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| build_automatic_transmission(AutoTransMode::FirstGear));
    let phys = check_mental_model(&model);
    let asm = expand_mental_model_to_3d(&model);
    let spat = check_spatial_assembly(&model, &asm);
    let bytes_res = if view.eq_ignore_ascii_case("isometric") || view.eq_ignore_ascii_case("iso") {
        render_isometric_png(&asm, Some(&phys), Some(&spat), w, h)
    } else {
        render_cutaway_png(&asm, Some(&phys), Some(&spat), w, h)
    };
    match bytes_res {
        Ok(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn subset_model(base: &MentalModel, id: &str, name: &str, keep_ids: &[&str], include_planetary: bool) -> MentalModel {
    let keep: std::collections::BTreeSet<&str> = keep_ids.iter().copied().collect();
    let parts = base
        .parts
        .iter()
        .filter(|p| keep.contains(p.id.as_str()))
        .cloned()
        .collect();
    let connections = base
        .connections
        .iter()
        .filter(|c| keep.contains(c.from_part.as_str()) && keep.contains(c.to_part.as_str()))
        .cloned()
        .collect();
    let planetary_sets = if include_planetary {
        base.planetary_sets.clone()
    } else {
        Vec::new()
    };
    MentalModel {
        id: id.into(),
        name: name.into(),
        description: base.description.clone(),
        parts,
        connections,
        planetary_sets,
    }
}

#[derive(Deserialize)]
struct ReplayQuery {
    delay_ms: Option<u64>,
}

async fn post_session_replay(
    State(state): State<Arc<V3State>>,
    Path(scenario): Path<String>,
    Query(q): Query<ReplayQuery>,
) -> Json<Value> {
    let delay = Duration::from_millis(q.delay_ms.unwrap_or(0).min(3000));
    let mut events_emitted = 0usize;

    if scenario.contains("steak") {
        let steps: Vec<(&str, &str, (BondGraph, f64))> = vec![
            (
                "Step 1/4: Cold thin aluminum skillet meets 12 C ribeye -> thermal mass collapses!",
                "steak-thin-pan",
                build_steak_bond_graph(SteakMode::ThinPanCollapse),
            ),
            (
                "Step 2/4: Wait — surface moisture is boiling at 100 C, clamping crust & blocking Maillard!",
                "steak-wet",
                build_steak_bond_graph(SteakMode::WetSurfaceFault),
            ),
            (
                "Step 3/4: Pat steak dry + heavy cast iron -> Maillard 202.6 C & +26 C carryover!",
                "steak-dry",
                build_steak_bond_graph(SteakMode::DryCastIron),
            ),
            (
                "Step 4/4: Same universal kernel on a rocket nozzle -> mid-burn vapor-lock melts wall @ 1603 C!",
                "rocket-lock",
                locira_v3_physics::build_rocket_nozzle_graph(true),
            ),
        ];
        for (i, (clause, target, (bg, dur))) in steps.iter().enumerate() {
            let tr = simulate_bond_graph(bg, *dur, 400);
            *state.active_bond_graph.lock().unwrap() = Some((bg.clone(), *dur));
            *state.active_kind.lock().unwrap() = "bond_graph".into();
            state.emit(MindEvent::ThoughtClause { clause: (*clause).into(), step: i + 1 });
            state.emit(MindEvent::PartSpawned { label: (*target).into(), domain: "thermal".into() });
            state.emit(MindEvent::SimulationUpdated {
                scenario: (*target).into(),
                valid: tr.valid,
                summary: format!("{} (valid={})", bg.name, tr.valid),
            });
            events_emitted += 3;
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
        }
        return Json(json!({
            "scenario": scenario,
            "steps": steps.len(),
            "events_emitted": events_emitted,
        }));
    }

    // Progressive 6-stage piece-by-piece transmission build ("build" or "transmission")
    let full_first = build_automatic_transmission(AutoTransMode::FirstGear);
    let stages: Vec<(&str, &str, MentalModel)> = vec![
        (
            "Stage 1/6: Spawning bare rigid aluminum housing + coaxial input & output shafts...",
            "housing,input_shaft,output_shaft",
            subset_model(
                &full_first,
                "build_stage_1",
                "Build 1/6 — Bare Case & Coaxial Shafts",
                &["housing", "input_shaft", "output_shaft"],
                false,
            ),
        ),
        (
            "Stage 2/6: Installing input/output rolling bearings & dynamic lip seals...",
            "bearing_in,bearing_out,seal_in,seal_out",
            subset_model(
                &full_first,
                "build_stage_2",
                "Build 2/6 — Bearings & Fluid Seals",
                &["housing", "input_shaft", "output_shaft", "bearing_in", "bearing_out", "seal_in", "seal_out"],
                false,
            ),
        ),
        (
            "Stage 3/6: Dropping in planetary gearset (sun Z=24, carrier, ring Z=48)...",
            "sun_gear,carrier,ring_gear",
            subset_model(
                &full_first,
                "build_stage_3",
                "Build 3/6 — Planetary Gearset",
                &["housing", "input_shaft", "output_shaft", "bearing_in", "bearing_out", "seal_in", "seal_out", "sun_gear", "carrier", "ring_gear"],
                true,
            ),
        ),
        (
            "Stage 4/6: Testing fault — clamping low brake band AND direct clutch simultaneously!",
            "brake_low+clutch_direct",
            build_automatic_transmission(AutoTransMode::BindUpFault),
        ),
        (
            "Stage 5/6: Fault caught! Releasing direct clutch + adding piston & ATF oil cooler (+3.00:1 OK)!",
            "piston_apply,atf_cooler",
            build_automatic_transmission(AutoTransMode::FirstGear),
        ),
        (
            "Stage 6/6: Upgrading to novel 2-stage coaxial planetary torque splitter (+12.00:1 OK)!",
            "stage_2_planetary_splitter",
            build_novel_coaxial_torque_splitter(),
        ),
    ];

    for (i, (clause, spawned, model)) in stages.iter().enumerate() {
        let phys = check_mental_model(model);
        let asm = expand_mental_model_to_3d(model);
        let spat = check_spatial_assembly(model, &asm);
        let valid = phys.valid && spat.valid;
        *state.active_model.lock().unwrap() = Some(model.clone());
        *state.active_kind.lock().unwrap() = "model".into();

        state.emit(MindEvent::ThoughtClause { clause: (*clause).into(), step: i + 1 });
        state.emit(MindEvent::PartSpawned { label: (*spawned).into(), domain: "mechanical_rotation".into() });
        state.emit(MindEvent::ModelUpdated {
            model_id: model.id.clone(),
            name: model.name.clone(),
            valid,
            part_count: model.parts.len(),
        });
        if let Some(v) = phys.violations.first() {
            state.emit(MindEvent::FaultTriggered {
                code: format!("{:?}", v.code),
                message: v.message.clone(),
            });
        } else {
            state.emit(MindEvent::FaultResolved {
                message: format!("{} verified OK ({} parts)", model.name, model.parts.len()),
            });
        }
        events_emitted += 4;
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
    }

    Json(json!({
        "scenario": scenario,
        "steps": stages.len(),
        "events_emitted": events_emitted,
    }))
}

#[derive(Deserialize)]
struct AnalogyQuery {
    archetype: Option<String>,
    limit: Option<usize>,
}

async fn get_analogies(
    State(state): State<Arc<V3State>>,
    Query(q): Query<AnalogyQuery>,
) -> Response {
    let store = state.store.lock().unwrap();
    match store.list_analogies(q.archetype.as_deref()) {
        Ok(mut list) => {
            if let Some(lim) = q.limit {
                list.truncate(lim.clamp(1, 5000));
            } else if q.archetype.is_none() {
                list.truncate(100);
            }
            Json(list).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct SleepReq {
    min_score: Option<f64>,
}

async fn post_sleep_analogies(
    State(state): State<Arc<V3State>>,
    body: Option<Json<SleepReq>>,
) -> Response {
    let min_score = body.and_then(|b| b.min_score).unwrap_or(0.55);
    let store = state.store.lock().unwrap();
    match sleep_discover_analogies(&store, min_score) {
        Ok(rep) => Json(rep).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_dream_discover(
    State(state): State<Arc<V3State>>,
    Json(req): Json<DreamDiscoveryRequest>,
) -> Response {
    let store = state.store.lock().unwrap();
    match run_dream_discovery(&store, &req) {
        Ok(rep) => {
            state.emit(MindEvent::DreamComplete {
                total: rep.total_evaluated,
                rejected: rep.rejected_physics_count,
                winners: rep.top_hypotheses.len(),
            });
            Json(rep).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct HypQuery {
    status: Option<String>,
}

async fn get_hypotheses(
    State(state): State<Arc<V3State>>,
    Query(q): Query<HypQuery>,
) -> Response {
    let store = state.store.lock().unwrap();
    match store.list_hypotheses(q.status.as_deref()) {
        Ok(list) => Json(list).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn get_tier2_backends() -> Json<Value> {
    Json(json!({ "backends": detect_tier2_backends(), "gpu_vram_mb": 0 }))
}

async fn get_suite() -> Json<Value> {
    Json(serde_json::to_value(locira_v3_physics::run_12_domain_certification()).unwrap_or_default())
}

#[derive(Deserialize)]
struct EscalateReq {
    wet_surface: Option<bool>,
    distill: Option<bool>,
}

async fn post_tier2_escalate(
    State(state): State<Arc<V3State>>,
    Json(req): Json<EscalateReq>,
) -> Response {
    let wet = req.wet_surface.unwrap_or(true);
    match escalate_thermal_pde(wet) {
        Ok(res) => {
            if req.distill.unwrap_or(false) {
                if let Some(ref w) = res.distilled_warning {
                    let store = state.store.lock().unwrap();
                    let _ = distill_tier2_finding_to_store(
                        &store,
                        "thermal_mass",
                        "wet surface phase clamp (Tier 2 verified)",
                        "water boiling @ 100 C -> blocks Maillard browning",
                        w,
                    );
                }
            }
            Json(res).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct Rk4EscalateReq {
    graph: BondGraph,
    target_node: String,
    duration_s: f64,
}

async fn post_tier2_rk4(Json(req): Json<Rk4EscalateReq>) -> Response {
    match escalate_bond_graph_rk4(&req.graph, &req.target_node, req.duration_s) {
        Ok(res) => Json(res).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn post_thalamus_scan(Json(input): Json<ThalamusScanInput>) -> Json<Value> {
    Json(serde_json::to_value(scan_clause_for_physical_risk(&input)).unwrap_or_default())
}

#[derive(Deserialize)]
struct VerbReq {
    text: Option<String>,
    call: Option<V3VerbCall>,
}

async fn post_verb(
    State(state): State<Arc<V3State>>,
    Json(req): Json<VerbReq>,
) -> Response {
    let call = match (req.call, req.text.as_deref().and_then(parse_v3_verb)) {
        (Some(c), _) => c,
        (None, Some(c)) => c,
        (None, None) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Provide `call` or parseable `text` verb" })),
            )
                .into_response()
        }
    };
    let active = state.active_model.lock().unwrap().clone();
    let store = state.store.lock().unwrap();
    match execute_v3_verb(&store, active.as_ref(), &call) {
        Ok(out) => Json(out).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn get_demo(
    State(state): State<Arc<V3State>>,
    Path(name): Path<String>,
) -> Response {
    let Some(model) = demo_model_by_name(&name) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("unknown demo '{name}'") })),
        )
            .into_response();
    };
    let phys = check_mental_model(&model);
    let asm = expand_mental_model_to_3d(&model);
    let spat = check_spatial_assembly(&model, &asm);
    let scene = build_scene_snapshot(&asm, Some(&phys), Some(&spat));
    *state.active_model.lock().unwrap() = Some(model.clone());
    *state.active_kind.lock().unwrap() = "model".into();
    Json(json!({
        "model": model,
        "valid": phys.valid && spat.valid,
        "physics": phys,
        "spatial": spat,
        "scene": scene,
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    fn test_app() -> Router {
        let state = Arc::new(V3State::in_memory().unwrap());
        v3_router(state)
    }

    async fn read_body_bytes(resp: Response) -> Vec<u8> {
        axum::body::to_bytes(resp.into_body(), 10 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec()
    }

    #[tokio::test]
    async fn health_ui_and_archetypes_endpoints() {
        let app = test_app();
        let resp = app
            .clone()
            .oneshot(Request::builder().uri("/v3/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let v: Value = serde_json::from_slice(&read_body_bytes(resp).await).unwrap();
        assert_eq!(v["status"], "ok");
        assert!(v["archetypes"].as_u64().unwrap() >= 40);

        let ui = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(ui.status(), StatusCode::OK);
        let html = String::from_utf8(read_body_bytes(ui).await).unwrap();
        assert!(html.contains("Locira v3"));

        let archs = app
            .oneshot(Request::builder().uri("/v3/archetypes").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(archs.status(), StatusCode::OK);
        let list: Vec<Value> = serde_json::from_slice(&read_body_bytes(archs).await).unwrap();
        assert!(list.len() >= 40);
    }

    #[tokio::test]
    async fn deduce_check_picture_analogies_thalamus_and_verb_endpoints() {
        let app = test_app();

        // Deduce
        let ded = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/deduce")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"description":"rigid case with input and output shafts, automatic shifting under load"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ded.status(), StatusCode::OK);
        let ded_v: Value = serde_json::from_slice(&read_body_bytes(ded).await).unwrap();
        let ids: Vec<&str> = ded_v["deduced_archetype_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect();
        assert!(ids.contains(&"wet_clutch_pack"));

        // Model check: valid 1st gear vs bindup fault
        let ok_model = serde_json::to_string(&build_automatic_transmission(AutoTransMode::FirstGear)).unwrap();
        let chk_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/model/check")
                    .header("content-type", "application/json")
                    .body(Body::from(ok_model.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v_ok: Value = serde_json::from_slice(&read_body_bytes(chk_ok).await).unwrap();
        assert_eq!(v_ok["valid"], true);

        let bad_model = serde_json::to_string(&build_automatic_transmission(AutoTransMode::BindUpFault)).unwrap();
        let chk_bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/model/check")
                    .header("content-type", "application/json")
                    .body(Body::from(bad_model))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v_bad: Value = serde_json::from_slice(&read_body_bytes(chk_bad).await).unwrap();
        assert_eq!(v_bad["valid"], false);

        // Picture PNG
        let pic = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/model/picture?view=cutaway")
                    .header("content-type", "application/json")
                    .body(Body::from(ok_model))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pic.headers().get("content-type").unwrap(), "image/png");
        let png = read_body_bytes(pic).await;
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");

        // Universal Simulate + Heatmap PNG
        let usim = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/universal/simulate")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"scenario":"steak-dry"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(usim.status(), StatusCode::OK);
        let uv: Value = serde_json::from_slice(&read_body_bytes(usim).await).unwrap();
        assert_eq!(uv["trace"]["valid"], true);
        assert!(uv["trace"]["peak_efforts"]["crust"].as_f64().unwrap() >= 140.0);

        let upic = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/universal/picture")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"scenario":"steak-dry"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(upic.headers().get("content-type").unwrap(), "image/png");
        let upng = read_body_bytes(upic).await;
        assert_eq!(&upng[0..8], b"\x89PNG\r\n\x1a\n");

        // Live replay + Dream Discovery + Hypotheses + Tier 2 backends
        let rep = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/session/replay/steak?delay_ms=0")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rep.status(), StatusCode::OK);

        let drm = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/dream/discover")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"problem":"Reduce switching spike","base_scenario":"hydraulic","num_mutations":30}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(drm.status(), StatusCode::OK);
        let dv: Value = serde_json::from_slice(&read_body_bytes(drm).await).unwrap();
        assert!(dv["rejected_physics_count"].as_u64().unwrap() >= 6);

        let hyps = app
            .clone()
            .oneshot(Request::builder().uri("/v3/hypotheses?status=quarantined").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(hyps.status(), StatusCode::OK);
        let hv: Vec<Value> = serde_json::from_slice(&read_body_bytes(hyps).await).unwrap();
        assert!(!hv.is_empty());

        let t2 = app
            .clone()
            .oneshot(Request::builder().uri("/v3/tier2/backends").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(t2.status(), StatusCode::OK);

        // Sleep analogies + Thalamus + Verb
        let slp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/sleep/analogies")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"min_score":0.55}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(slp.status(), StatusCode::OK);

        let th = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/thalamus/scan")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"clause":"I guess both clutches lock at the same time inside the planetary gear housing"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let th_v: Value = serde_json::from_slice(&read_body_bytes(th).await).unwrap();
        assert_eq!(th_v["fire"], true);

        let vb = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/verb")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"text":"[analogy \"wet_clutch_pack\"]"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(vb.status(), StatusCode::OK);

        let st = app
            .clone()
            .oneshot(Request::builder().uri("/v3/suite").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(st.status(), StatusCode::OK);
        let st_v: Value = serde_json::from_slice(&read_body_bytes(st).await).unwrap();
        assert_eq!(st_v["failed_checks"], 0);
        assert!(st_v["total_checks"].as_u64().unwrap() >= 20);

        let cmp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/compile")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"text":"hold a 48V DC motor rotor stalled with no current limit"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cmp.status(), StatusCode::OK);
        let cv: Value = serde_json::from_slice(&read_body_bytes(cmp).await).unwrap();
        assert_eq!(cv["matched_domain"], "electromechanical");
        assert_eq!(cv["fault_detected"], true);
        assert_eq!(cv["extracted_params"]["volts"], 48.0);

        let th_auto = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/session/thought")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"clause":"drop a wet steak straight onto a 260 C skillet for fast Maillard"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(th_auto.status(), StatusCode::OK);
        let tv: Value = serde_json::from_slice(&read_body_bytes(th_auto).await).unwrap();
        assert_eq!(tv["thalamus"]["fire"], true);
        assert_eq!(tv["compiled"]["matched_scenario"], "steak_wet");
        assert_eq!(tv["active_kind"], "bond_graph");
        assert!(tv["inner_voice"].as_str().unwrap().contains("Wait — mentally simulating"));

        // Pure software clause stays silent (no false alarm)
        let th_sw = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/session/thought")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"clause":"reverse a string slice in Rust using chars().rev()"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(th_sw.status(), StatusCode::OK);
        let swv: Value = serde_json::from_slice(&read_body_bytes(th_sw).await).unwrap();
        assert_eq!(swv["thalamus"]["fire"], false);
        assert!(swv["compiled"].is_null());

        // Transmission bind-up switches active viewport to 3D CAD model
        let th_tr = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/session/thought")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"clause":"clamp both the low brake band and direct clutch simultaneously in an automatic transmission"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(th_tr.status(), StatusCode::OK);
        let trv: Value = serde_json::from_slice(&read_body_bytes(th_tr).await).unwrap();
        assert_eq!(trv["thalamus"]["fire"], true);
        assert_eq!(trv["active_kind"], "model");
        assert_eq!(trv["compiled"]["fault_detected"], true);
        assert!(trv["inner_voice"].as_str().unwrap().contains("Wait — mentally simulating"));

        let db = app
            .clone()
            .oneshot(Request::builder().uri("/v3/drift-bench").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(db.status(), StatusCode::OK);
        let dv: Value = serde_json::from_slice(&read_body_bytes(db).await).unwrap();
        assert_eq!(dv["traps_caught"], 16);
        assert_eq!(dv["false_alarms"], 0);
        assert_eq!(dv["controls_total"], 12);
        assert_eq!(dv["valid_physics_total"], 10);
        assert_eq!(dv["valid_physics_false_alarms"], 0);

        // Safe FTS5 query with reserved words
        let fts = app
            .clone()
            .oneshot(Request::builder().uri("/v3/archetypes?q=NOT+OR+gear").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(fts.status(), StatusCode::OK);

        // Compile verb & Dream XML verb
        let vb_c = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/verb")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"text":"[compile \"wet steak on 260 C skillet\"]"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(vb_c.status(), StatusCode::OK);
        let vbc_v: Value = serde_json::from_slice(&read_body_bytes(vb_c).await).unwrap();
        assert!(vbc_v["inner_voice"].as_str().unwrap().contains("PHASE_CLAMP_PINNED"));

        let vb_d = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/verb")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"text":"<brain op=\"dream\" problem=\"Cool battery\" scenario=\"battery\" />"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(vb_d.status(), StatusCode::OK);

        // Universal Tier 2 RK4 endpoint
        let (bg, dur) = locira_v3_physics::build_ev_battery_graph(true);
        let rk4_body = serde_json::to_string(&json!({
            "graph": bg,
            "target_node": "cell_temp",
            "duration_s": dur
        }))
        .unwrap();
        let rk4_resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v3/tier2/rk4")
                    .header("content-type", "application/json")
                    .body(Body::from(rk4_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rk4_resp.status(), StatusCode::OK);
        let rk4_v: Value = serde_json::from_slice(&read_body_bytes(rk4_resp).await).unwrap();
        if rk4_v["executed"].as_bool().unwrap_or(false) {
            assert_eq!(rk4_v["passed"], true);
        }
    }
}
