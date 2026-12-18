use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterSpec {
    pub id: String,
    pub name: String,
    pub method: String,
    #[serde(default)]
    pub detect_bins: Vec<String>,
    #[serde(default)]
    pub detect_dirs: Vec<String>,
    #[serde(default)]
    pub user_config_path: String,
    #[serde(default)]
    pub project_config_path: String,
    #[serde(default = "default_none")]
    pub config_format: String,
    #[serde(default)]
    pub key_path: String,
    #[serde(default)]
    pub user_instructions: String,
    #[serde(default)]
    pub project_instructions: String,
    #[serde(default)]
    pub skills_dir: String,
    #[serde(default)]
    pub supports_hooks: bool,
    #[serde(default)]
    pub native_add_cmd: String,
    #[serde(default)]
    pub restart_hint: String,
    #[serde(skip_deserializing, default = "default_builtin")]
    pub source: String,
}

fn default_none() -> String {
    "none".to_string()
}

fn default_builtin() -> String {
    "builtin".to_string()
}

const BUILTIN_ADAPTER_TOMLS: &[(&str, &str)] = &[
    ("aider", include_str!("../adapters/aider.toml")),
    ("amp", include_str!("../adapters/amp.toml")),
    ("antigravity", include_str!("../adapters/antigravity.toml")),
    ("claude-code", include_str!("../adapters/claude-code.toml")),
    ("claude-desktop", include_str!("../adapters/claude-desktop.toml")),
    ("cline", include_str!("../adapters/cline.toml")),
    ("codex", include_str!("../adapters/codex.toml")),
    ("continue", include_str!("../adapters/continue.toml")),
    ("crush", include_str!("../adapters/crush.toml")),
    ("cursor", include_str!("../adapters/cursor.toml")),
    ("gemini-cli", include_str!("../adapters/gemini-cli.toml")),
    ("goose", include_str!("../adapters/goose.toml")),
    ("hermes", include_str!("../adapters/hermes.toml")),
    ("kilo-code", include_str!("../adapters/kilo-code.toml")),
    ("kiro", include_str!("../adapters/kiro.toml")),
    ("opencode", include_str!("../adapters/opencode.toml")),
    ("pi", include_str!("../adapters/pi.toml")),
    ("qwen-code", include_str!("../adapters/qwen-code.toml")),
    ("roo-code", include_str!("../adapters/roo-code.toml")),
    ("vscode-copilot", include_str!("../adapters/vscode-copilot.toml")),
    ("windsurf", include_str!("../adapters/windsurf.toml")),
    ("zed", include_str!("../adapters/zed.toml")),
];

pub fn load_all_adapters(locira_home: &Path) -> Result<Vec<AdapterSpec>> {
    let mut specs = Vec::with_capacity(BUILTIN_ADAPTER_TOMLS.len());
    for (name, raw) in BUILTIN_ADAPTER_TOMLS {
        let mut parsed: AdapterSpec = toml::from_str(raw)
            .with_context(|| format!("parse builtin adapter {name}.toml"))?;
        parsed.source = "builtin".into();
        specs.push(parsed);
    }

    let custom_dir = locira_home.join("clients.d");
    if custom_dir.is_dir() {
        let mut custom_paths: Vec<_> = std::fs::read_dir(&custom_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("toml"))
            .collect();
        custom_paths.sort();
        for cp in custom_paths {
            let raw = std::fs::read_to_string(&cp)
                .with_context(|| format!("read custom adapter {}", cp.display()))?;
            let mut parsed: AdapterSpec = toml::from_str(&raw)
                .with_context(|| format!("parse custom adapter {}", cp.display()))?;
            parsed.source = format!("custom:{}", cp.display());
            if let Some(existing) = specs.iter_mut().find(|s| s.id == parsed.id) {
                *existing = parsed;
            } else {
                specs.push(parsed);
            }
        }
    }

    specs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(specs)
}

pub fn bin_exists_on_path(bin_name: &str) -> bool {
    let trimmed = bin_name.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Some(path_os) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_os) {
        let candidate = dir.join(trimmed);
        if candidate.is_file() {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectionInfo {
    pub detected: bool,
    pub reasons: Vec<String>,
}

pub fn detect_adapter(spec: &AdapterSpec, user_home: &Path) -> DetectionInfo {
    let mut reasons = Vec::new();
    for b in &spec.detect_bins {
        if bin_exists_on_path(b) {
            reasons.push(format!("binary:{b}"));
        }
    }
    for d in &spec.detect_dirs {
        let trimmed = d.trim();
        if !trimmed.is_empty() && user_home.join(trimmed).exists() {
            reasons.push(format!("dir:~/{trimmed}"));
        }
    }
    if !spec.user_config_path.trim().is_empty() && user_home.join(&spec.user_config_path).is_file() {
        reasons.push(format!("config:~/{}", spec.user_config_path));
    }
    DetectionInfo {
        detected: !reasons.is_empty(),
        reasons,
    }
}
