//! Multi-brain registry, isolated LOCIRA_HOME creation, and Hermes profile wiring.
use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static REGISTRY_MEM_LOCK: Mutex<()> = Mutex::new(());
thread_local! {
    static REGISTRY_LOCK_DEPTH: Cell<usize> = const { Cell::new(0) };
}

struct RegistryLockDepthGuard;
impl Drop for RegistryLockDepthGuard {
    fn drop(&mut self) {
        REGISTRY_LOCK_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// Reentrant process+OS-advisory lock protecting read-modify-write operations on `brains.json`.
pub fn with_registry_lock<F, R>(primary_home: &Path, f: F) -> Result<R>
where
    F: FnOnce() -> Result<R>,
{
    let already_held = REGISTRY_LOCK_DEPTH.with(|d| {
        let cur = d.get();
        if cur > 0 {
            d.set(cur + 1);
            true
        } else {
            false
        }
    });
    if already_held {
        let _depth = RegistryLockDepthGuard;
        return f();
    }

    let _mem = REGISTRY_MEM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(primary_home)
        .with_context(|| format!("create primary locira home {}", primary_home.display()))?;
    let lock_path = primary_home.join(".brains.lock");
    let lock_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("open brain registry lock {}", lock_path.display()))?;
    lock_file
        .lock()
        .with_context(|| format!("lock brain registry {}", lock_path.display()))?;
    REGISTRY_LOCK_DEPTH.with(|d| d.set(1));
    let _depth = RegistryLockDepthGuard;
    f()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainEntry {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub agents: Vec<String>,
    #[serde(default)]
    pub isolated: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub block_system_noise: bool,
    #[serde(default)]
    pub domain_keywords: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainRegistryFile {
    #[serde(default)]
    pub brains: Vec<BrainEntry>,
    #[serde(default)]
    pub active_brains: Vec<String>,
    #[serde(default)]
    pub ignored_brains: Vec<String>,
}

impl BrainRegistryFile {
    pub fn normalized_active_brains(&self) -> Vec<String> {
        let valid_ids: BTreeSet<&str> = self.brains.iter().map(|b| b.id.as_str()).collect();
        let mut out: Vec<String> = Vec::new();
        for id in &self.active_brains {
            if valid_ids.contains(id.as_str()) && !out.contains(id) {
                out.push(id.clone());
            }
        }
        if out.is_empty() {
            if valid_ids.contains("core") {
                out.push("core".to_string());
            } else if let Some(first) = self.brains.first() {
                out.push(first.id.clone());
            }
        }
        out
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.normalized_active_brains().iter().any(|x| x == id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesProfileInfo {
    pub name: String,
    pub config_path: String,
    pub memory_provider: String,
    pub locira_home: String,
    pub sync_turns: bool,
    pub assigned_brain_id: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub bot_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateBrainRequest {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub isolated: Option<bool>,
    #[serde(default)]
    pub hermes_profiles: Vec<String>,
    #[serde(default)]
    pub sync_turns: Option<bool>,
    #[serde(default)]
    pub active: Option<bool>,
    #[serde(default)]
    pub block_system_noise: Option<bool>,
    #[serde(default)]
    pub domain_keywords: Option<Vec<String>>,
}

/// Validate and normalize a brain identifier slug (`[a-z0-9][a-z0-9_-]{0,39}`).
pub fn slugify_brain_id(raw: &str) -> Result<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        bail!("Brain id cannot be empty");
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") {
        bail!("Brain id contains invalid path characters");
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_sep = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_sep = false;
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.is_empty() && !prev_sep {
            out.push(if ch == '_' { '_' } else { '-' });
            prev_sep = true;
        }
    }
    while out.ends_with('-') || out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() || out.len() > 40 {
        bail!("Brain id must be 1..40 alphanumeric/dash/underscore characters");
    }
    if !out
        .chars()
        .next()
        .map(|c| c.is_ascii_alphanumeric())
        .unwrap_or(false)
    {
        bail!("Brain id must start with an ASCII letter or digit");
    }
    Ok(out)
}

pub fn user_home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn registry_path(primary_home: &Path) -> PathBuf {
    primary_home.join("brains.json")
}

fn expand_tilde(raw: &str, user_home: &Path) -> PathBuf {
    let s = raw.trim();
    if s == "~" {
        return user_home.to_path_buf();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        return user_home.join(rest);
    }
    PathBuf::from(s)
}

pub fn normalize_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn title_case_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn save_registry(primary_home: &Path, reg: &BrainRegistryFile) -> Result<()> {
    std::fs::create_dir_all(primary_home)
        .with_context(|| format!("create primary locira home {}", primary_home.display()))?;
    let path = registry_path(primary_home);
    let tmp = primary_home.join("brains.json.tmp");
    let raw = serde_json::to_string_pretty(reg)?;
    std::fs::write(&tmp, raw)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Discover Hermes profiles (`default` + `~/.hermes/profiles/<name>`) and their Locira wiring.
pub fn discover_hermes_profiles(user_home: &Path) -> Vec<HermesProfileInfo> {
    let hermes_root = user_home.join(".hermes");
    let mut configs: Vec<(String, PathBuf)> = Vec::new();
    let default_cfg = hermes_root.join("config.yaml");
    if default_cfg.is_file() {
        configs.push(("default".to_string(), default_cfg));
    }
    let profiles_dir = hermes_root.join("profiles");
    if let Ok(entries) = std::fs::read_dir(&profiles_dir) {
        let mut sub: Vec<(String, PathBuf)> = Vec::new();
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let p = ent.path();
            let cfg = p.join("config.yaml");
            if p.is_dir() && cfg.is_file() {
                sub.push((name, cfg));
            }
        }
        sub.sort_by(|a, b| a.0.cmp(&b.0));
        configs.extend(sub);
    }

    configs
        .into_iter()
        .map(|(name, cfg_path)| {
            let (provider, locira_home, sync_turns) = parse_hermes_memory_yaml(&cfg_path);
            let profile_dir = cfg_path.parent().unwrap_or(&hermes_root);
            let (display_name, bot_mode) = parse_hermes_profile_meta(profile_dir);
            HermesProfileInfo {
                name,
                config_path: cfg_path.to_string_lossy().to_string(),
                memory_provider: provider,
                locira_home,
                sync_turns,
                assigned_brain_id: None,
                display_name,
                bot_mode,
            }
        })
        .collect()
}

pub fn discover_hermes_profiles_for_registry(
    primary_home: &Path,
    user_home: &Path,
    brains: &[BrainEntry],
) -> Vec<HermesProfileInfo> {
    let mut profiles = discover_hermes_profiles(user_home);
    let mut path_to_id: HashMap<PathBuf, String> = HashMap::new();
    for b in brains {
        path_to_id.insert(normalize_path(Path::new(&b.path)), b.id.clone());
    }
    let norm_primary = normalize_path(primary_home);
    for p in &mut profiles {
        if p.memory_provider == "locira" {
            let target = if p.locira_home.trim().is_empty() {
                norm_primary.clone()
            } else {
                normalize_path(&expand_tilde(&p.locira_home, user_home))
            };
            p.assigned_brain_id = path_to_id.get(&target).cloned();
        }
    }
    profiles
}

fn unquote_yaml_scalar(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some((before, _)) = s.split_once(" #") {
        s = before.trim();
    }
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s = &s[1..s.len() - 1];
    }
    s.to_string()
}

fn parse_hermes_memory_yaml(cfg_path: &Path) -> (String, String, bool) {
    let Ok(content) = std::fs::read_to_string(cfg_path) else {
        return (String::new(), String::new(), true);
    };
    let mut in_memory = false;
    let mut provider = String::new();
    let mut locira_home = String::new();
    let mut sync_turns = true;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let is_top_level = !line.starts_with(' ') && !line.starts_with('\t');
        if is_top_level {
            in_memory = trimmed == "memory:" || trimmed.starts_with("memory:");
            continue;
        }
        if !in_memory {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = unquote_yaml_scalar(v);
            match key {
                "provider" => provider = val,
                "locira_home" => locira_home = val,
                "locira_sync_turns" => {
                    sync_turns = !matches!(
                        val.to_ascii_lowercase().as_str(),
                        "false" | "0" | "no" | "off"
                    );
                }
                _ => {}
            }
        }
    }
    (provider, locira_home, sync_turns)
}

fn parse_hermes_profile_meta(profile_dir: &Path) -> (Option<String>, bool) {
    let Ok(content) = std::fs::read_to_string(profile_dir.join("profile.yaml")) else {
        return (None, false);
    };
    let mut display_name: Option<String> = None;
    let mut bot_mode = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') && !line.starts_with('\t') {
            if let Some(rest) = trimmed.strip_prefix("display_name:") {
                let val = unquote_yaml_scalar(rest);
                if !val.is_empty() {
                    display_name = Some(val);
                }
            }
        }
        if trimmed.contains("hermes-bots:") {
            bot_mode = true;
        }
    }
    (display_name, bot_mode)
}

fn format_yaml_scalar(val: &str) -> String {
    if val.is_empty()
        || val.contains(':')
        || val.contains('#')
        || val.contains(' ')
        || val.starts_with('\'')
        || val.starts_with('"')
    {
        format!("\"{}\"", val.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        val.to_string()
    }
}

fn set_hermes_memory_yaml(content: &str, brain_path: &str, sync_turns: bool) -> String {
    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    let mut mem_idx: Option<usize> = None;
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if !line.starts_with(' ') && !line.starts_with('\t') && (t == "memory:" || t == "memory: {}") {
            mem_idx = Some(idx);
            break;
        }
    }

    let desired_sync = if sync_turns { "true" } else { "false" };
    let desired_home = format_yaml_scalar(brain_path);

    match mem_idx {
        None => {
            if !lines.is_empty() && !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                lines.push(String::new());
            }
            lines.push("memory:".to_string());
            lines.push("  memory_enabled: true".to_string());
            lines.push("  user_profile_enabled: true".to_string());
            lines.push("  provider: locira".to_string());
            lines.push(format!("  locira_home: {desired_home}"));
            lines.push(format!("  locira_sync_turns: {desired_sync}"));
        }
        Some(start) => {
            lines[start] = "memory:".to_string();
            let mut end = start + 1;
            while end < lines.len() {
                let l = &lines[end];
                let t = l.trim();
                if !t.is_empty() && !t.starts_with('#') && !l.starts_with(' ') && !l.starts_with('\t') {
                    break;
                }
                end += 1;
            }
            let mut saw_provider = false;
            let mut saw_home = false;
            let mut saw_sync = false;
            let mut saw_mem_en = false;
            let mut saw_user_en = false;
            for line in &mut lines[start + 1..end] {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                if let Some((k, _)) = t.split_once(':') {
                    match k.trim() {
                        "provider" => {
                            *line = format!("{indent}provider: locira");
                            saw_provider = true;
                        }
                        "locira_home" => {
                            *line = format!("{indent}locira_home: {desired_home}");
                            saw_home = true;
                        }
                        "locira_sync_turns" => {
                            *line = format!("{indent}locira_sync_turns: {desired_sync}");
                            saw_sync = true;
                        }
                        "memory_enabled" => {
                            *line = format!("{indent}memory_enabled: true");
                            saw_mem_en = true;
                        }
                        "user_profile_enabled" => {
                            *line = format!("{indent}user_profile_enabled: true");
                            saw_user_en = true;
                        }
                        _ => {}
                    }
                }
            }
            let mut extra = Vec::new();
            if !saw_mem_en {
                extra.push("  memory_enabled: true".to_string());
            }
            if !saw_user_en {
                extra.push("  user_profile_enabled: true".to_string());
            }
            if !saw_provider {
                extra.push("  provider: locira".to_string());
            }
            if !saw_home {
                extra.push(format!("  locira_home: {desired_home}"));
            }
            if !saw_sync {
                extra.push(format!("  locira_sync_turns: {desired_sync}"));
            }
            if !extra.is_empty() {
                let mut insert_at = end;
                while insert_at > start + 1 && lines[insert_at - 1].trim().is_empty() {
                    insert_at -= 1;
                }
                lines.splice(insert_at..insert_at, extra);
            }
        }
    }

    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Wire a Hermes profile's `config.yaml` to a specific Locira brain directory.
pub fn wire_hermes_profile(
    user_home: &Path,
    profile_name: &str,
    brain_path: &Path,
    sync_turns: bool,
) -> Result<()> {
    let prof = profile_name.trim();
    if prof.is_empty() || prof.contains('/') || prof.contains('\\') || prof.contains("..") {
        bail!("Invalid Hermes profile name: {profile_name}");
    }
    let cfg_path = if prof == "default" {
        user_home.join(".hermes").join("config.yaml")
    } else {
        user_home
            .join(".hermes")
            .join("profiles")
            .join(prof)
            .join("config.yaml")
    };
    if !cfg_path.is_file() {
        bail!("Hermes profile config not found: {}", cfg_path.display());
    }

    let original = std::fs::read_to_string(&cfg_path)
        .with_context(|| format!("read {}", cfg_path.display()))?;

    let ts = Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let real_trash = user_home.join("_trash");
    if real_trash.is_dir() {
        let bak_dir = real_trash.join(format!("locira-brain-wire-{ts}"));
        let _ = std::fs::create_dir_all(&bak_dir);
        let _ = std::fs::copy(&cfg_path, bak_dir.join(format!("{prof}-config.yaml")));
    } else if let Some(parent) = cfg_path.parent() {
        let _ = std::fs::copy(&cfg_path, parent.join(format!("config.yaml.bak.{ts}")));
    }

    let updated = set_hermes_memory_yaml(&original, &brain_path.to_string_lossy(), sync_turns);
    let tmp = cfg_path.with_extension("yaml.tmp");
    std::fs::write(&tmp, updated)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &cfg_path)?;
    Ok(())
}

