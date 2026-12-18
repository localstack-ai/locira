mod ferro_import;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use locira_core::ambient::{discover_transcript_files, extract_ambient_signals};
use locira_core::attention::{build_poke_prompt, dispatch_poke_with_log_and_env};
use locira_core::belief::parse_as_of_timestamp;
use locira_core::brains::{resolve_brain_identity, slugify_brain_id, user_home_dir};
use locira_core::rsi::evaluate_verification_check;
use locira_core::types::{
    AttentionStatus, AutonomyLevel, BrainRegion, CapabilityTier, EdgeRel, EvidenceRequest,
    FailureClass, ItemKind, LessonScope, LessonStage, Modality, OpenSimProblemRequest, Origin,
    Outcome, RecallDepth, RecallRequest, RecordLessonRequest, RecordSimAttemptRequest,
    RememberRequest, RsiGateInput, Sensitivity, StoreTarget, TelemetryEvent,
    VerifySimAttemptRequest,
};
use locira_core::{HttpTelemetrySink, InferenceProvider, LeadResearcher, TelemetrySink};
use locira_infer_onnx::{
    benchmark_local_inference, list_model_manifest, pull_model_artifact,
    recommend_hardware_profile, verify_model_manifest, vetted_custom_models, CpuInferenceProvider,
};
use locira_mcp::{run_stdio_proxy, run_stdio_server, try_discover_live_daemon};
use locira_media::ingest_file;
use locira_server::{serve, AppState, BroadcastTelemetrySink};
use locira_store_sqlite::jsonl::{read_records_dedup, JsonlRecord};
use locira_store_sqlite::{
    create_brain_backup, export_ctxpack_full, import_ctxpack_bytes_with_trust,
    import_ctxpack_with_trust, inspect_ctxpack, inspect_ctxpack_bytes, restore_brain_backup,
    DualBrainStore,
};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::broadcast;

#[derive(Parser)]
#[command(name = "locira", version, about = "Locira — CPU-native Cognitive Multimodal Memory Engine")]
struct Cli {
    #[arg(long, global = true)]
    project: Option<PathBuf>,

    #[arg(long, global = true, help = "Override Locira brain home directory (defaults to LOCIRA_HOME_OVERRIDE / LOCIRA_HOME / ~/.locira)")]
    home: Option<PathBuf>,

    #[arg(long, global = true)]
    json: bool,

    #[arg(long, global = true, help = "Bypass running daemon proxy and open local SQLite directly")]
    direct: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum DreamCmd {
    /// Show recent Dream Lab runs
    Status,
    /// List Dream Lab proposals
    Proposals {
        #[arg(long, default_value = "pending")]
        status: String,
    },
    /// Approve a pending Dream proposal (or --all)
    Approve {
        id: Option<i64>,
        #[arg(long)]
        all: bool,
    },
    /// Reject a pending Dream proposal (or --all)
    Reject {
        id: Option<i64>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        kind: Option<String>,
    },
    /// Apply a tested repo_patch proposal
    ApplyPatch { id: i64 },
    /// Rollback a Dream run by ID
    Rollback {
        run_id: i64,
        #[arg(long)]
        permanent: bool,
    },
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize .locira/ in the project directory and register in Permanent Brain
    Init {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        tags: Option<String>,
    },
    /// Ingest an image, audio, video, or document into memory
    Ingest {
        path: PathBuf,
        #[arg(long)]
        permanent: bool,
        #[arg(long)]
        topic: Option<String>,
    },
    /// Run Lead Researcher + 7 Specialist Interns recall
    Recall {
        query: String,
        #[arg(long)]
        image: Option<PathBuf>,
        #[arg(long, default_value = "fast")]
        depth: String,
        #[arg(long, default_value_t = 0)]
        budget: usize,
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        delta: bool,
        #[arg(long)]
        include_private: bool,
        #[arg(long)]
        as_of: Option<String>,
        #[arg(long)]
        small_model: bool,
    },
    /// Manage Dream Lab runs, proposals, and rollbacks
    Dream {
        #[command(subcommand)]
        cmd: DreamCmd,
    },
    /// Remember a typed memory
    Remember {
        #[arg(long, default_value = "fact")]
        kind: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        content: String,
        #[arg(long)]
        permanent: bool,
        #[arg(long)]
        topic: Option<String>,
        #[arg(long)]
        pin: bool,
        #[arg(long = "anchor")]
        anchors: Vec<String>,
        #[arg(long)]
        origin: Option<String>,
        #[arg(long)]
        metadata_json: Option<String>,
    },
    /// Link two memory items with a typed graph edge
    Link {
        src_id: i64,
        dst_id: i64,
        #[arg(long, default_value = "relates_to")]
        rel: String,
        #[arg(long, default_value_t = 1.0)]
        weight: f64,
        #[arg(long)]
        permanent: bool,
    },
    /// Manage procedural lessons and Mastery Gate transitions
    Lesson {
        #[command(subcommand)]
        action: LessonCmd,
    },
    /// Manage cross-project references in Permanent Brain
    Projects {
        #[command(subcommand)]
        action: ProjectsCmd,
    },
    /// Launch 3D Living Brain Visualizer & Live Tuning GUI
    Ui {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8777)]
        port: u16,
        /// Expose server on LAN with mandatory 6-digit pairing authentication
        #[arg(long)]
        lan: bool,
        /// Enable native HTTPS/WSS TLS listener for Quest 3 WebXR (implies --lan)
        #[arg(long)]
        tls: bool,
        /// HTTPS/TLS listen port when --tls is enabled
        #[arg(long, default_value_t = 8778)]
        tls_port: u16,
    },
    /// Run Sleep Consolidation, Mastery Gate graduation sweep & Microglia decay
    Sleep,
    /// Explain intern routing & full score breakdown for a query
    Explain { query: String },
    /// Run CPU latency & Mastery Gate benchmark harness
    Bench {
        #[arg(long, default_value_t = 1000)]
        items: usize,
    },
    /// Export or import portable .ctxpack bundles
    Pack {
        #[command(subcommand)]
        action: PackCmd,
    },
    /// Back up the full brain (memories, media, tracts, and settings) to a .tar.gz archive
    Backup {
        /// Destination .tar.gz file path (defaults to ./locira-backup-core-<timestamp>.tar.gz)
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Restore a full brain and settings backup from a .tar.gz archive
    Restore {
        /// Input .tar.gz backup archive created by `locira backup` or the Settings UI
        archive: PathBuf,
        /// Skip creating an automatic pre-restore safety backup under ~/.locira/backups/
        #[arg(long)]
        no_safety_backup: bool,
    },
    /// Rebuild SQLite DB deterministically from memories.jsonl
    Rebuild,
    /// Run MCP server (stdio or http)
    Mcp {
        #[arg(long, default_value = "stdio")]
        transport: String,
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8777)]
        port: u16,
        /// Auto-create .locira/ when launched inside an uninitialized code project folder
        #[arg(long)]
        auto_init: bool,
        /// Force direct local SQLite mode instead of proxying to running daemon
        #[arg(long)]
        direct: bool,
    },
    /// Port memories, media, links, and settings from a running Ferro viewer API
    ImportFerro {
        #[arg(long, default_value = "http://127.0.0.1:8766")]
        url: String,
        #[arg(long)]
        permanent: bool,
        #[arg(long)]
        auto_split: bool,
        #[arg(long)]
        include_private: bool,
        #[arg(long)]
        include_media: bool,
        #[arg(long)]
        no_settings: bool,
        #[arg(long, default_value_t = 5000)]
        limit: usize,
        #[arg(long)]
        dry_run: bool,
    },
    /// Manage Locira Attention Layer ("Pokes") and autonomous agent dispatch
    Poke {
        #[command(subcommand)]
        action: PokeCmd,
    },
    /// Manage Self-Improvement Memory (SIM) root-cause problems, attempts, and predictions
    Sim {
        #[command(subcommand)]
        action: SimCmd,
    },
    /// Inspect Locira installation health, runtime ports, stores, models, and attention status
    Doctor,
    /// Manage local ONNX neural model manifest & artifacts (~/.locira/models/)
    Models {
        #[command(subcommand)]
        action: ModelsCmd,
    },
    /// Forget a memory by ID or UID (moves to Trash by default; --hard/--permanent purges all tables & thumbs)
    Forget {
        id: String,
        #[arg(long, alias = "permanent")]
        hard: bool,
        #[arg(long)]
        permanent_store: bool,
    },
    /// Inspect, restore, or purge soft-deleted memories in Trash
    Trash {
        #[command(subcommand)]
        action: TrashCmd,
    },
    /// Re-embed stored memories with the currently configured embedding provider
    Reindex {
        #[arg(long, default_value = "all")]
        store: String,
    },
    /// Bounded Continual Recursive Self-Improvement (CRSI): CPU weight tuning, 5-gate validation, pruning, rollback
    Rsi {
        #[command(subcommand)]
        action: RsiCmd,
    },
    /// Watch local AI agent transcripts passively, scrub secrets, and extract decisions, lessons & pokes
    Watch {
        #[arg(long)]
        once: bool,
        #[arg(long)]
        path: Option<PathBuf>,
        #[arg(long, default_value = "manual")]
        agent: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Show memory & skill changes between a git ref (default HEAD) and current .locira/memories.jsonl
    Diff {
        #[arg(default_value = "HEAD")]
        git_ref: String,
    },
    /// Trace origin, mastery evidence, file anchors, and git provenance of a memory item
    Blame {
        id_or_uid: String,
    },
    /// Generate a Markdown PR summary of AI memories and graduated skills learned since base_ref
    PrSummary {
        #[arg(default_value = "HEAD")]
        base_ref: String,
    },
    /// Manage opt-in Proactive Curiosity, proactivity slider, research seeds, and discoveries
    Curiosity {
        #[command(subcommand)]
        action: CuriosityCmd,
    },
    /// Inspect and curate Locira's emergent self-model (temperament, likes, dislikes, mind-changes)
    #[command(name = "self")]
    SelfModel {
        #[command(subcommand)]
        action: SelfCmd,
    },
    /// Manage multi-brain isolation registry and per-agent Hermes wiring
    Brain {
        #[command(subcommand)]
        cmd: BrainCmd,
    },
}

#[derive(Subcommand)]
enum BrainCmd {
    /// List registered brains and Hermes profile wiring
    List,
    /// Create a new isolated brain directory and optionally wire Hermes profiles
    Create {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        path: Option<String>,
        #[arg(long = "hermes-profile")]
        hermes_profiles: Vec<String>,
        #[arg(long)]
        sync_turns: Option<bool>,
        #[arg(long, default_value_t = true)]
        isolated: bool,
    },
    /// Wire one or more Hermes profiles to an existing brain
    Assign {
        id: String,
        #[arg(long = "hermes-profile")]
        hermes_profiles: Vec<String>,
        #[arg(long)]
        sync_turns: Option<bool>,
    },
    /// Unregister a non-core brain (keeps files on disk intact)
    Remove { id: String },
}

#[derive(Subcommand)]
enum CuriosityCmd {
    Status,
    Enable,
    Disable,
    Proactivity {
        value: f64,
    },
    Seed {
        question: String,
        #[arg(long)]
        topic: Option<String>,
        #[arg(long, default_value_t = 0)]
        depth: u8,
        #[arg(long)]
        permanent: bool,
    },
    Scan,
    Discoveries {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        unshared: bool,
        #[arg(long)]
        include_resolved: bool,
    },
    Verify {
        id: i64,
        #[arg(long)]
        outcome: String,
        #[arg(long)]
        note: Option<String>,
    },
    AutoValidate,
}

