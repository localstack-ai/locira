use crate::*;

#[derive(Embed)]
#[folder = "ui/"]
pub(crate) struct UiAssets;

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
pub(crate) struct CachedBrain {
    pub(crate) store: Arc<DualBrainStore>,
    pub(crate) researcher: Arc<LeadResearcher>,
}

#[derive(Clone, Default, Serialize)]
pub(crate) struct ActivePokeRun {
    pub(crate) id: i64,
    pub(crate) title: String,
    #[serde(skip_serializing)]
    pub(crate) uses_bot_chat: bool,
}

#[derive(Clone, Default, Serialize)]
pub(crate) struct AttentionProcessorState {
    pub(crate) running_now: bool,
    pub(crate) queue_draining: bool,
    pub(crate) active_pokes: Vec<ActivePokeRun>,
    pub(crate) active_concurrency: usize,
    pub(crate) idle_detected: bool,
    pub(crate) idle_reason: String,
    pub(crate) current_poke_id: Option<i64>,
    pub(crate) current_poke_title: Option<String>,
    pub(crate) last_tick_at: Option<i64>,
    pub(crate) last_summary: String,
    pub(crate) processed_total: u64,
}

#[derive(Clone)]
pub(crate) struct ServerState {
    pub(crate) default: AppState,
    pub(crate) primary_home: PathBuf,
    pub(crate) cache: Arc<parking_lot::RwLock<HashMap<String, CachedBrain>>>,
    pub(crate) attention_wake: Arc<Notify>,
    pub(crate) ambient_wake: Arc<Notify>,
    pub(crate) attention_slot_notify: Arc<Notify>,
    pub(crate) attention_proc: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    pub(crate) poke_logs: Arc<parking_lot::RwLock<HashMap<i64, (String, i64)>>>,
    pub(crate) sleep_log: Arc<parking_lot::RwLock<(String, i64)>>,
    pub(crate) sleep_running: Arc<AtomicBool>,
    pub(crate) last_activity_at: Arc<AtomicI64>,
    pub(crate) auth: auth::AuthState,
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

pub(crate) struct BoolResetGuard(pub(crate) Arc<AtomicBool>);

impl Drop for BoolResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn now_unix_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn startup_project_meta(base_store: &DualBrainStore) -> Option<(String, String, String)> {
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
pub(crate) struct ResolvedLayers {
    pub(crate) brain_id: String,
    pub(crate) include_permanent: bool,
    pub(crate) base_store: Arc<DualBrainStore>,
    pub(crate) base_researcher: Arc<LeadResearcher>,
    pub(crate) projects: Vec<(String, String, String, Arc<DualBrainStore>, Arc<LeadResearcher>)>,
}

impl ResolvedLayers {
    pub(crate) fn active_stores(&self) -> Vec<(Option<&'static str>, &Arc<DualBrainStore>)> {
        let mut out = Vec::new();
        if self.include_permanent {
            out.push((Some("permanent"), &self.base_store));
        }
        for (_, _, _, ps, _) in &self.projects {
            out.push((Some("project"), ps));
        }
        out
    }

    pub(crate) fn effective_store(&self) -> &Arc<DualBrainStore> {
        self.projects
            .first()
            .map(|(_, _, _, ps, _)| ps)
            .unwrap_or(&self.base_store)
    }
}

#[derive(Clone, Default)]
pub(crate) struct AttentionLayerFilter {
    pub(crate) all: bool,
    pub(crate) include_permanent: bool,
    pub(crate) project_uids: Vec<String>,
    pub(crate) project_roots: Vec<String>,
    pub(crate) startup_uid: Option<String>,
}

impl AttentionLayerFilter {
    pub(crate) fn all() -> Self {
        Self {
            all: true,
            ..Default::default()
        }
    }

    pub(crate) fn from_layers(layers: &ResolvedLayers) -> Self {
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

    pub(crate) fn matches(&self, item: &AttentionItem) -> bool {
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
    pub(crate) fn new(default: AppState) -> Self {
        Self::with_auth(default, false, false)
    }

    pub(crate) fn with_auth(default: AppState, lan_enabled: bool, tls_enabled: bool) -> Self {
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
            ambient_wake: Arc::new(Notify::new()),
            attention_slot_notify: Arc::new(Notify::new()),
            attention_proc: Arc::new(parking_lot::RwLock::new(AttentionProcessorState::default())),
            poke_logs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            sleep_log: Arc::new(parking_lot::RwLock::new((String::new(), 0))),
            sleep_running: Arc::new(AtomicBool::new(false)),
            last_activity_at: Arc::new(AtomicI64::new(0)),
            auth,
        }
    }

    pub(crate) fn resolve_id(&self, headers: &HeaderMap, brain_param: Option<&str>) -> String {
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

    pub(crate) fn resolve_project_ref(&self, headers: &HeaderMap, project_param: Option<&str>) -> Option<String> {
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

    pub(crate) fn resolve_base(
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

    pub(crate) fn open_project_store(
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

    pub(crate) fn open_permanent_store(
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

    pub(crate) fn resolve(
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

    pub(crate) fn resolve_layers(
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

    pub(crate) fn open_trainer_store(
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

    pub(crate) fn resolve_base_for_entry(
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

    pub(crate) fn resolve_store_for_entry(&self, entry: &BrainEntry) -> Option<Arc<DualBrainStore>> {
        self.resolve_base_for_entry(entry).map(|(s, _)| s)
    }
}