pub fn load_or_init_registry(primary_home: &Path) -> Result<BrainRegistryFile> {
    load_or_init_registry_in(primary_home, &user_home_dir())
}

pub fn load_or_init_registry_in(primary_home: &Path, user_home: &Path) -> Result<BrainRegistryFile> {
    with_registry_lock(primary_home, || {
        load_or_init_registry_in_inner(primary_home, user_home)
    })
}

fn load_or_init_registry_in_inner(primary_home: &Path, user_home: &Path) -> Result<BrainRegistryFile> {
    let reg_file = registry_path(primary_home);
    let existed = reg_file.is_file();
    let mut reg: BrainRegistryFile = if existed {
        let raw = std::fs::read_to_string(&reg_file)?;
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        BrainRegistryFile::default()
    };

    let mut dirty = !existed;
    let now = Utc::now().timestamp();
    let norm_primary = normalize_path(primary_home);

    // Ensure "core" exists at index 0
    if let Some(pos) = reg.brains.iter().position(|b| b.id == "core") {
        if pos != 0 {
            let core = reg.brains.remove(pos);
            reg.brains.insert(0, core);
            dirty = true;
        }
    } else {
        reg.brains.insert(
            0,
            BrainEntry {
                id: "core".to_string(),
                name: "Shared Core".to_string(),
                path: primary_home.to_string_lossy().to_string(),
                description: "Default shared permanent brain + registered project brains".to_string(),
                agents: Vec::new(),
                isolated: false,
                created_at: now,
                block_system_noise: false,
                domain_keywords: Vec::new(),
            },
        );
        dirty = true;
    }

    // Auto-discover sibling `.locira-<slug>` directories containing `permanent/`
    if let Some(parent_dir) = primary_home.parent() {
        let prefix = primary_home
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}-"))
            .unwrap_or_else(|| ".locira-".to_string());
        if let Ok(entries) = std::fs::read_dir(parent_dir) {
            let mut discovered: Vec<(String, PathBuf)> = Vec::new();
            for ent in entries.flatten() {
                let fname = ent.file_name().to_string_lossy().to_string();
                if let Some(raw_slug) = fname.strip_prefix(&prefix) {
                    let p = ent.path();
                    if p.is_dir() && p.join("permanent").is_dir() {
                        if let Ok(slug) = slugify_brain_id(raw_slug) {
                            if slug != "core" {
                                discovered.push((slug, p));
                            }
                        }
                    }
                }
            }
            discovered.sort_by(|a, b| a.0.cmp(&b.0));
            for (slug, p) in discovered {
                let norm_p = normalize_path(&p);
                let norm_p_str = norm_p.to_string_lossy().to_string();
                let ignored = reg.ignored_brains.iter().any(|ig| {
                    ig == &slug || normalize_path(Path::new(ig)) == norm_p || ig == &norm_p_str
                });
                if ignored {
                    continue;
                }
                let already = reg.brains.iter().any(|b| {
                    b.id == slug || normalize_path(Path::new(&b.path)) == norm_p
                });
                if !already {
                    reg.brains.push(BrainEntry {
                        id: slug.clone(),
                        name: format!("{} (Private)", title_case_slug(&slug)),
                        path: p.to_string_lossy().to_string(),
                        description: format!("Isolated private brain for {slug}"),
                        agents: Vec::new(),
                        isolated: true,
                        created_at: now,
                        block_system_noise: true,
                        domain_keywords: Vec::new(),
                    });
                    dirty = true;
                }
            }
        }
    }

    let normalized_active = reg.normalized_active_brains();
    if reg.active_brains != normalized_active {
        reg.active_brains = normalized_active;
        dirty = true;
    }

    // Refresh `hermes:<profile>` agent tags from actual Hermes configs
    let profiles = discover_hermes_profiles(user_home);
    let mut by_path: HashMap<PathBuf, Vec<String>> = HashMap::new();
    for p in &profiles {
        if p.memory_provider == "locira" {
            let target = if p.locira_home.trim().is_empty() {
                norm_primary.clone()
            } else {
                normalize_path(&expand_tilde(&p.locira_home, user_home))
            };
            by_path
                .entry(target)
                .or_default()
                .push(format!("hermes:{}", p.name));
        }
    }
    for b in &mut reg.brains {
        let bp = normalize_path(Path::new(&b.path));
        let non_hermes: Vec<String> = b
            .agents
            .iter()
            .filter(|a| !a.starts_with("hermes:"))
            .cloned()
            .collect();
        let mut combined: BTreeSet<String> = non_hermes.into_iter().collect();
        if let Some(hs) = by_path.get(&bp) {
            for h in hs {
                combined.insert(h.clone());
            }
        }
        let next_agents: Vec<String> = combined.into_iter().collect();
        if b.agents != next_agents {
            b.agents = next_agents;
            dirty = true;
        }
    }

    if dirty {
        save_registry(primary_home, &reg)?;
    }
    Ok(reg)
}

