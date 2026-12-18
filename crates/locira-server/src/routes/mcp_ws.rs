use crate::*;

pub(crate) async fn get_health(State(st): State<ServerState>) -> impl IntoResponse {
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

pub(crate) async fn serve_index() -> Response {
    serve_embedded_path("index.html")
}

pub(crate) async fn serve_static(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    serve_embedded_path(if path.is_empty() { "index.html" } else { path })
}

pub(crate) fn serve_embedded_path(path: &str) -> Response {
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


pub(crate) async fn ws_recall_stream(
    State(st): State<ServerState>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    let rx = st.default.telemetry_tx.subscribe();
    ws.on_upgrade(move |socket| handle_ws(socket, rx))
}

pub(crate) async fn handle_ws(mut socket: WebSocket, mut rx: broadcast::Receiver<String>) {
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

pub(crate) async fn post_mcp(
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

pub(crate) static DREAM_AUDIT_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

