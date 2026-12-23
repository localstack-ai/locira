use crate::*;
use axum::http::HeaderValue;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn resolve_trainer_dir(locira_home: &FsPath) -> Option<PathBuf> {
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
        .find(|d| d.join("server.py").is_file())
}

pub(crate) fn trainer_base_url() -> String {
    std::env::var("LOCIRA_TRAINER_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8796".to_string())
}

fn parse_loopback_host_port(base: &str) -> Option<(String, u16)> {
    let stripped = base
        .strip_prefix("http://")
        .or_else(|| base.strip_prefix("https://"))?;
    let host_port = stripped.split('/').next()?;
    let (host, port_str) = if let Some(rest) = host_port.strip_prefix('[') {
        let (h, p) = rest.split_once("]:")?;
        (h.to_string(), p)
    } else {
        let (h, p) = host_port.rsplit_once(':')?;
        (h.to_string(), p)
    };
    let port = port_str.parse::<u16>().ok()?;
    let low = host.to_ascii_lowercase();
    if matches!(low.as_str(), "127.0.0.1" | "localhost" | "::1") {
        Some((host, port))
    } else {
        None
    }
}

fn autostart_disabled() -> bool {
    matches!(
        std::env::var("LOCIRA_TRAINER_NO_AUTOSTART")
            .ok()
            .as_deref(),
        Some("1") | Some("true") | Some("yes")
    )
}

pub(crate) async fn ensure_trainer_running(st: &ServerState) -> Result<String, String> {
    let base = trainer_base_url();
    let status_url = format!("{base}/api/status");
    if let Ok(resp) = st
        .http_client
        .get(&status_url)
        .timeout(Duration::from_millis(900))
        .send()
        .await
    {
        if resp.status().is_success() {
            return Ok(base);
        }
    }

    if autostart_disabled() {
        return Err("Trainer auto-start disabled".to_string());
    }

    let Some((host, port)) = parse_loopback_host_port(&base) else {
        return Err(format!("Remote trainer at {base} is unreachable"));
    };
    let Some(trainer_dir) = resolve_trainer_dir(&st.primary_home) else {
        return Err("trainer/server.py not found".to_string());
    };

    let mut guard = st.trainer_sidecar.lock().await;
    if let Ok(resp) = st
        .http_client
        .get(&status_url)
        .timeout(Duration::from_millis(600))
        .send()
        .await
    {
        if resp.status().is_success() {
            return Ok(base);
        }
    }

    if let Some(child) = guard.as_mut() {
        if let Ok(Some(_)) = child.try_wait() {
            *guard = None;
        }
    }

    if guard.is_none() {
        let server_py = trainer_dir.join("server.py");
        let packs_dir = trainer_dir.join("packs");
        let runs_dir = trainer_dir.join("runs");
        let _ = std::fs::create_dir_all(&packs_dir);
        let _ = std::fs::create_dir_all(&runs_dir);

        let log_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(runs_dir.join("trainer_server.log"))
            .ok();
        let (stdout_cfg, stderr_cfg) = match log_file {
            Some(f) => {
                let f2 = f.try_clone().ok();
                (
                    Stdio::from(f),
                    f2.map(Stdio::from).unwrap_or_else(Stdio::null),
                )
            }
            None => (Stdio::null(), Stdio::null()),
        };

        let mut cmd = Command::new("python3");
        cmd.arg(&server_py)
            .arg("--host")
            .arg(&host)
            .arg("--port")
            .arg(port.to_string())
            .arg("--packs-dir")
            .arg(&packs_dir)
            .env("LOCIRA_TRAINER_PACKS_DIR", &packs_dir)
            .env("LOCIRA_TRAINER_RUNS_DIR", &runs_dir)
            .stdin(Stdio::null())
            .stdout(stdout_cfg)
            .stderr(stderr_cfg);

        if let Ok(exe) = std::env::current_exe() {
            cmd.env("LOCIRA_BIN", exe);
        }
        if std::env::var_os("LOCIRA_URL").is_none() {
            cmd.env("LOCIRA_URL", "http://127.0.0.1:8777");
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn trainer/server.py: {e}"))?;
        *guard = Some(child);
    }

    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if let Ok(resp) = st
            .http_client
            .get(&status_url)
            .timeout(Duration::from_millis(600))
            .send()
            .await
        {
            if resp.status().is_success() {
                return Ok(base);
            }
        }
    }

    Err(format!("Trainer sidecar did not become ready at {base}"))
}