fn ensure_models_symlink(primary_home: &Path, brain_path: &Path) {
    let src_models = primary_home.join("models");
    let dst_models = brain_path.join("models");
    if src_models.exists() && !dst_models.exists() {
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(&src_models, &dst_models);
        }
    }
}

pub fn create_brain(primary_home: &Path, req: CreateBrainRequest) -> Result<BrainEntry> {
    create_brain_in(primary_home, &user_home_dir(), req)
}

pub fn create_brain_in(
    primary_home: &Path,
    user_home: &Path,
    req: CreateBrainRequest,
) -> Result<BrainEntry> {
    with_registry_lock(primary_home, || {
        create_brain_in_inner(primary_home, user_home, req)
    })
}

fn create_brain_in_inner(
    primary_home: &Path,
    user_home: &Path,
    req: CreateBrainRequest,
) -> Result<BrainEntry> {
    let id = slugify_brain_id(&req.id)?;
    if id == "core" {
        bail!("'core' is reserved for the primary shared brain");
    }
    let mut reg = load_or_init_registry_in(primary_home, user_home)?;
    if reg.brains.iter().any(|b| b.id == id) {
        bail!("Brain '{id}' already exists");
    }

    let isolated = req.isolated.unwrap_or(true);
    let brain_path = match req.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => expand_tilde(custom, user_home),
        None => {
            let parent = primary_home.parent().unwrap_or_else(|| Path::new("."));
            let base_name = primary_home
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(".locira");
            parent.join(format!("{base_name}-{id}"))
        }
    };

    std::fs::create_dir_all(&brain_path)
        .with_context(|| format!("create brain dir {}", brain_path.display()))?;
    #[cfg(unix)]
    if isolated {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&brain_path, std::fs::Permissions::from_mode(0o700));
    }
    ensure_models_symlink(primary_home, &brain_path);

    let sync_turns = req.sync_turns.unwrap_or(true);
    for prof in &req.hermes_profiles {
        wire_hermes_profile(user_home, prof, &brain_path, sync_turns)?;
    }

    let display_name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            if isolated {
                format!("{} (Private)", title_case_slug(&id))
            } else {
                title_case_slug(&id)
            }
        });
    let brain_cfg_path = brain_path.join("config.toml");
    if !brain_cfg_path.exists()
        && (crate::config::LociraConfig::has_user_default(primary_home)
            || primary_home.join("config.toml").is_file())
    {
        if let Ok(mut seeded) = crate::config::LociraConfig::load_effective_default(primary_home) {
            seeded.project.uid.clear();
            seeded.project.name = display_name.clone();
            let _ = seeded.save_atomic(&brain_cfg_path);
        }
    }
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();

    let entry = BrainEntry {
        id: id.clone(),
        name: display_name,
        path: brain_path.to_string_lossy().to_string(),
        description,
        agents: req
            .hermes_profiles
            .iter()
            .map(|p| format!("hermes:{}", p.trim()))
            .collect(),
        isolated,
        created_at: Utc::now().timestamp(),
        block_system_noise: req.block_system_noise.unwrap_or(isolated),
        domain_keywords: req.domain_keywords.unwrap_or_default(),
    };
    let norm_bp = normalize_path(&brain_path);
    let norm_bp_str = norm_bp.to_string_lossy().to_string();
    reg.ignored_brains.retain(|ig| {
        ig != &id && normalize_path(Path::new(ig)) != norm_bp && ig != &norm_bp_str
    });
    if req.active == Some(true) && !reg.active_brains.contains(&id) {
        reg.active_brains.push(id.clone());
    }
    reg.brains.push(entry);
    save_registry(primary_home, &reg)?;

    let refreshed = load_or_init_registry_in(primary_home, user_home)?;
    refreshed
        .brains
        .into_iter()
        .find(|b| b.id == id)
        .ok_or_else(|| anyhow::anyhow!("Created brain '{id}' missing after reload"))
}

