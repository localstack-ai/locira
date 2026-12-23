use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Fact,
    Episode,
    Decision,
    Preference,
    Lesson,
    Playbook,
    Rule,
    Person,
    ProjectRef,
    Warning,
    Comet,
    Image,
    Audio,
    Video,
    Keyframe,
    Document,
}

impl ItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Episode => "episode",
            Self::Decision => "decision",
            Self::Preference => "preference",
            Self::Lesson => "lesson",
            Self::Playbook => "playbook",
            Self::Rule => "rule",
            Self::Person => "person",
            Self::ProjectRef => "project_ref",
            Self::Warning => "warning",
            Self::Comet => "comet",
            Self::Image => "image",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Keyframe => "keyframe",
            Self::Document => "document",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "fact" => Some(Self::Fact),
            "episode" => Some(Self::Episode),
            "decision" => Some(Self::Decision),
            "preference" => Some(Self::Preference),
            "lesson" => Some(Self::Lesson),
            "playbook" => Some(Self::Playbook),
            "rule" => Some(Self::Rule),
            "person" => Some(Self::Person),
            "project_ref" => Some(Self::ProjectRef),
            "warning" => Some(Self::Warning),
            "comet" => Some(Self::Comet),
            "image" => Some(Self::Image),
            "audio" => Some(Self::Audio),
            "video" => Some(Self::Video),
            "keyframe" => Some(Self::Keyframe),
            "document" => Some(Self::Document),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modality {
    Text,
    Image,
    Audio,
    Video,
    Document,
}

impl Modality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Document => "document",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "text" => Some(Self::Text),
            "image" => Some(Self::Image),
            "audio" => Some(Self::Audio),
            "video" => Some(Self::Video),
            "document" => Some(Self::Document),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    UserExplicit,
    AgentInferred,
    MediaIngest,
    Consolidation,
    SelfResearched,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UserExplicit => "user_explicit",
            Self::AgentInferred => "agent_inferred",
            Self::MediaIngest => "media_ingest",
            Self::Consolidation => "consolidation",
            Self::SelfResearched => "self_researched",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "user_explicit" => Some(Self::UserExplicit),
            "agent_inferred" => Some(Self::AgentInferred),
            "media_ingest" => Some(Self::MediaIngest),
            "consolidation" => Some(Self::Consolidation),
            "self_researched" => Some(Self::SelfResearched),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainRegion {
    Pfc,
    Hippocampus,
    Neocortex,
    BasalGanglia,
    Occipital,
    Temporal,
    Amygdala,
}

impl BrainRegion {
    pub const ALL: [Self; 7] = [
        Self::Pfc,
        Self::Hippocampus,
        Self::Neocortex,
        Self::BasalGanglia,
        Self::Occipital,
        Self::Temporal,
        Self::Amygdala,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pfc => "pfc",
            Self::Hippocampus => "hippocampus",
            Self::Neocortex => "neocortex",
            Self::BasalGanglia => "basal_ganglia",
            Self::Occipital => "occipital",
            Self::Temporal => "temporal",
            Self::Amygdala => "amygdala",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "pfc" => Some(Self::Pfc),
            "hippocampus" => Some(Self::Hippocampus),
            "neocortex" => Some(Self::Neocortex),
            "basal_ganglia" => Some(Self::BasalGanglia),
            "occipital" => Some(Self::Occipital),
            "temporal" => Some(Self::Temporal),
            "amygdala" => Some(Self::Amygdala),
            _ => None,
        }
    }

    pub fn color_hex(self) -> &'static str {
        match self {
            Self::Pfc => "#38bdf8",
            Self::Hippocampus => "#a855f7",
            Self::Neocortex => "#60a5fa",
            Self::BasalGanglia => "#facc15",
            Self::Occipital => "#2dd4bf",
            Self::Temporal => "#fb923c",
            Self::Amygdala => "#f43f5e",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonStage {
    Candidate,
    Probationary,
    Graduated,
    Demoted,
}

impl LessonStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Candidate => "candidate",
            Self::Probationary => "probationary",
            Self::Graduated => "graduated",
            Self::Demoted => "demoted",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "candidate" => Some(Self::Candidate),
            "probationary" => Some(Self::Probationary),
            "graduated" => Some(Self::Graduated),
            "demoted" => Some(Self::Demoted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonScope {
    Project,
    Universal,
}

impl LessonScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Universal => "universal",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "project" => Some(Self::Project),
            "universal" => Some(Self::Universal),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    Normal,
    Private,
    Secret,
}

impl Sensitivity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Private => "private",
            Self::Secret => "secret",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "normal" => Some(Self::Normal),
            "private" => Some(Self::Private),
            "secret" => Some(Self::Secret),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Fresh,
    AnchorChanged,
    Stale,
    Superseded,
}

