use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LociraConfig {
    pub project: ProjectSection,
    pub runtime: RuntimeSection,
    pub recall: RecallSection,
    pub interns: InternsSection,
    pub mastery: MasterySection,
    pub media: MediaSection,
    pub retention: RetentionSection,
    pub sleep: SleepSection,
    pub attention: AttentionSection,
    pub inference: InferenceSection,
    pub rsi: RsiSection,
    pub ambient: AmbientSection,
    pub curiosity: CuriositySection,
    pub faces: FacesSection,
    pub value: ValueSection,
    pub dream: DreamConfig,
    pub storage: StorageSection,
    pub mcp: McpSection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct McpSection {
    pub tool_listing: String,
}

impl Default for McpSection {
    fn default() -> Self {
        Self {
            tool_listing: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageSection {
    pub live_jsonl_mirror: bool,
}

impl Default for StorageSection {
    fn default() -> Self {
        Self {
            live_jsonl_mirror: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSection {
    pub name: String,
    pub uid: String,
    pub stall_days: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RuntimeSection {
    pub max_onnx_threads: usize,
    pub max_intern_threads: usize,
    pub ui_telemetry_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RecallSection {
    pub default_depth: String,
    pub default_token_budget: usize,
    pub rerank_top_n: usize,
    pub max_rerank_tokens: usize,
    pub alpha_conv: f32,
    pub beta_spread: f32,
    pub max_round2_projects: usize,
    pub round2_timeout_ms: u64,
    pub min_rerank_score: f64,
    pub max_playbooks_packed: usize,
    pub mmr_lambda: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InternsSection {
    pub weights: InternWeights,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InternWeights {
    pub permanent: f32,
    pub visual: f32,
    pub archivist: f32,
    pub associator: f32,
    pub connector: f32,
    pub historian: f32,
    pub auditor: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MasterySection {
    pub min_successes: i64,
    pub min_distinct_sessions: i64,
    pub min_trust: f64,
    pub max_failure_ratio: f64,
    pub quarantine_threshold: f64,
    pub idle_decay_days: f64,
    pub idle_decay_floor: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaSection {
    pub near_dup: f64,
    pub link_threshold: f64,
    pub same_event_s: i64,
    pub salience_threshold: f64,
    pub vad_enabled: bool,
    pub video_max_keyframes_per_min: usize,
    pub video_keyframe_phash_dedup: u32,
    #[serde(default = "default_max_file_mb")]
    pub max_file_mb: u64,
}

fn default_max_file_mb() -> u64 {
    200
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RetentionSection {
    pub inactive_years: i64,
    pub ephemeral_grace_hours: i64,
    pub raw_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeWindow {
    pub start_hour: u8,
    pub end_hour: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SleepSection {
    pub window: TimeWindow,
    pub provider: String,
    pub model: String,
    pub api_base: String,
    pub api_key: String,
    pub max_items_per_run: usize,
    pub temperature: f32,
    pub timeout_secs: u64,
}

impl SleepSection {
    pub const ALLOWED_PROVIDERS: [&'static str; 8] = [
        "cpu_default",
        "switchgear",
        "ollama",
        "openai_compatible",
        "openai",
        "anthropic",
        "gemini",
        "openrouter",
    ];

    pub fn is_valid_provider(p: &str) -> bool {
        Self::ALLOWED_PROVIDERS.contains(&p) || p == "switchyard"
    }

    pub fn is_llm_enabled(&self) -> bool {
        self.provider != "cpu_default" && !self.model.trim().is_empty()
    }

    pub fn default_api_base_for(provider: &str) -> &'static str {
        match provider {
            "switchgear" | "switchyard" => "http://127.0.0.1:8899/v1",
            "ollama" | "openai_compatible" => "http://127.0.0.1:11434/v1",
            "openai" => "https://api.openai.com/v1",
            "anthropic" => "https://api.anthropic.com",
            "gemini" => "https://generativelanguage.googleapis.com",
            "openrouter" => "https://openrouter.ai/api/v1",
            _ => "",
        }
    }

    pub fn effective_api_base(&self) -> String {
        let trimmed = self.api_base.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else {
            Self::default_api_base_for(&self.provider).to_string()
        }
    }

    pub fn default_env_vars_for(provider: &str) -> &'static [&'static str] {
        match provider {
            "openai" => &["OPENAI_API_KEY"],
            "anthropic" => &["ANTHROPIC_API_KEY"],
            "gemini" => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            "openrouter" => &["OPENROUTER_API_KEY"],
            _ => &[],
        }
    }

    pub fn resolve_api_key(&self) -> Option<String> {
        let raw = self.api_key.trim();
        if let Some(var_name) = raw.strip_prefix("env:") {
            let var = var_name.trim();
            if var.is_empty() {
                return None;
            }
            return std::env::var(var).ok().filter(|v| !v.trim().is_empty());
        }
        if !raw.is_empty() {
            return Some(raw.to_string());
        }
        for var in Self::default_env_vars_for(&self.provider) {
            if let Ok(val) = std::env::var(var) {
                if !val.trim().is_empty() {
                    return Some(val);
                }
            }
        }
        None
    }

    /// Masked hint for UI/diagnostics. Never returns the raw secret.
    pub fn api_key_hint(&self) -> String {
        let raw = self.api_key.trim();
        if raw.starts_with("env:") {
            return raw.to_string();
        }
        if !raw.is_empty() {
            let chars: Vec<char> = raw.chars().collect();
            if chars.len() > 8 {
                let prefix: String = chars[..4].iter().collect();
                let suffix: String = chars[chars.len() - 4..].iter().collect();
                return format!("{prefix}…{suffix}");
            }
            return "••••".to_string();
        }
        for var in Self::default_env_vars_for(&self.provider) {
            if let Ok(val) = std::env::var(var) {
                if !val.trim().is_empty() {
                    return format!("env:{var} (detected)");
                }
            }
        }
        String::new()
    }
}

fn default_hermes_session_mode() -> String {
    "per_poke".into()
}

fn default_max_concurrent() -> usize {
    4
}

fn default_idle_max_concurrent() -> usize {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AttentionSection {
    pub quiet_hours: TimeWindow,
    pub cadence_hours: f64,
    pub threshold: f64,
    pub enabled: bool,
    pub default_autonomy: String,
    pub executor: String,
    pub hermes_profile: String,
    pub hermes_desktop: bool,
    #[serde(default)]
    pub hermes_yolo: bool,
    #[serde(default = "default_hermes_session_mode")]
    pub hermes_session_mode: String,
    pub executor_bin: String,
    pub executor_model: String,
    pub executor_args: String,
    pub executor_cmd: String,
    pub notify_cmd: String,
    pub webhook_url: String,
    pub tick_secs: u64,
    pub max_attempts: u32,
    pub max_per_tick: usize,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent: usize,
    #[serde(default = "default_idle_max_concurrent")]
    pub idle_max_concurrent: usize,
    pub ignore_quiet_hours: bool,
    pub dispatch_timeout_secs: u64,
    pub desktop_notify: bool,
}

impl AttentionSection {
    pub const ALLOWED_AUTONOMY: [&'static str; 3] = ["notify", "propose", "auto_act"];
    pub const ALLOWED_EXECUTORS: [&'static str; 11] = [
        "none",
        "claude-code",
        "codex",
        "gemini-cli",
        "opencode",
        "pi",
        "hermes",
        "antigravity",
        "openclaw",
        "webhook",
        "custom",
    ];

    pub fn is_valid_autonomy(v: &str) -> bool {
        Self::ALLOWED_AUTONOMY.contains(&v)
    }

    pub fn is_valid_executor(v: &str) -> bool {
        Self::ALLOWED_EXECUTORS.contains(&v)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InferenceSection {
    pub provider: String,
    #[serde(default = "default_inference_profile")]
    pub profile: String,
    pub embed_model: String,
    pub rerank_model: String,
    #[serde(default)]
    pub visual_model: String,
    #[serde(default = "default_caption_provider")]
    pub caption_provider: String,
    #[serde(default)]
    pub embed_dims: usize,
    pub api_base: String,
    pub api_key: String,
    pub timeout_secs: u64,
}

fn default_inference_profile() -> String {
    "lite".into()
}

fn default_caption_provider() -> String {
    "off".into()
}

impl Default for InferenceSection {
    fn default() -> Self {
        Self {
            provider: "cpu_builtin".into(),
            profile: "lite".into(),
            embed_model: "BAAI/bge-small-en-v1.5".into(),
            rerank_model: "ms-marco-MiniLM-L-6-v2".into(),
            visual_model: "color-layout-512-v1".into(),
            caption_provider: "off".into(),
            embed_dims: 0,
            api_base: String::new(),
            api_key: String::new(),
            timeout_secs: 15,
        }
    }
}

impl InferenceSection {
    pub const ALLOWED_PROVIDERS: [&'static str; 5] = [
        "cpu_builtin",
        "switchgear",
        "openai_compatible",
        "openai",
        "ollama",
    ];

    pub fn is_valid_provider(p: &str) -> bool {
        Self::ALLOWED_PROVIDERS.contains(&p) || p == "switchyard"
    }

    pub fn effective_api_base(&self) -> String {
        let trimmed = self.api_base.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        match self.provider.as_str() {
            "switchgear" | "switchyard" => "http://127.0.0.1:8899/v1".into(),
            "ollama" | "openai_compatible" => "http://127.0.0.1:11434/v1".into(),
            "openai" => "https://api.openai.com/v1".into(),
            _ => String::new(),
        }
    }

    pub fn resolve_api_key(&self) -> Option<String> {
        let raw = self.api_key.trim();
        if let Some(var_name) = raw.strip_prefix("env:") {
            let var = var_name.trim();
            if var.is_empty() {
                return None;
            }
            return std::env::var(var).ok().filter(|v| !v.trim().is_empty());
        }
        if !raw.is_empty() {
            return Some(raw.to_string());
        }
        if self.provider == "openai" {
            return std::env::var("OPENAI_API_KEY")
                .ok()
                .filter(|v| !v.trim().is_empty());
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RsiSection {
    pub enabled: bool,
    pub auto_tune_recall_in_sleep: bool,
    pub auto_apply_cpu_weights: bool,
    pub max_rounds: usize,
    pub candidates_per_round: usize,
    pub min_target_gain: f64,
    pub max_heldout_drop: f64,
    pub require_predicted_fix: bool,
    pub latency_budget_ms: f64,
    pub confirm_seeds: usize,
    pub allow_prompt_evolution: bool,
    pub allow_verifier_synthesis: bool,
}

impl Default for RsiSection {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_tune_recall_in_sleep: true,
            auto_apply_cpu_weights: false,
            max_rounds: 3,
            candidates_per_round: 3,
            min_target_gain: 0.01,
            max_heldout_drop: 0.01,
            require_predicted_fix: true,
            latency_budget_ms: 25.0,
            confirm_seeds: 2,
            allow_prompt_evolution: true,
            allow_verifier_synthesis: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AmbientSection {
    pub enabled: bool,
    pub poll_secs: u64,
    pub max_bytes_per_tick: usize,
    pub auto_extract_lessons: bool,
    pub auto_extract_pokes: bool,
    pub auto_extract_sim: bool,
    pub min_salience: f64,
    pub sources: Vec<String>,
    pub exclude_paths: Vec<String>,
    pub llm_distill_enabled: bool,
    pub max_card_chars: usize,
    pub anti_pointer_strict: bool,
    pub capture_corrections: bool,
    pub capture_tool_lookups: bool,
    pub dedup_threshold: f64,
    pub protect_fresh_days: u64,
}

impl Default for AmbientSection {
    fn default() -> Self {
        Self {
            enabled: false,
            poll_secs: 15,
            max_bytes_per_tick: 262_144,
            auto_extract_lessons: true,
            auto_extract_pokes: true,
            auto_extract_sim: true,
            min_salience: 0.55,
            sources: vec![
                "claude-code".into(),
                "codex".into(),
                "gemini-cli".into(),
                "callosa".into(),
            ],
            exclude_paths: vec!["**/secrets/**".into(), "**/.env*".into()],
            llm_distill_enabled: true,
            max_card_chars: 1020,
            anti_pointer_strict: true,
            capture_corrections: true,
            capture_tool_lookups: true,
            dedup_threshold: 0.85,
            protect_fresh_days: 7,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CuriositySection {
    pub enabled: bool,
    pub proactivity: f64,
    pub max_pokes_per_day: u32,
    pub max_hop_depth: u8,
    pub score_cap: f64,
    pub min_salience: f64,
    pub max_edges_for_stub: usize,
    pub idle_only: bool,
    pub dream_in_sleep: bool,
    pub autonomy: String,
    pub base_temperament: String,
    pub self_model_enabled: bool,
    pub initial_research_trust: f64,
}

impl CuriositySection {
    pub const ALLOWED_TEMPERAMENTS: [&'static str; 4] = [
        "curious",
        "craftsman",
        "synthesizer",
        "blank_slate",
    ];

    pub fn is_valid_temperament(t: &str) -> bool {
        Self::ALLOWED_TEMPERAMENTS.contains(&t)
    }

    pub fn share_threshold(&self) -> Option<f64> {
        if self.proactivity <= 0.0 {
            None
        } else {
            Some((1.0 - self.proactivity).clamp(0.15, 1.0))
        }
    }

    pub fn proactivity_band(&self) -> &'static str {
        if self.proactivity <= 0.0 {
            "silent"
        } else if self.proactivity <= 0.35 {
            "digest"
        } else if self.proactivity <= 0.70 {
            "selective"
        } else {
            "eager"
        }
    }
}

impl Default for CuriositySection {
    fn default() -> Self {
        Self {
            enabled: false,
            proactivity: 0.45,
            max_pokes_per_day: 2,
            max_hop_depth: 2,
            score_cap: 0.62,
            min_salience: 0.45,
            max_edges_for_stub: 1,
            idle_only: true,
            dream_in_sleep: true,
            autonomy: "propose".into(),
            base_temperament: "curious".into(),
            self_model_enabled: true,
            initial_research_trust: 0.65,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FacesSection {
    pub auto_link: bool,
    pub threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ValueSection {
    pub min_score: f64,
}

impl Default for ProjectSection {
    fn default() -> Self {
        Self {
            name: "default".into(),
            uid: String::new(),
            stall_days: 7.0,
        }
    }
}

impl Default for RuntimeSection {
    fn default() -> Self {
        Self {
            max_onnx_threads: 4,
            max_intern_threads: 8,
            ui_telemetry_url: "http://127.0.0.1:8777/v1/telemetry/event".into(),
        }
    }
}

impl Default for RecallSection {
    fn default() -> Self {
        Self {
            default_depth: "fast".into(),
            default_token_budget: 3500,
            rerank_top_n: 22,
            max_rerank_tokens: 256,
            alpha_conv: 0.25,
            beta_spread: 0.15,
            max_round2_projects: 2,
            round2_timeout_ms: 40,
            min_rerank_score: 0.24,
            max_playbooks_packed: 6,
            mmr_lambda: 0.75,
        }
    }
}

impl Default for InternWeights {
    fn default() -> Self {
        Self {
            permanent: 1.15,
            visual: 0.85,
            archivist: 0.90,
            associator: 1.00,
            connector: 0.95,
            historian: 0.95,
            auditor: 1.10,
        }
    }
}

impl Default for InternsSection {
    fn default() -> Self {
        Self {
            weights: InternWeights::default(),
        }
    }
}

impl Default for MasterySection {
    fn default() -> Self {
        Self {
            min_successes: 3,
            min_distinct_sessions: 2,
            min_trust: 0.75,
            max_failure_ratio: 0.20,
            quarantine_threshold: 0.35,
            idle_decay_days: 90.0,
            idle_decay_floor: 0.55,
        }
    }
}

impl Default for MediaSection {
    fn default() -> Self {
        Self {
            near_dup: 0.92,
            link_threshold: 0.78,
            same_event_s: 3600,
            salience_threshold: 0.45,
            vad_enabled: true,
            video_max_keyframes_per_min: 6,
            video_keyframe_phash_dedup: 6,
            max_file_mb: 200,
        }
    }
}

impl Default for RetentionSection {
    fn default() -> Self {
        Self {
            inactive_years: 3,
            ephemeral_grace_hours: 48,
            raw_days: 90,
        }
    }
}

impl Default for TimeWindow {
    fn default() -> Self {
        Self {
            start_hour: 2,
            end_hour: 5,
        }
    }
}

impl Default for SleepSection {
    fn default() -> Self {
        Self {
            window: TimeWindow {
                start_hour: 2,
                end_hour: 5,
            },
            provider: "cpu_default".into(),
            model: "cpu_default".into(),
            api_base: String::new(),
            api_key: String::new(),
            max_items_per_run: 24,
            temperature: 0.1,
            timeout_secs: 45,
        }
    }
}

impl Default for AttentionSection {
    fn default() -> Self {
        Self {
            quiet_hours: TimeWindow {
                start_hour: 22,
                end_hour: 8,
            },
            cadence_hours: 20.0,
            threshold: 0.35,
            enabled: true,
            default_autonomy: "notify".into(),
            executor: "none".into(),
            hermes_profile: String::new(),
            hermes_desktop: true,
            hermes_yolo: false,
            hermes_session_mode: default_hermes_session_mode(),
            executor_bin: String::new(),
            executor_model: String::new(),
            executor_args: String::new(),
            executor_cmd: String::new(),
            notify_cmd: String::new(),
            webhook_url: String::new(),
            tick_secs: 300,
            max_attempts: 2,
            max_per_tick: 4,
            max_concurrent: default_max_concurrent(),
            idle_max_concurrent: default_idle_max_concurrent(),
            ignore_quiet_hours: false,
            dispatch_timeout_secs: 1800,
            desktop_notify: true,
        }
    }
}

impl Default for FacesSection {
    fn default() -> Self {
        Self {
            auto_link: false,
            threshold: 0.62,
        }
    }
}

impl Default for ValueSection {
    fn default() -> Self {
        Self { min_score: 0.15 }
    }
}

impl Default for LociraConfig {
    fn default() -> Self {
        Self {
            project: ProjectSection::default(),
            runtime: RuntimeSection::default(),
            recall: RecallSection::default(),
            interns: InternsSection::default(),
            mastery: MasterySection::default(),
            media: MediaSection::default(),
            retention: RetentionSection::default(),
            sleep: SleepSection::default(),
            attention: AttentionSection::default(),
            inference: InferenceSection::default(),
            rsi: RsiSection::default(),
            ambient: AmbientSection::default(),
            curiosity: CuriositySection::default(),
            faces: FacesSection::default(),
            value: ValueSection::default(),
            dream: DreamConfig::default(),
            storage: StorageSection::default(),
            mcp: McpSection::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DreamConfig {
    pub enabled: bool,
    pub sandbox_backend: String,
    pub project_write_mode: String,
    pub max_consolidations_per_run: usize,
    pub collision_audit_enabled: bool,
    pub collision_cluster_size: usize,
    pub max_inline_collision_tokens: usize,
}

impl Default for DreamConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sandbox_backend: "auto".to_string(),
            project_write_mode: "auto_untracked".to_string(),
            max_consolidations_per_run: 15,
            collision_audit_enabled: true,
            collision_cluster_size: 10,
            max_inline_collision_tokens: 90,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SecretsFile {
    pub sleep_api_key: String,
    pub inference_api_key: String,
}

fn is_secret_literal(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty() && !t.starts_with("env:")
}

pub fn secrets_path_for(config_path: &Path) -> PathBuf {
    config_path.with_file_name("secrets.toml")
}

fn write_atomic_with_mode(path: &Path, content: &str, mode_0600: bool) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, content)?;
    #[cfg(unix)]
    if mode_0600 {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl LociraConfig {
    pub fn user_default_path(primary_home: &Path) -> PathBuf {
        primary_home.join("defaults").join("config.toml")
    }

    pub fn has_user_default(primary_home: &Path) -> bool {
        Self::user_default_path(primary_home).is_file()
    }

    pub fn load_effective_default(primary_home: &Path) -> anyhow::Result<Self> {
        let user_def = Self::user_default_path(primary_home);
        if user_def.is_file() {
            return Self::load_or_default(&user_def);
        }
        let primary_cfg = primary_home.join("config.toml");
        if primary_cfg.is_file() {
            return Self::load_or_default(&primary_cfg);
        }
        Ok(Self::default())
    }

    pub fn without_secrets(&self) -> Self {
        let mut clean = self.clone();
        if is_secret_literal(&clean.sleep.api_key) {
            clean.sleep.api_key.clear();
        }
        if is_secret_literal(&clean.inference.api_key) {
            clean.inference.api_key.clear();
        }
        clean
    }

    pub fn load_or_default(path: &Path) -> anyhow::Result<Self> {
        let mut cfg = if path.exists() {
            let raw = std::fs::read_to_string(path)?;
            toml::from_str(&raw)?
        } else {
            Self::default()
        };

        let legacy_had_literal =
            is_secret_literal(&cfg.sleep.api_key) || is_secret_literal(&cfg.inference.api_key);

        let sec_path = secrets_path_for(path);
        if sec_path.exists() {
            if let Ok(sec_raw) = std::fs::read_to_string(&sec_path) {
                if let Ok(sec) = toml::from_str::<SecretsFile>(&sec_raw) {
                    if cfg.sleep.api_key.trim().is_empty() && !sec.sleep_api_key.trim().is_empty() {
                        cfg.sleep.api_key = sec.sleep_api_key;
                    }
                    if cfg.inference.api_key.trim().is_empty()
                        && !sec.inference_api_key.trim().is_empty()
                    {
                        cfg.inference.api_key = sec.inference_api_key;
                    }
                }
            }
        }

        if legacy_had_literal {
            let _ = cfg.save_atomic(path);
        }
        Ok(cfg)
    }

    pub fn save_atomic(&self, path: &Path) -> anyhow::Result<()> {
        let sec = SecretsFile {
            sleep_api_key: if is_secret_literal(&self.sleep.api_key) {
                self.sleep.api_key.trim().to_string()
            } else {
                String::new()
            },
            inference_api_key: if is_secret_literal(&self.inference.api_key) {
                self.inference.api_key.trim().to_string()
            } else {
                String::new()
            },
        };
        let sec_path = secrets_path_for(path);
        if !sec.sleep_api_key.is_empty() || !sec.inference_api_key.is_empty() || sec_path.exists()
        {
            let sec_content = toml::to_string_pretty(&sec)?;
            write_atomic_with_mode(&sec_path, &sec_content, true)?;
        }

        let sanitized = self.without_secrets();
        let content = toml::to_string_pretty(&sanitized)?;
        write_atomic_with_mode(path, &content, false)?;
        Ok(())
    }

    /// Flat settings view compatible with UniverseViewer `/v1/settings` + Locira extensions.
    pub fn to_settings_map(&self) -> HashMap<String, Value> {
        let mut m = HashMap::new();
        m.insert("sleep.window".into(), serde_json::json!(self.sleep.window));
        m.insert(
            "sleep.window_start".into(),
            serde_json::json!(self.sleep.window.start_hour),
        );
        m.insert(
            "sleep.window_end".into(),
            serde_json::json!(self.sleep.window.end_hour),
        );
        m.insert(
            "sleep.provider".into(),
            serde_json::json!(self.sleep.provider),
        );
        m.insert("sleep.model".into(), serde_json::json!(self.sleep.model));
        m.insert(
            "sleep.api_base".into(),
            serde_json::json!(self.sleep.effective_api_base()),
        );
        m.insert(
            "sleep.api_key_set".into(),
            serde_json::json!(self.sleep.resolve_api_key().is_some()),
        );
        m.insert(
            "sleep.api_key_hint".into(),
            serde_json::json!(self.sleep.api_key_hint()),
        );
        m.insert(
            "sleep.max_items_per_run".into(),
            serde_json::json!(self.sleep.max_items_per_run),
        );
        m.insert(
            "sleep.temperature".into(),
            serde_json::json!(self.sleep.temperature),
        );
        m.insert(
            "sleep.timeout_secs".into(),
            serde_json::json!(self.sleep.timeout_secs),
        );
        m.insert(
            "attention.quiet_hours".into(),
            serde_json::json!(self.attention.quiet_hours),
        );
        m.insert(
            "attention.quiet_start".into(),
            serde_json::json!(self.attention.quiet_hours.start_hour),
        );
        m.insert(
            "attention.quiet_end".into(),
            serde_json::json!(self.attention.quiet_hours.end_hour),
        );
        m.insert(
            "attention.cadence_hours".into(),
            serde_json::json!(self.attention.cadence_hours),
        );
        m.insert(
            "attention.threshold".into(),
            serde_json::json!(self.attention.threshold),
        );
        m.insert(
            "attention.enabled".into(),
            serde_json::json!(self.attention.enabled),
        );
        m.insert(
            "attention.default_autonomy".into(),
            serde_json::json!(self.attention.default_autonomy),
        );
        m.insert(
            "attention.executor".into(),
            serde_json::json!(self.attention.executor),
        );
        m.insert(
            "attention.hermes_profile".into(),
            serde_json::json!(self.attention.hermes_profile),
        );
        m.insert(
            "attention.hermes_desktop".into(),
            serde_json::json!(self.attention.hermes_desktop),
        );
        m.insert(
            "attention.hermes_yolo".into(),
            serde_json::json!(self.attention.hermes_yolo),
        );
        m.insert(
            "attention.hermes_session_mode".into(),
            serde_json::json!(self.attention.hermes_session_mode),
        );
        m.insert(
            "attention.executor_bin".into(),
            serde_json::json!(self.attention.executor_bin),
        );
        m.insert(
            "attention.executor_model".into(),
            serde_json::json!(self.attention.executor_model),
        );
        m.insert(
            "attention.executor_args".into(),
            serde_json::json!(self.attention.executor_args),
        );
        m.insert(
            "attention.executor_cmd".into(),
            serde_json::json!(self.attention.executor_cmd),
        );
        m.insert(
            "attention.notify_cmd".into(),
            serde_json::json!(self.attention.notify_cmd),
        );
        m.insert(
            "attention.webhook_url".into(),
            serde_json::json!(self.attention.webhook_url),
        );
        m.insert(
            "attention.tick_secs".into(),
            serde_json::json!(self.attention.tick_secs),
        );
        m.insert(
            "attention.max_attempts".into(),
            serde_json::json!(self.attention.max_attempts),
        );
        m.insert(
            "attention.max_per_tick".into(),
            serde_json::json!(self.attention.max_per_tick),
        );
        m.insert(
            "attention.max_concurrent".into(),
            serde_json::json!(self.attention.max_concurrent),
        );
        m.insert(
            "attention.idle_max_concurrent".into(),
            serde_json::json!(self.attention.idle_max_concurrent),
        );
        m.insert(
            "attention.ignore_quiet_hours".into(),
            serde_json::json!(self.attention.ignore_quiet_hours),
        );
        m.insert(
            "attention.dispatch_timeout_secs".into(),
            serde_json::json!(self.attention.dispatch_timeout_secs),
        );
        m.insert(
            "attention.desktop_notify".into(),
            serde_json::json!(self.attention.desktop_notify),
        );
        m.insert(
            "projects.stall_days".into(),
            serde_json::json!(self.project.stall_days),
        );
        m.insert(
            "media.salience_threshold".into(),
            serde_json::json!(self.media.salience_threshold),
        );
        m.insert(
            "media.near_dup".into(),
            serde_json::json!(self.media.near_dup),
        );
        m.insert(
            "media.link_threshold".into(),
            serde_json::json!(self.media.link_threshold),
        );
        m.insert(
            "media.same_event_s".into(),
            serde_json::json!(self.media.same_event_s),
        );
        m.insert(
            "media.vad_enabled".into(),
            serde_json::json!(self.media.vad_enabled),
        );
        m.insert(
            "faces.auto_link".into(),
            serde_json::json!(self.faces.auto_link),
        );
        m.insert(
            "faces.threshold".into(),
            serde_json::json!(self.faces.threshold),
        );
        m.insert(
            "retention.inactive_years".into(),
            serde_json::json!(self.retention.inactive_years),
        );
        m.insert(
            "retention.ephemeral_grace_hours".into(),
            serde_json::json!(self.retention.ephemeral_grace_hours),
        );
        m.insert(
            "retention.raw_days".into(),
            serde_json::json!(self.retention.raw_days),
        );
        m.insert(
            "value.min_score".into(),
            serde_json::json!(self.value.min_score),
        );
        m.insert(
            "mastery.min_successes".into(),
            serde_json::json!(self.mastery.min_successes),
        );
        m.insert(
            "mastery.min_distinct_sessions".into(),
            serde_json::json!(self.mastery.min_distinct_sessions),
        );
        m.insert(
            "mastery.min_trust".into(),
            serde_json::json!(self.mastery.min_trust),
        );
        m.insert(
            "mastery.max_failure_ratio".into(),
            serde_json::json!(self.mastery.max_failure_ratio),
        );
        m.insert(
            "mastery.quarantine_threshold".into(),
            serde_json::json!(self.mastery.quarantine_threshold),
        );
        m.insert(
            "mastery.idle_decay_days".into(),
            serde_json::json!(self.mastery.idle_decay_days),
        );
        m.insert(
            "mastery.idle_decay_floor".into(),
            serde_json::json!(self.mastery.idle_decay_floor),
        );
        m.insert(
            "recall.default_depth".into(),
            serde_json::json!(self.recall.default_depth),
        );
        m.insert(
            "recall.rerank_top_n".into(),
            serde_json::json!(self.recall.rerank_top_n),
        );
        m.insert(
            "recall.alpha_conv".into(),
            serde_json::json!(self.recall.alpha_conv),
        );
        m.insert(
            "recall.beta_spread".into(),
            serde_json::json!(self.recall.beta_spread),
        );
        m.insert(
            "recall.default_token_budget".into(),
            serde_json::json!(self.recall.default_token_budget),
        );
        m.insert(
            "recall.min_rerank_score".into(),
            serde_json::json!(self.recall.min_rerank_score),
        );
        m.insert(
            "recall.max_playbooks_packed".into(),
            serde_json::json!(self.recall.max_playbooks_packed),
        );
        m.insert(
            "recall.mmr_lambda".into(),
            serde_json::json!(self.recall.mmr_lambda),
        );
        m.insert(
            "inference.provider".into(),
            serde_json::json!(self.inference.provider),
        );
        m.insert(
            "inference.profile".into(),
            serde_json::json!(self.inference.profile),
        );
        m.insert(
            "inference.embed_model".into(),
            serde_json::json!(self.inference.embed_model),
        );
        m.insert(
            "inference.rerank_model".into(),
            serde_json::json!(self.inference.rerank_model),
        );
        m.insert(
            "inference.visual_model".into(),
            serde_json::json!(self.inference.visual_model),
        );
        m.insert(
            "inference.caption_provider".into(),
            serde_json::json!(self.inference.caption_provider),
        );
        m.insert(
            "inference.embed_dims".into(),
            serde_json::json!(self.inference.embed_dims),
        );
        m.insert(
            "inference.api_base".into(),
            serde_json::json!(self.inference.effective_api_base()),
        );
        m.insert(
            "inference.api_key_set".into(),
            serde_json::json!(self.inference.resolve_api_key().is_some()),
        );
        m.insert(
            "inference.timeout_secs".into(),
            serde_json::json!(self.inference.timeout_secs),
        );
        m.insert("rsi.enabled".into(), serde_json::json!(self.rsi.enabled));
        m.insert(
            "rsi.auto_tune_recall_in_sleep".into(),
            serde_json::json!(self.rsi.auto_tune_recall_in_sleep),
        );
        m.insert(
            "rsi.auto_apply_cpu_weights".into(),
            serde_json::json!(self.rsi.auto_apply_cpu_weights),
        );
        m.insert(
            "rsi.max_heldout_drop".into(),
            serde_json::json!(self.rsi.max_heldout_drop),
        );
        m.insert(
            "rsi.latency_budget_ms".into(),
            serde_json::json!(self.rsi.latency_budget_ms),
        );
        m.insert(
            "rsi.allow_prompt_evolution".into(),
            serde_json::json!(self.rsi.allow_prompt_evolution),
        );
        m.insert(
            "rsi.allow_verifier_synthesis".into(),
            serde_json::json!(self.rsi.allow_verifier_synthesis),
        );
        m.insert(
            "ambient.enabled".into(),
            serde_json::json!(self.ambient.enabled),
        );
        m.insert(
            "ambient.poll_secs".into(),
            serde_json::json!(self.ambient.poll_secs),
        );
        m.insert(
            "ambient.min_salience".into(),
            serde_json::json!(self.ambient.min_salience),
        );
        m.insert(
            "ambient.auto_extract_lessons".into(),
            serde_json::json!(self.ambient.auto_extract_lessons),
        );
        m.insert(
            "ambient.auto_extract_pokes".into(),
            serde_json::json!(self.ambient.auto_extract_pokes),
        );
        m.insert(
            "ambient.auto_extract_sim".into(),
            serde_json::json!(self.ambient.auto_extract_sim),
        );
        m.insert(
            "ambient.sources".into(),
            serde_json::json!(self.ambient.sources),
        );
        m.insert(
            "ambient.llm_distill_enabled".into(),
            serde_json::json!(self.ambient.llm_distill_enabled),
        );
        m.insert(
            "ambient.max_card_chars".into(),
            serde_json::json!(self.ambient.max_card_chars),
        );
        m.insert(
            "ambient.anti_pointer_strict".into(),
            serde_json::json!(self.ambient.anti_pointer_strict),
        );
        m.insert(
            "ambient.capture_corrections".into(),
            serde_json::json!(self.ambient.capture_corrections),
        );
        m.insert(
            "ambient.capture_tool_lookups".into(),
            serde_json::json!(self.ambient.capture_tool_lookups),
        );
        m.insert(
            "ambient.dedup_threshold".into(),
            serde_json::json!(self.ambient.dedup_threshold),
        );
        m.insert(
            "ambient.protect_fresh_days".into(),
            serde_json::json!(self.ambient.protect_fresh_days),
        );
        m.insert(
            "curiosity.enabled".into(),
            serde_json::json!(self.curiosity.enabled),
        );
        m.insert(
            "curiosity.proactivity".into(),
            serde_json::json!(self.curiosity.proactivity),
        );
        m.insert(
            "curiosity.max_pokes_per_day".into(),
            serde_json::json!(self.curiosity.max_pokes_per_day),
        );
        m.insert(
            "curiosity.max_hop_depth".into(),
            serde_json::json!(self.curiosity.max_hop_depth),
        );
        m.insert(
            "curiosity.score_cap".into(),
            serde_json::json!(self.curiosity.score_cap),
        );
        m.insert(
            "curiosity.min_salience".into(),
            serde_json::json!(self.curiosity.min_salience),
        );
        m.insert(
            "curiosity.max_edges_for_stub".into(),
            serde_json::json!(self.curiosity.max_edges_for_stub),
        );
        m.insert(
            "curiosity.idle_only".into(),
            serde_json::json!(self.curiosity.idle_only),
        );
        m.insert(
            "curiosity.dream_in_sleep".into(),
            serde_json::json!(self.curiosity.dream_in_sleep),
        );
        m.insert(
            "curiosity.autonomy".into(),
            serde_json::json!(self.curiosity.autonomy),
        );
        m.insert(
            "curiosity.base_temperament".into(),
            serde_json::json!(self.curiosity.base_temperament),
        );
        m.insert(
            "storage.live_jsonl_mirror".into(),
            serde_json::json!(self.storage.live_jsonl_mirror),
        );
        m.insert(
            "media.max_file_mb".into(),
            serde_json::json!(self.media.max_file_mb),
        );
        m.insert(
            "curiosity.self_model_enabled".into(),
            serde_json::json!(self.curiosity.self_model_enabled),
        );
        m.insert(
            "curiosity.initial_research_trust".into(),
            serde_json::json!(self.curiosity.initial_research_trust),
        );
        m.insert(
            "interns.permanent".into(),
            serde_json::json!(self.interns.weights.permanent),
        );
        m.insert(
            "interns.visual".into(),
            serde_json::json!(self.interns.weights.visual),
        );
        m.insert(
            "interns.archivist".into(),
            serde_json::json!(self.interns.weights.archivist),
        );
        m.insert(
            "interns.associator".into(),
            serde_json::json!(self.interns.weights.associator),
        );
        m.insert(
            "interns.connector".into(),
            serde_json::json!(self.interns.weights.connector),
        );
        m.insert(
            "interns.historian".into(),
            serde_json::json!(self.interns.weights.historian),
        );
        m.insert(
            "interns.auditor".into(),
            serde_json::json!(self.interns.weights.auditor),
        );
        m.insert(
            "dream.enabled".into(),
            serde_json::json!(self.dream.enabled),
        );
        m.insert(
            "dream.collision_audit_enabled".into(),
            serde_json::json!(self.dream.collision_audit_enabled),
        );
        m.insert(
            "dream.project_write_mode".into(),
            serde_json::json!(self.dream.project_write_mode),
        );
        m.insert(
            "dream.sandbox_backend".into(),
            serde_json::json!(self.dream.sandbox_backend),
        );
        m.insert(
            "dream.max_consolidations_per_run".into(),
            serde_json::json!(self.dream.max_consolidations_per_run),
        );
        m.insert(
            "dream.collision_cluster_size".into(),
            serde_json::json!(self.dream.collision_cluster_size),
        );
        m.insert(
            "dream.max_inline_collision_tokens".into(),
            serde_json::json!(self.dream.max_inline_collision_tokens),
        );
        m.insert(
            "mcp.tool_listing".into(),
            serde_json::json!(self.mcp.tool_listing),
        );
        m
    }

    pub fn apply_settings_patch(&mut self, patch: &HashMap<String, Value>) {
        for (k, v) in patch {
            match k.as_str() {
                "sleep.window" => {
                    if let Ok(w) = serde_json::from_value::<TimeWindow>(v.clone()) {
                        self.sleep.window = w;
                    }
                }
                "sleep.window_start" => {
                    if let Some(n) = v.as_u64() {
                        self.sleep.window.start_hour = (n.min(23)) as u8;
                    }
                }
                "sleep.window_end" => {
                    if let Some(n) = v.as_u64() {
                        self.sleep.window.end_hour = (n.min(23)) as u8;
                    }
                }
                "sleep.provider" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if SleepSection::is_valid_provider(&norm) {
                            self.sleep.provider = norm;
                        }
                    }
                }
                "sleep.model" => {
                    if let Some(s) = v.as_str() {
                        self.sleep.model = s.trim().to_string();
                    }
                }
                "sleep.api_base" => {
                    if let Some(s) = v.as_str() {
                        self.sleep.api_base = s.trim().to_string();
                    }
                }
                "sleep.api_key" => {
                    if let Some(s) = v.as_str() {
                        self.sleep.api_key = s.trim().to_string();
                    }
                }
                "sleep.max_items_per_run" => {
                    if let Some(n) = v.as_u64() {
                        self.sleep.max_items_per_run = (n as usize).clamp(1, 200);
                    }
                }
                "sleep.temperature" => {
                    if let Some(n) = v.as_f64() {
                        self.sleep.temperature = (n as f32).clamp(0.0, 1.5);
                    }
                }
                "sleep.timeout_secs" => {
                    if let Some(n) = v.as_u64() {
                        self.sleep.timeout_secs = n.clamp(5, 300);
                    }
                }
                "attention.quiet_hours" => {
                    if let Ok(w) = serde_json::from_value::<TimeWindow>(v.clone()) {
                        self.attention.quiet_hours = w;
                    }
                }
                "attention.quiet_start" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.quiet_hours.start_hour = (n.min(23)) as u8;
                    }
                }
                "attention.quiet_end" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.quiet_hours.end_hour = (n.min(23)) as u8;
                    }
                }
                "attention.cadence_hours" => {
                    if let Some(n) = v.as_f64() {
                        self.attention.cadence_hours = n;
                    }
                }
                "attention.threshold" => {
                    if let Some(n) = v.as_f64() {
                        self.attention.threshold = n.clamp(0.0, 1.0);
                    }
                }
                "attention.enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.attention.enabled = b;
                    }
                }
                "attention.default_autonomy" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if AttentionSection::is_valid_autonomy(&norm) {
                            self.attention.default_autonomy = norm;
                        }
                    }
                }
                "attention.executor" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if AttentionSection::is_valid_executor(&norm) {
                            self.attention.executor = norm;
                        }
                    }
                }
                "attention.hermes_profile" => {
                    if let Some(s) = v.as_str() {
                        self.attention.hermes_profile = s.trim().to_string();
                    }
                }
                "attention.hermes_desktop" => {
                    if let Some(b) = v.as_bool() {
                        self.attention.hermes_desktop = b;
                    }
                }
                "attention.hermes_yolo" => {
                    if let Some(b) = v.as_bool() {
                        self.attention.hermes_yolo = b;
                    }
                }
                "attention.hermes_session_mode" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        self.attention.hermes_session_mode = if norm == "bot_chat" {
                            "bot_chat".into()
                        } else {
                            "per_poke".into()
                        };
                    }
                }
                "attention.executor_bin" => {
                    if let Some(s) = v.as_str() {
                        self.attention.executor_bin = s.trim().to_string();
                    }
                }
                "attention.executor_model" => {
                    if let Some(s) = v.as_str() {
                        self.attention.executor_model = s.trim().to_string();
                    }
                }
                "attention.executor_args" => {
                    if let Some(s) = v.as_str() {
                        self.attention.executor_args = s.trim().to_string();
                    }
                }
                "attention.executor_cmd" => {
                    if let Some(s) = v.as_str() {
                        self.attention.executor_cmd = s.trim().to_string();
                    }
                }
                "attention.notify_cmd" => {
                    if let Some(s) = v.as_str() {
                        self.attention.notify_cmd = s.trim().to_string();
                    }
                }
                "attention.webhook_url" => {
                    if let Some(s) = v.as_str() {
                        self.attention.webhook_url = s.trim().to_string();
                    }
                }
                "attention.tick_secs" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.tick_secs = n.clamp(30, 86400);
                    }
                }
                "attention.max_attempts" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.max_attempts = (n as u32).clamp(1, 20);
                    }
                }
                "attention.max_per_tick" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.max_per_tick = (n as usize).clamp(1, 20);
                    }
                }
                "attention.max_concurrent" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.max_concurrent = (n as usize).clamp(1, 8);
                    }
                }
                "attention.idle_max_concurrent" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.idle_max_concurrent = (n as usize).clamp(1, 8);
                    }
                }
                "attention.ignore_quiet_hours" => {
                    if let Some(b) = v.as_bool() {
                        self.attention.ignore_quiet_hours = b;
                    }
                }
                "attention.dispatch_timeout_secs" => {
                    if let Some(n) = v.as_u64() {
                        self.attention.dispatch_timeout_secs = n.clamp(60, 7200);
                    }
                }
                "attention.desktop_notify" => {
                    if let Some(b) = v.as_bool() {
                        self.attention.desktop_notify = b;
                    }
                }
                "projects.stall_days" => {
                    if let Some(n) = v.as_f64() {
                        self.project.stall_days = n;
                    }
                }
                "media.salience_threshold" => {
                    if let Some(n) = v.as_f64() {
                        self.media.salience_threshold = n;
                    }
                }
                "media.near_dup" => {
                    if let Some(n) = v.as_f64() {
                        self.media.near_dup = n.clamp(0.5, 0.999);
                    }
                }
                "media.link_threshold" => {
                    if let Some(n) = v.as_f64() {
                        self.media.link_threshold = n.clamp(0.3, 0.99);
                    }
                }
                "media.same_event_s" => {
                    if let Some(n) = v.as_i64() {
                        self.media.same_event_s = n.max(1);
                    }
                }
                "media.vad_enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.media.vad_enabled = b;
                    }
                }
                "faces.auto_link" => {
                    if let Some(b) = v.as_bool() {
                        self.faces.auto_link = b;
                    }
                }
                "faces.threshold" => {
                    if let Some(n) = v.as_f64() {
                        self.faces.threshold = n.clamp(0.1, 0.99);
                    }
                }
                "retention.inactive_years" => {
                    if let Some(n) = v.as_i64() {
                        self.retention.inactive_years = n.max(1);
                    } else if let Some(f) = v.as_f64() {
                        self.retention.inactive_years = (f.round() as i64).max(1);
                    }
                }
                "retention.ephemeral_grace_hours" => {
                    if let Some(n) = v.as_i64() {
                        self.retention.ephemeral_grace_hours = n.max(1);
                    }
                }
                "retention.raw_days" => {
                    if let Some(n) = v.as_i64() {
                        self.retention.raw_days = n.max(1);
                    }
                }
                "value.min_score" => {
                    if let Some(n) = v.as_f64() {
                        self.value.min_score = n.clamp(0.0, 1.0);
                    }
                }
                "mastery.min_successes" => {
                    if let Some(n) = v.as_i64() {
                        self.mastery.min_successes = n.clamp(1, 20);
                    }
                }
                "mastery.min_distinct_sessions" => {
                    if let Some(n) = v.as_i64() {
                        self.mastery.min_distinct_sessions = n.clamp(1, 10);
                    }
                }
                "mastery.min_trust" => {
                    if let Some(n) = v.as_f64() {
                        self.mastery.min_trust = n.clamp(0.1, 0.99);
                    }
                }
                "mastery.max_failure_ratio" => {
                    if let Some(n) = v.as_f64() {
                        self.mastery.max_failure_ratio = n.clamp(0.05, 0.95);
                    }
                }
                "mastery.quarantine_threshold" => {
                    if let Some(n) = v.as_f64() {
                        self.mastery.quarantine_threshold = n.clamp(0.05, 0.7);
                    }
                }
                "mastery.idle_decay_days" => {
                    if let Some(n) = v.as_f64() {
                        self.mastery.idle_decay_days = n.clamp(0.0, 3650.0);
                    }
                }
                "mastery.idle_decay_floor" => {
                    if let Some(n) = v.as_f64() {
                        self.mastery.idle_decay_floor = n.clamp(0.40, 0.90);
                    }
                }
                "recall.default_depth" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if matches!(norm.as_str(), "fast" | "balanced" | "deep") {
                            self.recall.default_depth = norm;
                        }
                    }
                }
                "recall.rerank_top_n" => {
                    if let Some(n) = v.as_u64() {
                        self.recall.rerank_top_n = (n as usize).clamp(5, 100);
                    }
                }
                "recall.alpha_conv" => {
                    if let Some(n) = v.as_f64() {
                        self.recall.alpha_conv = (n as f32).clamp(0.0, 1.5);
                    }
                }
                "recall.beta_spread" => {
                    if let Some(n) = v.as_f64() {
                        self.recall.beta_spread = (n as f32).clamp(0.0, 1.0);
                    }
                }
                "recall.default_token_budget" => {
                    if let Some(n) = v.as_u64() {
                        self.recall.default_token_budget = (n as usize).clamp(200, 32000);
                    }
                }
                "recall.min_rerank_score" => {
                    if let Some(n) = v.as_f64() {
                        self.recall.min_rerank_score = n.clamp(0.0, 0.95);
                    }
                }
                "recall.max_playbooks_packed" => {
                    if let Some(n) = v.as_u64() {
                        self.recall.max_playbooks_packed = (n as usize).clamp(1, 16);
                    }
                }
                "recall.mmr_lambda" => {
                    if let Some(n) = v.as_f64() {
                        self.recall.mmr_lambda = n.clamp(0.0, 1.0);
                    }
                }
                "inference.provider" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if InferenceSection::is_valid_provider(&norm) {
                            self.inference.provider = norm;
                        }
                    }
                }
                "inference.profile" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if matches!(norm.as_str(), "lite" | "standard" | "max" | "custom") {
                            self.inference.profile = norm;
                        }
                    }
                }
                "inference.embed_model" => {
                    if let Some(s) = v.as_str() {
                        self.inference.embed_model = s.trim().to_string();
                    }
                }
                "inference.rerank_model" => {
                    if let Some(s) = v.as_str() {
                        self.inference.rerank_model = s.trim().to_string();
                    }
                }
                "inference.visual_model" => {
                    if let Some(s) = v.as_str() {
                        self.inference.visual_model = s.trim().to_string();
                    }
                }
                "inference.caption_provider" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if matches!(norm.as_str(), "off" | "florence2" | "llm") {
                            self.inference.caption_provider = norm;
                        }
                    }
                }
                "inference.embed_dims" => {
                    if let Some(n) = v.as_u64() {
                        self.inference.embed_dims = (n as usize).clamp(0, 4096);
                    }
                }
                "inference.api_base" => {
                    if let Some(s) = v.as_str() {
                        self.inference.api_base = s.trim().to_string();
                    }
                }
                "inference.api_key" => {
                    if let Some(s) = v.as_str() {
                        self.inference.api_key = s.trim().to_string();
                    }
                }
                "inference.timeout_secs" => {
                    if let Some(n) = v.as_u64() {
                        self.inference.timeout_secs = n.clamp(5, 120);
                    }
                }
                "rsi.enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.rsi.enabled = b;
                    }
                }
                "rsi.auto_tune_recall_in_sleep" => {
                    if let Some(b) = v.as_bool() {
                        self.rsi.auto_tune_recall_in_sleep = b;
                    }
                }
                "rsi.auto_apply_cpu_weights" => {
                    if let Some(b) = v.as_bool() {
                        self.rsi.auto_apply_cpu_weights = b;
                    }
                }
                "rsi.max_heldout_drop" => {
                    if let Some(n) = v.as_f64() {
                        self.rsi.max_heldout_drop = n.clamp(0.0, 0.2);
                    }
                }
                "rsi.latency_budget_ms" => {
                    if let Some(n) = v.as_f64() {
                        self.rsi.latency_budget_ms = n.clamp(1.0, 1000.0);
                    }
                }
                "rsi.allow_prompt_evolution" => {
                    if let Some(b) = v.as_bool() {
                        self.rsi.allow_prompt_evolution = b;
                    }
                }
                "rsi.allow_verifier_synthesis" => {
                    if let Some(b) = v.as_bool() {
                        self.rsi.allow_verifier_synthesis = b;
                    }
                }
                "ambient.enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.enabled = b;
                    }
                }
                "ambient.poll_secs" => {
                    if let Some(n) = v.as_u64() {
                        self.ambient.poll_secs = n.clamp(3, 3600);
                    }
                }
                "ambient.min_salience" => {
                    if let Some(n) = v.as_f64() {
                        self.ambient.min_salience = n.clamp(0.1, 0.99);
                    }
                }
                "ambient.auto_extract_lessons" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.auto_extract_lessons = b;
                    }
                }
                "ambient.auto_extract_pokes" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.auto_extract_pokes = b;
                    }
                }
                "ambient.auto_extract_sim" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.auto_extract_sim = b;
                    }
                }
                "ambient.sources" => {
                    if let Some(arr) = v.as_array() {
                        let list: Vec<String> = arr
                            .iter()
                            .filter_map(|x| x.as_str())
                            .map(|s| s.trim().to_ascii_lowercase())
                            .filter(|s| !s.is_empty())
                            .collect();
                        self.ambient.sources = list;
                    }
                }
                "ambient.llm_distill_enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.llm_distill_enabled = b;
                    }
                }
                "ambient.max_card_chars" => {
                    if let Some(n) = v.as_u64() {
                        self.ambient.max_card_chars = (n as usize).clamp(240, 2400);
                    }
                }
                "ambient.anti_pointer_strict" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.anti_pointer_strict = b;
                    }
                }
                "ambient.capture_corrections" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.capture_corrections = b;
                    }
                }
                "ambient.capture_tool_lookups" => {
                    if let Some(b) = v.as_bool() {
                        self.ambient.capture_tool_lookups = b;
                    }
                }
                "ambient.dedup_threshold" => {
                    if let Some(n) = v.as_f64() {
                        self.ambient.dedup_threshold = n.clamp(0.50, 0.99);
                    }
                }
                "ambient.protect_fresh_days" => {
                    if let Some(n) = v.as_u64() {
                        self.ambient.protect_fresh_days = n.clamp(0, 365);
                    }
                }
                "curiosity.enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.curiosity.enabled = b;
                    }
                }
                "curiosity.proactivity" => {
                    if let Some(n) = v.as_f64() {
                        self.curiosity.proactivity = n.clamp(0.0, 1.0);
                    }
                }
                "curiosity.max_pokes_per_day" => {
                    if let Some(n) = v.as_u64() {
                        self.curiosity.max_pokes_per_day = (n as u32).clamp(0, 50);
                    }
                }
                "curiosity.max_hop_depth" => {
                    if let Some(n) = v.as_u64() {
                        self.curiosity.max_hop_depth = (n as u8).clamp(1, 5);
                    }
                }
                "curiosity.score_cap" => {
                    if let Some(n) = v.as_f64() {
                        self.curiosity.score_cap = n.clamp(0.1, 1.0);
                    }
                }
                "curiosity.min_salience" => {
                    if let Some(n) = v.as_f64() {
                        self.curiosity.min_salience = n.clamp(0.0, 1.0);
                    }
                }
                "curiosity.max_edges_for_stub" => {
                    if let Some(n) = v.as_u64() {
                        self.curiosity.max_edges_for_stub = (n as usize).clamp(0, 10);
                    }
                }
                "curiosity.idle_only" => {
                    if let Some(b) = v.as_bool() {
                        self.curiosity.idle_only = b;
                    }
                }
                "curiosity.dream_in_sleep" => {
                    if let Some(b) = v.as_bool() {
                        self.curiosity.dream_in_sleep = b;
                    }
                }
                "curiosity.autonomy" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if AttentionSection::is_valid_autonomy(&norm) {
                            self.curiosity.autonomy = norm;
                        }
                    }
                }
                "curiosity.base_temperament" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if CuriositySection::is_valid_temperament(&norm) {
                            self.curiosity.base_temperament = norm;
                        }
                    }
                }
                "curiosity.self_model_enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.curiosity.self_model_enabled = b;
                    }
                }
                "curiosity.initial_research_trust" => {
                    if let Some(n) = v.as_f64() {
                        self.curiosity.initial_research_trust = n.clamp(0.1, 1.0);
                    }
                }
                "dream.enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.dream.enabled = b;
                    }
                }
                "storage.live_jsonl_mirror" => {
                    if let Some(b) = v.as_bool() {
                        self.storage.live_jsonl_mirror = b;
                    }
                }
                "media.max_file_mb" => {
                    if let Some(n) = v.as_u64() {
                        self.media.max_file_mb = n.clamp(1, 10_240);
                    }
                }
                "dream.collision_audit_enabled" => {
                    if let Some(b) = v.as_bool() {
                        self.dream.collision_audit_enabled = b;
                    }
                }
                "dream.project_write_mode" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if matches!(norm.as_str(), "ask" | "auto_untracked" | "auto") {
                            self.dream.project_write_mode = norm;
                        }
                    }
                }
                "dream.sandbox_backend" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if matches!(norm.as_str(), "auto" | "bwrap" | "git_shared") {
                            self.dream.sandbox_backend = norm;
                        }
                    }
                }
                "dream.max_consolidations_per_run" => {
                    if let Some(n) = v.as_u64() {
                        self.dream.max_consolidations_per_run = (n as usize).clamp(1, 100);
                    }
                }
                "dream.collision_cluster_size" => {
                    if let Some(n) = v.as_u64() {
                        self.dream.collision_cluster_size = (n as usize).clamp(2, 30);
                    }
                }
                "dream.max_inline_collision_tokens" => {
                    if let Some(n) = v.as_u64() {
                        self.dream.max_inline_collision_tokens = (n as usize).clamp(20, 400);
                    }
                }
                "interns.permanent" => {
                    if let Some(n) = v.as_f64() {
                        self.interns.weights.permanent = (n as f32).clamp(0.0, 3.0);
                    }
                }
                "interns.visual" => {
                    if let Some(n) = v.as_f64() {
                        self.interns.weights.visual = (n as f32).clamp(0.0, 3.0);
                    }
                }
                "interns.archivist" => {
                    if let Some(n) = v.as_f64() {
                        self.interns.weights.archivist = (n as f32).clamp(0.0, 3.0);
                    }
                }
                "interns.associator" => {
                    if let Some(n) = v.as_f64() {
                        self.interns.weights.associator = (n as f32).clamp(0.0, 3.0);
                    }
                }
                "interns.connector" => {
                    if let Some(n) = v.as_f64() {
                        self.interns.weights.connector = (n as f32).clamp(0.0, 3.0);
                    }
                }
                "interns.historian" => {
                    if let Some(n) = v.as_f64() {
                        self.interns.weights.historian = (n as f32).clamp(0.0, 3.0);
                    }
                }
                "interns.auditor" => {
                    if let Some(n) = v.as_f64() {
                        self.interns.weights.auditor = (n as f32).clamp(0.0, 3.0);
                    }
                }
                "mcp.tool_listing" => {
                    if let Some(s) = v.as_str() {
                        let norm = s.trim().to_ascii_lowercase();
                        if matches!(norm.as_str(), "auto" | "all") {
                            self.mcp.tool_listing = norm;
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curiosity_config_slider_and_settings_roundtrip() {
        let mut cfg = LociraConfig::default();
        assert!(!cfg.curiosity.enabled);
        assert_eq!(cfg.curiosity.proactivity_band(), "selective");
        assert!((cfg.curiosity.share_threshold().unwrap() - 0.55).abs() < 1e-9);

        let mut patch = HashMap::new();
        patch.insert("curiosity.enabled".into(), serde_json::json!(true));
        patch.insert("curiosity.proactivity".into(), serde_json::json!(0.0));
        patch.insert("curiosity.max_pokes_per_day".into(), serde_json::json!(4));
        patch.insert("curiosity.base_temperament".into(), serde_json::json!("synthesizer"));
        patch.insert("curiosity.initial_research_trust".into(), serde_json::json!(0.65));
        cfg.apply_settings_patch(&patch);

        assert!(cfg.curiosity.enabled);
        assert_eq!(cfg.curiosity.proactivity_band(), "silent");
        assert!(cfg.curiosity.share_threshold().is_none());
        assert_eq!(cfg.curiosity.max_pokes_per_day, 4);
        assert_eq!(cfg.curiosity.base_temperament, "synthesizer");

        patch.insert("curiosity.proactivity".into(), serde_json::json!(1.5));
        cfg.apply_settings_patch(&patch);
        assert_eq!(cfg.curiosity.proactivity, 1.0);
        assert_eq!(cfg.curiosity.proactivity_band(), "eager");
        assert!((cfg.curiosity.share_threshold().unwrap() - 0.15).abs() < 1e-9);

        let map = cfg.to_settings_map();
        assert_eq!(map["curiosity.enabled"], serde_json::json!(true));
        assert_eq!(map["curiosity.base_temperament"], serde_json::json!("synthesizer"));

        let mut att_patch = HashMap::new();
        assert_eq!(cfg.to_settings_map()["attention.hermes_session_mode"], serde_json::json!("per_poke"));
        assert_eq!(cfg.to_settings_map()["attention.max_concurrent"], serde_json::json!(4));
        assert_eq!(cfg.to_settings_map()["attention.idle_max_concurrent"], serde_json::json!(4));
        att_patch.insert("attention.executor".into(), serde_json::json!("hermes"));
        att_patch.insert("attention.hermes_profile".into(), serde_json::json!("boss"));
        att_patch.insert("attention.hermes_desktop".into(), serde_json::json!(false));
        att_patch.insert("attention.hermes_session_mode".into(), serde_json::json!("bot_chat"));
        att_patch.insert("attention.ignore_quiet_hours".into(), serde_json::json!(true));
        att_patch.insert("attention.max_per_tick".into(), serde_json::json!(7));
        att_patch.insert("attention.max_concurrent".into(), serde_json::json!(2));
        att_patch.insert("attention.idle_max_concurrent".into(), serde_json::json!(6));
        att_patch.insert("attention.dispatch_timeout_secs".into(), serde_json::json!(900));
        att_patch.insert("attention.executor_bin".into(), serde_json::json!("/usr/local/bin/hermes"));
        att_patch.insert("attention.executor_model".into(), serde_json::json!("qwen4"));
        att_patch.insert("attention.executor_args".into(), serde_json::json!("--verbose"));
        att_patch.insert("attention.notify_cmd".into(), serde_json::json!("notify-kurt"));
        att_patch.insert("ambient.sources".into(), serde_json::json!(["hermes", "openclaw"]));
        cfg.apply_settings_patch(&att_patch);
        let map2 = cfg.to_settings_map();
        assert_eq!(map2["attention.executor"], serde_json::json!("hermes"));
        assert_eq!(map2["attention.hermes_profile"], serde_json::json!("boss"));
        assert_eq!(map2["attention.hermes_desktop"], serde_json::json!(false));
        assert_eq!(map2["attention.hermes_session_mode"], serde_json::json!("bot_chat"));
        assert_eq!(map2["attention.ignore_quiet_hours"], serde_json::json!(true));
        assert_eq!(map2["attention.max_per_tick"], serde_json::json!(7));
        assert_eq!(map2["attention.max_concurrent"], serde_json::json!(2));
        assert_eq!(map2["attention.idle_max_concurrent"], serde_json::json!(6));
        assert_eq!(map2["attention.dispatch_timeout_secs"], serde_json::json!(900));
        assert_eq!(map2["attention.executor_model"], serde_json::json!("qwen4"));
        assert_eq!(map2["attention.notify_cmd"], serde_json::json!("notify-kurt"));
        assert_eq!(map2["ambient.sources"], serde_json::json!(["hermes", "openclaw"]));

        let mut oc_patch = HashMap::new();
        oc_patch.insert("attention.executor".into(), serde_json::json!("openclaw"));
        cfg.apply_settings_patch(&oc_patch);
        assert_eq!(cfg.attention.executor, "openclaw");

        let mut ext_patch = HashMap::new();
        ext_patch.insert("sleep.window_start".into(), serde_json::json!(1));
        ext_patch.insert("sleep.window_end".into(), serde_json::json!(6));
        ext_patch.insert("attention.quiet_start".into(), serde_json::json!(23));
        ext_patch.insert("attention.quiet_end".into(), serde_json::json!(7));
        ext_patch.insert("recall.default_depth".into(), serde_json::json!("deep"));
        ext_patch.insert("recall.rerank_top_n".into(), serde_json::json!(40));
        ext_patch.insert("mastery.max_failure_ratio".into(), serde_json::json!(0.30));
        ext_patch.insert("media.vad_enabled".into(), serde_json::json!(false));
        ext_patch.insert("inference.timeout_secs".into(), serde_json::json!(30));
        ext_patch.insert("ambient.auto_extract_lessons".into(), serde_json::json!(false));
        ext_patch.insert("ambient.auto_extract_pokes".into(), serde_json::json!(false));
        ext_patch.insert("ambient.auto_extract_sim".into(), serde_json::json!(false));
        ext_patch.insert("rsi.allow_prompt_evolution".into(), serde_json::json!(false));
        ext_patch.insert("rsi.allow_verifier_synthesis".into(), serde_json::json!(false));
        ext_patch.insert("retention.inactive_years".into(), serde_json::json!(4.0));
        cfg.apply_settings_patch(&ext_patch);
        let map3 = cfg.to_settings_map();
        assert_eq!(map3["sleep.window_start"], serde_json::json!(1));
        assert_eq!(map3["sleep.window_end"], serde_json::json!(6));
        assert_eq!(map3["attention.quiet_start"], serde_json::json!(23));
        assert_eq!(map3["attention.quiet_end"], serde_json::json!(7));
        assert_eq!(map3["recall.default_depth"], serde_json::json!("deep"));
        assert_eq!(map3["recall.rerank_top_n"], serde_json::json!(40));
        assert!((map3["mastery.max_failure_ratio"].as_f64().unwrap() - 0.30).abs() < 1e-6);
        assert_eq!(map3["media.vad_enabled"], serde_json::json!(false));
        assert_eq!(map3["inference.timeout_secs"], serde_json::json!(30));
        assert_eq!(map3["ambient.auto_extract_lessons"], serde_json::json!(false));
        assert_eq!(map3["ambient.auto_extract_pokes"], serde_json::json!(false));
        assert_eq!(map3["ambient.auto_extract_sim"], serde_json::json!(false));
        assert_eq!(map3["rsi.allow_prompt_evolution"], serde_json::json!(false));
        assert_eq!(map3["rsi.allow_verifier_synthesis"], serde_json::json!(false));
        assert_eq!(map3["retention.inactive_years"], serde_json::json!(4));

        // Verify ambient learner benchmark defaults & patch roundtrips
        let def_amb = LociraConfig::default();
        assert!(def_amb.ambient.llm_distill_enabled);
        assert_eq!(def_amb.ambient.max_card_chars, 1020);
        assert!(def_amb.ambient.anti_pointer_strict);
        assert!(def_amb.ambient.capture_corrections);
        assert!(def_amb.ambient.capture_tool_lookups);
        assert!((def_amb.ambient.dedup_threshold - 0.85).abs() < 1e-9);
        assert_eq!(def_amb.ambient.protect_fresh_days, 7);
        assert!(def_amb.ambient.sources.contains(&"callosa".to_string()));

        let mut amb_patch = HashMap::new();
        amb_patch.insert("ambient.llm_distill_enabled".into(), serde_json::json!(false));
        amb_patch.insert("ambient.max_card_chars".into(), serde_json::json!(5000));
        amb_patch.insert("ambient.anti_pointer_strict".into(), serde_json::json!(false));
        amb_patch.insert("ambient.capture_corrections".into(), serde_json::json!(false));
        amb_patch.insert("ambient.capture_tool_lookups".into(), serde_json::json!(false));
        amb_patch.insert("ambient.dedup_threshold".into(), serde_json::json!(0.92));
        amb_patch.insert("ambient.protect_fresh_days".into(), serde_json::json!(14));
        cfg.apply_settings_patch(&amb_patch);
        let map4 = cfg.to_settings_map();
        assert_eq!(map4["ambient.llm_distill_enabled"], serde_json::json!(false));
        assert_eq!(map4["ambient.max_card_chars"], serde_json::json!(2400));
        assert_eq!(map4["ambient.anti_pointer_strict"], serde_json::json!(false));
        assert_eq!(map4["ambient.capture_corrections"], serde_json::json!(false));
        assert_eq!(map4["ambient.capture_tool_lookups"], serde_json::json!(false));
        assert!((map4["ambient.dedup_threshold"].as_f64().unwrap() - 0.92).abs() < 1e-9);
        assert_eq!(map4["ambient.protect_fresh_days"], serde_json::json!(14));
    }

    #[test]
    fn user_default_precedence_and_secret_scrubbing() {
        let base = std::env::temp_dir().join(format!("locira_user_def_{}", uuid::Uuid::now_v7()));
        let primary = base.join("primary");
        std::fs::create_dir_all(&primary).unwrap();

        assert!(!LociraConfig::has_user_default(&primary));
        assert_eq!(
            LociraConfig::user_default_path(&primary),
            primary.join("defaults").join("config.toml")
        );

        // Falls back to factory defaults when neither file exists
        let fallback = LociraConfig::load_effective_default(&primary).unwrap();
        assert_eq!(fallback.recall.default_token_budget, 3500);

        // Falls back to primary config.toml when no user default template exists
        let mut primary_cfg = LociraConfig::default();
        primary_cfg.recall.default_token_budget = 4100;
        primary_cfg.save_atomic(&primary.join("config.toml")).unwrap();
        let from_primary = LociraConfig::load_effective_default(&primary).unwrap();
        assert_eq!(from_primary.recall.default_token_budget, 4100);

        // User default template wins over primary config.toml and stores literal secrets separately
        let mut user_def = LociraConfig::default();
        user_def.recall.default_token_budget = 5200;
        user_def.sleep.provider = "openai".into();
        user_def.sleep.model = "gpt-4o-mini".into();
        user_def.sleep.api_key = "sk-template-secret-9999".into();
        user_def
            .save_atomic(&LociraConfig::user_default_path(&primary))
            .unwrap();
        assert!(LociraConfig::has_user_default(&primary));

        let raw_toml =
            std::fs::read_to_string(LociraConfig::user_default_path(&primary)).unwrap();
        assert!(!raw_toml.contains("sk-template-secret-9999"));
        assert!(primary.join("defaults").join("secrets.toml").is_file());
        assert!(!primary.join("secrets.toml").exists());

        let effective = LociraConfig::load_effective_default(&primary).unwrap();
        assert_eq!(effective.recall.default_token_budget, 5200);
        assert_eq!(effective.sleep.api_key, "sk-template-secret-9999");

        let _ = std::fs::remove_dir_all(&base);
    }
}