pub(crate) async fn get_trainer_status(State(st): State<ServerState>) -> Response {
    let base = match ensure_trainer_running(&st).await {
        Ok(b) => b,
        Err(err) => {
            return Json(json!({
                "ok": true,
                "online": false,
                "url": trainer_base_url(),
                "start_cmd": "./trainer/run.sh",
                "error": err,
            }))
            .into_response();
        }
    };
    let url = format!("{base}/api/status");
    match st
        .http_client
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
            Ok(mut val) => {
                if let Some(obj) = val.as_object_mut() {
                    obj.entry("ok").or_insert_with(|| json!(true));
                    obj.entry("online").or_insert_with(|| json!(true));
                }
                Json(val).into_response()
            }
            Err(e) => Json(json!({
                "ok": true,
                "online": false,
                "url": base,
                "start_cmd": "./trainer/run.sh",
                "error": format!("Invalid trainer JSON: {e}"),
            }))
            .into_response(),
        },
        Ok(resp) => Json(json!({
            "ok": true,
            "online": false,
            "url": base,
            "start_cmd": "./trainer/run.sh",
            "error": format!("Trainer returned HTTP {}", resp.status()),
        }))
        .into_response(),
        Err(e) => Json(json!({
            "ok": true,
            "online": false,
            "url": base,
            "start_cmd": "./trainer/run.sh",
            "error": format!("Trainer unreachable: {e}"),
        }))
        .into_response(),
    }
}

pub(crate) async fn proxy_trainer_get(
    State(st): State<ServerState>,
    Path(rest): Path<String>,
    axum::extract::OriginalUri(orig): axum::extract::OriginalUri,
) -> Response {
    let base = match ensure_trainer_running(&st).await {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "ok": false,
                    "online": false,
                    "url": trainer_base_url(),
                    "start_cmd": "./trainer/run.sh",
                    "error": e,
                })),
            )
                .into_response();
        }
    };

    let query = orig.query().map(|q| format!("?{q}")).unwrap_or_default();
    let url = format!("{base}/api/{rest}{query}");
    let is_sse = rest.ends_with("/events");
    let client = if is_sse {
        reqwest::Client::builder().build().unwrap_or_else(|_| st.http_client.clone())
    } else {
        st.http_client.clone()
    };
    let mut req = client.get(&url);
    if !is_sse {
        req = req.timeout(Duration::from_secs(15));
    }

    match req.send().await {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16())
                .unwrap_or(StatusCode::BAD_GATEWAY);
            let ct = resp
                .headers()
                .get(header::CONTENT_TYPE)
                .cloned()
                .unwrap_or_else(|| HeaderValue::from_static("application/json"));
            let disp = resp.headers().get(header::CONTENT_DISPOSITION).cloned();
            if is_sse {
                let mut builder = Response::builder()
                    .status(status)
                    .header(header::CONTENT_TYPE, "text/event-stream")
                    .header(header::CACHE_CONTROL, "no-cache");
                if let Some(d) = disp {
                    builder = builder.header(header::CONTENT_DISPOSITION, d);
                }
                return builder
                    .body(Body::from_stream(resp.bytes_stream()))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
            let bytes = resp.bytes().await.unwrap_or_default();
            let mut builder = Response::builder()
                .status(status)
                .header(header::CONTENT_TYPE, ct);
            if let Some(d) = disp {
                builder = builder.header(header::CONTENT_DISPOSITION, d);
            }
            builder
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(e) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "ok": false,
                "online": false,
                "url": base,
                "start_cmd": "./trainer/run.sh",
                "error": format!("Brain Trainer offline: {e}"),
            })),
        )
            .into_response(),
    }
}

