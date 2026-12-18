use crate::*;

#[derive(Deserialize, Default)]
pub(crate) struct BackupExportReq {
    #[serde(default)]
    pub(crate) viewer_settings: Option<Value>,
}

pub(crate) async fn post_backup_export(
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

pub(crate) async fn post_backup_restore(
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
pub(crate) struct PackExportQuery {
    pub(crate) brain: Option<String>,
    pub(crate) topic: Option<String>,
    pub(crate) graduated_only: Option<bool>,
    pub(crate) domain: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) summary: Option<String>,
    pub(crate) tags: Option<String>,
}

pub(crate) fn parse_csv_tags(raw: Option<&str>) -> Vec<String> {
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

pub(crate) async fn get_pack_export(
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
pub(crate) struct PackImportQuery {
    pub(crate) brain: Option<String>,
    pub(crate) mode: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) summary: Option<String>,
    pub(crate) tags: Option<String>,
    pub(crate) trust_pack: Option<bool>,
}

#[derive(Deserialize, Default)]
pub(crate) struct PackImportJsonBody {
    pub(crate) source: String,
    pub(crate) mode: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) summary: Option<String>,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    pub(crate) trust_pack: Option<bool>,
}

pub(crate) async fn post_pack_import(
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
pub(crate) async fn install_ctxpack_into_brain(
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