pub fn assign_hermes_profiles(
    primary_home: &Path,
    brain_id: &str,
    profiles: &[String],
    sync_turns: Option<bool>,
) -> Result<BrainEntry> {
    assign_hermes_profiles_in(primary_home, &user_home_dir(), brain_id, profiles, sync_turns)
}

pub fn assign_hermes_profiles_in(
    primary_home: &Path,
    user_home: &Path,
    brain_id: &str,
    profiles: &[String],
    sync_turns: Option<bool>,
) -> Result<BrainEntry> {
    with_registry_lock(primary_home, || {
        let reg = load_or_init_registry_in(primary_home, user_home)?;
    let entry = reg
        .brains
        .iter()
        .find(|b| b.id == brain_id)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Unknown brain '{brain_id}'"))?;
    let brain_path = PathBuf::from(&entry.path);
    for prof in profiles {
        let p = prof.trim();
        if p.is_empty() {
            continue;
        }
        let st = sync_turns.unwrap_or_else(|| entry.isolated || p == "default");
        wire_hermes_profile(user_home, p, &brain_path, st)?;
    }
    let refreshed = load_or_init_registry_in(primary_home, user_home)?;
    refreshed
        .brains
        .into_iter()
        .find(|b| b.id == brain_id)
        .ok_or_else(|| anyhow::anyhow!("Brain '{brain_id}' missing after assignment"))
    })
}

