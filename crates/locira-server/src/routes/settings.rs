use crate::*;

pub(crate) async fn get_settings(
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

pub(crate) async fn post_settings_reset(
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
