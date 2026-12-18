use crate::*;

pub(crate) async fn viewer_topics(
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

pub(crate) async fn viewer_regions(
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
pub(crate) struct ItemsQuery {
    pub(crate) limit: Option<usize>,
    pub(crate) offset: Option<usize>,
    pub(crate) include_private: Option<String>,
    pub(crate) region: Option<String>,
    pub(crate) as_of: Option<i64>,
    pub(crate) brain: Option<String>,
    pub(crate) scope: Option<String>,
}

pub(crate) async fn viewer_items(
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
pub(crate) struct EdgesQuery {
    pub(crate) min_strength: Option<f64>,
    pub(crate) limit: Option<usize>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn viewer_edges(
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

pub(crate) async fn viewer_stats(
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
pub(crate) struct MediaQuery {
    pub(crate) thumb: Option<String>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn viewer_media(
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
pub(crate) struct TracesQuery {
    pub(crate) limit: Option<usize>,
    pub(crate) brain: Option<String>,
}

pub(crate) async fn viewer_traces(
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

pub(crate) async fn viewer_trace_by_id(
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