#[derive(Subcommand)]
enum SelfCmd {
    Show,
    Prune { id: i64 },
    Temperament { preset: String },
}

#[derive(Subcommand)]
enum ModelsCmd {
    List,
    Verify,
    Recommend,
    Bench {
        #[arg(long, default_value_t = 32)]
        samples: usize,
    },
    Pull {
        #[arg(long, default_value = "text_embed")]
        role: String,
        #[arg(long)]
        url: Option<String>,
    },
}

#[derive(Subcommand)]
enum TrashCmd {
    List {
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        permanent: bool,
    },
    Restore {
        id: String,
        #[arg(long)]
        permanent: bool,
    },
    Purge {
        #[arg(long, default_value_t = 30)]
        days: u64,
        #[arg(long)]
        permanent: bool,
    },
}

#[derive(Subcommand)]
enum RsiCmd {
    Status,
    TuneRecall {
        #[arg(long)]
        apply: bool,
    },
    GateCheck {
        #[arg(long)]
        suite: String,
        #[arg(long, default_value = "qwen4")]
        model: String,
        #[arg(long)]
        base_score: f64,
        #[arg(long)]
        cand_score: f64,
        #[arg(long)]
        base_heldout: Option<f64>,
        #[arg(long)]
        cand_heldout: Option<f64>,
        #[arg(long = "predicted")]
        predicted: Vec<String>,
        #[arg(long = "fixed")]
        fixed: Vec<String>,
        #[arg(long, default_value_t = 2.0)]
        p95_ms: f64,
        #[arg(long, default_value_t = 2)]
        passes: usize,
        #[arg(long, default_value = "brief_template")]
        surface: String,
    },
    Prune {
        #[arg(long)]
        model: String,
        #[arg(long)]
        dry_run: bool,
    },
    History {
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    Rollback {
        run_id: i64,
    },
    VerifyCheck {
        #[arg(long)]
        check: String,
        #[arg(long)]
        text: String,
    },
}

#[derive(Subcommand)]
enum PokeCmd {
    List {
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        no_scan: bool,
    },
    Scan,
    Prompt {
        #[arg(long)]
        quiet: bool,
    },
    Resolve {
        id: i64,
        #[arg(long)]
        done: bool,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        snooze: Option<f64>,
        #[arg(long)]
        note: Option<String>,
    },
    Dispatch {
        #[arg(long)]
        id: Option<i64>,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum SimCmd {
    Open {
        #[arg(long)]
        root_cause: String,
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        failure_class: Option<String>,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long)]
        permanent: bool,
    },
    Attempt {
        #[arg(long)]
        problem_id: i64,
        #[arg(long)]
        what: String,
        #[arg(long)]
        rationale: String,
        #[arg(long = "predicted")]
        predicted: Vec<String>,
        #[arg(long = "file")]
        files: Vec<String>,
        #[arg(long)]
        model_id: Option<String>,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        domain: Option<String>,
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        lesson_id: Option<i64>,
        #[arg(long)]
        permanent: bool,
    },
    Verify {
        #[arg(long)]
        attempt_id: i64,
        #[arg(long = "fixed")]
        fixed: Vec<String>,
        #[arg(long = "missed")]
        missed: Vec<String>,
        #[arg(long, default_value_t = 0)]
        passed: i64,
        #[arg(long, default_value_t = 0)]
        total: i64,
        #[arg(long)]
        accepted: bool,
        #[arg(long)]
        permanent: bool,
    },
    List {
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        status: Option<String>,
    },
    Merge {
        #[arg(long)]
        permanent: bool,
    },
}

#[derive(Subcommand)]
enum LessonCmd {
    List {
        #[arg(long)]
        permanent: bool,
    },
    Add {
        #[arg(long)]
        title: String,
        #[arg(long)]
        trigger: String,
        #[arg(long)]
        procedure: String,
        #[arg(long)]
        anti: Option<String>,
        #[arg(long)]
        verify: Option<String>,
        #[arg(long, default_value = "universal")]
        scope: String,
        #[arg(long, default_value = "cli_s1")]
        session: String,
    },
    Outcome {
        item_id: i64,
        #[arg(long)]
        success: bool,
        #[arg(long)]
        failure: bool,
        #[arg(long)]
        partial: bool,
        #[arg(long, default_value = "cli_s2")]
        session: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        verify_output: Option<String>,
    },
}

#[derive(Subcommand)]
enum ProjectsCmd {
    List,
    Link {
        src_id: i64,
        dst_id: i64,
        #[arg(long, default_value = "references_project")]
        rel: String,
    },
    /// Set trigger tags for a registered project or sub-brain
    Tag {
        /// Project UID or name
        project: String,
        /// Tags (pass multiple args or comma-separated)
        tags: Vec<String>,
    },
}

#[derive(Subcommand)]
enum PackCmd {
    Export {
        out_path: PathBuf,
        #[arg(long)]
        topic: Option<String>,
        #[arg(long)]
        graduated_only: bool,
        #[arg(long)]
        pack_id: Option<String>,
        #[arg(long)]
        domain: Option<String>,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        tags: Option<String>,
        #[arg(long = "model")]
        tested_models: Vec<String>,
    },
    Inspect {
        in_path: PathBuf,
    },
    Import {
        in_path: PathBuf,
        #[arg(long)]
        trust_pack: bool,
        #[arg(long)]
        no_reindex: bool,
    },
    /// Download/install a .ctxpack from a local path or http(s) URL as a sub-brain plugin or merge
    Install {
        /// Local .ctxpack file path or http(s):// URL
        source: String,
        /// Install mode: "sub-brain" (isolated tag-routed plugin) or "merge" (into active store)
        #[arg(long, default_value = "sub-brain")]
        mode: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        tags: Option<String>,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        trust_pack: bool,
        #[arg(long)]
        no_reindex: bool,
    },
}

fn parse_tags_csv(raw: Option<&str>) -> Vec<String> {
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

fn find_project_root_in(cwd: &Path, user_home: Option<&Path>, locira_home: Option<&Path>) -> Option<PathBuf> {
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

fn find_project_root(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    let cwd = std::env::current_dir().ok()?;
    let user_home = std::env::var_os("HOME").map(PathBuf::from);
    let locira_home = DualBrainStore::default_locira_home();
    find_project_root_in(&cwd, user_home.as_deref(), Some(&locira_home))
}

/// Walk upward from `cwd` looking for project root markers while stopping before `$HOME` or `/`.
fn find_auto_project_root(cwd: &Path, user_home: &Path) -> Option<PathBuf> {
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

fn read_runtime_telemetry_url(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let val = serde_json::from_str::<serde_json::Value>(&raw).ok()?;
    val.get("telemetry_url")
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn resolve_telemetry_url_with(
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

fn resolve_telemetry_url(locira_home: &Path, fallback: &str) -> String {
    let env_val = std::env::var("LOCIRA_TELEMETRY_URL").ok();
    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    resolve_telemetry_url_with(locira_home, env_val.as_deref(), home_dir.as_deref(), fallback)
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    let home = cli
        .home
        .clone()
        .unwrap_or_else(DualBrainStore::default_locira_home);
    let primary_home = user_home_dir().join(".locira");
    let (brain_id, brain_name) = resolve_brain_identity(&primary_home, &home);

    match cli.command {
        Commands::Init { name, summary, tags } => {
            let root = cli
                .project
                .unwrap_or_else(|| std::env::current_dir().unwrap());
            let proj_name = name.unwrap_or_else(|| {
                root.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("project")
                    .to_string()
            });
            let tag_list = parse_tags_csv(tags.as_deref());
            let store = DualBrainStore::init_project_with_tags(
                &home,
                &root,
                &proj_name,
                summary.as_deref(),
                tag_list.clone(),
            )?;
            let out = json!({
                "status": "initialized",
                "project_uid": store.project_uid,
                "project_dir": store.project_dir,
                "permanent_dir": store.permanent_dir,
                "tags": tag_list,
            });
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("Initialized Locira brain for '{proj_name}' at {}", root.display());
            }
        }
        Commands::Ingest {
            path,
            permanent,
            topic,
        } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let infer = CpuInferenceProvider::new(&home);
            let rep = ingest_file(&store, &infer, &path, permanent, topic.as_deref()).await?;
            let out = json!({
                "item_id": rep.item_id,
                "uid": rep.uid,
                "kind": rep.kind.as_str(),
                "brain_region": rep.brain_region,
                "thumb_path": rep.thumb_path,
                "phash": rep.phash,
                "chunks_created": rep.chunks_created,
            });
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "Ingested {} -> region={} id={} (chunks={})",
                    path.display(),
                    rep.brain_region,
                    rep.item_id,
                    rep.chunks_created
                );
            }
        }
        Commands::Dream { cmd } => {
            let root = find_project_root(cli.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            match cmd {
                DreamCmd::Status => {
                    let runs = store.list_dream_runs(20)?;
                    println!("{}", serde_json::to_string_pretty(&runs)?);
                }
                DreamCmd::Proposals { status } => {
                    let filter = if status == "all" { None } else { Some(status.as_str()) };
                    let props = store.list_dream_proposals(filter)?;
                    println!("{}", serde_json::to_string_pretty(&props)?);
                }
                DreamCmd::Approve { id, all } => {
                    if all {
                        let pending = store.list_dream_proposals(Some("pending"))?;
                        for p in pending {
                            let res = store.approve_dream_proposal(p.id)?;
                            println!("Approved proposal #{} ({})", res.id, res.kind);
                        }
                    } else if let Some(pid) = id {
                        let res = store.approve_dream_proposal(pid)?;
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        anyhow::bail!("Provide proposal <id> or --all");
                    }
                }
                DreamCmd::Reject { id, all, kind } => {
                    if all {
                        let count = store.reject_all_pending_dream_proposals(kind.as_deref())?;
                        println!("Rejected {} pending proposal(s)", count);
                    } else if let Some(pid) = id {
                        let res = store.reject_dream_proposal(pid)?;
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        anyhow::bail!("Provide proposal <id> or --all");
                    }
                }
                DreamCmd::ApplyPatch { id } => {
                    let res = store.apply_dream_repo_patch(id)?;
                    println!("{}", serde_json::to_string_pretty(&res)?);
                }
                DreamCmd::Rollback { run_id, permanent } => {
                    let target = if permanent {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let count = store.rollback_dream_run(target, run_id)?;
                    println!("Rolled back dream run #{} ({} rows affected)", run_id, count);
                }
            }
        }
        Commands::Remember {
            kind,
            title,
            content,
            permanent,
            topic,
            pin,
            anchors,
            origin,
            metadata_json,
        } => {
            if !cli.direct {
                if let Some(ep) = try_discover_live_daemon(&home).await {
                    let client = reqwest::Client::new();
                    let payload = json!({
                        "kind": kind,
                        "title": title,
                        "content": content,
                        "permanent": permanent,
                        "topic_path": topic,
                        "pinned": pin,
                        "file_anchors": anchors,
                        "origin": origin,
                        "metadata_json": metadata_json.as_deref().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()),
                    });
                    let mut req = client.post(format!("{}/v1/remember", ep.url)).json(&payload);
                    if let Some(tok) = ep.proxy_token.as_deref() {
                        req = req.header("x-locira-proxy-token", tok);
                    }
                    if let Ok(resp) = req.send().await {
                        if resp.status().is_success() {
                            if let Ok(out) = resp.json::<serde_json::Value>().await {
                                if cli.json {
                                    println!("{}", serde_json::to_string_pretty(&out)?);
                                } else {
                                    println!(
                                        "Remembered #{} ({}) in {} [via daemon]",
                                        out["id"], out["brain_region"], out["store"]
                                    );
                                }
                                return Ok(());
                            }
                        }
                    }
                }
            }
            let root = find_project_root(cli.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = CpuInferenceProvider::new(&home);
            let vt = infer
                .embed_text_batch(&[format!("{title} {content}").as_str()])
                .await
                .ok()
                .and_then(|mut v| v.pop());
            let k = ItemKind::from_str(&kind).unwrap_or(ItemKind::Fact);
            let parsed_origin = origin
                .as_deref()
                .and_then(Origin::from_str)
                .unwrap_or(Origin::UserExplicit);
            let (target, id, uid, region) = store.remember(
                &RememberRequest {
                    kind: k,
                    modality: Modality::Text,
                    origin: parsed_origin,
                    title: title.clone(),
                    content,
                    permanent,
                    topic_path: topic,
                    project_uid: None,
                    agent_id: None,
                    branch: None,
                    pinned: pin,
                    ephemeral: false,
                    event_time: None,
                    expires_at: None,
                    sensitivity: Sensitivity::Normal,
                    file_anchors: anchors,
                    region_override: None,
                    metadata_json,
                },
                vt.as_ref(),
                None,
            )?;
            let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
            let tel = HttpTelemetrySink::from_url(&tel_url);
            let proj_uid = if target == StoreTarget::Project {
                store.project_uid.clone()
            } else {
                None
            };
            let proj_name = if target == StoreTarget::Project {
                store.project_display_name()
            } else {
                None
            };
            tel.emit(TelemetryEvent::MemoryCreated {
                item_id: id,
                brain_region: region,
                title,
                brain_id: Some(brain_id.clone()),
                brain_name: Some(brain_name.clone()),
                item_uid: Some(uid.clone()),
                store_target: Some(target.as_str().to_string()),
                project_uid: proj_uid,
                project_name: proj_name,
            })
            .await;

            let out = json!({ "id": id, "uid": uid, "store": target, "brain_region": region.as_str() });
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("Saved memory #{id} in region={} ({:?})", region.as_str(), target);
            }
        }
        Commands::Link {
            src_id,
            dst_id,
            rel,
            weight,
            permanent,
        } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let norm_rel = rel.trim().to_ascii_lowercase();
            let edge_rel = EdgeRel::from_str(&norm_rel).ok_or_else(|| {
                anyhow::anyhow!(
                    "Invalid --rel '{}'. Expected one of: relates_to, caused_by, fixes, depicts, part_of, supports, contradicts, supersedes, same_event, similar_to, references_project, graduated_from",
                    rel
                )
            })?;
            let target = if permanent || store.project_db.is_none() {
                StoreTarget::Permanent
            } else {
                StoreTarget::Project
            };
            let w = weight.clamp(0.0, 1.0);
            let edge_id = store.link_items(target, src_id, dst_id, edge_rel, w, "curated")?;
            let out = json!({
                "ok": true,
                "edge_id": edge_id,
                "src_id": src_id,
                "dst_id": dst_id,
                "rel": edge_rel.as_str(),
                "weight": w,
                "store": target.as_str(),
            });
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "Linked #{src_id} --[{}]--> #{dst_id} (edge #{edge_id}, weight={w:.2}, store={})",
                    edge_rel.as_str(),
                    target.as_str()
                );
            }
        }
        Commands::Recall {
            query,
            image,
            depth,
            budget,
            session,
            delta,
            include_private,
            as_of,
            small_model,
        } => {
            let root = find_project_root(cli.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let cfg = store.config.read().clone();
            let infer = Arc::new(CpuInferenceProvider::with_config(&home, cfg.inference.clone()));
            let tel_url = resolve_telemetry_url(&home, &cfg.runtime.ui_telemetry_url);
            let tel = Arc::new(HttpTelemetrySink::from_url(&tel_url));
            let researcher = LeadResearcher::new(store, infer, cfg).with_telemetry(tel);
            let as_of_ts = as_of
                .as_deref()
                .map(parse_as_of_timestamp)
                .transpose()?;
            let brief = researcher
                .recall(&RecallRequest {
                    query,
                    image_path: image.map(|p| p.display().to_string()),
                    intent_override: None,
                    depth: if depth == "deep" {
                        RecallDepth::Deep
                    } else {
                        RecallDepth::Fast
                    },
                    token_budget: budget,
                    session_id: session,
                    delta,
                    include_cross_project: true,
                    include_private,
                    include_history: false,
                    source_label: Some("cli".into()),
                    as_of: as_of_ts,
                    small_model_safe: small_model,
                })
                .await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&brief)?);
            } else {
                println!(
                    "Intent: {} | Total: {:.2} ms | Playbooks: {} | Memories: {}",
                    brief.intent,
                    brief.timing_ms.total_ms,
                    brief.playbooks_and_rules.len(),
                    brief.memories.len()
                );
                for pb in &brief.playbooks_and_rules {
                    println!(
                        "  [PLAYBOOK {:?} | {}] {} -> {}",
                        pb.stage, pb.brain_region.as_str(), pb.title, pb.procedure_text
                    );
                }
                for m in &brief.memories {
                    println!(
                        "  [{:.3} | {} | {:?}] {}: {}",
                        m.score,
                        m.brain_region.as_str(),
                        m.interns,
                        m.title,
                        m.content
                    );
                }
            }
        }
        Commands::Explain { query } => {
            let root = find_project_root(cli.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = Arc::new(CpuInferenceProvider::new(&home));
            let cfg = store.config.read().clone();
            let tel_url = resolve_telemetry_url(&home, &cfg.runtime.ui_telemetry_url);
            let tel = Arc::new(HttpTelemetrySink::from_url(&tel_url));
            let researcher = LeadResearcher::new(store, infer, cfg).with_telemetry(tel);
            let brief = researcher
                .recall(&RecallRequest {
                    query,
                    ..Default::default()
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&brief)?);
        }
        Commands::Lesson { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = CpuInferenceProvider::new(&home);
            match action {
                LessonCmd::List { permanent } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let list = store.list_lessons(target)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else {
                        for (it, l) in list {
                            println!(
                                "#{} [{:?} | {:?}] {} (wins={}, fails={}, sessions={}, trust={:.2})",
                                it.id,
                                l.stage,
                                it.brain_region,
                                it.title,
                                l.success_count,
                                l.failure_count,
                                l.distinct_sessions,
                                it.trust_score
                            );
                        }
                    }
                }
                LessonCmd::Add {
                    title,
                    trigger,
                    procedure,
                    anti,
                    verify,
                    scope,
                    session,
                } => {
                    let vt = infer
                        .embed_text_batch(&[format!("{title} {trigger} {procedure}").as_str()])
                        .await
                        .ok()
                        .and_then(|mut v| v.pop());
                    let sc = if scope == "universal" {
                        LessonScope::Universal
                    } else {
                        LessonScope::Project
                    };
                    let (target, id, uid, stage) = store.record_lesson(
                        &RecordLessonRequest {
                            title: title.clone(),
                            trigger_pattern: trigger,
                            procedure_text: procedure,
                            anti_pattern: anti,
                            verification_check: verify,
                            scope: sc,
                            topic_path: None,
                            session_id: session,
                            initial_outcome: Outcome::Success,
                        },
                        vt.as_ref(),
                    )?;
                    let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
                    let tel = HttpTelemetrySink::from_url(&tel_url);
                    let proj_uid = if target == StoreTarget::Project {
                        store.project_uid.clone()
                    } else {
                        None
                    };
                    let proj_name = if target == StoreTarget::Project {
                        store.project_display_name()
                    } else {
                        None
                    };
                    tel.emit(TelemetryEvent::MemoryCreated {
                        item_id: id,
                        brain_region: BrainRegion::Hippocampus,
                        title,
                        brain_id: Some(brain_id.clone()),
                        brain_name: Some(brain_name.clone()),
                        item_uid: Some(uid.clone()),
                        store_target: Some(target.as_str().to_string()),
                        project_uid: proj_uid,
                        project_name: proj_name,
                    })
                    .await;
                    let out = json!({ "id": id, "uid": uid, "store": target, "stage": stage.as_str(), "success_count": 1 });
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&out)?);
                    } else {
                        println!("Recorded lesson #{id} as {:?} (1/3 toward Permanent)", stage);
                    }
                }
                LessonCmd::Outcome {
                    item_id,
                    success,
                    failure,
                    partial,
                    session,
                    note,
                    verify_output,
                } => {
                    let outcome = if failure {
                        Outcome::Failure
                    } else if partial {
                        Outcome::Partial
                    } else if success {
                        Outcome::Success
                    } else {
                        Outcome::Partial
                    };
                    let target = if store.project_db.is_some() {
                        StoreTarget::Project
                    } else {
                        StoreTarget::Permanent
                    };
                    let tr = locira_core::traits::StorageBackend::record_evidence(
                        store.as_ref(),
                        EvidenceRequest {
                            item_id,
                            store: target,
                            session_id: session,
                            outcome,
                            note,
                            verify_output,
                        },
                    )
                    .await?;
                    if tr.quarantined || tr.graduated_to_permanent || tr.new_stage != tr.old_stage {
                        let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
                        let tel = HttpTelemetrySink::from_url(&tel_url);
                        let ev = if tr.quarantined {
                            TelemetryEvent::MemoryQuarantined {
                                item_id: tr.item_id,
                                reason: "repeated failure".into(),
                            }
                        } else {
                            TelemetryEvent::ConsolidationMigrate {
                                item_id: tr.item_id,
                                from_region: BrainRegion::Hippocampus,
                                to_region: tr.brain_region,
                                stage: tr.new_stage,
                            }
                        };
                        tel.emit(ev).await;
                    }
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&tr)?);
                    } else {
                        println!(
                            "Lesson #{} -> stage={:?} region={} trust={:.2} wins={} graduated={}",
                            tr.item_id,
                            tr.new_stage,
                            tr.brain_region.as_str(),
                            tr.trust_score,
                            tr.success_count,
                            tr.graduated_to_permanent
                        );
                    }
                }
            }
        }
        Commands::Projects { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                ProjectsCmd::List => {
                    let list = store.list_projects()?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else {
                        for p in list {
                            println!("{} ({}) -> {}", p.name, p.uid, p.root_path);
                        }
                    }
                }
                ProjectsCmd::Link { src_id, dst_id, rel } => {
                    let target = if store.project_db.is_some() {
                        StoreTarget::Project
                    } else {
                        StoreTarget::Permanent
                    };
                    let edge_rel = EdgeRel::from_str(&rel).unwrap_or(EdgeRel::ReferencesProject);
                    let id = store.link_items(target, src_id, dst_id, edge_rel, 1.0, "curated")?;
                    println!("{}", json!({ "edge_id": id }));
                }
                ProjectsCmd::Tag { project, tags } => {
                    let mut parsed = Vec::new();
                    for raw in &tags {
                        for t in parse_tags_csv(Some(raw.as_str())) {
                            if !parsed.iter().any(|x: &String| x.eq_ignore_ascii_case(&t)) {
                                parsed.push(t);
                            }
                        }
                    }
                    let updated = store.update_project_tags(&project, &parsed)?;
                    if !updated {
                        anyhow::bail!("Project '{project}' not found");
                    }
                    println!("{}", json!({ "ok": true, "project": project, "tags": parsed }));
                }
            }
        }
        Commands::Sleep => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let cfg = store.config.read().clone();
            let infer = CpuInferenceProvider::with_config(&home, cfg.inference.clone());
            let (rep, _, _) = store
                .run_sleep_consolidation_with_infer(Some(&infer))
                .await?;
            if rep.items_reclassified > 0
                || rep.lessons_graduated > 0
                || rep.duplicates_merged > 0
                || rep.links_created > 0
            {
                let tel_url = resolve_telemetry_url(&home, &store.config.read().runtime.ui_telemetry_url);
                let tel = HttpTelemetrySink::from_url(&tel_url);
                tel.emit(TelemetryEvent::ConsolidationMigrate {
                    item_id: 0,
                    from_region: BrainRegion::Hippocampus,
                    to_region: BrainRegion::BasalGanglia,
                    stage: LessonStage::Graduated,
                })
                .await;
            }
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Sleep complete ({}/{}): reclassified={}, links_created={}, dupes={}, graduated={}, llm_items={}, llm_lessons={}, llm_facts={}, anchors_checked={}, anchors_changed={}, pruned={}",
                    rep.sleep_provider,
                    rep.sleep_model,
                    rep.items_reclassified,
                    rep.links_created,
                    rep.duplicates_merged,
                    rep.lessons_graduated,
                    rep.llm_items_processed,
                    rep.llm_lessons_extracted,
                    rep.llm_facts_extracted,
                    rep.anchors_checked,
                    rep.anchors_changed,
                    rep.items_pruned
                );
                if let Some(ref w) = rep.sleep_warning {
                    eprintln!("Warning: {w}");
                }
            }
        }
        Commands::Rebuild => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let count = store.rebuild_project_from_jsonl()?;
            println!("{}", json!({ "rebuilt_items": count }));
        }
        Commands::Pack { action } => {
            let root = find_project_root(cli.project.as_deref());
            match action {
                PackCmd::Export {
                    out_path,
                    topic,
                    graduated_only,
                    pack_id,
                    domain,
                    summary,
                    tags,
                    tested_models,
                } => {
                    let store = DualBrainStore::open(&home, root.as_deref())?;
                    let tag_list = parse_tags_csv(tags.as_deref());
                    let rep = export_ctxpack_full(
                        &store,
                        &out_path,
                        topic.as_deref(),
                        graduated_only,
                        pack_id.as_deref(),
                        domain.as_deref(),
                        summary.as_deref(),
                        tag_list,
                        tested_models,
                    )?;
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                }
                PackCmd::Inspect { in_path } => {
                    let rep = inspect_ctxpack(&in_path)?;
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                }
                PackCmd::Import {
                    in_path,
                    trust_pack,
                    no_reindex,
                } => {
                    let store = DualBrainStore::open(&home, root.as_deref())?;
                    let rep = import_ctxpack_with_trust(&store, &in_path, trust_pack)?;
                    let mut reindexed = 0usize;
                    if !no_reindex && rep.imported > 0 {
                        let cfg = store.config.read().clone();
                        let infer = CpuInferenceProvider::with_config(&home, cfg.inference.clone());
                        let target = if store.project_db.is_some() {
                            Some(StoreTarget::Project)
                        } else {
                            Some(StoreTarget::Permanent)
                        };
                        let rx = store
                            .reindex_embeddings(target, &infer, &cfg.inference.embed_model)
                            .await?;
                        reindexed = rx.permanent_reindexed + rx.project_reindexed;
                    }
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "imported": rep.imported,
                            "skipped": rep.skipped,
                            "reindexed": reindexed,
                        }))?
                    );
                }
                PackCmd::Install {
                    source,
                    mode,
                    name,
                    tags,
                    summary,
                    trust_pack,
                    no_reindex,
                } => {
                    let src_trimmed = source.trim();
                    let bytes = if src_trimmed.starts_with("http://")
                        || src_trimmed.starts_with("https://")
                    {
                        let client = reqwest::Client::builder()
                            .timeout(std::time::Duration::from_secs(120))
                            .build()?;
                        client
                            .get(src_trimmed)
                            .send()
                            .await?
                            .error_for_status()?
                            .bytes()
                            .await?
                            .to_vec()
                    } else {
                        std::fs::read(src_trimmed)?
                    };

                    let inspected = inspect_ctxpack_bytes(&bytes)?;
                    if !inspected.checksum_valid {
                        anyhow::bail!("ctxpack checksum mismatch");
                    }

                    let eff_mode = mode.trim().to_ascii_lowercase();
                    if eff_mode == "merge" {
                        let store = DualBrainStore::open(&home, root.as_deref())?;
                        let (rep, manifest) =
                            import_ctxpack_bytes_with_trust(&store, &bytes, trust_pack)?;
                        let mut reindexed = 0usize;
                        if !no_reindex && rep.imported > 0 {
                            let cfg = store.config.read().clone();
                            let infer =
                                CpuInferenceProvider::with_config(&home, cfg.inference.clone());
                            let target = if store.project_db.is_some() {
                                Some(StoreTarget::Project)
                            } else {
                                Some(StoreTarget::Permanent)
                            };
                            let rx = store
                                .reindex_embeddings(target, &infer, &cfg.inference.embed_model)
                                .await?;
                            reindexed = rx.permanent_reindexed + rx.project_reindexed;
                        }
                        let out = json!({
                            "ok": true,
                            "mode": "merge",
                            "pack_id": manifest.pack_id,
                            "imported": rep.imported,
                            "skipped": rep.skipped,
                            "reindexed": reindexed,
                        });
                        println!("{}", serde_json::to_string_pretty(&out)?);
                    } else if eff_mode == "sub-brain" || eff_mode == "subbrain" {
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
                        let slug = slugify_brain_id(raw_slug)?;

                        let mut tag_list = parse_tags_csv(tags.as_deref());
                        if tag_list.is_empty() {
                            tag_list = inspected.manifest.tags.clone();
                        }
                        if !tag_list.iter().any(|t| t.eq_ignore_ascii_case(&slug)) {
                            tag_list.insert(0, slug.clone());
                        }
                        let eff_summary = summary
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                            .or_else(|| inspected.manifest.summary.clone())
                            .unwrap_or_else(|| format!("Sub-brain plugin: {slug}"));

                        let sub_dir = home.join("sub-brains").join(&slug);
                        std::fs::create_dir_all(&sub_dir)?;
                        let sub_store = DualBrainStore::init_project_with_tags(
                            &home,
                            &sub_dir,
                            &slug,
                            Some(&eff_summary),
                            tag_list.clone(),
                        )?;
                        let (rep, manifest) =
                            import_ctxpack_bytes_with_trust(&sub_store, &bytes, trust_pack)?;
                        let mut reindexed = 0usize;
                        if !no_reindex && rep.imported > 0 {
                            let cfg = sub_store.config.read().clone();
                            let infer =
                                CpuInferenceProvider::with_config(&home, cfg.inference.clone());
                            let rx = sub_store
                                .reindex_embeddings(
                                    Some(StoreTarget::Project),
                                    &infer,
                                    &cfg.inference.embed_model,
                                )
                                .await?;
                            reindexed = rx.project_reindexed;
                        }
                        let out = json!({
                            "ok": true,
                            "mode": "sub-brain",
                            "pack_id": manifest.pack_id,
                            "slug": slug,
                            "project_uid": sub_store.project_uid,
                            "sub_brain_path": sub_dir.display().to_string(),
                            "tags": tag_list,
                            "imported": rep.imported,
                            "skipped": rep.skipped,
                            "reindexed": reindexed,
                        });
                        println!("{}", serde_json::to_string_pretty(&out)?);
                    } else {
                        anyhow::bail!("Unknown install mode '{mode}' (expected 'sub-brain' or 'merge')");
                    }
                }
            }
        }
        Commands::Backup { out } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let res = create_brain_backup(&store, "core", None)?;
            let out_path = out.unwrap_or_else(|| PathBuf::from(&res.filename));
            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            std::fs::write(&out_path, &res.bytes)?;
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "path": out_path.display().to_string(),
                        "bytes": res.bytes.len(),
                        "manifest": res.manifest,
                    }))?
                );
            } else {
                println!(
                    "Saved full backup to {} ({} bytes · {} memories · {} tracts · {} media files)",
                    out_path.display(),
                    res.bytes.len(),
                    res.manifest.item_count,
                    res.manifest.link_count,
                    res.manifest.media_files
                );
            }
        }
        Commands::Restore {
            archive,
            no_safety_backup,
        } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let bytes = std::fs::read(&archive)?;
            let report = restore_brain_backup(&store, &bytes, !no_safety_backup)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Restored {} file(s): {} memories · {} tracts · {} media files (project_restored={})",
                    report.restored_files,
                    report.permanent_items,
                    report.links,
                    report.media_files,
                    report.project_restored
                );
                if let Some(sb) = report.safety_backup_path {
                    println!("Safety backup saved at: {sb}");
                }
                if let Some(note) = report.project_note {
                    println!("Note: {note}");
                }
            }
        }
        Commands::Ui {
            host,
            port,
            lan,
            tls,
            tls_port,
        } => {
            let root = find_project_root(cli.project.as_deref());
            let store = Arc::new(DualBrainStore::open(&home, root.as_deref())?);
            let infer = Arc::new(CpuInferenceProvider::new(&home));
            let (tx, _rx) = broadcast::channel(1024);
            let tel: Arc<dyn TelemetrySink> = Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
            let researcher = Arc::new(
                LeadResearcher::new(store.clone(), infer, store.config.read().clone())
                    .with_telemetry(tel.clone()),
            );
            locira_server::serve_with_options(
                &host,
                port,
                AppState {
                    store,
                    researcher,
                    telemetry_tx: tx,
                    telemetry_sink: tel,
                },
                locira_server::ServeOptions {
                    lan,
                    tls,
                    tls_port,
                },
            )
            .await?;
        }
        Commands::Mcp {
            transport,
            host,
            port,
            auto_init,
            direct,
        } => {
            if transport != "http" && !cli.direct && !direct {
                if let Some(ep) = try_discover_live_daemon(&home).await {
                    run_stdio_proxy(&ep.mcp_url, ep.proxy_token.as_deref()).await?;
                    return Ok(());
                }
            }
            let mut root = find_project_root(cli.project.as_deref());
            let store = if let Some(ref existing_root) = root {
                Arc::new(DualBrainStore::open(&home, Some(existing_root.as_path()))?)
            } else if auto_init {
                let cwd = std::env::current_dir()?;
                let user_home = std::env::var("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("/"));
                if let Some(detected) = find_auto_project_root(&cwd, &user_home) {
                    let pname = detected
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("project")
                        .to_string();
                    root = Some(detected.clone());
                    Arc::new(DualBrainStore::init_project(&home, &detected, &pname, None)?)
                } else {
                    Arc::new(DualBrainStore::open(&home, None)?)
                }
            } else {
                Arc::new(DualBrainStore::open(&home, root.as_deref())?)
            };
            let _ = &root;
            let infer = Arc::new(CpuInferenceProvider::new(&home));
            let cfg = store.config.read().clone();
            if transport == "http" {
                let (tx, _rx) = broadcast::channel(1024);
                let tel: Arc<dyn TelemetrySink> =
                    Arc::new(BroadcastTelemetrySink { tx: tx.clone() });
                let researcher = Arc::new(
                    LeadResearcher::new(store.clone(), infer, cfg).with_telemetry(tel.clone()),
                );
                serve(
                    &host,
                    port,
                    AppState {
                        store,
                        researcher,
                        telemetry_tx: tx,
                        telemetry_sink: tel,
                    },
                )
                .await?;
            } else {
                let tel_url = resolve_telemetry_url(&home, &cfg.runtime.ui_telemetry_url);
                let tel: Arc<dyn TelemetrySink> = Arc::new(HttpTelemetrySink::from_url(&tel_url));
                let researcher = Arc::new(
                    LeadResearcher::new(store.clone(), infer, cfg).with_telemetry(tel.clone()),
                );
                run_stdio_server(store, researcher, tel).await?;
            }
        }
        Commands::Bench { items } => {
            let report = run_cpu_benchmark(items).await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Bench ({} items): ingest_total={:.1}ms | recall_p50={:.2}ms | recall_p95={:.2}ms | mastery_graduated={} | delta_saved_tokens={}",
                    report["items"],
                    report["ingest_ms"],
                    report["recall_p50_ms"],
                    report["recall_p95_ms"],
                    report["mastery_graduated"],
                    report["delta_saved_tokens"]
                );
            }
        }
        Commands::ImportFerro {
            url,
            permanent,
            auto_split,
            include_private,
            include_media,
            no_settings,
            limit,
            dry_run,
        } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let infer = CpuInferenceProvider::new(&home);
            let rep = ferro_import::import_from_ferro(
                &store,
                &infer,
                &ferro_import::FerroImportOptions {
                    url,
                    permanent,
                    auto_split,
                    include_private,
                    include_media,
                    sync_settings: !no_settings,
                    limit,
                    dry_run,
                },
            )
            .await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Imported {} Ferro memories (fetched={}, skipped_existing={}, skipped_secrets={}, media={}, links={}, settings_synced={})",
                    rep.imported_items,
                    rep.fetched_items,
                    rep.skipped_existing,
                    rep.skipped_secrets,
                    rep.media_downloaded,
                    rep.links_imported,
                    rep.settings_synced
                );
                println!("Brain regions: {:?}", rep.by_region);
            }
        }
        Commands::Poke { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                PokeCmd::List { status, no_scan } => {
                    if !no_scan {
                        let _ = store.scan_attention_pokes();
                    }
                    let pokes = match status.as_deref() {
                        None => {
                            let mut combined = store.list_attention_pokes(Some("in_flight"), 50)?;
                            let due = store.pending_attention_pokes(50, false, false)?;
                            for p in due {
                                if !combined.iter().any(|existing| existing.id == p.id) {
                                    combined.push(p);
                                }
                            }
                            combined
                        }
                        Some("due") => store.pending_attention_pokes(50, false, false)?,
                        Some(st) => store.list_attention_pokes(Some(st), 50)?,
                    };
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&pokes)?);
                    } else if pokes.is_empty() {
                        println!("No due attention pokes.");
                    } else {
                        for p in pokes {
                            println!(
                                "#{} [{:?} | score={:.2} | {:?}] {}",
                                p.id, p.kind, p.score, p.status, p.title
                            );
                        }
                    }
                }
                PokeCmd::Scan => {
                    let upserted = store.scan_attention_pokes()?;
                    let due = store.pending_attention_pokes(20, false, false)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "scanned_upserted": upserted, "due": due }))?);
                    } else {
                        println!("Scanned attention sources: upserted={upserted}, due={}", due.len());
                    }
                }
                PokeCmd::Prompt { quiet } => {
                    let _ = store.scan_attention_pokes();
                    let due = store.pending_attention_pokes(3, true, false)?;
                    if !due.is_empty() {
                        let att_cfg = store.config.read().attention.clone();
                        let auto = AutonomyLevel::from_str(&att_cfg.default_autonomy);
                        for p in &due {
                            println!("{}", build_poke_prompt(p, auto));
                        }
                    } else if !quiet {
                        println!("No due Locira attention pokes.");
                    }
                }
                PokeCmd::Resolve {
                    id,
                    done,
                    status,
                    snooze,
                    note,
                } => {
                    let mut effective_snooze = snooze;
                    let st = if let Some(ref raw_status) = status {
                        match raw_status.trim().to_ascii_lowercase().as_str() {
                            "done" | "resolved" => AttentionStatus::Done,
                            "snooze" | "snoozed" => {
                                if effective_snooze.is_none() {
                                    effective_snooze = Some(1.0);
                                }
                                AttentionStatus::Snoozed
                            }
                            other => anyhow::bail!(
                                "invalid --status '{}'; expected 'done' or 'snoozed'",
                                other
                            ),
                        }
                    } else if effective_snooze.is_some() {
                        AttentionStatus::Snoozed
                    } else {
                        let _ = done;
                        AttentionStatus::Done
                    };
                    let item = store
                        .resolve_attention_poke(id, st, effective_snooze, note.as_deref())
                        .with_context(|| format!("brain home={}", store.locira_home.display()))?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&item)?);
                    } else {
                        println!("Poke #{} -> {:?}", item.id, item.status);
                    }
                }
                PokeCmd::Dispatch { id, dry_run } => {
                    let _ = store.scan_attention_pokes();
                    let att_cfg = store.config.read().attention.clone();
                    let target = if let Some(pid) = id {
                        store
                            .list_attention_pokes(Some("all"), 200)?
                            .into_iter()
                            .find(|p| p.id == pid)
                    } else {
                        store
                            .pending_attention_pokes(1, false, false)?
                            .into_iter()
                            .next()
                    };
                    let Some(item) = target else {
                        anyhow::bail!("No matching due attention poke found.");
                    };
                    if !dry_run && !store.mark_attention_in_flight(item.id)? {
                        anyhow::bail!("Poke #{} is already in_flight or reached max_attempts", item.id);
                    }
                    let home_str = store.locira_home.to_string_lossy().into_owned();
                    let mut extra_env = vec![
                        ("LOCIRA_HOME".to_string(), home_str.clone()),
                        ("LOCIRA_HOME_OVERRIDE".to_string(), home_str),
                    ];
                    if let Some(ref pdir) = store.project_dir {
                        let proot = if pdir.file_name().and_then(|s| s.to_str()) == Some(".locira") {
                            pdir.parent().unwrap_or(pdir)
                        } else {
                            pdir.as_path()
                        };
                        let pstr = proot.to_string_lossy().into_owned();
                        extra_env.push(("LOCIRA_PROJECT_ROOT".to_string(), pstr.clone()));
                        extra_env.push(("LOCIRA_PROJECT_ROOT_OVERRIDE".to_string(), pstr));
                    }
                    let res =
                        dispatch_poke_with_log_and_env(&item, &att_cfg, dry_run, None, Some(&extra_env))
                            .await;
                    if !dry_run {
                        let _ = store.finish_attention_dispatch(item.id, &res);
                    }
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        println!(
                            "Dispatch poke #{} (executor={}, autonomy={}, dry_run={}, launched={}): {}",
                            res.poke_id,
                            res.executor,
                            res.autonomy.as_str(),
                            res.dry_run,
                            res.launched,
                            res.command_preview
                        );
                    }
                }
            }
        }
        Commands::Sim { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                SimCmd::Open {
                    root_cause,
                    session,
                    failure_class,
                    tier,
                    permanent,
                } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let rec = store.open_sim_problem(
                        target,
                        OpenSimProblemRequest {
                            root_cause,
                            opened_session: session,
                            opened_project: None,
                            failure_class: failure_class.as_deref().map(FailureClass::from_str),
                            capability_tier: tier.as_deref().map(CapabilityTier::from_str),
                        },
                    )?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&rec)?);
                    } else {
                        println!("SIM {} (#{}) [{}]: {}", rec.problem.code, rec.problem.id, rec.problem.status.as_str(), rec.problem.root_cause);
                    }
                }
                SimCmd::Attempt {
                    problem_id,
                    what,
                    rationale,
                    predicted,
                    files,
                    model_id,
                    provider,
                    domain,
                    session,
                    lesson_id,
                    permanent,
                } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let att = store.record_sim_attempt(
                        target,
                        RecordSimAttemptRequest {
                            problem_id,
                            lesson_id,
                            session_id: session,
                            model_id,
                            provider,
                            domain,
                            what,
                            rationale,
                            files,
                            predicted,
                        },
                    )?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&att)?);
                    } else {
                        println!("SIM attempt #{} recorded under problem #{}", att.id, att.problem_id);
                    }
                }
                SimCmd::Verify {
                    attempt_id,
                    fixed,
                    missed,
                    passed,
                    total,
                    accepted,
                    permanent,
                } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let (att, st) = store.verify_sim_attempt(
                        target,
                        VerifySimAttemptRequest {
                            attempt_id,
                            fixed,
                            missed,
                            passed,
                            total,
                            accepted,
                        },
                    )?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "attempt": att, "problem_status": st.as_str() }))?);
                    } else {
                        println!(
                            "SIM attempt #{} verified ({}/{} passed, accepted={}, problem_status={})",
                            att.id, att.passed, att.total, att.accepted, st.as_str()
                        );
                    }
                }
                SimCmd::List { query, status } => {
                    let list = store.list_sim_problems(None, query.as_deref(), status.as_deref(), 50)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else if list.is_empty() {
                        println!("No matching SIM problems.");
                    } else {
                        for r in list {
                            println!(
                                "{} (#{}) [{}] ({} attempts): {}",
                                r.problem.code,
                                r.problem.id,
                                r.problem.status.as_str(),
                                r.attempts.len(),
                                r.problem.root_cause
                            );
                        }
                    }
                }
                SimCmd::Merge { permanent } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let rep = store.merge_duplicate_sim_problems(target)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!("Merged {} duplicate SIM problems.", rep.duplicates_merged);
                    }
                }
            }
        }
        Commands::Doctor => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let stats = store.viewer_stats()?;
            let cfg = store.config.read().clone();
            let ui_rt: Option<serde_json::Value> = std::fs::read_to_string(home.join("ui-runtime.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok());
            let _ = store.scan_attention_pokes();
            let due_pokes = store.pending_attention_pokes(10, false, false).unwrap_or_default();
            let open_sim = store.list_sim_problems(None, None, Some("open"), 20).unwrap_or_default();
            let models_rep = verify_model_manifest(&home).ok();
            let onnx_disabled = std::env::var("LOCIRA_DISABLE_ONNX").ok().as_deref() == Some("1");
            let onnx_active = !onnx_disabled
                && models_rep
                    .as_ref()
                    .map(|m| m.ready_count >= 2)
                    .unwrap_or(false);
            let rsi_runs = store.list_rsi_runs(5).unwrap_or_default();

            let doc = json!({
                "ok": true,
                "version": env!("CARGO_PKG_VERSION"),
                "locira_home": home.display().to_string(),
                "config_path": home.join("config.toml").display().to_string(),
                "project_root": root.as_ref().map(|p| p.display().to_string()),
                "stats": stats,
                "sleep": {
                    "provider": cfg.sleep.provider,
                    "model": cfg.sleep.model,
                    "api_base": cfg.sleep.effective_api_base(),
                    "api_key_set": cfg.sleep.resolve_api_key().is_some(),
                },
                "inference": {
                    "provider": cfg.inference.provider,
                    "embed_model": cfg.inference.embed_model,
                    "models_ready": models_rep.as_ref().map(|m| m.ready_count).unwrap_or(0),
                    "onnx_active": onnx_active,
                },
                "attention": {
                    "enabled": cfg.attention.enabled,
                    "default_autonomy": cfg.attention.default_autonomy,
                    "executor": cfg.attention.executor,
                    "due_pokes_count": due_pokes.len(),
                },
                "sim": {
                    "open_problems_count": open_sim.len(),
                },
                "rsi": {
                    "enabled": cfg.rsi.enabled,
                    "recent_runs": rsi_runs.len(),
                },
                "ui_runtime": ui_rt,
            });
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&doc)?);
            } else {
                println!("Locira Doctor v{}", env!("CARGO_PKG_VERSION"));
                println!("  Home:      {}", home.display());
                println!("  Project:   {}", root.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(Permanent Brain only)".into()));
                println!("  Memories:  {} items, {} links", stats.items, stats.links);
                let ready_n = models_rep.as_ref().map(|m| m.ready_count).unwrap_or(0);
                println!("  Inference: {} ({}, onnx_models_ready={}/2)", cfg.inference.provider, cfg.inference.embed_model, ready_n);
                println!("  Sleep LLM: {} / {}", cfg.sleep.provider, cfg.sleep.model);
                println!("  Attention: enabled={}, autonomy={}, executor={}, due_pokes={}", cfg.attention.enabled, cfg.attention.default_autonomy, cfg.attention.executor, due_pokes.len());
                println!("  Open SIM:  {} problems | RSI runs: {}", open_sim.len(), rsi_runs.len());
            }
        }
        Commands::Models { action } => match action {
            ModelsCmd::List => {
                let man = list_model_manifest(&home)?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&man)?);
                } else {
                    for m in &man.models {
                        println!(
                            "{:<13} | ready={} | {} | {}",
                            m.role, m.ready, m.model_id, m.path
                        );
                    }
                }
            }
            ModelsCmd::Verify => {
                let rep = verify_model_manifest(&home)?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!("Models verified ({}/{} ready in {})", rep.ready_count, rep.total, rep.models_dir);
                    for e in &rep.entries {
                        println!(
                            "  {:<13} | exists={} | checksum_ok={} | ready={}",
                            e.role, e.exists, e.checksum_ok, e.ready
                        );
                    }
                }
            }
            ModelsCmd::Recommend => {
                let rec = recommend_hardware_profile(&home.join("models"));
                let catalog = vetted_custom_models();
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "recommendation": rec,
                            "catalog": catalog,
                        }))?
                    );
                } else {
                    println!(
                        "Hardware: {} CPU cores | {} GiB RAM | {} GiB free disk",
                        rec.cpu_cores, rec.total_ram_gb, rec.free_disk_gb
                    );
                    println!(
                        "Recommended profile: {} ({})",
                        rec.recommended_profile, rec.reason
                    );
                    println!("  text_embed: {}", rec.text_model);
                    println!("  reranker:   {}", rec.reranker_model);
                    println!("  visual:     {}", rec.visual_model);
                    println!(
                        "  est footprint: ~{} MB RAM, ~{} MB disk",
                        rec.estimated_ram_mb, rec.estimated_disk_mb
                    );
                    println!("Commercial-safe vetted models:");
                    for m in catalog {
                        println!("  - {:<42} [{}] ({}d, ~{} MB)", m.id, m.license, m.dims, m.size_mb);
                    }
                }
            }
            ModelsCmd::Bench { samples } => {
                let rep = benchmark_local_inference(&home, samples).await?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!(
                        "Bench ({} samples): text_model={} visual_model={}",
                        rep.samples, rep.text_model_id, rep.visual_model_id
                    );
                    println!(
                        "  embed:  {:.2} ms total ({:.2} ms/doc)",
                        rep.embed_total_ms, rep.embed_per_doc_ms
                    );
                    println!(
                        "  rerank: {:.2} ms total ({:.2} ms/doc)",
                        rep.rerank_total_ms, rep.rerank_per_doc_ms
                    );
                }
            }
            ModelsCmd::Pull { role, url } => {
                let entry = pull_model_artifact(&home, &role, url.as_deref()).await?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&entry)?);
                } else {
                    println!(
                        "Pulled model role={} ({}) sha256={}...",
                        entry.role,
                        entry.model_id,
                        &entry.sha256[..entry.sha256.len().min(12)]
                    );
                }
            }
        },
        Commands::Forget {
            id,
            hard,
            permanent_store,
        } => {
            if !cli.direct {
                if let Some(ep) = try_discover_live_daemon(&home).await {
                    let client = reqwest::Client::new();
                    let url = format!(
                        "{}/v1/memory/{id}?hard={hard}{}",
                        ep.url,
                        if permanent_store { "&permanent=true" } else { "" }
                    );
                    let mut req = client.delete(&url);
                    if let Some(tok) = ep.proxy_token.as_deref() {
                        req = req.header("x-locira-proxy-token", tok);
                    }
                    if let Ok(resp) = req.send().await {
                        if resp.status().is_success() {
                            if let Ok(body) = resp.json::<serde_json::Value>().await {
                                if cli.json {
                                    println!("{}", serde_json::to_string_pretty(&body)?);
                                } else {
                                    println!("Forgot memory '{id}' via live daemon.");
                                }
                                return Ok(());
                            }
                        }
                    }
                }
            }
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let targets = if permanent_store || store.project_db.is_none() {
                vec![StoreTarget::Permanent]
            } else {
                vec![StoreTarget::Project, StoreTarget::Permanent]
            };
            let mut forgotten = None;
            for t in targets {
                if let Some(rep) = store.forget_item(t, &id, hard)? {
                    forgotten = Some(rep);
                    break;
                }
            }
            match forgotten {
                Some(rep) => {
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "{} item #{} ({}) in {} store (thumbs removed: {})",
                            if rep.hard { "Purged" } else { "Moved to Trash:" },
                            rep.item_id,
                            rep.title,
                            rep.store,
                            rep.thumbs_removed
                        );
                    }
                }
                None => anyhow::bail!("Memory '{id}' not found"),
            }
        }
        Commands::Trash { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                TrashCmd::List { limit, permanent } => {
                    let target = if permanent {
                        Some(StoreTarget::Permanent)
                    } else if store.project_db.is_some() {
                        None
                    } else {
                        Some(StoreTarget::Permanent)
                    };
                    let items = store.list_trash(target, limit)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("Trash is empty.");
                    } else {
                        for it in &items {
                            println!("#{} [{}] {} ({})", it.id, it.store, it.title, it.uid);
                        }
                    }
                }
                TrashCmd::Restore { id, permanent } => {
                    let targets = if permanent || store.project_db.is_none() {
                        vec![StoreTarget::Permanent]
                    } else {
                        vec![StoreTarget::Project, StoreTarget::Permanent]
                    };
                    let mut restored = None;
                    for t in targets {
                        if store.restore_item(t, &id)? {
                            restored = Some(t);
                            break;
                        }
                    }
                    match restored {
                        Some(t) => println!("Restored '{id}' in {} store.", t.as_str()),
                        None => anyhow::bail!("Trashed memory '{id}' not found"),
                    }
                }
                TrashCmd::Purge { days, permanent } => {
                    let target = if permanent || store.project_db.is_none() {
                        StoreTarget::Permanent
                    } else {
                        StoreTarget::Project
                    };
                    let purged = store.purge_trash(target, days)?;
                    println!("Purged {purged} item(s) from {} trash.", target.as_str());
                }
            }
        }
        Commands::Reindex { store: store_arg } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let cfg = store.config.read().clone();
            let infer = CpuInferenceProvider::with_config(&home, cfg.inference.clone());
            let target = match store_arg.as_str() {
                "permanent" => Some(StoreTarget::Permanent),
                "project" => Some(StoreTarget::Project),
                _ => None,
            };
            let rep = store
                .reindex_embeddings(target, &infer, &cfg.inference.embed_model)
                .await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Reindexed permanent={}, project={} items in {:.2} ms (model={})",
                    rep.permanent_reindexed, rep.project_reindexed, rep.elapsed_ms, rep.embed_model_id
                );
            }
        }
        Commands::Rsi { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                RsiCmd::Status => {
                    let profiles = store.list_harness_profiles()?;
                    let runs = store.list_rsi_runs(10)?;
                    let cfg = store.config.read().rsi.clone();
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "config": cfg, "profiles": profiles, "runs": runs }))?);
                    } else {
                        println!("Locira Bounded RSI (enabled={}, auto_tune_sleep={})", cfg.enabled, cfg.auto_tune_recall_in_sleep);
                        println!("  Active/Saved Profiles: {} | Recorded Runs: {}", profiles.len(), runs.len());
                        for p in profiles.iter().filter(|p| p.active) {
                            println!("  [ACTIVE #{}] {} ({})", p.id, p.profile_key, p.capability_tier.as_str());
                        }
                    }
                }
                RsiCmd::TuneRecall { apply } => {
                    let (run, proposed) = store.tune_recall_weights_cpu(apply)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "run": run, "proposed_weights": proposed }))?);
                    } else {
                        println!(
                            "RSI CPU Tune #{} [{}]: score {:.3} -> {:.3} (weights={:?})",
                            run.id, run.status, run.baseline_score, run.final_score, proposed
                        );
                    }
                }
                RsiCmd::GateCheck {
                    suite,
                    model,
                    base_score,
                    cand_score,
                    base_heldout,
                    cand_heldout,
                    predicted,
                    fixed,
                    p95_ms,
                    passes,
                    surface,
                } => {
                    let input = RsiGateInput {
                        base_target_score: base_score,
                        candidate_target_score: cand_score,
                        base_heldout_score: base_heldout,
                        candidate_heldout_score: cand_heldout,
                        predicted_fixes: predicted,
                        actual_fixed: fixed,
                        recall_p95_ms: p95_ms,
                        confirmed_passes: passes,
                        surface,
                    };
                    let (run, dec) = store.record_rsi_candidate_gate(&suite, &model, &input, json!({ "cli_gate_check": true }))?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "run": run, "decision": dec }))?);
                    } else {
                        println!(
                            "RSI Gate Run #{} [accepted={}]: delta={:+.3}{}",
                            run.id,
                            dec.accepted,
                            dec.target_delta,
                            dec.reject_reason.as_deref().map(|r| format!(" | reject: {r}")).unwrap_or_default()
                        );
                    }
                }
                RsiCmd::Prune { model, dry_run } => {
                    let recs = store.prune_for_model(&model, dry_run)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&recs)?);
                    } else if recs.is_empty() {
                        println!("No over-scaffolding lessons flagged for model '{model}'.");
                    } else {
                        for r in recs {
                            println!("  Lesson #{} ({}) -> {} ({})", r.lesson_id, r.title, r.action, r.reason);
                        }
                    }
                }
                RsiCmd::History { limit } => {
                    let runs = store.list_rsi_runs(limit)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&runs)?);
                    } else {
                        for r in runs {
                            println!(
                                "Run #{} [{}] {} ({}) {:.3} -> {:.3}",
                                r.id, r.status, r.mode, r.target_model_id, r.baseline_score, r.final_score
                            );
                        }
                    }
                }
                RsiCmd::Rollback { run_id } => {
                    let run = store.rollback_rsi_run(run_id)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&run)?);
                    } else {
                        println!("Rolled back RSI Run #{} to base profile {:?}", run.id, run.base_profile_id);
                    }
                }
                RsiCmd::VerifyCheck { check, text } => {
                    let (passed, detail) = evaluate_verification_check(&check, &text);
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "passed": passed, "detail": detail }))?);
                    } else {
                        println!("VerifyCheck passed={passed}: {detail}");
                    }
                }
            }
        }
        Commands::Watch {
            once,
            path,
            agent,
            dry_run,
        } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let cfg = store.config.read().clone();
            let user_home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.clone());

            let run_once = || -> Result<serde_json::Value> {
                let mut files: Vec<(String, PathBuf)> = if let Some(ref p) = path {
                    if p.is_dir() {
                        discover_transcript_files(p, &cfg.ambient.sources, &cfg.ambient.exclude_paths)
                    } else {
                        vec![(agent.clone(), p.clone())]
                    }
                } else {
                    discover_transcript_files(&user_home, &cfg.ambient.sources, &cfg.ambient.exclude_paths)
                };
                if files.is_empty() && path.is_none() {
                    files = Vec::new();
                }

                let mut files_scanned = 0usize;
                let mut extracted_count = 0usize;
                let mut stored_count = 0usize;
                let mut previews = Vec::new();

                for (ag, fpath) in files {
                    let Ok(bytes) = std::fs::read(&fpath) else {
                        continue;
                    };
                    files_scanned += 1;
                    let key = fpath.to_string_lossy().to_string();
                    let offset = store.get_ambient_cursor(&key).unwrap_or(0) as usize;
                    if offset >= bytes.len() {
                        continue;
                    }
                    let slice_end = (offset + cfg.ambient.max_bytes_per_tick).min(bytes.len());
                    let chunk = String::from_utf8_lossy(&bytes[offset..slice_end]);
                    let signals = extract_ambient_signals(&ag, &chunk, cfg.ambient.min_salience);
                    extracted_count += signals.len();

                    for sig in signals {
                        if dry_run {
                            previews.push(sig);
                            continue;
                        }
                        if sig.is_lesson && cfg.ambient.auto_extract_lessons {
                            let _ = store.record_lesson(
                                &RecordLessonRequest {
                                    title: sig.title.clone(),
                                    trigger_pattern: sig.trigger_pattern.clone().unwrap_or_else(|| format!("ambient:{ag}")),
                                    procedure_text: sig.procedure_text.clone().unwrap_or_else(|| sig.content.clone()),
                                    anti_pattern: None,
                                    verification_check: None,
                                    scope: LessonScope::Project,
                                    topic_path: Some(format!("ambient/{ag}")),
                                    session_id: format!("ambient_{ag}"),
                                    initial_outcome: Outcome::Success,
                                },
                                None,
                            );
                            stored_count += 1;
                        } else {
                            let kind = ItemKind::from_str(&sig.kind).unwrap_or(ItemKind::Episode);
                            let _ = store.remember(
                                &RememberRequest {
                                    kind,
                                    modality: Modality::Text,
                                    origin: Origin::AgentInferred,
                                    title: sig.title.clone(),
                                    content: sig.content.clone(),
                                    permanent: false,
                                    topic_path: Some(format!("ambient/{ag}")),
                                    project_uid: None,
                                    agent_id: Some(ag.clone()),
                                    branch: None,
                                    pinned: false,
                                    ephemeral: sig.due_at.is_some(),
                                    event_time: sig.due_at,
                                    expires_at: None,
                                    sensitivity: Sensitivity::Normal,
                                    file_anchors: vec![],
                                    region_override: None,
                                    metadata_json: None,
                                },
                                None,
                                None,
                            );
                            stored_count += 1;
                        }
                        if sig.is_poke && cfg.ambient.auto_extract_pokes {
                            let _ = store.scan_attention_pokes();
                        }
                    }

                    if !dry_run {
                        let _ = store.set_ambient_cursor(&key, &ag, slice_end as u64);
                    }
                }

                Ok(json!({
                    "files_scanned": files_scanned,
                    "extracted": extracted_count,
                    "stored": stored_count,
                    "dry_run": dry_run,
                    "previews": previews,
                }))
            };

            if once || dry_run {
                let res = run_once()?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                let poll = std::time::Duration::from_secs(cfg.ambient.poll_secs.max(3));
                loop {
                    let res = run_once()?;
                    if res["stored"].as_u64().unwrap_or(0) > 0 {
                        println!("{}", serde_json::to_string(&res)?);
                    }
                    tokio::time::sleep(poll).await;
                }
            }
        }
        Commands::Diff { git_ref } => {
            let root = find_project_root(cli.project.as_deref())
                .ok_or_else(|| anyhow::anyhow!("No project .locira/ folder found"))?;
            let diff_rep = compute_git_memory_diff(&root, &git_ref)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&diff_rep)?);
            } else {
                println!("Locira Memory Diff vs {git_ref}:");
                println!(
                    "  Added: {} | Updated: {} | Superseded/Removed: {}",
                    diff_rep["added"].as_array().map(|a| a.len()).unwrap_or(0),
                    diff_rep["updated"].as_array().map(|a| a.len()).unwrap_or(0),
                    diff_rep["removed"].as_array().map(|a| a.len()).unwrap_or(0),
                );
            }
        }
        Commands::Blame { id_or_uid } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            let blame = compute_memory_blame(&store, root.as_deref(), &id_or_uid)?;
            println!("{}", serde_json::to_string_pretty(&blame)?);
        }
        Commands::PrSummary { base_ref } => {
            let root = find_project_root(cli.project.as_deref())
                .ok_or_else(|| anyhow::anyhow!("No project .locira/ folder found"))?;
            let diff_rep = compute_git_memory_diff(&root, &base_ref)?;
            let added = diff_rep["added"].as_array().cloned().unwrap_or_default();
            let updated = diff_rep["updated"].as_array().cloned().unwrap_or_default();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&diff_rep)?);
            } else {
                println!("### Locira Memory Delta (`{base_ref}..HEAD`)\n");
                println!("- **Added memories/skills:** {}", added.len());
                for a in added.iter().take(10) {
                    println!("  - `{}` — {}", a["kind"].as_str().unwrap_or("fact"), a["title"].as_str().unwrap_or(""));
                }
                println!("- **Updated / superseded:** {}", updated.len());
                for u in updated.iter().take(10) {
                    println!("  - `{}` — {}", u["kind"].as_str().unwrap_or("fact"), u["title"].as_str().unwrap_or(""));
                }
            }
        }
        Commands::Curiosity { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                CuriosityCmd::Status => {
                    let st = store.curiosity_status()?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!(
                            "Curiosity: {} | proactivity={:.2} ({}) | pokes_24h={}/{} | open={} | seeds={} | discoveries={} | temperament={} (self_model={})",
                            if st.enabled { "ENABLED" } else { "disabled" },
                            st.proactivity,
                            st.band,
                            st.pokes_last_24h,
                            st.max_pokes_per_day,
                            st.open_curiosity_pokes,
                            st.queued_seeds,
                            st.discoveries_count,
                            st.base_temperament,
                            st.self_model_enabled,
                        );
                    }
                }
                CuriosityCmd::Enable => {
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.enabled".into(), json!(true));
                    let map = store.patch_settings(&patch)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&map)?);
                    } else {
                        println!("Proactive Curiosity enabled.");
                    }
                }
                CuriosityCmd::Disable => {
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.enabled".into(), json!(false));
                    let map = store.patch_settings(&patch)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&map)?);
                    } else {
                        println!("Proactive Curiosity disabled.");
                    }
                }
                CuriosityCmd::Proactivity { value } => {
                    let clamped = value.clamp(0.0, 1.0);
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.proactivity".into(), json!(clamped));
                    let _ = store.patch_settings(&patch)?;
                    let st = store.curiosity_status()?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!("Proactivity set to {:.2} (band: {}).", st.proactivity, st.band);
                    }
                }
                CuriosityCmd::Seed {
                    question,
                    topic,
                    depth,
                    permanent,
                } => {
                    let (target, id, uid) = store.add_curiosity_seed(
                        &question,
                        topic.as_deref(),
                        depth,
                        None,
                        permanent,
                    )?;
                    let scanned = if store.config.read().curiosity.enabled {
                        store.scan_curiosity_gaps().unwrap_or(0)
                    } else {
                        0
                    };
                    if cli.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&json!({
                                "id": id, "uid": uid, "store": target.as_str(), "scanned": scanned
                            }))?
                        );
                    } else {
                        println!("Seeded curiosity question #{id} ({}) [scanned={scanned}].", target.as_str());
                    }
                }
                CuriosityCmd::Scan => {
                    let added = store.scan_curiosity_gaps()?;
                    let pokes: Vec<_> = store
                        .list_attention_pokes(Some("open"), 50)?
                        .into_iter()
                        .filter(|p| p.kind == locira_core::types::AttentionKind::CuriosityGap)
                        .collect();
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "added": added, "open_curiosity_pokes": pokes }))?);
                    } else {
                        println!("Curiosity scan: added={added}, open={}", pokes.len());
                        for p in pokes {
                            println!("  #{} [score={:.2}] {}", p.id, p.score, p.title);
                        }
                    }
                }
                CuriosityCmd::Discoveries {
                    limit,
                    unshared,
                    include_resolved,
                } => {
                    let items = store.list_discoveries_filtered(limit, unshared, None, include_resolved)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("No pending self-researched discoveries.");
                    } else {
                        for d in items {
                            println!(
                                "#{} [score={:.2} | trust={:.2} | {}] {}",
                                d.id,
                                d.discovery_score,
                                d.trust_score,
                                if d.shared { "shared" } else { "quiet" },
                                d.title
                            );
                        }
                    }
                }
                CuriosityCmd::Verify { id, outcome, note } => {
                    let res = store
                        .record_discovery_feedback(id, &outcome, note.as_deref(), "cli_agent")
                        .await?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        println!("Discovery #{id} recorded as '{outcome}'.");
                    }
                }
                CuriosityCmd::AutoValidate => {
                    let (verified, debunked) = store.auto_validate_all_discoveries()?;
                    if cli.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&json!({
                                "verified": verified,
                                "debunked": debunked
                            }))?
                        );
                    } else {
                        println!("Auto-validated discoveries: verified={verified}, debunked={debunked}");
                    }
                }
            }
        }
        Commands::SelfModel { action } => {
            let root = find_project_root(cli.project.as_deref());
            let store = DualBrainStore::open(&home, root.as_deref())?;
            match action {
                SelfCmd::Show => {
                    let prof = store.get_self_profile()?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&prof)?);
                    } else {
                        println!("Base Temperament: {}", prof.base_temperament);
                        for (label, list) in [
                            ("Temperament", &prof.temperament),
                            ("Likes", &prof.likes),
                            ("Dislikes", &prof.dislikes),
                            ("Curious About", &prof.curious_about),
                            ("Mind Changes", &prof.mind_changes),
                        ] {
                            if !list.is_empty() {
                                println!("  {label}:");
                                for t in list {
                                    println!("    #{} [{:.2}] {} — {}", t.id, t.valence, t.object_val, t.rationale);
                                }
                            }
                        }
                    }
                }
                SelfCmd::Prune { id } => {
                    let ok = store.prune_self_trait(id)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "pruned": ok, "id": id }))?);
                    } else if ok {
                        println!("Pruned self trait #{id}.");
                    } else {
                        println!("Self trait #{id} not found or already pruned.");
                    }
                }
                SelfCmd::Temperament { preset } => {
                    let norm = preset.trim().to_ascii_lowercase();
                    if !locira_core::config::CuriositySection::is_valid_temperament(&norm) {
                        anyhow::bail!("Invalid temperament '{preset}'. Allowed: curious, craftsman, synthesizer, blank_slate");
                    }
                    let mut patch = std::collections::HashMap::new();
                    patch.insert("curiosity.base_temperament".into(), json!(norm));
                    let _ = store.patch_settings(&patch)?;
                    let seeded = store.ensure_self_temperament()?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "base_temperament": norm, "seeded": seeded }))?);
                    } else {
                        println!("Base temperament set to '{norm}' (seeded={seeded}).");
                    }
                }
            }
        }
        Commands::Brain { cmd } => {
            use locira_core::brains::{
                assign_hermes_profiles, create_brain, discover_hermes_profiles_for_registry,
                load_or_init_registry, unregister_brain, user_home_dir, CreateBrainRequest,
            };
            match cmd {
                BrainCmd::List => {
                    let reg = load_or_init_registry(&home)?;
                    let profiles = discover_hermes_profiles_for_registry(
                        &home,
                        &user_home_dir(),
                        &reg.brains,
                    );
                    if cli.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&json!({
                                "default_brain": "core",
                                "brains": reg.brains,
                                "hermes_profiles": profiles,
                            }))?
                        );
                    } else {
                        println!("Brains ({}):", reg.brains.len());
                        for b in &reg.brains {
                            let tag = if b.isolated { "private 0700" } else { "shared core" };
                            let agents = if b.agents.is_empty() {
                                "none".to_string()
                            } else {
                                b.agents.join(", ")
                            };
                            println!("  - {} ({}) [{}] -> {} | agents: {}", b.id, b.name, tag, b.path, agents);
                        }
                    }
                }
                BrainCmd::Create {
                    id,
                    name,
                    description,
                    path,
                    hermes_profiles,
                    sync_turns,
                    isolated,
                } => {
                    let entry = create_brain(
                        &home,
                        CreateBrainRequest {
                            id,
                            name,
                            description,
                            path,
                            isolated: Some(isolated),
                            hermes_profiles,
                            sync_turns,
                            ..Default::default()
                        },
                    )?;
                    let _ = DualBrainStore::open(std::path::Path::new(&entry.path), None)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "brain": entry }))?);
                    } else {
                        println!("Created brain '{}' at {}", entry.id, entry.path);
                    }
                }
                BrainCmd::Assign {
                    id,
                    hermes_profiles,
                    sync_turns,
                } => {
                    let entry = assign_hermes_profiles(&home, &id, &hermes_profiles, sync_turns)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "brain": entry }))?);
                    } else {
                        println!("Wired {} -> brain '{}'", entry.agents.join(", "), entry.id);
                    }
                }
                BrainCmd::Remove { id } => {
                    let removed = unregister_brain(&home, &id)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "removed": removed }))?);
                    } else {
                        println!("Unregistered '{}' (directory kept at {})", removed.id, removed.path);
                    }
                }
            }
        }
    }

    Ok(())
}

