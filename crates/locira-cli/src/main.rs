mod ferro_import;

mod commands;
use commands::*;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use locira_core::ambient::{collect_transcript_files_in_dir, discover_transcript_files};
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
pub(crate) struct Cli {
    #[arg(long, global = true)]
    project: Option<PathBuf>,

    #[arg(long, global = true, help = "Override Locira brain home directory (defaults to LOCIRA_HOME_OVERRIDE / LOCIRA_HOME / ~/.locira)")]
    home: Option<PathBuf>,

    #[arg(long, global = true)]
    json: bool,

    #[arg(long, global = true, help = "Bypass running daemon proxy and open local SQLite directly")]
    direct: bool,

    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Subcommand)]
pub(crate) enum DreamCmd {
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
pub(crate) enum Commands {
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
    /// Interactive or non-interactive hardware, model, and AI agent setup wizard
    Setup {
        #[arg(long)]
        non_interactive: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        profile: Option<String>,
        #[arg(long, value_delimiter = ',')]
        clients: Option<Vec<String>>,
        #[arg(long)]
        all_detected: bool,
        #[arg(long)]
        no_service: bool,
        #[arg(long)]
        no_browser: bool,
    },
    /// List, install, test, or uninstall coding-agent MCP/skill integrations (22 built-in adapters)
    Agents {
        #[command(subcommand)]
        action: AgentsCmd,
    },
    /// Manage background user-level daemon service (systemd / launchd)
    Service {
        #[command(subcommand)]
        action: ServiceCmd,
    },
    /// Cleanly uninstall Locira integrations and daemon service (use --purge-data to also wipe LOCIRA_HOME)
    Uninstall {
        #[arg(long)]
        purge_data: bool,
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
pub(crate) enum BrainCmd {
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
pub(crate) enum CuriosityCmd {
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
pub(crate) enum SelfCmd {
    Show,
    Prune { id: i64 },
    Temperament { preset: String },
}

#[derive(Subcommand)]
pub(crate) enum ModelsCmd {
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
pub(crate) enum AgentsCmd {
    List,
    Install { id: String },
    Uninstall { id: String },
    Test { id: String },
}

#[derive(Subcommand)]
pub(crate) enum ServiceCmd {
    Install,
    Uninstall,
    Status,
}

#[derive(Subcommand)]
pub(crate) enum TrashCmd {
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
pub(crate) enum RsiCmd {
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
pub(crate) enum PokeCmd {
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
pub(crate) enum SimCmd {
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
pub(crate) enum LessonCmd {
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
pub(crate) enum ProjectsCmd {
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
pub(crate) enum PackCmd {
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
    let meta = commands::CliMeta {
        home,
        project: cli.project,
        json: cli.json,
        direct: cli.direct,
        brain_id,
        brain_name,
    };
    match cli.command {
        c @ (Commands::Ingest { .. }
        | Commands::Remember { .. }
        | Commands::Link { .. }
        | Commands::Recall { .. }
        | Commands::Explain { .. }
        | Commands::Lesson { .. }
        | Commands::Forget { .. }
        | Commands::Trash { .. }
        | Commands::Watch { .. }
        | Commands::Diff { .. }
        | Commands::Blame { .. }
        | Commands::PrSummary { .. }) => commands::memory::handle_memory(c, &meta).await,
        c @ (Commands::Init { .. }
        | Commands::Projects { .. }
        | Commands::Sleep
        | Commands::Rebuild
        | Commands::Pack { .. }
        | Commands::Backup { .. }
        | Commands::Restore { .. }
        | Commands::Brain { .. }) => commands::brain::handle_brain(c, &meta).await,
        c @ (Commands::Dream { .. }
        | Commands::Poke { .. }
        | Commands::Sim { .. }
        | Commands::Rsi { .. }
        | Commands::Curiosity { .. }
        | Commands::SelfModel { .. }) => commands::cognitive::handle_cognitive(c, &meta).await,
        c @ (Commands::Ui { .. }
        | Commands::Mcp { .. }
        | Commands::Bench { .. }
        | Commands::ImportFerro { .. }
        | Commands::Doctor
        | Commands::Models { .. }
        | Commands::Reindex { .. }
        | Commands::Setup { .. }
        | Commands::Agents { .. }
        | Commands::Service { .. }
        | Commands::Uninstall { .. }) => commands::ops::handle_ops(c, &meta).await,
    }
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
