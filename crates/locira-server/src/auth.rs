use axum::body::Body;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use parking_lot::RwLock;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};

fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub token_sha256: String,
    pub created_at: i64,
    pub last_seen: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct DevicesFile {
    #[serde(default)]
    devices: Vec<PairedDevice>,
}

#[derive(Debug, Clone)]
struct PairingCodeState {
    code: String,
    expires_at: i64,
}

#[derive(Debug, Clone, Default)]
struct FailAttempt {
    count: u32,
    locked_until: i64,
}

#[derive(Clone)]
pub struct AuthState {
    pub locira_home: PathBuf,
    pub lan_enabled: bool,
    pub tls_enabled: bool,
    pub proxy_token: String,
    pub allowed_hosts: Arc<RwLock<HashSet<String>>>,
    pub allowed_lan_origins: Arc<RwLock<HashSet<String>>>,
    devices: Arc<RwLock<Vec<PairedDevice>>>,
    pairing_code: Arc<RwLock<Option<PairingCodeState>>>,
    pair_failures: Arc<RwLock<HashMap<String, FailAttempt>>>,
}

impl AuthState {
    pub fn new(locira_home: &FsPath, lan_enabled: bool, tls_enabled: bool) -> Self {
        let devices = load_devices(&locira_home.join("devices.json"));
        let proxy_token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        Self {
            locira_home: locira_home.to_path_buf(),
            lan_enabled,
            tls_enabled,
            proxy_token,
            allowed_hosts: Arc::new(RwLock::new(HashSet::new())),
            allowed_lan_origins: Arc::new(RwLock::new(HashSet::new())),
            devices: Arc::new(RwLock::new(devices)),
            pairing_code: Arc::new(RwLock::new(None)),
            pair_failures: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn allow_lan_host(&self, host: &str, http_port: u16, tls_port: Option<u16>) {
        let low = host.trim().to_ascii_lowercase();
        if low.is_empty() {
            return;
        }
        self.allowed_hosts.write().insert(low.clone());
        let mut origins = self.allowed_lan_origins.write();
        origins.insert(format!("http://{low}:{http_port}"));
        origins.insert(format!("https://{low}:{http_port}"));
        if let Some(tp) = tls_port {
            origins.insert(format!("https://{low}:{tp}"));
        }
    }

    pub fn issue_pairing_code(&self) -> (String, i64) {
        let mut rng = rand::rng();
        let num: u32 = rng.random_range(0..1_000_000);
        let code = format!("{num:06}");
        let expires_at = now_ts() + 300;
        *self.pairing_code.write() = Some(PairingCodeState {
            code: code.clone(),
            expires_at,
        });
        (code, expires_at)
    }

    pub fn is_valid_device_token(&self, raw_token: &str) -> bool {
        let digest = sha256_hex(raw_token.as_bytes());
        let now = now_ts();
        let mut guard = self.devices.write();
        if let Some(dev) = guard.iter_mut().find(|d| d.token_sha256 == digest) {
            dev.last_seen = now;
            return true;
        }
        false
    }

    pub fn list_devices(&self) -> Vec<PairedDevice> {
        self.devices.read().clone()
    }

    pub fn revoke_device(&self, id: &str) -> bool {
        let mut guard = self.devices.write();
        let before = guard.len();
        guard.retain(|d| d.id != id);
        let removed = guard.len() != before;
        if removed {
            let _ = save_devices(&self.locira_home.join("devices.json"), &guard);
        }
        removed
    }

    pub fn is_allowed_origin(&self, origin: &str) -> bool {
        if is_allowed_loopback_origin(origin) {
            return true;
        }
        if self.lan_enabled {
            let low = origin.trim().trim_end_matches('/').to_ascii_lowercase();
            return self.allowed_lan_origins.read().contains(&low);
        }
        false
    }

    pub fn is_allowed_host_header(&self, host_hdr: &str) -> bool {
        let host = extract_host_only(host_hdr);
        if matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1") {
            return true;
        }
        if self.lan_enabled {
            return self.allowed_hosts.read().contains(&host);
        }
        false
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

fn load_devices(path: &FsPath) -> Vec<PairedDevice> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<DevicesFile>(&raw)
        .map(|d| d.devices)
        .unwrap_or_default()
}

fn save_devices(path: &FsPath, devices: &[PairedDevice]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let body = serde_json::to_string_pretty(&DevicesFile {
        devices: devices.to_vec(),
    })?;
    std::fs::write(&tmp, body)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn is_allowed_loopback_origin(origin: &str) -> bool {
    let low = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    low.starts_with("http://127.0.0.1:")
        || low.starts_with("https://127.0.0.1:")
        || low.starts_with("http://localhost:")
        || low.starts_with("https://localhost:")
        || low.starts_with("http://[::1]:")
        || low.starts_with("https://[::1]:")
        || low == "http://127.0.0.1"
        || low == "https://127.0.0.1"
        || low == "http://localhost"
        || low == "https://localhost"
        || low == "http://[::1]"
        || low == "https://[::1]"
}

pub fn extract_host_only(host_hdr: &str) -> String {
    let trimmed = host_hdr.trim().to_ascii_lowercase();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return rest[..end].to_string();
        }
    }
    trimmed
        .split(':')
        .next()
        .unwrap_or("")
        .to_string()
}

pub fn build_cors_layer(auth: AuthState) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            origin
                .to_str()
                .map(|s| auth.is_allowed_origin(s))
                .unwrap_or(false)
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::HeaderName::from_static("x-locira-layers"),
            header::HeaderName::from_static("x-locira-dream-token"),
            header::HeaderName::from_static("x-locira-proxy-token"),
        ])
        .allow_credentials(true)
}