fn parse_jsonl_map_str(raw: &str) -> std::collections::HashMap<String, JsonlRecord> {
    let mut map = std::collections::HashMap::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<JsonlRecord>(t) {
            map.insert(rec.uid.clone(), rec);
        }
    }
    map
}

fn compute_git_memory_diff(project_root: &Path, git_ref: &str) -> Result<serde_json::Value> {
    let jsonl_path = project_root.join(".locira/memories.jsonl");
    let current = read_records_dedup(&jsonl_path)?;

    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(project_root)
        .arg("show")
        .arg(format!("{git_ref}:.locira/memories.jsonl"))
        .output();

    let prev = match out {
        Ok(o) if o.status.success() => parse_jsonl_map_str(&String::from_utf8_lossy(&o.stdout)),
        _ => std::collections::HashMap::new(),
    };

    let mut added = Vec::new();
    let mut updated = Vec::new();
    let mut removed = Vec::new();

    for (uid, rec) in &current {
        match prev.get(uid) {
            None => added.push(json!({ "uid": uid, "kind": rec.kind, "title": rec.title, "brain_region": rec.brain_region })),
            Some(old) if old.content_hash != rec.content_hash || old.freshness != rec.freshness => {
                updated.push(json!({
                    "uid": uid,
                    "kind": rec.kind,
                    "title": rec.title,
                    "old_freshness": old.freshness,
                    "new_freshness": rec.freshness,
                }));
            }
            _ => {}
        }
    }
    for (uid, old) in &prev {
        if !current.contains_key(uid) {
            removed.push(json!({ "uid": uid, "kind": old.kind, "title": old.title }));
        }
    }

    Ok(json!({
        "git_ref": git_ref,
        "added": added,
        "updated": updated,
        "removed": removed,
    }))
}