pub fn rename_brain(
    primary_home: &Path,
    brain_id: &str,
    new_name: &str,
    new_description: Option<&str>,
) -> Result<BrainEntry> {
    rename_brain_in(primary_home, &user_home_dir(), brain_id, new_name, new_description)
}

pub fn rename_brain_in(
    primary_home: &Path,
    user_home: &Path,
    brain_id: &str,
    new_name: &str,
    new_description: Option<&str>,
) -> Result<BrainEntry> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 {
        bail!("Brain name must be between 1 and 80 characters");
    }
    with_registry_lock(primary_home, || {
        let mut reg = load_or_init_registry_in(primary_home, user_home)?;
        let entry = reg
            .brains
            .iter_mut()
            .find(|b| b.id == brain_id)
            .ok_or_else(|| anyhow::anyhow!("Unknown brain '{brain_id}'"))?;
        entry.name = trimmed.to_string();
        if let Some(desc) = new_description {
            entry.description = desc.trim().to_string();
        }
        let updated = entry.clone();
        save_registry(primary_home, &reg)?;
        Ok(updated)
    })
}

pub fn set_brain_active(
    primary_home: &Path,
    brain_id: &str,
    active: bool,
) -> Result<Vec<String>> {
    set_brain_active_in(primary_home, &user_home_dir(), brain_id, active)
}

pub fn set_brain_active_in(
    primary_home: &Path,
    user_home: &Path,
    brain_id: &str,
    active: bool,
) -> Result<Vec<String>> {
    with_registry_lock(primary_home, || {
        let mut reg = load_or_init_registry_in(primary_home, user_home)?;
        if !reg.brains.iter().any(|b| b.id == brain_id) {
            bail!("Unknown brain '{brain_id}'");
        }
        let mut active_list = reg.normalized_active_brains();
        if active {
            if !active_list.iter().any(|x| x == brain_id) {
                active_list.push(brain_id.to_string());
            }
        } else {
            if active_list.len() <= 1 && active_list.iter().any(|x| x == brain_id) {
                bail!("At least one brain must remain active");
            }
            active_list.retain(|x| x != brain_id);
        }
        reg.active_brains = active_list.clone();
        save_registry(primary_home, &reg)?;
        Ok(active_list)
    })
}

pub fn set_active_brains(primary_home: &Path, ids: &[String]) -> Result<Vec<String>> {
    set_active_brains_in(primary_home, &user_home_dir(), ids)
}

pub fn set_active_brains_in(
    primary_home: &Path,
    user_home: &Path,
    ids: &[String],
) -> Result<Vec<String>> {
    with_registry_lock(primary_home, || {
        let mut reg = load_or_init_registry_in(primary_home, user_home)?;
        let valid: BTreeSet<&str> = reg.brains.iter().map(|b| b.id.as_str()).collect();
        let mut next = Vec::new();
        for raw in ids {
            let id = raw.trim();
            if id.is_empty() {
                continue;
            }
            if !valid.contains(id) {
                bail!("Unknown brain '{id}'");
            }
            if !next.iter().any(|x| x == id) {
                next.push(id.to_string());
            }
        }
        if next.is_empty() {
            bail!("At least one brain must remain active");
        }
        reg.active_brains = next.clone();
        save_registry(primary_home, &reg)?;
        Ok(next)
    })
}