pub(crate) async fn proxy_trainer_post(
    State(st): State<ServerState>,
    Path(rest): Path<String>,
    body: axum::body::Bytes,
) -> Response {
    let base = match ensure_trainer_running(&st).await {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "ok": false,
                    "online": false,
                    "url": trainer_base_url(),
                    "start_cmd": "./trainer/run.sh",
                    "error": e,
                })),
            )
                .into_response();
        }
    };

    let url = format!("{base}/api/{rest}");
    match st
        .http_client
        .post(&url)
        .timeout(Duration::from_secs(60))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
    {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16())
                .unwrap_or(StatusCode::BAD_GATEWAY);
            let bytes = resp.bytes().await.unwrap_or_default();
            Response::builder()
                .status(status)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(e) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "ok": false,
                "online": false,
                "url": base,
                "start_cmd": "./trainer/run.sh",
                "error": format!("Brain Trainer offline: {e}"),
            })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct TrainerInstallBody {
    pub(crate) path: String,
    pub(crate) mode: Option<String>,
    pub(crate) trust_pack: Option<bool>,
}

pub(crate) async fn post_trainer_install_brain(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerInstallBody>,
) -> Response {
    let (brain_id, base_store, base_researcher) =
        match st.resolve_base(&headers, bq.brain.as_deref()) {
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
    let rel = body.path.trim();
    if rel.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "path is required" })),
        )
            .into_response();
    }
    let packs_root = match trainer_dir.join("packs").canonicalize() {
        Ok(p) => p,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "trainer/packs directory not found" })),
            )
                .into_response();
        }
    };
    let target = match packs_root.join(rel).canonicalize() {
        Ok(p) => p,
        Err(_) => {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "ok": false, "error": "Invalid .ctxpack path" })),
            )
                .into_response();
        }
    };
    if !target.starts_with(&packs_root)
        || target.extension().and_then(|s| s.to_str()) != Some("ctxpack")
        || !target.is_file()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": "Invalid .ctxpack path" })),
        )
            .into_response();
    }

    let bytes = match tokio::fs::read(&target).await {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": format!("Failed reading .ctxpack: {e}") })),
            )
                .into_response();
        }
    };

    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom-brain")
        .to_string();
    let parent = target.parent();
    let meta: Option<Value> = parent.and_then(|dir| {
        let genesis = dir.join("genesis.json");
        let legacy = dir.join(format!("{stem}.meta.json"));
        let p = if genesis.is_file() {
            genesis
        } else if legacy.is_file() {
            legacy
        } else {
            return None;
        };
        std::fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    });

    let name = meta
        .as_ref()
        .and_then(|m| {
            m.get("brain_id")
                .or_else(|| m.get("slug"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
        })
        .or(Some(stem));
    let summary = meta
        .as_ref()
        .and_then(|m| {
            m.get("summary")
                .or_else(|| m.get("topic"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
        });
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
        name,
        summary,
        tags,
        trust_pack,
    )
    .await
}

pub(crate) async fn serve_trainer_redirect() -> Response {
    axum::response::Redirect::permanent("/trainer/").into_response()
}

fn serve_trainer_ui_file(primary_home: &FsPath, file: &str) -> Response {
    if file == "favicon.png" {
        return serve_static_file("favicon.png");
    }
    let allowed_ct = match file {
        "index.html" => "text/html; charset=utf-8",
        "styles.css" => "text/css; charset=utf-8",
        "app.js" => "application/javascript; charset=utf-8",
        _ => return (StatusCode::NOT_FOUND, "Not found").into_response(),
    };
    let Some(trainer_dir) = resolve_trainer_dir(primary_home) else {
        return (
            StatusCode::NOT_FOUND,
            "Brain Trainer UI not found (trainer/server.py missing)",
        )
            .into_response();
    };
    let path = trainer_dir.join("ui").join(file);
    match std::fs::read(&path) {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, allowed_ct)
            .header(header::CACHE_CONTROL, "no-store")
            .body(Body::from(bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(_) => (StatusCode::NOT_FOUND, format!("Missing UI file: {file}")).into_response(),
    }
}

fn serve_static_file(path: &str) -> Response {
    match UiAssets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime.as_ref())
                .body(Body::from(content.data.into_owned()))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        None => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}

pub(crate) async fn serve_trainer_index(State(st): State<ServerState>) -> Response {
    serve_trainer_ui_file(&st.primary_home, "index.html")
}

pub(crate) async fn serve_trainer_asset(
    State(st): State<ServerState>,
    Path(file): Path<String>,
) -> Response {
    serve_trainer_ui_file(&st.primary_home, &file)
}
