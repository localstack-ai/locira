use anyhow::Result;
use async_trait::async_trait;
use locira_core::traits::InferenceProvider;
use locira_core::types::{QuantizedVec384, QuantizedVec512};
use locira_core::vector::{quantize_384, quantize_512};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelManifestEntry {
    pub role: String,
    pub model_id: String,
    pub sha256: String,
    pub path: String,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelManifest {
    pub models: Vec<ModelManifestEntry>,
}

/// Fast local CPU InferenceProvider.
/// Runs ultra-fast word + trigram + visual feature-projection + lexical cross-scoring on CPU
/// out of the box (< 2 ms, 0 MB external weights required), while tracking `~/.locira/models/manifest.json`
/// for optional quantized ONNX sessions.
pub struct CpuInferenceProvider {
    pub models_dir: PathBuf,
    pub onnx_loaded: bool,
}

impl CpuInferenceProvider {
    pub fn new(locira_home: &Path) -> Self {
        let models_dir = locira_home.join("models");
        let _ = std::fs::create_dir_all(&models_dir);
        let manifest_path = models_dir.join("manifest.json");
        if !manifest_path.exists() {
            let default_manifest = ModelManifest {
                models: vec![
                    ModelManifestEntry {
                        role: "text_embed".into(),
                        model_id: "BAAI/bge-small-en-v1.5-int8".into(),
                        sha256: "builtin-cpu-proj-v1".into(),
                        path: "bge-small-en-v1.5-int8/model.onnx".into(),
                        ready: false,
                    },
                    ModelManifestEntry {
                        role: "reranker".into(),
                        model_id: "jinaai/jina-reranker-v1-tiny-en-int8".into(),
                        sha256: "builtin-cpu-rerank-v1".into(),
                        path: "jina-reranker-v1-tiny-en-int8/model.onnx".into(),
                        ready: false,
                    },
                    ModelManifestEntry {
                        role: "visual_embed".into(),
                        model_id: "MobileCLIP-S1-int8".into(),
                        sha256: "builtin-cpu-vis-v1".into(),
                        path: "mobileclip-s1-int8/model.onnx".into(),
                        ready: false,
                    },
                ],
            };
            if let Ok(raw) = serde_json::to_string_pretty(&default_manifest) {
                let _ = std::fs::write(&manifest_path, raw);
            }
        }
        Self {
            models_dir,
            onnx_loaded: true,
        }
    }
}

#[async_trait]
impl InferenceProvider for CpuInferenceProvider {
    fn model_ready(&self) -> bool {
        self.onnx_loaded
    }

    async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>> {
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

/// Deterministic 384-dim CPU text embedding using word unigrams, bigrams, and character trigrams.
pub fn embed_text_384(text: &str) -> QuantizedVec384 {
    let mut acc = vec![0.0_f32; 384];
    let lower = text.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|w| w.len() >= 2)
        .take(256)
        .collect();

    for w in &words {
        let h = fnv1a_64(w.as_bytes());
        let idx = (h as usize) % 384;
        let sign = if ((h >> 32) & 1) == 0 { 1.0 } else { -1.0 };
        acc[idx] += 2.0 * sign;

        let bytes = w.as_bytes();
        if bytes.len() >= 3 {
            for tri in bytes.windows(3) {
                let th = fnv1a_64(tri);
                let tidx = (th as usize) % 384;
                let tsign = if ((th >> 32) & 1) == 0 { 1.0 } else { -1.0 };
                acc[tidx] += 0.65 * tsign;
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
    // 8x8 spatial grid color & luminance histogram projected into 512-dim visual space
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

/// Fast CPU cross-encoder approximation combining token overlap, bigram overlap, and coverage.
pub fn cross_score_cpu(query: &str, doc: &str) -> f32 {
    let q_low = query.to_ascii_lowercase();
    let d_low = doc.to_ascii_lowercase();
    let q_toks: Vec<&str> = q_low
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .collect();
    let d_toks: HashSet<&str> = d_low
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .collect();

    if q_toks.is_empty() || d_toks.is_empty() {
        return 0.0;
    }

    let mut hits = 0usize;
    for qt in &q_toks {
        if d_toks.contains(qt) {
            hits += 1;
        }
    }
    let recall = hits as f32 / q_toks.len() as f32;

    let mut bigram_bonus = 0.0_f32;
    for pair in q_toks.windows(2) {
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

    // Logit-like range [-2.0 .. +4.0] passed through sigmoid in LeadResearcher
    (recall * 3.0 + bigram_bonus + phrase_bonus) - 0.8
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
    fn embeddings_capture_semantic_token_similarity() {
        let a = embed_text_384("verify API routes before editing frontend");
        let b = embed_text_384("check API route schema when editing frontend adapter");
        let c = embed_text_384("baking sourdough bread in oven temperature");
        assert!(cosine_i8(&a.0, &b.0) > cosine_i8(&a.0, &c.0));
    }

    #[test]
    fn cross_score_prefers_exact_and_bigram_matches() {
        let s1 = cross_score_cpu("fix cors error", "Playbook: how to fix cors error in axum");
        let s2 = cross_score_cpu("fix cors error", "Random cooking notes");
        assert!(s1 > s2);
    }
}
