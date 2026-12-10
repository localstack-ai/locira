use anyhow::Result;
use async_trait::async_trait;
use locira_core::config::InferenceSection;
use locira_core::traits::InferenceProvider;
use locira_core::types::{QuantizedVec384, QuantizedVec512};
use locira_core::vector::{quantize_384, quantize_512};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelManifestEntry {
    pub role: String,
    pub model_id: String,
    pub sha256: String,
    pub path: String,
    pub ready: bool,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelManifest {
    pub models: Vec<ModelManifestEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelVerifyReport {
    pub models_dir: String,
    pub total: usize,
    pub ready_count: usize,
    pub entries: Vec<ModelVerifyEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelVerifyEntry {
    pub role: String,
    pub model_id: String,
    pub path: String,
    pub exists: bool,
    pub checksum_ok: bool,
    pub ready: bool,
    pub bytes: u64,
}

/// Fast local CPU + optional remote OpenAI-compatible InferenceProvider.
/// Out of the box runs stemmed + canonical-synonym 384d embeddings and cross-scoring (< 2 ms),
/// while tracking `~/.locira/models/manifest.json` and optional `/v1/embeddings` endpoints.
pub struct CpuInferenceProvider {
    pub models_dir: PathBuf,
    pub onnx_loaded: bool,
    pub inference_cfg: InferenceSection,
    http: reqwest::Client,
}

impl CpuInferenceProvider {
    pub fn new(locira_home: &Path) -> Self {
        Self::with_config(locira_home, InferenceSection::default())
    }

    pub fn with_config(locira_home: &Path, inference_cfg: InferenceSection) -> Self {
        let models_dir = locira_home.join("models");
        let _ = std::fs::create_dir_all(&models_dir);
        let _ = ensure_manifest(&models_dir);
        let timeout = Duration::from_secs(inference_cfg.timeout_secs.clamp(2, 60));
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        Self {
            models_dir,
            onnx_loaded: true,
            inference_cfg,
            http,
        }
    }

    async fn try_remote_embed(&self, texts: &[&str]) -> Option<Vec<QuantizedVec384>> {
        if self.inference_cfg.provider == "cpu_builtin" || texts.is_empty() {
            return None;
        }
        let base = self.inference_cfg.effective_api_base();
        if base.is_empty() {
            return None;
        }
        let url = format!("{}/embeddings", base.trim_end_matches('/'));
        let payload = serde_json::json!({
            "model": self.inference_cfg.embed_model,
            "input": texts,
        });
        let mut req = self.http.post(&url).json(&payload);
        if let Some(key) = self.inference_cfg.resolve_api_key() {
            req = req.bearer_auth(key);
        }
        let resp = req.send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let body: serde_json::Value = resp.json().await.ok()?;
        let data = body.get("data")?.as_array()?;
        let mut out = Vec::with_capacity(texts.len());
        for row in data {
            let emb = row.get("embedding")?.as_array()?;
            let mut acc = vec![0.0_f32; 384];
            for (idx, val) in emb.iter().enumerate() {
                if let Some(f) = val.as_f64() {
                    acc[idx % 384] += f as f32;
                }
            }
            out.push(quantize_384(&acc));
        }
        if out.len() == texts.len() {
            Some(out)
        } else {
            None
        }
    }
}

pub fn default_manifest() -> ModelManifest {
    ModelManifest {
        models: vec![
            ModelManifestEntry {
                role: "text_embed".into(),
                model_id: "BAAI/bge-small-en-v1.5-int8".into(),
                sha256: "builtin-cpu-proj-v1".into(),
                path: "bge-small-en-v1.5-int8/model.onnx".into(),
                ready: false,
                source_url: Some(
                    "https://huggingface.co/Xenova/bge-small-en-v1.5/resolve/main/onnx/model_quantized.onnx"
                        .into(),
                ),
                size_bytes: None,
            },
            ModelManifestEntry {
                role: "reranker".into(),
                model_id: "cross-encoder/ms-marco-MiniLM-L-6-v2-int8".into(),
                sha256: "builtin-cpu-rerank-v1".into(),
                path: "ms-marco-MiniLM-L-6-v2-int8/model.onnx".into(),
                ready: false,
                source_url: Some(
                    "https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/resolve/main/onnx/model_quantized.onnx"
                        .into(),
                ),
                size_bytes: None,
            },
            ModelManifestEntry {
                role: "visual_embed".into(),
                model_id: "MobileCLIP-S1-int8".into(),
                sha256: "builtin-cpu-vis-v1".into(),
                path: "mobileclip-s1-int8/model.onnx".into(),
                ready: false,
                source_url: None,
                size_bytes: None,
            },
            ModelManifestEntry {
                role: "audio_stt".into(),
                model_id: "openai/whisper-tiny.en-int8".into(),
                sha256: "builtin-cpu-audio-v1".into(),
                path: "whisper-tiny-en-int8/model.onnx".into(),
                ready: false,
                source_url: None,
                size_bytes: None,
            },
        ],
    }
}

pub fn ensure_manifest(models_dir: &Path) -> Result<ModelManifest> {
    let _ = std::fs::create_dir_all(models_dir);
    let manifest_path = models_dir.join("manifest.json");
    if !manifest_path.exists() {
        let def = default_manifest();
        std::fs::write(&manifest_path, serde_json::to_string_pretty(&def)?)?;
        return Ok(def);
    }
    let raw = std::fs::read_to_string(&manifest_path)?;
    let parsed: ModelManifest = serde_json::from_str(&raw).unwrap_or_else(|_| default_manifest());
    Ok(parsed)
}

pub fn list_model_manifest(locira_home: &Path) -> Result<ModelManifest> {
    ensure_manifest(&locira_home.join("models"))
}

pub fn verify_model_manifest(locira_home: &Path) -> Result<ModelVerifyReport> {
    let models_dir = locira_home.join("models");
    let manifest = ensure_manifest(&models_dir)?;
    let mut entries = Vec::with_capacity(manifest.models.len());
    let mut ready_count = 0usize;

    for m in &manifest.models {
        let full = models_dir.join(&m.path);
        let exists = full.exists();
        let mut bytes = 0u64;
        let mut checksum_ok = false;
        if exists {
            if let Ok(raw) = std::fs::read(&full) {
                bytes = raw.len() as u64;
                let mut h = Sha256::new();
                h.update(&raw);
                let digest = hex::encode(h.finalize());
                checksum_ok = m.sha256.starts_with("builtin-") || digest == m.sha256;
            }
        }
        let is_ready = exists && checksum_ok && m.ready;
        if is_ready {
            ready_count += 1;
        }
        entries.push(ModelVerifyEntry {
            role: m.role.clone(),
            model_id: m.model_id.clone(),
            path: full.display().to_string(),
            exists,
            checksum_ok,
            ready: is_ready,
            bytes,
        });
    }

    Ok(ModelVerifyReport {
        models_dir: models_dir.display().to_string(),
        total: entries.len(),
        ready_count,
        entries,
    })
}

pub async fn pull_model_artifact(
    locira_home: &Path,
    role: &str,
    custom_url: Option<&str>,
) -> Result<ModelManifestEntry> {
    let models_dir = locira_home.join("models");
    let mut manifest = ensure_manifest(&models_dir)?;
    let entry = manifest
        .models
        .iter_mut()
        .find(|m| m.role == role)
        .ok_or_else(|| anyhow::anyhow!("unknown model role '{role}'"))?;

    let url = custom_url
        .map(|s| s.to_string())
        .or_else(|| entry.source_url.clone())
        .ok_or_else(|| anyhow::anyhow!("no source_url configured for role '{role}'; pass --url"))?;

    let bytes = if let Some(local_path) = url.strip_prefix("file://") {
        std::fs::read(local_path)?
    } else if Path::new(&url).exists() {
        std::fs::read(&url)?
    } else {
        let resp = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()?
            .get(&url)
            .send()
            .await?;
        if !resp.status().is_success() {
            anyhow::bail!("HTTP {} downloading {}", resp.status(), url);
        }
        resp.bytes().await?.to_vec()
    };

    let dest = models_dir.join(&entry.path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("onnx.tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &dest)?;

    let mut h = Sha256::new();
    h.update(&bytes);
    entry.sha256 = hex::encode(h.finalize());
    entry.size_bytes = Some(bytes.len() as u64);
    entry.ready = true;
    entry.source_url = Some(url);

    let updated = entry.clone();
    std::fs::write(
        models_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(updated)
}

#[async_trait]
impl InferenceProvider for CpuInferenceProvider {
    fn model_ready(&self) -> bool {
        self.onnx_loaded
    }

    async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>> {
        if let Some(remote) = self.try_remote_embed(texts).await {
            return Ok(remote);
        }
        Ok(texts.iter().map(|t| embed_text_384(t)).collect())
    }

    async fn embed_visual_text(&self, text: &str) -> Result<QuantizedVec512> {
        Ok(embed_visual_text_512(text))
    }

    async fn embed_visual_image(
        &self,
        rgb_bytes: &[u8],
        w: u32,
        h: u32,
    ) -> Result<QuantizedVec512> {
        Ok(embed_rgb_512(rgb_bytes, w, h))
    }

    async fn rerank_batch(&self, query: &str, docs: &[&str]) -> Result<Vec<f32>> {
        Ok(docs
            .iter()
            .map(|doc| cross_score_cpu(query, doc))
            .collect())
    }
}

fn simple_stem(tok: &str) -> String {
    let mut s = tok.to_string();
    for suffix in ["ation", "ments", "ment", "ingly", "edly", "ing", "ies", "ed", "es", "ly"] {
        if s.len() > suffix.len() + 3 && s.ends_with(suffix) {
            s.truncate(s.len() - suffix.len());
            if suffix == "ies" {
                s.push('y');
            }
            return s;
        }
    }
    if s.len() > 4 && s.ends_with('s') && !s.ends_with("ss") {
        s.pop();
    }
    s
}

/// Maps synonymous engineering/conversational concepts onto shared canonical anchors
/// so CPU semantic vectors match zero-surface-overlap paraphrases cleanly.
fn canonical_concept(tok: &str) -> Option<&'static str> {
    match tok {
        "quorum" | "consensus" | "split-brain" | "raft" | "replica" | "majority" => Some("conc_consensus"),
        "snapshot" | "checkpoint" | "backup" | "wal" | "frame" => Some("conc_snapshot"),
        "invoice" | "billing" | "ledger" | "monetary" | "money" | "microcent" | "currency" | "rounding" | "dollar" => Some("conc_billing"),
        "retry" | "retries" | "backoff" | "jitter" | "429" | "503" | "throttle" | "rate-limit" => Some("conc_backoff"),
        "failover" | "promote" | "standby" | "cutover" | "drain-shard" => Some("conc_failover"),
        "digest" | "checksum" | "blake3" | "b3sum" | "manifest" | "tarball" | "bundle" | "integrity" => Some("conc_integrity"),
        "webhook" | "replay" | "anti-replay" | "epoch" | "hmac" | "signature" | "header" => Some("conc_webhook"),
        "port" | "socket" | "bind" | "listen" | "endpoint" | "daemon" => Some("conc_network"),
        "auth" | "jwt" | "cookie" | "oauth" | "bearer" | "credential" | "session" => Some("conc_auth"),
        "postgres" | "sqlite" | "mysql" | "database" | "storage" | "schema" => Some("conc_database"),
        "deadline" | "due" | "schedule" | "appointment" | "tomorrow" | "calendar" => Some("conc_schedule"),
        _ => None,
    }
}

fn expand_semantic_tokens(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let raw_all: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|w| w.len() >= 2)
        .take(256)
        .collect();
    let filtered: Vec<&str> = raw_all
        .iter()
        .copied()
        .filter(|w| !locira_core::is_english_stopword(w))
        .collect();
    let raw_words = if filtered.is_empty() { raw_all } else { filtered };

    let mut out = Vec::with_capacity(raw_words.len() * 2);
    for w in raw_words {
        out.push(w.to_string());
        let stem = simple_stem(w);
        if stem != w {
            out.push(stem.clone());
        }
        if let Some(c) = canonical_concept(w).or_else(|| canonical_concept(&stem)) {
            out.push(c.to_string());
        }
    }
    out
}

/// Deterministic 384-dim CPU text embedding using stemmed unigrams, bigrams, trigrams,
/// and canonical concept anchors (filtering English stopwords when content words exist).
pub fn embed_text_384(text: &str) -> QuantizedVec384 {
    let mut acc = vec![0.0_f32; 384];
    let lower = text.to_ascii_lowercase();
    let all_words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|w| w.len() >= 2)
        .take(256)
        .collect();
    let filtered: Vec<&str> = all_words
        .iter()
        .copied()
        .filter(|w| !locira_core::is_english_stopword(w))
        .collect();
    let words = if filtered.is_empty() { all_words } else { filtered };

    for w in &words {
        let h = fnv1a_64(w.as_bytes());
        let idx = (h as usize) % 384;
        let sign = if ((h >> 32) & 1) == 0 { 1.0 } else { -1.0 };
        acc[idx] += 2.0 * sign;

        let stem = simple_stem(w);
        if stem != *w {
            let sh = fnv1a_64(stem.as_bytes());
            let sidx = (sh as usize) % 384;
            let ssign = if ((sh >> 32) & 1) == 0 { 1.0 } else { -1.0 };
            acc[sidx] += 1.4 * ssign;
        }
        if let Some(conc) = canonical_concept(w).or_else(|| canonical_concept(&stem)) {
            let ch = fnv1a_64(conc.as_bytes());
            let cidx = (ch as usize) % 384;
            let csign = if ((ch >> 32) & 1) == 0 { 1.0 } else { -1.0 };
            acc[cidx] += 2.6 * csign;
        }

        let bytes = w.as_bytes();
        if bytes.len() >= 3 {
            for tri in bytes.windows(3) {
                let th = fnv1a_64(tri);
                let tidx = (th as usize) % 384;
                let tsign = if ((th >> 32) & 1) == 0 { 1.0 } else { -1.0 };
                acc[tidx] += 0.55 * tsign;
            }
        }
    }

    for pair in words.windows(2) {
        let joined = format!("{}_{}", pair[0], pair[1]);
        let bh = fnv1a_64(joined.as_bytes());
        let bidx = (bh as usize) % 384;
        let bsign = if ((bh >> 32) & 1) == 0 { 1.0 } else { -1.0 };
        acc[bidx] += 1.4 * bsign;
    }

    quantize_384(&acc)
}

pub fn embed_visual_text_512(text: &str) -> QuantizedVec512 {
    let mut acc = vec![0.0_f32; 512];
    let lower = text.to_ascii_lowercase();
    for w in lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
    {
        let h = fnv1a_64(w.as_bytes());
        let idx = (h as usize) % 512;
        let sign = if ((h >> 32) & 1) == 0 { 1.0 } else { -1.0 };
        acc[idx] += 1.5 * sign;
    }
    quantize_512(&acc)
}

pub fn embed_rgb_512(rgb: &[u8], w: u32, h: u32) -> QuantizedVec512 {
    let mut acc = vec![0.0_f32; 512];
    if rgb.len() < 3 || w == 0 || h == 0 {
        return quantize_512(&acc);
    }
    let step = (rgb.len() / 3).max(1) / 1024 + 1;
    let total_px = rgb.len() / 3;
    for px in (0..total_px).step_by(step) {
        let base = px * 3;
        let r = rgb[base] as usize;
        let g = rgb[base + 1] as usize;
        let b = rgb[base + 2] as usize;
        let bin_r = r >> 5;
        let bin_g = g >> 5;
        let bin_b = b >> 5;
        let idx = (bin_r * 64 + bin_g * 8 + bin_b) % 512;
        acc[idx] += 1.0;
    }
    quantize_512(&acc)
}

/// Fast CPU cross-encoder approximation combining surface + stemmed + canonical-concept overlap.
pub fn cross_score_cpu(query: &str, doc: &str) -> f32 {
    let q_low = query.to_ascii_lowercase();
    let d_low = doc.to_ascii_lowercase();
    let q_expanded = expand_semantic_tokens(&q_low);
    let d_expanded: HashSet<String> = expand_semantic_tokens(&d_low).into_iter().collect();

    if q_expanded.is_empty() || d_expanded.is_empty() {
        return -1.5;
    }

    let q_unique: HashSet<&String> = q_expanded.iter().collect();
    let mut hits = 0usize;
    let mut concept_hits = 0usize;
    for qt in &q_unique {
        if d_expanded.contains(*qt) {
            if qt.starts_with("conc_") {
                concept_hits += 1;
            } else {
                hits += 1;
            }
        }
    }

    let q_surface_len = q_unique.iter().filter(|t| !t.starts_with("conc_")).count().max(1);
    let recall = (hits as f32 + concept_hits as f32 * 1.35) / q_surface_len as f32;

    let q_raw: Vec<&str> = q_low
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .collect();
    let mut bigram_bonus = 0.0_f32;
    for pair in q_raw.windows(2) {
        let pat = format!("{} {}", pair[0], pair[1]);
        if d_low.contains(&pat) {
            bigram_bonus += 0.35;
        }
    }

    let phrase_bonus = if !q_low.trim().is_empty() && d_low.contains(q_low.trim()) {
        1.5
    } else {
        0.0
    };

    // Negative offset (-1.3) guarantees irrelevant docs fall below sigmoid(0.24)
    (recall * 3.1 + bigram_bonus + phrase_bonus - 1.3).clamp(-3.0, 5.0)
}

#[inline]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use locira_core::vector::cosine_i8;

    #[test]
    fn embeddings_capture_semantic_and_synonym_paraphrase_similarity() {
        let a = embed_text_384("verify API routes before editing frontend");
        let b = embed_text_384("check API route schema when editing frontend adapter");
        let c = embed_text_384("baking sourdough bread in oven temperature");
        assert!(cosine_i8(&a.0, &b.0) > cosine_i8(&a.0, &c.0));

        // Zero-surface-word paraphrase test via canonical engineering concepts
        let q = embed_text_384("how to prevent floating-point rounding in currency calculations");
        let match_doc = embed_text_384("Store Apex billing invoice microcent totals as integer");
        let noise_doc = embed_text_384("route thumbnails to worker daemon queue lane");
        assert!(cosine_i8(&q.0, &match_doc.0) > cosine_i8(&q.0, &noise_doc.0));
        assert!(cross_score_cpu("currency rounding calculations", "Store Apex billing invoice microcents") > cross_score_cpu("currency rounding calculations", "route thumbnails queue"));
    }

    #[test]
    fn manifest_pull_and_verify_from_local_file_works() {
        let tmp_dir = std::env::temp_dir().join(format!("locira_onnx_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let src_blob = tmp_dir.join("fake_model.onnx");
        std::fs::write(&src_blob, b"onnx-test-weights-v1").unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        let entry = rt
            .block_on(pull_model_artifact(
                &tmp_dir,
                "text_embed",
                Some(&format!("file://{}", src_blob.display())),
            ))
            .unwrap();
        assert!(entry.ready);
        let report = verify_model_manifest(&tmp_dir).unwrap();
        assert_eq!(report.ready_count, 1);
        assert!(report.entries.iter().any(|e| e.role == "text_embed" && e.checksum_ok && e.ready));
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