impl Freshness {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::AnchorChanged => "anchor_changed",
            Self::Stale => "stale",
            Self::Superseded => "superseded",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "fresh" => Some(Self::Fresh),
            "anchor_changed" => Some(Self::AnchorChanged),
            "stale" => Some(Self::Stale),
            "superseded" => Some(Self::Superseded),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionLevel {
    L0,
    L1,
    L2,
    L3,
}

impl CompressionLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::L0 => "L0",
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "L0" => Some(Self::L0),
            "L1" => Some(Self::L1),
            "L2" => Some(Self::L2),
            "L3" => Some(Self::L3),
            _ => None,
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::L0 => 0,
            Self::L1 => 1,
            Self::L2 => 2,
            Self::L3 => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeRel {
    RelatesTo,
    CausedBy,
    Fixes,
    Depicts,
    PartOf,
    Supports,
    Contradicts,
    Supersedes,
    SameEvent,
    SimilarTo,
    ReferencesProject,
    GraduatedFrom,
}

impl EdgeRel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RelatesTo => "relates_to",
            Self::CausedBy => "caused_by",
            Self::Fixes => "fixes",
            Self::Depicts => "depicts",
            Self::PartOf => "part_of",
            Self::Supports => "supports",
            Self::Contradicts => "contradicts",
            Self::Supersedes => "supersedes",
            Self::SameEvent => "same_event",
            Self::SimilarTo => "similar_to",
            Self::ReferencesProject => "references_project",
            Self::GraduatedFrom => "graduated_from",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "relates_to" => Some(Self::RelatesTo),
            "caused_by" => Some(Self::CausedBy),
            "fixes" => Some(Self::Fixes),
            "depicts" => Some(Self::Depicts),
            "part_of" => Some(Self::PartOf),
            "supports" => Some(Self::Supports),
            "contradicts" => Some(Self::Contradicts),
            "supersedes" => Some(Self::Supersedes),
            "same_event" => Some(Self::SameEvent),
            "similar_to" => Some(Self::SimilarTo),
            "references_project" => Some(Self::ReferencesProject),
            "graduated_from" => Some(Self::GraduatedFrom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Success,
    Failure,
    Partial,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Partial => "partial",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "success" => Some(Self::Success),
            "failure" => Some(Self::Failure),
            "partial" => Some(Self::Partial),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackSignal {
    Cited,
    Applied,
    Pinned,
    Dismissed,
    FailedFix,
    ConfirmedFix,
}

impl FeedbackSignal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cited => "cited",
            Self::Applied => "applied",
            Self::Pinned => "pinned",
            Self::Dismissed => "dismissed",
            Self::FailedFix => "failed_fix",
            Self::ConfirmedFix => "confirmed_fix",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "cited" => Some(Self::Cited),
            "applied" => Some(Self::Applied),
            "pinned" => Some(Self::Pinned),
            "dismissed" => Some(Self::Dismissed),
            "failed_fix" => Some(Self::FailedFix),
            "confirmed_fix" => Some(Self::ConfirmedFix),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreTarget {
    Permanent,
    Project,
}

impl StoreTarget {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Permanent => "permanent",
            Self::Project => "project",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreKind {
    Permanent,
    Project,
    CrossProject(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InternId {
    Permanent,
    Visual,
    Archivist,
    Associator,
    Connector,
    Historian,
    Auditor,
}

impl InternId {
    pub fn bit(self) -> u8 {
        match self {
            Self::Permanent => 1 << 0,
            Self::Visual => 1 << 1,
            Self::Archivist => 1 << 2,
            Self::Associator => 1 << 3,
            Self::Connector => 1 << 4,
            Self::Historian => 1 << 5,
            Self::Auditor => 1 << 6,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Permanent => "permanent",
            Self::Visual => "visual",
            Self::Archivist => "archivist",
            Self::Associator => "associator",
            Self::Connector => "connector",
            Self::Historian => "historian",
            Self::Auditor => "auditor",
        }
    }

    pub fn color_hex(self) -> &'static str {
        match self {
            Self::Permanent => "#60a5fa",
            Self::Visual => "#2dd4bf",
            Self::Archivist => "#fb923c",
            Self::Associator => "#a855f7",
            Self::Connector => "#34d399",
            Self::Historian => "#facc15",
            Self::Auditor => "#f43f5e",
        }
    }

    pub fn decode_mask(mask: u8) -> Vec<String> {
        let all = [
            Self::Permanent,
            Self::Visual,
            Self::Archivist,
            Self::Associator,
            Self::Connector,
            Self::Historian,
            Self::Auditor,
        ];
        all.iter()
            .filter(|i| (mask & i.bit()) != 0)
            .map(|i| i.as_str().to_string())
            .collect()
    }
}

/// Compact 16-byte Stage-1 hit struct avoiding heap allocations for content strings.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CandidateHit {
    pub item_id: i64,
    pub store: StoreKind,
    pub intern_mask: u8,
    pub hop_depth: u8,
    pub score: f32,
}

#[derive(Debug, Clone)]
pub struct GraphHit {
    pub item_id: i64,
    pub neighbor_id: i64,
    pub rel: EdgeRel,
    pub weight: f32,
    pub hop_depth: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuantizedVec384(pub Vec<i8>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuantizedVec512(pub Vec<i8>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonRecord {
    pub scope: LessonScope,
    pub stage: LessonStage,
    pub trigger_pattern: String,
    pub procedure_text: String,
    pub anti_pattern: Option<String>,
    pub verification_check: Option<String>,
    pub success_count: i64,
    pub failure_count: i64,
    #[serde(default)]
    pub partial_count: i64,
    pub distinct_sessions: i64,
    pub distinct_projects: i64,
    pub graduated_at: Option<i64>,
    pub last_verified_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAsset {
    pub id: i64,
    pub item_id: i64,
    pub kind: String,
    pub mime: String,
    pub file_path: String,
    pub sha256: String,
    pub phash: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration_ms: Option<i64>,
    pub thumb_path: Option<String>,
    pub ocr_text: Option<String>,
    pub transcript_text: Option<String>,
    pub exif_json: String,
    pub parent_asset_id: Option<i64>,
    pub timestamp_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileAnchor {
    pub id: i64,
    pub item_id: i64,
    pub file_path: String,
    pub sha256: String,
    pub last_checked_at: i64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectEntry {
    pub uid: String,
    pub name: String,
    pub root_path: String,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub created_at: i64,
    pub last_active: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HydratedItem {
    pub id: i64,
    pub uid: String,
    pub store: StoreTarget,
    pub project_uid: Option<String>,
    pub kind: ItemKind,
    pub modality: Modality,
    pub origin: Origin,
    pub title: String,
    pub content: String,
    pub summary_l0: String,
    pub summary_l1: String,
    pub content_hash: String,
    pub topic_id: Option<i64>,
    pub topic_path: Option<String>,
    pub brain_region: BrainRegion,
    pub agent_id: String,
    pub branch: Option<String>,
    pub tier: String,
    pub compression: CompressionLevel,
    pub pinned: bool,
    pub ephemeral: bool,
    pub event_time: Option<i64>,
    pub expires_at: Option<i64>,
    pub sensitivity: Sensitivity,
    pub freshness: Freshness,
    pub superseded_by: Option<i64>,
    pub valid_from: i64,
    pub valid_until: Option<i64>,
    pub trust_score: f64,
    pub quarantined: bool,
    pub access_count: i64,
    pub salience_score: f64,
    pub decay_score: f64,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_accessed: i64,
    pub lesson: Option<LessonRecord>,
    pub media: Option<MediaAsset>,
    pub anchors: Vec<FileAnchor>,
    #[serde(default)]
    pub model_schema: Option<ModelSchema>,
    #[serde(default)]
    pub collision_edges: Vec<CollisionEdgeView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RememberRequest {
    pub kind: ItemKind,
    pub modality: Modality,
    pub origin: Origin,
    pub title: String,
    pub content: String,
    pub permanent: bool,
    pub topic_path: Option<String>,
    pub project_uid: Option<String>,
    pub agent_id: Option<String>,
    pub branch: Option<String>,
    pub pinned: bool,
    pub ephemeral: bool,
    pub event_time: Option<i64>,
    pub expires_at: Option<i64>,
    pub sensitivity: Sensitivity,
    pub file_anchors: Vec<String>,
    pub region_override: Option<BrainRegion>,
    pub metadata_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordLessonRequest {
    pub title: String,
    pub trigger_pattern: String,
    pub procedure_text: String,
    pub anti_pattern: Option<String>,
    pub verification_check: Option<String>,
    pub scope: LessonScope,
    pub topic_path: Option<String>,
    pub session_id: String,
    pub initial_outcome: Outcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceRequest {
    pub item_id: i64,
    pub store: StoreTarget,
    pub session_id: String,
    pub outcome: Outcome,
    pub note: Option<String>,
    #[serde(default)]
    pub verify_output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasteryTransition {
    pub item_id: i64,
    pub uid: String,
    pub old_stage: LessonStage,
    pub new_stage: LessonStage,
    pub trust_score: f64,
    pub success_count: i64,
    pub failure_count: i64,
    #[serde(default)]
    pub partial_count: i64,
    pub distinct_sessions: i64,
    pub distinct_projects: i64,
    pub graduated_to_permanent: bool,
    pub quarantined: bool,
    pub brain_region: BrainRegion,
    #[serde(default)]
    pub verification_passed: Option<bool>,
    #[serde(default)]
    pub verification_detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecallDepth {
    Fast,
    Deep,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallRequest {
    pub query: String,
    pub image_path: Option<String>,
    pub intent_override: Option<String>,
    pub depth: RecallDepth,
    pub token_budget: usize,
    pub session_id: Option<String>,
    pub delta: bool,
    pub include_cross_project: bool,
    pub include_private: bool,
    pub include_history: bool,
    pub source_label: Option<String>,
    #[serde(default)]
    pub as_of: Option<i64>,
    #[serde(default)]
    pub small_model_safe: bool,
}

impl Default for RecallRequest {
    fn default() -> Self {
        Self {
            query: String::new(),
            image_path: None,
            intent_override: None,
            depth: RecallDepth::Fast,
            token_budget: 3500,
            session_id: None,
            delta: false,
            include_cross_project: true,
            include_private: false,
            include_history: false,
            source_label: None,
            as_of: None,
            small_model_safe: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefTiming {
    pub router_ms: f64,
    pub interns_wall_ms: f64,
    pub round2_ms: f64,
    pub rerank_ms: f64,
    pub pack_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBudgetReport {
    pub limit: usize,
    pub used: usize,
    pub delta_saved_est: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefPlaybook {
    pub id: i64,
    pub uid: String,
    pub stage: LessonStage,
    pub brain_region: BrainRegion,
    pub title: String,
    pub trigger_pattern: String,
    pub procedure_text: String,
    pub anti_pattern: Option<String>,
    pub verification_check: Option<String>,
    pub trust_score: f64,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreBreakdown {
    pub bm25: f64,
    pub vec_text: f64,
    pub vec_visual: f64,
    pub graph: f64,
    pub temporal: f64,
    pub convergence: f64,
    pub rerank: f64,
    pub salience: f64,
    pub trust: f64,
    pub final_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefMemory {
    pub id: i64,
    pub uid: String,
    pub store: StoreTarget,
    pub brain_region: BrainRegion,
    pub kind: ItemKind,
    pub compression: CompressionLevel,
    pub content_hash: String,
    pub freshness: Freshness,
    pub title: String,
    pub content: String,
    pub score: f64,
    pub interns: Vec<String>,
    pub breakdown: ScoreBreakdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefMediaRef {
    pub id: i64,
    pub brain_region: BrainRegion,
    pub kind: String,
    pub file_path: String,
    pub thumb_url: String,
    pub ocr_excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InternTrace {
    pub intern: String,
    pub hits: usize,
    pub weight: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchBrief {
    pub brief_id: String,
    pub intent: String,
    pub rerank_skipped: bool,
    pub timing_ms: BriefTiming,
    pub token_budget: TokenBudgetReport,
    pub playbooks_and_rules: Vec<BriefPlaybook>,
    pub memories: Vec<BriefMemory>,
    pub warnings: Vec<BriefMemory>,
    pub media: Vec<BriefMediaRef>,
    pub cross_project_refs: Vec<ProjectEntry>,
    pub delta_omitted_ids: Vec<i64>,
    pub intern_trace: Vec<InternTrace>,
    #[serde(default)]
    pub attention_pokes: Vec<AttentionItem>,
    #[serde(default)]
    pub sim_context: Vec<SimProblemRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub self_context: Vec<SelfTrait>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
}

impl ResearchBrief {
    /// Format a compact, human-readable preview of what is returned to the LLM.
    pub fn format_llm_brief_preview(&self, max_chars: usize) -> String {
        let mut sections: Vec<String> = Vec::new();

        if !self.playbooks_and_rules.is_empty() {
            let mut lines = vec!["## Playbooks & Rules".to_string()];
            for pb in &self.playbooks_and_rules {
                lines.push(format!(
                    "- **{}** [{} · {:?}]",
                    pb.title,
                    pb.brain_region.as_str(),
                    pb.stage
                ));
                if !pb.procedure_text.trim().is_empty() {
                    lines.push(format!("  {}", pb.procedure_text.trim()));
                }
                if let Some(ref anti) = pb.anti_pattern {
                    if !anti.trim().is_empty() {
                        lines.push(format!("  Avoid: {}", anti.trim()));
                    }
                }
                if let Some(ref verify) = pb.verification_check {
                    if !verify.trim().is_empty() {
                        lines.push(format!("  Verify: {}", verify.trim()));
                    }
                }
            }
            sections.push(lines.join("\n"));
        }

        if !self.memories.is_empty() {
            let mut lines = vec!["## Memories".to_string()];
            for m in &self.memories {
                lines.push(format!(
                    "- **{}** [{} · score {:.2}]",
                    m.title,
                    m.brain_region.as_str(),
                    m.score
                ));
                if !m.content.trim().is_empty() {
                    lines.push(format!("  {}", m.content.trim()));
                }
            }
            sections.push(lines.join("\n"));
        }

        if !self.warnings.is_empty() {
            let mut lines = vec!["## Warnings".to_string()];
            for w in &self.warnings {
                lines.push(format!("- **{}**", w.title));
                if !w.content.trim().is_empty() {
                    lines.push(format!("  {}", w.content.trim()));
                }
            }
            sections.push(lines.join("\n"));
        }

        let joined = sections.join("\n\n");
        if max_chars == 0 || joined.chars().count() <= max_chars {
            return joined;
        }
        let mut out: String = joined.chars().take(max_chars.saturating_sub(14)).collect();
        out.push_str("\n… (truncated)");
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfTrait {
    pub id: i64,
    pub predicate: String,
    pub object_val: String,
    pub valence: f64,
    pub confidence: f64,
    pub rationale: String,
    pub evidence_count: u32,
    pub valid_from: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfProfile {
    pub base_temperament: String,
    pub temperament: Vec<SelfTrait>,
    pub likes: Vec<SelfTrait>,
    pub dislikes: Vec<SelfTrait>,
    pub curious_about: Vec<SelfTrait>,
    pub mind_changes: Vec<SelfTrait>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryItem {
    pub id: i64,
    pub uid: String,
    pub title: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_path: Option<String>,
    pub brain_region: BrainRegion,
    pub trust_score: f64,
    pub discovery_score: f64,
    pub shared: bool,
    #[serde(default)]
    pub sources: Vec<serde_json::Value>,
    pub curiosity_depth: u8,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_outcome: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuriosityStatus {
    pub enabled: bool,
    pub proactivity: f64,
    pub band: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_threshold: Option<f64>,
    pub pokes_last_24h: u32,
    pub max_pokes_per_day: u32,
    pub open_curiosity_pokes: usize,
    pub queued_seeds: usize,
    pub discoveries_count: usize,
    #[serde(default)]
    pub pending_discoveries: usize,
    #[serde(default)]
    pub verified_discoveries: usize,
    #[serde(default)]
    pub debunked_discoveries: usize,
    pub base_temperament: String,
    pub self_model_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionKind {
    Deadline,
    Reminder,
    Birthday,
    ProjectStall,
    UnresolvedSim,
    ProbationaryLesson,
    StaleAnchor,
    CuriosityGap,
    DiscoveryShare,
}

impl AttentionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Deadline => "deadline",
            Self::Reminder => "reminder",
            Self::Birthday => "birthday",
            Self::ProjectStall => "project_stall",
            Self::UnresolvedSim => "unresolved_sim",
            Self::ProbationaryLesson => "probationary_lesson",
            Self::StaleAnchor => "stale_anchor",
            Self::CuriosityGap => "curiosity_gap",
            Self::DiscoveryShare => "discovery_share",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "deadline" => Self::Deadline,
            "birthday" => Self::Birthday,
            "project_stall" => Self::ProjectStall,
            "unresolved_sim" => Self::UnresolvedSim,
            "probationary_lesson" => Self::ProbationaryLesson,
            "stale_anchor" => Self::StaleAnchor,
            "curiosity_gap" => Self::CuriosityGap,
            "discovery_share" => Self::DiscoveryShare,
            _ => Self::Reminder,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionStatus {
    Open,
    InFlight,
    Snoozed,
    Done,
}

impl AttentionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InFlight => "in_flight",
            Self::Snoozed => "snoozed",
            Self::Done => "done",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "in_flight" => Self::InFlight,
            "snoozed" | "snooze" => Self::Snoozed,
            "done" | "resolved" | "complete" | "completed" | "closed" | "dismissed" => Self::Done,
            _ => Self::Open,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyLevel {
    Notify,
    Propose,
    AutoAct,
}

impl AutonomyLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Notify => "notify",
            Self::Propose => "propose",
            Self::AutoAct => "auto_act",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "propose" => Self::Propose,
            "auto_act" => Self::AutoAct,
            _ => Self::Notify,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttentionItem {
    pub id: i64,
    pub dedupe_key: String,
    pub kind: AttentionKind,
    pub brain_region: BrainRegion,
    pub title: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_uid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_store: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_item_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<i64>,
    pub score: f64,
    pub status: AttentionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomy: Option<AutonomyLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_poked_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<i64>,
    pub attempt_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_dispatch_result: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttentionDispatchResult {
    pub poke_id: i64,
    pub executor: String,
    pub autonomy: AutonomyLevel,
    pub dry_run: bool,
    pub launched: bool,
    pub command_preview: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_excerpt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimProblemStatus {
    Open,
    Resolved,
    Superseded,
}

impl SimProblemStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Resolved => "resolved",
            Self::Superseded => "superseded",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "resolved" => Self::Resolved,
            "superseded" => Self::Superseded,
            _ => Self::Open,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    #[default]
    Unknown,
    RetrievalMiss,
    ContextDilution,
    StaleContradiction,
    InterfaceContract,
    CompletionGate,
    PolicyCeiling,
}

impl FailureClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::RetrievalMiss => "retrieval_miss",
            Self::ContextDilution => "context_dilution",
            Self::StaleContradiction => "stale_contradiction",
            Self::InterfaceContract => "interface_contract",
            Self::CompletionGate => "completion_gate",
            Self::PolicyCeiling => "policy_ceiling",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "retrieval_miss" => Self::RetrievalMiss,
            "context_dilution" => Self::ContextDilution,
            "stale_contradiction" => Self::StaleContradiction,
            "interface_contract" => Self::InterfaceContract,
            "completion_gate" => Self::CompletionGate,
            "policy_ceiling" => Self::PolicyCeiling,
            _ => Self::Unknown,
        }
    }

    pub fn is_harness_fixable(&self) -> bool {
        !matches!(self, Self::PolicyCeiling)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityTier {
    #[default]
    TierSmall,
    TierMid,
    TierFrontier,
}

impl CapabilityTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TierSmall => "tier_small",
            Self::TierMid => "tier_mid",
            Self::TierFrontier => "tier_frontier",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "tier_mid" | "mid" => Self::TierMid,
            "tier_frontier" | "frontier" => Self::TierFrontier,
            _ => Self::TierSmall,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimProblem {
    pub id: i64,
    pub code: String,
    pub root_cause: String,
    pub normalized_cause: String,
    pub status: SimProblemStatus,
    #[serde(default)]
    pub failure_class: FailureClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_tier: Option<CapabilityTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_project: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimAttempt {
    pub id: i64,
    pub problem_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_uid: Option<String>,
    pub what: String,
    pub rationale: String,
    pub files: Vec<String>,
    pub predicted: Vec<String>,
    pub fixed: Vec<String>,
    pub missed: Vec<String>,
    pub passed: i64,
    pub total: i64,
    pub accepted: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimProblemRecord {
    pub store: StoreTarget,
    pub problem: SimProblem,
    pub attempts: Vec<SimAttempt>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenSimProblemRequest {
    pub root_cause: String,
    pub opened_session: Option<String>,
    pub opened_project: Option<String>,
    #[serde(default)]
    pub failure_class: Option<FailureClass>,
    #[serde(default)]
    pub capability_tier: Option<CapabilityTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordSimAttemptRequest {
    pub problem_id: i64,
    pub lesson_id: Option<i64>,
    pub session_id: Option<String>,
    pub model_id: Option<String>,
    pub provider: Option<String>,
    pub domain: Option<String>,
    pub what: String,
    pub rationale: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub predicted: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifySimAttemptRequest {
    pub attempt_id: i64,
    #[serde(default)]
    pub fixed: Vec<String>,
    #[serde(default)]
    pub missed: Vec<String>,
    pub passed: i64,
    pub total: i64,
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimMergeReport {
    pub duplicates_merged: usize,
    pub aliases_recorded: Vec<(String, i64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TelemetryEvent {
    RecallStart {
        recall_id: String,
        query: String,
        intent: String,
        source: String,
    },
    InternHit {
        recall_id: String,
        intern: String,
        color: String,
        node_ids: Vec<i64>,
        t_offset_ms: u64,
    },
    SpreadingEdge {
        recall_id: String,
        edges: Vec<(i64, i64)>,
    },
    Convergence {
        recall_id: String,
        node_ids: Vec<i64>,
        intern_count: u8,
    },
    RerankDone {
        recall_id: String,
        selected_ids: Vec<i64>,
        scores: HashMap<i64, ScoreBreakdown>,
    },
    BriefReady {
        recall_id: String,
        total_ms: f64,
        item_count: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brief_text: Option<String>,
    },
    MemoryCreated {
        item_id: i64,
        brain_region: BrainRegion,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brain_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brain_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item_uid: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        store_target: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_uid: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_name: Option<String>,
    },
    LessonProgress {
        item_id: i64,
        stage: LessonStage,
        success_count: i64,
        required: i64,
    },
    ConsolidationMigrate {
        item_id: i64,
        from_region: BrainRegion,
        to_region: BrainRegion,
        stage: LessonStage,
    },
    MemoryQuarantined {
        item_id: i64,
        reason: String,
    },
    AttentionPoke {
        poke_id: i64,
        kind: String,
        title: String,
        score: f64,
        autonomy: String,
    },
    RsiProgress {
        run_id: i64,
        round: usize,
        message: String,
        score: f64,
    },
    BeliefSuperseded {
        old_item_id: i64,
        new_item_id: i64,
        key: String,
    },
    CuriositySpark {
        poke_id: i64,
        source_item_id: Option<i64>,
        title: String,
        depth: u8,
    },
    DiscoveryReady {
        item_id: i64,
        title: String,
        discovery_score: f64,
        shared: bool,
    },
    SelfTasteUpdated {
        predicate: String,
        object_val: String,
        valence: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallTraceInternHit {
    pub intern: String,
    pub color: String,
    pub node_ids: Vec<i64>,
    pub t_offset_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallTraceRecord {
    pub recall_id: String,
    pub query: String,
    pub intent: String,
    pub source: String,
    pub created_at: i64,
    pub total_ms: f64,
    pub item_count: usize,
    pub intern_hits: Vec<RecallTraceInternHit>,
    pub spreading_edges: Vec<(i64, i64)>,
    pub convergence_ids: Vec<i64>,
    pub selected_ids: Vec<i64>,
    pub scores: HashMap<i64, ScoreBreakdown>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeliefTriple {
    pub id: i64,
    pub item_id: i64,
    pub subject: String,
    pub predicate: String,
    pub object_val: String,
    pub normalized_key: String,
    pub confidence: f64,
    pub valid_from: i64,
    pub valid_until: Option<i64>,
    pub superseded_by_item_id: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessProfile {
    pub id: i64,
    pub profile_key: String,
    pub capability_tier: CapabilityTier,
    pub model_family: Option<String>,
    pub weights_json: serde_json::Value,
    pub template_json: serde_json::Value,
    pub active: bool,
    pub parent_id: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsiRunRecord {
    pub id: i64,
    pub mode: String,
    pub suite_name: String,
    pub heldout_suite_name: Option<String>,
    pub target_model_id: String,
    pub base_profile_id: Option<i64>,
    pub promoted_profile_id: Option<i64>,
    pub rounds_planned: i64,
    pub rounds_completed: i64,
    pub baseline_score: f64,
    pub final_score: f64,
    pub baseline_heldout: Option<f64>,
    pub final_heldout: Option<f64>,
    pub status: String,
    pub summary_json: serde_json::Value,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsiCandidateRecord {
    pub id: i64,
    pub run_id: i64,
    pub round_num: i64,
    pub candidate_idx: i64,
    pub sim_attempt_id: Option<i64>,
    pub surface: String,
    pub mutation_diff_json: serde_json::Value,
    pub predicted_fixes: Vec<String>,
    pub actual_fixed: Vec<String>,
    pub actual_missed: Vec<String>,
    pub target_score: f64,
    pub heldout_score: Option<f64>,
    pub recall_p95_ms: f64,
    pub accepted: bool,
    pub reject_reason: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsiGateInput {
    pub base_target_score: f64,
    pub candidate_target_score: f64,
    pub base_heldout_score: Option<f64>,
    pub candidate_heldout_score: Option<f64>,
    pub predicted_fixes: Vec<String>,
    pub actual_fixed: Vec<String>,
    pub recall_p95_ms: f64,
    pub confirmed_passes: usize,
    pub surface: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsiGateDecision {
    pub accepted: bool,
    pub reject_reason: Option<String>,
    pub target_delta: f64,
    pub heldout_delta: Option<f64>,
    pub realized_predicted_fixes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsiPruneRecommendation {
    pub lesson_id: i64,
    pub title: String,
    pub reason: String,
    pub target_scope: String,
    pub helpful_delta: f64,
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbientExtraction {
    pub agent: String,
    pub kind: String,
    pub title: String,
    pub content: String,
    pub salience: f64,
    pub trigger_pattern: Option<String>,
    pub procedure_text: Option<String>,
    pub due_at: Option<i64>,
    pub is_poke: bool,
    pub is_lesson: bool,
    #[serde(default)]
    pub brain_region: Option<String>,
    #[serde(default)]
    pub signal_type: Option<String>,
    #[serde(default)]
    pub topic_path: Option<String>,
    #[serde(default)]
    pub distilled_by_llm: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepReport {
    pub duplicates_merged: usize,
    pub links_created: usize,
    #[serde(default)]
    pub links_pruned: usize,
    pub lessons_graduated: usize,
    pub items_reclassified: usize,
    pub anchors_checked: usize,
    pub anchors_changed: usize,
    pub items_pruned: usize,
    pub proposed_weights: Option<HashMap<String, f32>>,
    #[serde(default)]
    pub llm_items_processed: usize,
    #[serde(default)]
    pub llm_lessons_extracted: usize,
    #[serde(default)]
    pub llm_facts_extracted: usize,
    #[serde(default)]
    pub llm_curiosity_seeds: usize,
    #[serde(default)]
    pub llm_self_reflections: usize,
    #[serde(default)]
    pub sleep_provider: String,
    #[serde(default)]
    pub sleep_model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_warning: Option<String>,
    #[serde(default)]
    pub topic_coverage_entropy: f64,
    #[serde(default)]
    pub max_topic_share: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_topic_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelSchema {
    pub primary_citation: Option<String>,
    pub attribution_scope: Option<String>,
    pub ir_cutoff_or_domain_assumptions: Option<String>,
    pub uv_cutoff_or_free_parameters: Option<String>,
    pub governing_equation: Option<String>,
    pub parameterization: Option<String>,
    pub snapshot_and_derivative_tuple: Option<serde_json::Value>,
    pub dimensionality_caveat: Option<String>,
    #[serde(default)]
    pub limiting_cases: Vec<String>,
    pub taxonomy_class: Option<String>,
}

pub const COLLISION_RELS: &[&str] = &[
    "contradicts",
    "collides_at_limit",
    "incompatible_parameterization",
    "caveat_for",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CollisionEdgeView {
    pub rel: String,
    pub peer_title: String,
    pub reason: String,
}
