use crate::*;

#[derive(Deserialize, Default)]
pub(crate) struct SaveDefaultBody {
    #[serde(default)]
    pub(crate) apply_to_all_brains: Option<bool>,
}

#[derive(Deserialize, Default)]
pub(crate) struct ResetSettingsBody {
    #[serde(default)]
    pub(crate) mode: Option<String>,
}

pub(crate) async fn get_settings(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let mut resp = json!(store.get_settings_map());
    if let Some(obj) = resp.as_object_mut() {
        obj.insert(
            "_has_saved_default".into(),
            json!(LociraConfig::has_user_default(&st.primary_home)),
        );
        obj.insert(
            "_saved_default_path".into(),
            json!(LociraConfig::user_default_path(&st.primary_home)
                .display()
                .to_string()),
        );
    }
    Json(resp).into_response()
}

pub(crate) async fn post_settings(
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
            if patch.keys().any(|k| k.starts_with("ambient.")) {
                st.ambient_wake.notify_one();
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

pub(crate) async fn post_settings_save_default(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let opts: SaveDefaultBody = if body.is_empty() {
        SaveDefaultBody::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("Invalid JSON body: {e}") })),
                )
                    .into_response();
            }
        }
    };
    match store.save_current_as_global_default_in(&st.primary_home) {
        Ok(map) => {
            let saved_cfg = store.config.read().clone();
            if store.locira_home != st.primary_home {
                let mut def_cfg = st.default.store.config.write();
                let uid = def_cfg.project.uid.clone();
                let name = def_cfg.project.name.clone();
                *def_cfg = saved_cfg.clone();
                def_cfg.project.uid = uid;
                def_cfg.project.name = name;
            }
            let mut applied_brains: Option<usize> = None;
            if opts.apply_to_all_brains == Some(true) {
                let mut count = 0usize;
                if let Ok(reg) = load_or_init_registry(&st.primary_home) {
                    for entry in reg.brains {
                        let bpath = FsPath::new(&entry.path);
                        let cfg_path = bpath.join("config.toml");
                        if !bpath.is_dir() {
                            continue;
                        }
                        if let Ok(existing) = LociraConfig::load_or_default(&cfg_path) {
                            let mut next = saved_cfg.clone();
                            next.project.uid = existing.project.uid;
                            next.project.name = if existing.project.name.is_empty() {
                                entry.name.clone()
                            } else {
                                existing.project.name
                            };
                            if next.save_atomic(&cfg_path).is_ok() {
                                count += 1;
                                if entry.id != "core" {
                                    evict_brain_cache(&st, &entry.id);
                                }
                            }
                        }
                    }
                }
                applied_brains = Some(count);
            }
            let mut resp = json!(map);
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("_saved_as_default".into(), json!(true));
                obj.insert("_has_saved_default".into(), json!(true));
                obj.insert(
                    "_saved_default_path".into(),
                    json!(LociraConfig::user_default_path(&st.primary_home)
                        .display()
                        .to_string()),
                );
                if let Some(c) = applied_brains {
                    obj.insert("_applied_brains".into(), json!(c));
                }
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

pub(crate) async fn post_settings_reset(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    let (store, _) = match st.resolve(&headers, bq.brain.as_deref()) {
        Ok(pair) => pair,
        Err(resp) => return resp,
    };
    let opts: ResetSettingsBody = if body.is_empty() {
        ResetSettingsBody::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("Invalid JSON body: {e}") })),
                )
                    .into_response();
            }
        }
    };
    let mode_raw = opts
        .mode
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "factory".to_string());
    if mode_raw == "saved" || mode_raw == "user_default" {
        match store.restore_settings_to_user_default(&st.primary_home) {
            Ok((map, used_saved)) => {
                let mut resp = json!(map);
                if let Some(obj) = resp.as_object_mut() {
                    obj.insert("_reset".into(), json!(true));
                    obj.insert(
                        "_reset_mode".into(),
                        json!(if used_saved { "saved" } else { "factory" }),
                    );
                    obj.insert(
                        "_has_saved_default".into(),
                        json!(LociraConfig::has_user_default(&st.primary_home)),
                    );
                }
                Json(resp).into_response()
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response(),
        }
    } else {
        match store.reset_settings_to_factory_defaults() {
            Ok(map) => {
                let mut resp = json!(map);
                if let Some(obj) = resp.as_object_mut() {
                    obj.insert("_reset".into(), json!(true));
                    obj.insert("_reset_mode".into(), json!("factory"));
                    obj.insert(
                        "_has_saved_default".into(),
                        json!(LociraConfig::has_user_default(&st.primary_home)),
                    );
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
}