fn compute_memory_blame(
    store: &DualBrainStore,
    project_root: Option<&Path>,
    id_or_uid: &str,
) -> Result<serde_json::Value> {
    let mut val = store.blame_item(id_or_uid)?;
    if let (Some(root), Some(uid)) = (project_root, val["uid"].as_str().map(|s| s.to_string())) {
        if let Ok(out) = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["log", "-n", "3", "--oneline", "-S", &uid, "--", ".locira/memories.jsonl"])
            .output()
        {
            let commits: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.to_string())
                .collect();
            val["git_commits"] = json!(commits);
        }
    }
    Ok(val)
}

async fn run_cpu_benchmark(item_count: usize) -> Result<serde_json::Value> {
    let base = std::env::temp_dir().join(format!("locira_bench_{}", uuid::Uuid::now_v7()));
    let home = base.join("home");
    let proj = base.join("proj");
    std::fs::create_dir_all(&proj)?;

    let store = Arc::new(DualBrainStore::init_project(&home, &proj, "bench-proj", None)?);
    let infer = Arc::new(CpuInferenceProvider::new(&home));

    let t_ingest = Instant::now();
    for i in 0..item_count {
        let title = format!("Memory item {i} topic_{}", i % 20);
        let content = format!(
            "Detailed cognitive memory entry {i} covering api_contract, sqlite_wal, and workflow_{}.",
            i % 15
        );
        let vt = infer
            .embed_text_batch(&[content.as_str()])
            .await?
            .pop();
        store.remember(
            &RememberRequest {
                kind: if i % 7 == 0 { ItemKind::Decision } else { ItemKind::Fact },
                modality: Modality::Text,
                origin: Origin::AgentInferred,
                title,
                content,
                permanent: i % 10 == 0,
                topic_path: Some(format!("bench/group_{}", i % 10)),
                project_uid: None,
                agent_id: None,
                branch: None,
                pinned: i % 25 == 0,
                ephemeral: i % 30 == 0,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![],
                region_override: None,
                metadata_json: None,
            },
            vt.as_ref(),
            None,
        )?;
    }
    let ingest_ms = t_ingest.elapsed().as_secs_f64() * 1000.0;

    // Test Mastery Gate 3-win graduation
    let (_, lid, _, _) = store.record_lesson(
        &RecordLessonRequest {
            title: "Bench verify api_contract first".into(),
            trigger_pattern: "api_contract workflow".into(),
            procedure_text: "Always check sqlite_wal and api_contract before edits.".into(),
            anti_pattern: None,
            verification_check: None,
            scope: LessonScope::Universal,
            topic_path: Some("bench/lessons".into()),
            session_id: "b1".into(),
            initial_outcome: Outcome::Success,
        },
        None,
    )?;
    let _ = locira_core::traits::StorageBackend::record_evidence(
        store.as_ref(),
        EvidenceRequest {
            item_id: lid,
            store: StoreTarget::Project,
            session_id: "b2".into(),
            outcome: Outcome::Success,
            note: None,
            verify_output: None,
        },
    )
    .await?;
    let tr3 = locira_core::traits::StorageBackend::record_evidence(
        store.as_ref(),
        EvidenceRequest {
            item_id: lid,
            store: StoreTarget::Project,
            session_id: "b3".into(),
            outcome: Outcome::Success,
            note: None,
            verify_output: None,
        },
    )
    .await?;

    let researcher = LeadResearcher::new(store, infer, locira_core::LociraConfig::default());
    let mut latencies = Vec::with_capacity(25);
    for q_idx in 0..25 {
        let t = Instant::now();
        let _ = researcher
            .recall(&RecallRequest {
                query: format!("api_contract sqlite_wal workflow_{}", q_idx % 10),
                ..Default::default()
            })
            .await?;
        latencies.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = latencies[latencies.len() / 2];
    let p95 = latencies[((latencies.len() as f64) * 0.95) as usize];

    // Measure Session Delta token savings
    let _b1 = researcher
        .recall(&RecallRequest {
            query: "api_contract sqlite_wal".into(),
            session_id: Some("delta_s".into()),
            delta: true,
            ..Default::default()
        })
        .await?;
    let b2 = researcher
        .recall(&RecallRequest {
            query: "api_contract sqlite_wal".into(),
            session_id: Some("delta_s".into()),
            delta: true,
            ..Default::default()
        })
        .await?;

    let _ = std::fs::remove_dir_all(&base);
    Ok(json!({
        "items": item_count,
        "ingest_ms": ingest_ms,
        "recall_p50_ms": p50,
        "recall_p95_ms": p95,
        "mastery_graduated": tr3.graduated_to_permanent,
        "delta_saved_tokens": b2.token_budget.delta_saved_est,
        "delta_omitted_count": b2.delta_omitted_ids.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_project_root_detects_git_and_skips_home() {
        let base = std::env::temp_dir().join(format!("locira_cli_root_{}", uuid::Uuid::now_v7()));
        let fake_home = base.join("home");
        let repo = fake_home.join("Projects").join("my_app");
        let nested = repo.join("src").join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        // Put a marker in fake_home too, ensuring we still stop BEFORE fake_home!
        std::fs::create_dir_all(fake_home.join(".git")).unwrap();

        let detected = find_auto_project_root(&nested, &fake_home);
        assert_eq!(detected.as_deref(), Some(repo.canonicalize().unwrap().as_path()));

        // Outside any project repo inside fake_home -> None (falls back to Permanent Brain)
        let loose_dir = fake_home.join("Documents");
        std::fs::create_dir_all(&loose_dir).unwrap();
        assert_eq!(find_auto_project_root(&loose_dir, &fake_home), None);
        assert_eq!(find_auto_project_root(&fake_home, &fake_home), None);

        // Even when $HOME/.locira exists, find_project_root_in must skip $HOME and return None!
        let home_locira = fake_home.join(".locira");
        std::fs::create_dir_all(&home_locira).unwrap();
        assert_eq!(
            find_project_root_in(&loose_dir, Some(&fake_home), Some(&home_locira)),
            None
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_telemetry_url_reads_ui_runtime_json() {
        let base = std::env::temp_dir().join(format!("locira_cli_rt_{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&base).unwrap();
        let fake_home = base.join("fake_home");
        assert_eq!(
            resolve_telemetry_url_with(&base, None, Some(&fake_home), "http://127.0.0.1:8777/v1/telemetry/event"),
            "http://127.0.0.1:8777/v1/telemetry/event"
        );
        std::fs::write(
            base.join("ui-runtime.json"),
            r#"{"url":"http://127.0.0.1:8781","port":8781,"telemetry_url":"http://127.0.0.1:8781/v1/telemetry/event","pid":12345}"#,
        )
        .unwrap();
        assert_eq!(
            resolve_telemetry_url_with(&base, None, Some(&fake_home), "http://127.0.0.1:8777/v1/telemetry/event"),
            "http://127.0.0.1:8781/v1/telemetry/event"
        );
        assert_eq!(
            resolve_telemetry_url_with(
                &base,
                Some("http://127.0.0.1:8799/v1/telemetry/event"),
                Some(&fake_home),
                "http://127.0.0.1:8777/v1/telemetry/event"
            ),
            "http://127.0.0.1:8799/v1/telemetry/event"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
