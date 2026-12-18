use crate::*;

#[derive(Deserialize, Default)]
pub(crate) struct BrainOnlyQuery {
    pub(crate) brain: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct AssignBrainBody {
    #[serde(default)]
    pub(crate) hermes_profiles: Vec<String>,
    #[serde(default)]
    pub(crate) sync_turns: Option<bool>,
}

pub(crate) async fn get_brains(State(st): State<ServerState>) -> impl IntoResponse {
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

pub(crate) async fn post_create_brain(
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

pub(crate) async fn post_assign_brain(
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
pub(crate) struct RenameBody {
    pub(crate) name: String,
    pub(crate) description: Option<String>,
}

pub(crate) async fn post_rename_brain(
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

pub(crate) fn evict_brain_cache(st: &ServerState, id: &str) {
    let prefix = format!("{id}::");
    let mut guard = st.cache.write();
    guard.retain(|k, _| k != id && !k.starts_with(&prefix));
}

#[derive(Deserialize, Default)]
pub(crate) struct DeleteBrainQuery {
    pub(crate) delete_files: Option<bool>,
}

pub(crate) async fn delete_brain(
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
pub(crate) struct SetBrainActiveBody {
    pub(crate) active: bool,
}

pub(crate) async fn post_set_brain_active(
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
pub(crate) struct PutActiveBrainsBody {
    #[serde(default)]
    pub(crate) active_brains: Vec<String>,
}

pub(crate) async fn put_active_brains(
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
pub(crate) struct BrainGuardBody {
    pub(crate) block_system_noise: bool,
    #[serde(default)]
    pub(crate) domain_keywords: Option<Vec<String>>,
}

pub(crate) async fn post_set_brain_guard(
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
pub(crate) struct ScanNoiseBody {
    #[serde(default)]
    pub(crate) dry_run: Option<bool>,
}

pub(crate) async fn post_scan_brain_noise(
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
pub(crate) struct MergeBrainsBody {
    #[serde(default)]
    pub(crate) source_brain_ids: Vec<String>,
    #[serde(default)]
    pub(crate) target_brain_id: Option<String>,
    #[serde(default)]
    pub(crate) create_new_name: Option<String>,
    #[serde(default)]
    pub(crate) create_new_description: Option<String>,
    #[serde(default)]
    pub(crate) trust_graduated: Option<bool>,
    #[serde(default)]
    pub(crate) delete_sources: Option<bool>,
}

pub(crate) async fn post_merge_brains(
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


pub(crate) async fn get_projects(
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
pub(crate) struct RegisterProjectBody {
    pub(crate) path: String,
    pub(crate) name: Option<String>,
    pub(crate) summary: Option<String>,
    #[serde(default)]
    pub(crate) tags: Option<Vec<String>>,
}

pub(crate) async fn post_register_project(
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

pub(crate) async fn post_rename_project(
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

pub(crate) async fn delete_project(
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