pub fn update_brain_guard(
    primary_home: &Path,
    brain_id: &str,
    block_system_noise: bool,
    domain_keywords: Option<Vec<String>>,
) -> Result<BrainEntry> {
    update_brain_guard_in(
        primary_home,
        &user_home_dir(),
        brain_id,
        block_system_noise,
        domain_keywords,
    )
}

pub fn update_brain_guard_in(
    primary_home: &Path,
    user_home: &Path,
    brain_id: &str,
    block_system_noise: bool,
    domain_keywords: Option<Vec<String>>,
) -> Result<BrainEntry> {
    with_registry_lock(primary_home, || {
        let mut reg = load_or_init_registry_in(primary_home, user_home)?;
        let entry = reg
            .brains
            .iter_mut()
            .find(|b| b.id == brain_id)
            .ok_or_else(|| anyhow::anyhow!("Unknown brain '{brain_id}'"))?;
        entry.block_system_noise = block_system_noise;
        if let Some(kws) = domain_keywords {
            entry.domain_keywords = kws
                .into_iter()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
                .collect();
        }
        let updated = entry.clone();
        save_registry(primary_home, &reg)?;
        Ok(updated)
    })
}

pub fn delete_brain(
    primary_home: &Path,
    brain_id: &str,
    delete_files: bool,
) -> Result<(BrainEntry, bool)> {
    delete_brain_in(primary_home, &user_home_dir(), brain_id, delete_files)
}

pub fn delete_brain_in(
    primary_home: &Path,
    user_home: &Path,
    brain_id: &str,
    delete_files: bool,
) -> Result<(BrainEntry, bool)> {
    if brain_id == "core" {
        bail!("Cannot delete or unregister the primary 'core' brain");
    }
    with_registry_lock(primary_home, || {
        delete_brain_in_inner(primary_home, user_home, brain_id, delete_files)
    })
}

fn delete_brain_in_inner(
    primary_home: &Path,
    user_home: &Path,
    brain_id: &str,
    delete_files: bool,
) -> Result<(BrainEntry, bool)> {
    if brain_id == "core" {
        bail!("Cannot delete or unregister the primary 'core' brain");
    }
    let mut reg = load_or_init_registry_in(primary_home, user_home)?;
    let pos = reg
        .brains
        .iter()
        .position(|b| b.id == brain_id)
        .ok_or_else(|| anyhow::anyhow!("Unknown brain '{brain_id}'"))?;
    let removed = reg.brains.remove(pos);
    reg.active_brains.retain(|x| x != brain_id);
    if reg.active_brains.is_empty() && reg.brains.iter().any(|b| b.id == "core") {
        reg.active_brains.push("core".to_string());
    }

    let target_path = PathBuf::from(&removed.path);
    let norm_target = normalize_path(&target_path);
    let norm_primary = normalize_path(primary_home);
    let norm_user = normalize_path(user_home);

    let mut deleted_files = false;
    if delete_files {
        if norm_target == Path::new("/") || norm_target == norm_user || norm_target == norm_primary {
            bail!("Refusing to delete protected directory {}", norm_target.display());
        }
        let is_sibling_locira = target_path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.starts_with(".locira-"))
            .unwrap_or(false);
        let has_brain_db = target_path.join("permanent").join("brain.db").is_file()
            || target_path.join("permanent").is_dir();
        if !is_sibling_locira && !has_brain_db {
            bail!(
                "Refusing to delete directory without brain store signature: {}",
                target_path.display()
            );
        }
        if target_path.exists() {
            std::fs::remove_dir_all(&target_path)
                .with_context(|| format!("remove brain directory {}", target_path.display()))?;
            deleted_files = true;
        }
        let norm_str = norm_target.to_string_lossy().to_string();
        reg.ignored_brains
            .retain(|ig| ig != &removed.id && ig != &norm_str);
    } else {
        if !reg.ignored_brains.iter().any(|x| x == &removed.id) {
            reg.ignored_brains.push(removed.id.clone());
        }
        let norm_str = norm_target.to_string_lossy().to_string();
        if !reg.ignored_brains.iter().any(|x| x == &norm_str) {
            reg.ignored_brains.push(norm_str);
        }
    }

    save_registry(primary_home, &reg)?;
    Ok((removed, deleted_files))
}

pub fn unregister_brain(primary_home: &Path, brain_id: &str) -> Result<BrainEntry> {
    unregister_brain_in(primary_home, &user_home_dir(), brain_id)
}

pub fn unregister_brain_in(
    primary_home: &Path,
    user_home: &Path,
    brain_id: &str,
) -> Result<BrainEntry> {
    let (removed, _) = delete_brain_in(primary_home, user_home, brain_id, false)?;
    Ok(removed)
}

