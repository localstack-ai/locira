use crate::types::{
    CandidateHit, EvidenceRequest, GraphHit, HydratedItem, MasteryTransition, ProjectEntry,
    QuantizedVec384, QuantizedVec512, RecallTraceRecord, SelfTrait, Sensitivity, StoreKind,
    StoreTarget, TelemetryEvent,
};
use anyhow::Result;
use async_trait::async_trait;

#[async_trait]
pub trait StorageBackend: Send + Sync {
    fn has_project(&self) -> bool;
    fn project_uid(&self) -> Option<String>;
    fn known_projects(&self) -> Result<Vec<ProjectEntry>>;

    async fn query_fts(
        &self,
        store: StoreKind,
        query: &str,
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>>;

    async fn query_vec_text(
        &self,
        store: StoreKind,
        vec_i8: &[i8],
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>>;

    async fn query_vec_visual(
        &self,
        store: StoreKind,
        vec_i8: &[i8],
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>>;

    async fn traverse_edges(
        &self,
        store: StoreKind,
        seeds: &[i64],
        hops: u8,
        limit: usize,
    ) -> Result<Vec<GraphHit>>;

    async fn query_historian(
        &self,
        store: StoreKind,
        query: &str,
        limit: usize,
        include_private: bool,
    ) -> Result<Vec<CandidateHit>>;

    async fn query_auditor(
        &self,
        store: StoreKind,
        candidate_ids: &[i64],
    ) -> Result<Vec<CandidateHit>>;

    async fn hydrate_items(
        &self,
        keys: &[(StoreKind, i64)],
        include_history: bool,
    ) -> Result<Vec<HydratedItem>>;

    async fn check_file_anchors_for_items(&self, keys: &[(StoreKind, i64)]) -> Result<()>;

    async fn filter_session_delta(
        &self,
        session_id: &str,
        items: &[(i64, String, u8)],
    ) -> Result<Vec<i64>>;

    async fn record_session_deliveries(
        &self,
        session_id: &str,
        deliveries: &[(i64, String, String)],
    ) -> Result<()>;

    async fn record_evidence(&self, req: EvidenceRequest) -> Result<MasteryTransition>;

    async fn register_cross_project_store(&self, project: &ProjectEntry) -> Result<Option<u16>>;

    async fn bump_access_counts(&self, keys: &[(StoreTarget, i64)]) -> Result<()>;

    async fn query_self_traits(&self, _query: &str, _limit: usize) -> Result<Vec<SelfTrait>> {
        Ok(Vec::new())
    }

    async fn record_recall_trace(&self, _trace: &RecallTraceRecord) -> Result<()> {
        Ok(())
    }

    async fn fetch_document_siblings(
        &self,
        _store: StoreTarget,
        _title_prefix: &str,
        _limit: usize,
    ) -> Result<Vec<HydratedItem>> {
        Ok(Vec::new())
    }
}

#[async_trait]
pub trait InferenceProvider: Send + Sync {
    fn model_ready(&self) -> bool;
    fn semantic_visual_ready(&self) -> bool {
        false
    }
    fn active_text_model_id(&self) -> &str {
        "hash-ngram-384-v1"
    }
    fn active_visual_model_id(&self) -> &str {
        "color-layout-512-v1"
    }
    async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>>;
    async fn embed_visual_text(&self, text: &str) -> Result<QuantizedVec512>;
    async fn embed_visual_image(&self, rgb_bytes: &[u8], w: u32, h: u32) -> Result<QuantizedVec512>;
    async fn rerank_batch(&self, query: &str, docs: &[&str]) -> Result<Vec<f32>>;
}

#[derive(Debug, Clone)]
pub struct RequestAuth {
    pub tenant_id: String,
    pub allow_private: bool,
}

impl Default for RequestAuth {
    fn default() -> Self {
        Self {
            tenant_id: "local".into(),
            allow_private: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TenantScope {
    pub tenant_id: String,
    pub max_sensitivity: Sensitivity,
}

#[derive(Debug, Clone, Copy)]
pub enum PolicyAction {
    Read,
    Write,
    Admin,
}

pub trait AuthTenantPolicy: Send + Sync {
    fn authorize(&self, ctx: &RequestAuth, _action: PolicyAction) -> Result<TenantScope>;
}

#[derive(Debug, Default)]
pub struct LocalSingleUserPolicy;

impl AuthTenantPolicy for LocalSingleUserPolicy {
    fn authorize(&self, ctx: &RequestAuth, _action: PolicyAction) -> Result<TenantScope> {
        Ok(TenantScope {
            tenant_id: ctx.tenant_id.clone(),
            max_sensitivity: if ctx.allow_private {
                Sensitivity::Private
            } else {
                Sensitivity::Normal
            },
        })
    }
}

#[async_trait]
pub trait TelemetrySink: Send + Sync {
    async fn emit(&self, event: TelemetryEvent);
}

#[derive(Debug, Default)]
pub struct NoopTelemetry;

#[async_trait]
impl TelemetrySink for NoopTelemetry {
    async fn emit(&self, _event: TelemetryEvent) {}
}
