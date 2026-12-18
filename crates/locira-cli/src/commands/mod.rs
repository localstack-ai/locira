use crate::*;

pub(crate) mod brain;
pub(crate) mod cognitive;
pub(crate) mod memory;
pub(crate) mod ops;

pub(crate) struct CliMeta {
    pub(crate) home: PathBuf,
    pub(crate) project: Option<PathBuf>,
    pub(crate) json: bool,
    pub(crate) direct: bool,
    pub(crate) brain_id: String,
    pub(crate) brain_name: String,
}

pub(crate) fn parse_tags_csv(raw: Option<&str>) -> Vec<String> {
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

pub(crate) fn find_project_root_in(cwd: &Path, user_home: Option<&Path>, locira_home: Option<&Path>) -> Option<PathBuf> {
    let canon_home = user_home.map(|h| h.canonicalize().unwrap_or_else(|_| h.to_path_buf()));
    let canon_lhome = locira_home.map(|h| h.canonicalize().unwrap_or_else(|_| h.to_path_buf()));
    let canon_cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let mut cur = canon_cwd.as_path();
    loop {
        if canon_home.as_deref() == Some(cur) || cur.parent().is_none() {
            return None;
        }
        let dot = cur.join(".locira");
        if dot.exists() && !dot.join("permanent").exists() {
            let canon_dot = dot.canonicalize().unwrap_or_else(|_| dot.clone());
            if canon_lhome.as_deref() != Some(canon_dot.as_path()) {
                return Some(cur.to_path_buf());
            }
        }
        cur = cur.parent()?;
    }
}

pub(crate) fn find_project_root(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    let cwd = std::env::current_dir().ok()?;
    let user_home = std::env::var_os("HOME").map(PathBuf::from);
    let locira_home = DualBrainStore::default_locira_home();
    find_project_root_in(&cwd, user_home.as_deref(), Some(&locira_home))
}

/// Walk upward from `cwd` looking for project root markers while stopping before `$HOME` or `/`.
pub(crate) fn find_auto_project_root(cwd: &Path, user_home: &Path) -> Option<PathBuf> {
    const MARKERS: [&str; 5] = [".git", "Cargo.toml", "package.json", "pyproject.toml", "go.mod"];
    let canon_home = user_home
        .canonicalize()
        .unwrap_or_else(|_| user_home.to_path_buf());
    let canon_cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let mut cur = canon_cwd.as_path();
    loop {
        if cur == canon_home || cur.parent().is_none() {
            return None;
        }
        if MARKERS.iter().any(|m| cur.join(m).exists()) {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
}

pub(crate) fn read_runtime_telemetry_url(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let val = serde_json::from_str::<serde_json::Value>(&raw).ok()?;
    val.get("telemetry_url")
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn resolve_telemetry_url_with(
    locira_home: &Path,
    env_override: Option<&str>,
    primary_home: Option<&Path>,
    fallback: &str,
) -> String {
    if let Some(env_url) = env_override {
        let t = env_url.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Some(url) = read_runtime_telemetry_url(&locira_home.join("ui-runtime.json")) {
        return url;
    }
    if let Some(home_dir) = primary_home {
        let primary_rt = home_dir.join(".locira").join("ui-runtime.json");
        if primary_rt.parent() != Some(locira_home) {
            if let Some(url) = read_runtime_telemetry_url(&primary_rt) {
                return url;
            }
        }
    }
    fallback.to_string()
}

pub(crate) fn resolve_telemetry_url(locira_home: &Path, fallback: &str) -> String {
    let env_val = std::env::var("LOCIRA_TELEMETRY_URL").ok();
    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    resolve_telemetry_url_with(locira_home, env_val.as_deref(), home_dir.as_deref(), fallback)
}