fn is_loopback_peer(req: &Request<Body>) -> bool {
    if let Some(ci) = req.extensions().get::<ConnectInfo<SocketAddr>>() {
        return ci.0.ip().is_loopback();
    }
    // Synthetic in-process `tower::oneshot` requests do not attach ConnectInfo;
    // treat them as loopback unless Host explicitly specifies a non-loopback address.
    if let Some(host) = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
    {
        let h = extract_host_only(host);
        return matches!(h.as_str(), "localhost" | "127.0.0.1" | "::1");
    }
    true
}

fn peer_ip_key(req: &Request<Body>) -> String {
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip().to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

fn extract_bearer_or_cookie(headers: &HeaderMap) -> Option<String> {
    if let Some(auth_hdr) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(tok) = auth_hdr.strip_prefix("Bearer ") {
            let t = tok.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let part = part.trim();
            if let Some(val) = part.strip_prefix("locira_device=") {
                let v = val.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn is_public_lan_asset_or_pair(method: &Method, path: &str) -> bool {
    if method == Method::POST && path == "/v1/auth/pair" {
        return true;
    }
    if method != Method::GET {
        return false;
    }
    path == "/"
        || path == "/favicon.png"
        || path == "/v1/health"
        || path == "/minds-eye"
        || path == "/minds-eye/"
        || path.starts_with("/minds-eye/assets/")
        || path == "/trainer"
        || path == "/trainer/"
        || path == "/trainer/styles.css"
        || path == "/trainer/app.js"
        || path == "/trainer/favicon.png"
        || path == "/v3/health"
        || path.starts_with("/css/")
        || path.starts_with("/js/")
        || path.starts_with("/vendor/")
}

fn is_loopback_only_admin_path(path: &str) -> bool {
    path == "/v1/auth/code"
        || path.starts_with("/v1/auth/devices")
        || path.starts_with("/v1/setup/")
        || path == "/v1/agents"
        || path.starts_with("/v1/agents/")
        || path.ends_with("/apply-patch")
}

pub async fn security_guard(
    State(auth): State<AuthState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
    let headers = req.headers();

    // 1. Host header validation (DNS rebinding protection on ALL methods)
    if let Some(host_hdr) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        if !auth.is_allowed_host_header(host_hdr) {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    // 2. Origin header validation (protects BOTH GET data exfiltration and mutations)
    if let Some(orig) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !auth.is_allowed_origin(orig) {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    let path = req.uri().path();
    let method = req.method();
    let is_loopback = is_loopback_peer(&req);

    // 3. Loopback-only administrative endpoints
    if !is_loopback && is_loopback_only_admin_path(path) {
        return Err(StatusCode::FORBIDDEN);
    }

    // 4. Non-loopback requests require paired device auth (except static shell & /v1/auth/pair)
    if !is_loopback && !is_public_lan_asset_or_pair(method, path) {
        if let Some(tok) = extract_bearer_or_cookie(headers) {
            if auth.is_valid_device_token(&tok) {
                return Ok(next.run(req).await);
            }
        }
        return Err(StatusCode::UNAUTHORIZED);
    }

    Ok(next.run(req).await)
}

#[derive(Deserialize)]
pub struct PairReq {
    pub code: String,
    #[serde(default)]
    pub name: Option<String>,
}

pub async fn post_auth_pair(
    State(auth): State<AuthState>,
    ext: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(body): Json<PairReq>,
) -> impl IntoResponse {
    let peer = ext
        .map(|axum::Extension(ConnectInfo(addr))| addr.ip().to_string())
        .or_else(|| {
            headers
                .get("x-test-remote-ip")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "127.0.0.1".to_string());
    pair_inner(&auth, &peer, body)
}

fn pair_inner(auth: &AuthState, peer_key: &str, body: PairReq) -> Response {
    let now = now_ts();
    {
        let failures = auth.pair_failures.read();
        if let Some(f) = failures.get(peer_key) {
            if f.locked_until > now {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(json!({ "error": "Too many pairing attempts; try again later." })),
                )
                    .into_response();
            }
        }
    }

    let valid = {
        let guard = auth.pairing_code.read();
        match &*guard {
            Some(st) if st.expires_at >= now && st.code == body.code.trim() => true,
            _ => false,
        }
    };

    if !valid {
        let mut failures = auth.pair_failures.write();
        let entry = failures.entry(peer_key.to_string()).or_default();
        if entry.locked_until <= now && entry.count >= 5 {
            entry.count = 0;
        }
        entry.count += 1;
        if entry.count >= 5 {
            entry.locked_until = now + 900; // 15 minutes
        }
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Invalid or expired pairing code." })),
        )
            .into_response();
    }

    // Consume single-use code & clear failure counter
    *auth.pairing_code.write() = None;
    auth.pair_failures.write().remove(peer_key);

    let raw_token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let dev = PairedDevice {
        id: uuid::Uuid::now_v7().to_string(),
        name: body
            .name
            .unwrap_or_else(|| format!("Paired Device ({peer_key})")),
        token_sha256: sha256_hex(raw_token.as_bytes()),
        created_at: now,
        last_seen: now,
    };

    {
        let mut guard = auth.devices.write();
        guard.push(dev.clone());
        let _ = save_devices(&auth.locira_home.join("devices.json"), &guard);
    }

    let cookie = if auth.tls_enabled {
        format!("locira_device={raw_token}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=2592000")
    } else {
        format!("locira_device={raw_token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000")
    };

    let mut resp = Json(json!({
        "paired": true,
        "device_id": dev.id,
        "name": dev.name,
        "token": raw_token,
    }))
    .into_response();
    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

pub async fn post_auth_code(State(auth): State<AuthState>) -> impl IntoResponse {
    let (code, expires_at) = auth.issue_pairing_code();
    Json(json!({
        "code": code,
        "expires_at": expires_at,
    }))
}

pub async fn get_auth_devices(State(auth): State<AuthState>) -> impl IntoResponse {
    let devices: Vec<serde_json::Value> = auth
        .list_devices()
        .into_iter()
        .map(|d| {
            json!({
                "id": d.id,
                "name": d.name,
                "created_at": d.created_at,
                "last_seen": d.last_seen,
            })
        })
        .collect();
    Json(json!({ "devices": devices }))
}

pub async fn delete_auth_device(
    State(auth): State<AuthState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if auth.revoke_device(&id) {
        Json(json!({ "revoked": true, "id": id })).into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Device not found" })),
        )
            .into_response()
    }
}

pub fn detect_lan_ips() -> Vec<IpAddr> {
    let mut out = Vec::new();
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(local) = sock.local_addr() {
                if !local.ip().is_loopback() && !local.ip().is_unspecified() {
                    out.push(local.ip());
                }
            }
        }
    }
    out
}

pub fn peer_ip_for_log(req: &Request<Body>) -> String {
    peer_ip_key(req)
}