/// Resolve `(brain_id, display_name)` for a given `locira_home` directory against `primary_home`'s registry.
pub fn resolve_brain_identity(primary_home: &Path, locira_home: &Path) -> (String, String) {
    let norm_target = normalize_path(locira_home);
    if let Ok(reg) = load_or_init_registry(primary_home) {
        if let Some(entry) = reg
            .brains
            .iter()
            .find(|b| normalize_path(Path::new(&b.path)) == norm_target)
        {
            return (entry.id.clone(), entry.name.clone());
        }
    }
    let norm_primary = normalize_path(primary_home);
    if norm_target == norm_primary {
        return ("core".to_string(), "Core".to_string());
    }
    if locira_home.file_name().and_then(|s| s.to_str()) == Some("locira_home") {
        if let Some(parent) = locira_home.parent() {
            let grand_is_brains = parent
                .parent()
                .and_then(|g| g.file_name())
                .and_then(|s| s.to_str())
                == Some("brains");
            if grand_is_brains {
                if let Some(slug) = parent.file_name().and_then(|s| s.to_str()).filter(|s| !s.is_empty()) {
                    return (
                        format!("trainer:{slug}"),
                        format!("Trainer: {}", title_case_slug(slug)),
                    );
                }
            }
        }
    }
    if let Some(fname) = locira_home.file_name().and_then(|s| s.to_str()) {
        if let Some(slug) = fname.strip_prefix(".locira-").filter(|s| !s.is_empty()) {
            return (slug.to_string(), title_case_slug(slug));
        }
    }
    ("core".to_string(), "Core".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_rejects_bad_and_normalizes_good() {
        assert_eq!(slugify_brain_id("Legal Desk!").unwrap(), "legal-desk");
        assert_eq!(slugify_brain_id("qa_2").unwrap(), "qa_2");
        assert!(slugify_brain_id("").is_err());
        assert!(slugify_brain_id("../oops").is_err());
        assert!(slugify_brain_id("a/b").is_err());
    }

    #[test]
    fn auto_discovers_sibling_isolated_brains_and_wires_hermes() {
        let base = std::env::temp_dir().join(format!("locira_brains_{}", uuid::Uuid::now_v7()));
        let user_home = base.join("home");
        let primary = user_home.join(".locira");
        let health_dir = user_home.join(".locira-health");
        std::fs::create_dir_all(primary.join("models")).unwrap();
        std::fs::create_dir_all(health_dir.join("permanent")).unwrap();

        let hermes_default = user_home.join(".hermes");
        std::fs::create_dir_all(&hermes_default).unwrap();
        std::fs::write(hermes_default.join("config.yaml"), "model:\n  default: Qwen4\n").unwrap();
        std::fs::write(
            hermes_default.join("profile.yaml"),
            "display_name: The Boss\nui_meta:\n  hermes-bots:\n    pinned: true\n",
        )
        .unwrap();

        let hermes_health = user_home.join(".hermes").join("profiles").join("health");
        std::fs::create_dir_all(&hermes_health).unwrap();
        std::fs::write(
            hermes_health.join("config.yaml"),
            "model:\n  default: Qwen4\n# keep comment\nmemory:\n  provider: \"\"\n  memory_char_limit: 5000\n",
        )
        .unwrap();
        std::fs::write(
            hermes_health.join("profile.yaml"),
            "display_name: \"Health Coach\"\n",
        )
        .unwrap();

        let reg = load_or_init_registry_in(&primary, &user_home).unwrap();
        assert_eq!(reg.brains[0].id, "core");
        assert!(reg.brains.iter().any(|b| b.id == "health" && b.isolated));

        let created = create_brain_in(
            &primary,
            &user_home,
            CreateBrainRequest {
                id: "legal".to_string(),
                name: Some("Legal Vault".to_string()),
                description: Some("Contracts".to_string()),
                path: None,
                isolated: Some(true),
                hermes_profiles: vec!["health".to_string()],
                sync_turns: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(created.id, "legal");
        assert!(created.agents.contains(&"hermes:health".to_string()));
        assert!(user_home.join(".locira-legal").join("models").exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(user_home.join(".locira-legal"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);
        }

        let cfg_after = std::fs::read_to_string(hermes_health.join("config.yaml")).unwrap();
        assert!(cfg_after.contains("# keep comment"));
        assert!(cfg_after.contains("memory_char_limit: 5000"));
        assert!(cfg_after.contains("provider: locira"));
        assert!(cfg_after.contains("locira_sync_turns: false"));

        let profs = discover_hermes_profiles_for_registry(&primary, &user_home, &load_or_init_registry_in(&primary, &user_home).unwrap().brains);
        let d = profs.iter().find(|p| p.name == "default").unwrap();
        assert_eq!(d.display_name.as_deref(), Some("The Boss"));
        assert!(d.bot_mode);
        let h = profs.iter().find(|p| p.name == "health").unwrap();
        assert_eq!(h.assigned_brain_id.as_deref(), Some("legal"));
        assert_eq!(h.display_name.as_deref(), Some("Health Coach"));
        assert!(!h.bot_mode);
        assert!(!h.sync_turns);

        let removed = unregister_brain_in(&primary, &user_home, "legal").unwrap();
        assert_eq!(removed.id, "legal");
        assert!(user_home.join(".locira-legal").is_dir());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rename_brain_updates_display_name_in_registry() {
        let base = std::env::temp_dir().join(format!("locira_rename_brain_{}", uuid::Uuid::now_v7()));
        let user_home = base.join("home");
        let primary = user_home.join(".locira");
        std::fs::create_dir_all(&primary).unwrap();

        let _ = create_brain_in(
            &primary,
            &user_home,
            CreateBrainRequest {
                id: "physics".to_string(),
                name: Some("Physics".to_string()),
                description: Some("Old desc".to_string()),
                path: None,
                isolated: Some(true),
                hermes_profiles: Vec::new(),
                sync_turns: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert!(rename_brain_in(&primary, &user_home, "physics", "   ", None).is_err());

        let renamed = rename_brain_in(
            &primary,
            &user_home,
            "physics",
            "Quantum & Relativity",
            Some("Updated research vault"),
        )
        .unwrap();
        assert_eq!(renamed.name, "Quantum & Relativity");
        assert_eq!(renamed.description, "Updated research vault");

        let reloaded = load_or_init_registry_in(&primary, &user_home).unwrap();
        let entry = reloaded.brains.iter().find(|b| b.id == "physics").unwrap();
        assert_eq!(entry.name, "Quantum & Relativity");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn active_brains_guard_and_delete_behave_correctly() {
        let base = std::env::temp_dir().join(format!("locira_brain_ops_{}", uuid::Uuid::now_v7()));
        let user_home = base.join("home");
        let primary = user_home.join(".locira");
        std::fs::create_dir_all(&primary).unwrap();

        let reg0 = load_or_init_registry_in(&primary, &user_home).unwrap();
        assert_eq!(reg0.normalized_active_brains(), vec!["core".to_string()]);

        let _ = create_brain_in(
            &primary,
            &user_home,
            CreateBrainRequest {
                id: "cad".to_string(),
                name: Some("CAD Brain".to_string()),
                description: Some("CadQuery & OCCT".to_string()),
                isolated: Some(true),
                active: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        std::fs::create_dir_all(user_home.join(".locira-cad").join("permanent")).unwrap();

        let reg1 = load_or_init_registry_in(&primary, &user_home).unwrap();
        assert!(reg1.is_active("core"));
        assert!(reg1.is_active("cad"));

        // Can deactivate core while cad stays active, but cannot deactivate the last active brain
        let active_after = set_brain_active_in(&primary, &user_home, "core", false).unwrap();
        assert_eq!(active_after, vec!["cad".to_string()]);
        assert!(set_brain_active_in(&primary, &user_home, "cad", false).is_err());

        let active_set = set_active_brains_in(&primary, &user_home, &["core".into(), "cad".into()]).unwrap();
        assert_eq!(active_set, vec!["core".to_string(), "cad".to_string()]);

        // Guard update
        let guarded = update_brain_guard_in(
            &primary,
            &user_home,
            "cad",
            true,
            Some(vec!["cadquery".into(), "occt".into()]),
        )
        .unwrap();
        assert!(guarded.block_system_noise);
        assert_eq!(guarded.domain_keywords, vec!["cadquery", "occt"]);

        // Unregister (delete_files=false): files stay on disk, and reload does NOT re-discover
        let (unreg, del_files) = delete_brain_in(&primary, &user_home, "cad", false).unwrap();
        assert_eq!(unreg.id, "cad");
        assert!(!del_files);
        assert!(user_home.join(".locira-cad").is_dir());
        let reg_after_unreg = load_or_init_registry_in(&primary, &user_home).unwrap();
        assert!(!reg_after_unreg.brains.iter().any(|b| b.id == "cad"));

        // Re-create & delete permanently (delete_files=true)
        let _ = create_brain_in(
            &primary,
            &user_home,
            CreateBrainRequest {
                id: "temp-del".to_string(),
                name: Some("Temp Delete".to_string()),
                isolated: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(user_home.join(".locira-temp-del").is_dir());
        let (_, del_perm) = delete_brain_in(&primary, &user_home, "temp-del", true).unwrap();
        assert!(del_perm);
        assert!(!user_home.join(".locira-temp-del").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_brain_identity_identifies_trainer_homes() {
        let base = std::env::temp_dir().join(format!("locira_trainer_id_{}", uuid::Uuid::now_v7()));
        let primary = base.join("home").join(".locira");
        let trainer_home = base.join("trainer").join("brains").join("food").join("locira_home");
        std::fs::create_dir_all(&primary).unwrap();
        std::fs::create_dir_all(&trainer_home).unwrap();

        let (bid, bname) = resolve_brain_identity(&primary, &trainer_home);
        assert_eq!(bid, "trainer:food");
        assert_eq!(bname, "Trainer: Food");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn create_brain_seeds_config_from_user_default_template() {
        let base = std::env::temp_dir().join(format!("locira_brain_seed_{}", uuid::Uuid::now_v7()));
        let user_home = base.join("home");
        let primary = user_home.join(".locira");
        std::fs::create_dir_all(&primary).unwrap();

        let mut tmpl = crate::config::LociraConfig::default();
        tmpl.project.uid = "old-uid-should-clear".into();
        tmpl.project.name = "old-name".into();
        tmpl.recall.default_token_budget = 6100;
        tmpl.sleep.provider = "switchgear".into();
        tmpl.sleep.model = "Qwen4-35B-A3B-Unbound".into();
        tmpl.save_atomic(&crate::config::LociraConfig::user_default_path(&primary))
            .unwrap();

        let entry = create_brain_in(
            &primary,
            &user_home,
            CreateBrainRequest {
                id: "research".into(),
                name: Some("Research Brain".into()),
                isolated: Some(true),
                ..Default::default()
            },
        )
        .unwrap();

        let seeded =
            crate::config::LociraConfig::load_or_default(&std::path::PathBuf::from(&entry.path).join("config.toml"))
                .unwrap();
        assert_eq!(seeded.recall.default_token_budget, 6100);
        assert_eq!(seeded.sleep.provider, "switchgear");
        assert_eq!(seeded.sleep.model, "Qwen4-35B-A3B-Unbound");
        assert_eq!(seeded.project.name, "Research Brain");
        assert!(seeded.project.uid.is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }
}
