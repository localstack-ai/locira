use anyhow::Result;
use async_trait::async_trait;
use locira_core::config::InferenceSection;
use locira_core::traits::InferenceProvider;
use locira_core::types::{QuantizedVec384, QuantizedVec512};
use locira_core::vector::{quantize_384, quantize_512, quantize_vec};
use ort::environment::Environment;
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokenizers::{PaddingParams, Tokenizer, TruncationParams, TruncationStrategy};

pub const ALLOWED_LICENSES: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "Zlib",
    "BSL-1.0",
    "CC0-1.0",
    "CDLA-Permissive-2.0",
];

pub fn is_commercial_license_allowed(license: &str) -> bool {
    ALLOWED_LICENSES.iter().any(|l| l.eq_ignore_ascii_case(license.trim()))
}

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
    pub tokenizer_url: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default = "default_license_unknown")]
    pub license: String,
    #[serde(default)]
    pub license_url: Option<String>,
    #[serde(default)]
    pub dims: usize,
    #[serde(default = "default_pooling_cls")]
    pub pooling: String,
    #[serde(default)]
    pub query_prefix: Option<String>,
}

fn default_license_unknown() -> String {
    "user-supplied".to_string()
}

fn default_pooling_cls() -> String {
    "cls".to_string()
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

static ORT_ENV: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();

fn ort_err<E: std::fmt::Display>(e: E) -> anyhow::Error {
    anyhow::anyhow!("ort error: {e}")
}

fn shared_ort_env() -> Result<Environment> {
    let res = ORT_ENV.get_or_init(|| {
        ort::init()
            .with_name("locira")
            .build()
            .map_err(|e| format!("ort init failed: {e}"))
    });
    match res {
        Ok(env) => Ok(env.clone()),
        Err(msg) => anyhow::bail!("{msg}"),
    }
}

fn cpu_intra_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4)
}

/// Projects an arbitrary float embedding vector onto 384 dims cleanly:
/// exact 1:1 copy for native 384-dim models (e.g., BGE-small-en-v1.5),
/// deterministic signed random projection for other dimensions (preserving cosine).
pub fn project_to_384(raw: &[f32]) -> QuantizedVec384 {
    if raw.len() == 384 {
        return quantize_384(raw);
    }
    let mut acc = vec![0.0_f32; 384];
    for (i, &v) in raw.iter().enumerate() {
        let mut x = (i as u64).wrapping_add(0x9e3779b97f4a7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        let idx = (x as usize) % 384;
        let sign = if ((x >> 32) & 1) == 0 { 1.0 } else { -1.0 };
        acc[idx] += v * sign;
    }
    quantize_384(&acc)
}

pub fn split_windows(s: &str, win_chars: usize, stride: usize, max_windows: usize) -> Vec<&str> {
    if win_chars == 0 || stride == 0 {
        return vec![s];
    }
    let char_offsets: Vec<usize> = s.char_indices().map(|(idx, _)| idx).collect();
    let total_chars = char_offsets.len();
    if total_chars <= win_chars || max_windows <= 1 {
        let end = char_offsets.get(win_chars).copied().unwrap_or(s.len());
        return vec![&s[..end]];
    }
    let mut windows = Vec::new();
    let mut start_c = 0usize;
    while start_c < total_chars && windows.len() < max_windows {
        let end_c = (start_c + win_chars).min(total_chars);
        let byte_start = char_offsets[start_c];
        let byte_end = if end_c < total_chars {
            char_offsets[end_c]
        } else {
            s.len()
        };
        windows.push(&s[byte_start..byte_end]);
        if end_c == total_chars {
            break;
        }
        start_c += stride;
    }
    // Always ensure the final tail slice is covered if max_windows stopped early
    let last_covered_end = ((windows.len().saturating_sub(1)) * stride + win_chars).min(total_chars);
    if last_covered_end < total_chars {
        let tail_c = total_chars.saturating_sub(win_chars);
        let tail_start = char_offsets.get(tail_c).copied().unwrap_or(0);
        if windows.len() >= max_windows {
            windows.pop();
        }
        windows.push(&s[tail_start..]);
    }
    windows
}

pub fn split_head_tail(s: &str, win_chars: usize) -> Vec<&str> {
    split_windows(s, win_chars, win_chars, 2)
}

fn l2_normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-8 {
        v.iter().map(|x| x / norm).collect()
    } else {
        v.to_vec()
    }
}

pub struct OnnxEmbedEngine {
    session: Mutex<Session>,
    tokenizer: Mutex<Tokenizer>,
    expects_token_type_ids: bool,
    pad_id: i64,
    pooling: String,
    truncate_dims: usize,
    query_prefix: Option<String>,
}

impl OnnxEmbedEngine {
    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_with_options(dir, "cls", 0, None)
    }

    pub fn load_with_options(
        dir: &Path,
        pooling: &str,
        truncate_dims: usize,
        query_prefix: Option<String>,
    ) -> Result<Self> {
        let model_path = dir.join("model.onnx");
        let tok_path = dir.join("tokenizer.json");
        if !model_path.exists() || !tok_path.exists() {
            anyhow::bail!("missing ONNX model or tokenizer in {}", dir.display());
        }
        let env = shared_ort_env()?;
        let session = Session::builder(&env)
            .map_err(ort_err)?
            .with_intra_threads(cpu_intra_threads())
            .map_err(ort_err)?
            .commit_from_file(&model_path)
            .map_err(ort_err)?;
        let expects_token_type_ids = session
            .inputs()
            .iter()
            .any(|i| i.name() == "token_type_ids");
        let mut tokenizer = Tokenizer::from_file(&tok_path)
            .map_err(|e| anyhow::anyhow!("tokenizer load failed: {e}"))?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: 512,
                ..Default::default()
            }))
            .map_err(|e| anyhow::anyhow!("tokenizer truncation failed: {e}"))?;
        let pad_id = tokenizer
            .token_to_id("[PAD]")
            .or_else(|| tokenizer.token_to_id("<pad>"))
            .or_else(|| tokenizer.token_to_id("<|endoftext|>"))
            .unwrap_or(0) as i64;
        tokenizer.with_padding(Some(PaddingParams {
            pad_id: pad_id as u32,
            ..Default::default()
        }));

        Ok(Self {
            session: Mutex::new(session),
            tokenizer: Mutex::new(tokenizer),
            expects_token_type_ids,
            pad_id,
            pooling: pooling.to_ascii_lowercase(),
            truncate_dims,
            query_prefix,
        })
    }

    pub fn embed_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let prepared: Vec<String> = texts
            .iter()
            .map(|t| {
                if let Some(ref p) = self.query_prefix {
                    if !p.is_empty() && !t.starts_with(p) {
                        return format!("{p}{t}");
                    }
                }
                (*t).to_string()
            })
            .collect();
        let mut windows: Vec<(usize, &str)> = Vec::with_capacity(prepared.len());
        for (orig_idx, t) in prepared.iter().enumerate() {
            if t.chars().count() > 1800 {
                for slice in split_head_tail(t, 1600) {
                    windows.push((orig_idx, slice));
                }
            } else {
                windows.push((orig_idx, t.as_str()));
            }
        }
        windows.sort_by_key(|(_, s)| s.len());

        let mut accum: Vec<Option<Vec<f32>>> = vec![None; prepared.len()];
        for chunk in windows.chunks(16) {
            let encodings = {
                let tok = self
                    .tokenizer
                    .lock()
                    .map_err(|_| anyhow::anyhow!("embed tokenizer mutex poisoned"))?;
                let inputs: Vec<&str> = chunk.iter().map(|(_, s)| *s).collect();
                tok.encode_batch(inputs, true)
                    .map_err(|e| anyhow::anyhow!("embed tokenize failed: {e}"))?
            };

            let batch = encodings.len();
            let max_len = encodings
                .iter()
                .map(|e| e.get_ids().len())
                .max()
                .unwrap_or(1)
                .max(1);
            let mut ids_flat = vec![self.pad_id; batch * max_len];
            let mut mask_flat = vec![0_i64; batch * max_len];
            let mut types_flat = vec![0_i64; batch * max_len];
            let mut row_masks: Vec<Vec<i64>> = Vec::with_capacity(batch);

            for (b, enc) in encodings.iter().enumerate() {
                let ids = enc.get_ids();
                let mask = enc.get_attention_mask();
                let types = enc.get_type_ids();
                let row_off = b * max_len;
                let mut rmask = vec![0_i64; max_len];
                for t in 0..ids.len().min(max_len) {
                    ids_flat[row_off + t] = ids[t] as i64;
                    let m = mask[t] as i64;
                    mask_flat[row_off + t] = m;
                    rmask[t] = m;
                    types_flat[row_off + t] = types.get(t).copied().unwrap_or(0) as i64;
                }
                row_masks.push(rmask);
            }

            let mut ort_inputs: Vec<(&'static str, SessionInputValue<'static>)> = vec![
                (
                    "input_ids",
                    Tensor::from_array(([batch, max_len], ids_flat))
                        .map_err(ort_err)?
                        .into(),
                ),
                (
                    "attention_mask",
                    Tensor::from_array(([batch, max_len], mask_flat))
                        .map_err(ort_err)?
                        .into(),
                ),
            ];
            if self.expects_token_type_ids {
                ort_inputs.push((
                    "token_type_ids",
                    Tensor::from_array(([batch, max_len], types_flat))
                        .map_err(ort_err)?
                        .into(),
                ));
            }

            let mut session = self
                .session
                .lock()
                .map_err(|_| anyhow::anyhow!("embed session mutex poisoned"))?;
            let outputs = session.run(ort_inputs).map_err(ort_err)?;
            let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(ort_err)?;
            let dims: &[i64] = &**shape;
            match dims.len() {
                3 => {
                    let seq_len = dims[1].max(1) as usize;
                    let hid = dims[2].max(1) as usize;
                    for (b, &(orig_idx, _)) in chunk.iter().enumerate() {
                        let base = b * seq_len * hid;
                        let rmask = &row_masks[b];
                        let pooled = match self.pooling.as_str() {
                            "mean" => {
                                let mut mean = vec![0.0_f32; hid];
                                let mut count = 0.0_f32;
                                for t in 0..seq_len.min(rmask.len()) {
                                    if rmask[t] > 0 {
                                        let off = base + t * hid;
                                        for (d, val) in data[off..off + hid].iter().enumerate() {
                                            mean[d] += *val;
                                        }
                                        count += 1.0;
                                    }
                                }
                                if count > 0.0 {
                                    for v in &mut mean {
                                        *v /= count;
                                    }
                                }
                                mean
                            }
                            "last_token" => {
                                let last_t = rmask
                                    .iter()
                                    .rposition(|&m| m > 0)
                                    .unwrap_or(0)
                                    .min(seq_len - 1);
                                let off = base + last_t * hid;
                                data[off..off + hid].to_vec()
                            }
                            _ => data[base..base + hid].to_vec(),
                        };
                        let normed = l2_normalize(&pooled);
                        match accum[orig_idx] {
                            Some(ref mut prev) => {
                                for (dst, src) in prev.iter_mut().zip(normed.iter()) {
                                    *dst += src;
                                }
                            }
                            None => accum[orig_idx] = Some(normed),
                        }
                    }
                }
                2 => {
                    // [B, D]
                    let hid = dims[1].max(1) as usize;
                    for (b, &(orig_idx, _)) in chunk.iter().enumerate() {
                        let start = b * hid;
                        let normed = l2_normalize(&data[start..start + hid]);
                        match accum[orig_idx] {
                            Some(ref mut prev) => {
                                for (dst, src) in prev.iter_mut().zip(normed.iter()) {
                                    *dst += src;
                                }
                            }
                            None => accum[orig_idx] = Some(normed),
                        }
                    }
                }
                other => anyhow::bail!("unexpected ONNX embedding output rank: {other}"),
            }
        }
        Ok(accum
            .into_iter()
            .map(|opt| {
                let raw = opt.unwrap_or_else(|| vec![0.0_f32; 384]);
                let normed = l2_normalize(&raw);
                let final_vec = if self.truncate_dims > 0 && normed.len() > self.truncate_dims {
                    l2_normalize(&normed[..self.truncate_dims])
                } else {
                    normed
                };
                QuantizedVec384(quantize_vec(&final_vec))
            })
            .collect())
    }
}

pub struct OnnxRerankEngine {
    session: Mutex<Session>,
    tokenizer: Mutex<Tokenizer>,
    expects_token_type_ids: bool,
    pad_id: i64,
}

impl OnnxRerankEngine {
    pub fn load(dir: &Path) -> Result<Self> {
        let model_path = dir.join("model.onnx");
        let tok_path = dir.join("tokenizer.json");
        if !model_path.exists() || !tok_path.exists() {
            anyhow::bail!("missing ONNX reranker or tokenizer in {}", dir.display());
        }
        let env = shared_ort_env()?;
        let session = Session::builder(&env)
            .map_err(ort_err)?
            .with_intra_threads(cpu_intra_threads())
            .map_err(ort_err)?
            .commit_from_file(&model_path)
            .map_err(ort_err)?;
        let expects_token_type_ids = session
            .inputs()
            .iter()
            .any(|i| i.name() == "token_type_ids");
        let mut tokenizer = Tokenizer::from_file(&tok_path)
            .map_err(|e| anyhow::anyhow!("rerank tokenizer load failed: {e}"))?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: 320,
                strategy: TruncationStrategy::LongestFirst,
                ..Default::default()
            }))
            .map_err(|e| anyhow::anyhow!("rerank truncation failed: {e}"))?;
        let pad_id = tokenizer
            .token_to_id("[PAD]")
            .or_else(|| tokenizer.token_to_id("<pad>"))
            .or_else(|| tokenizer.token_to_id("<|pad|>"))
            .unwrap_or(0) as i64;
        tokenizer.with_padding(Some(PaddingParams {
            pad_id: pad_id as u32,
            ..Default::default()
        }));

        Ok(Self {
            session: Mutex::new(session),
            tokenizer: Mutex::new(tokenizer),
            expects_token_type_ids,
            pad_id,
        })
    }

    pub fn rerank_batch(&self, query: &str, docs: &[&str]) -> Result<Vec<f32>> {
        if docs.is_empty() {
            return Ok(Vec::new());
        }
        // Expand long documents (> 760 chars) into focused 760-char sliding windows (stride 620)
        // and take MaxP across windows so isolated turns inside mixed chunks score cleanly with minimal passes.
        let mut windows: Vec<(usize, &str)> = Vec::with_capacity(docs.len());
        for (orig_idx, &doc) in docs.iter().enumerate() {
            if doc.chars().count() > 760 {
                for slice in split_windows(doc, 760, 620, 4) {
                    windows.push((orig_idx, slice));
                }
            } else {
                windows.push((orig_idx, doc));
            }
        }
        windows.sort_by_key(|(_, s)| s.len());
        let mut out = vec![f32::NEG_INFINITY; docs.len()];

        for win_chunk in windows.chunks(8) {
            let encodings = {
                let tok = self
                    .tokenizer
                    .lock()
                    .map_err(|_| anyhow::anyhow!("rerank tokenizer mutex poisoned"))?;
                let pairs: Vec<(&str, &str)> =
                    win_chunk.iter().map(|(_, slice)| (query, *slice)).collect();
                tok.encode_batch(pairs, true)
                    .map_err(|e| anyhow::anyhow!("rerank tokenize failed: {e}"))?
            };

            let batch = encodings.len();
            let max_len = encodings
                .iter()
                .map(|e| e.get_ids().len())
                .max()
                .unwrap_or(1)
                .max(1);
            let mut ids_flat = vec![self.pad_id; batch * max_len];
            let mut mask_flat = vec![0_i64; batch * max_len];
            let mut types_flat = vec![0_i64; batch * max_len];

            for (b, enc) in encodings.iter().enumerate() {
                let ids = enc.get_ids();
                let mask = enc.get_attention_mask();
                let types = enc.get_type_ids();
                let row_off = b * max_len;
                for t in 0..ids.len().min(max_len) {
                    ids_flat[row_off + t] = ids[t] as i64;
                    mask_flat[row_off + t] = mask[t] as i64;
                    types_flat[row_off + t] = types.get(t).copied().unwrap_or(0) as i64;
                }
            }

            let mut ort_inputs: Vec<(&'static str, SessionInputValue<'static>)> = vec![
                (
                    "input_ids",
                    Tensor::from_array(([batch, max_len], ids_flat))
                        .map_err(ort_err)?
                        .into(),
                ),
                (
                    "attention_mask",
                    Tensor::from_array(([batch, max_len], mask_flat))
                        .map_err(ort_err)?
                        .into(),
                ),
            ];
            if self.expects_token_type_ids {
                ort_inputs.push((
                    "token_type_ids",
                    Tensor::from_array(([batch, max_len], types_flat))
                        .map_err(ort_err)?
                        .into(),
                ));
            }

            let mut session = self
                .session
                .lock()
                .map_err(|_| anyhow::anyhow!("rerank session mutex poisoned"))?;
            let outputs = session.run(ort_inputs).map_err(ort_err)?;
            let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(ort_err)?;
            let dims: &[i64] = &**shape;
            match dims.len() {
                2 if dims[1] == 1 => {
                    for (b, &(orig_idx, _)) in win_chunk.iter().enumerate() {
                        out[orig_idx] = out[orig_idx].max(data[b]);
                    }
                }
                2 if dims[1] == 2 => {
                    for (b, &(orig_idx, _)) in win_chunk.iter().enumerate() {
                        out[orig_idx] = out[orig_idx].max(data[b * 2 + 1] - data[b * 2]);
                    }
                }
                2 if dims[1] > 2 => {
                    let cols = dims[1] as usize;
                    for (b, &(orig_idx, _)) in win_chunk.iter().enumerate() {
                        out[orig_idx] = out[orig_idx].max(data[b * cols + 1]);
                    }
                }
                1 => {
                    for (b, &(orig_idx, _)) in win_chunk.iter().enumerate() {
                        out[orig_idx] = out[orig_idx].max(data[b]);
                    }
                }
                other => anyhow::bail!("unexpected ONNX reranker output rank: {other}"),
            }
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSpec {
    pub name: String,
    pub text_embed_id: String,
    pub reranker_id: String,
    pub visual_model_id: String,
    pub caption_ocr_id: String,
    pub dims: usize,
    pub min_ram_gb: u64,
    pub min_disk_mb: u64,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VettedModelSpec {
    pub id: String,
    pub role: String,
    pub license: String,
    pub license_url: String,
    pub dims: usize,
    pub pooling: String,
    pub query_prefix: Option<String>,
    pub subdir: String,
    pub size_mb: u64,
    pub source_url: Option<String>,
    pub tokenizer_url: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareRecommendation {
    pub cpu_cores: usize,
    pub total_ram_gb: u64,
    pub free_disk_gb: u64,
    pub recommended_profile: String,
    pub text_model: String,
    pub reranker_model: String,
    pub visual_model: String,
    pub estimated_ram_mb: u64,
    pub estimated_disk_mb: u64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchReport {
    pub samples: usize,
    pub text_model_id: String,
    pub visual_model_id: String,
    pub model_ready: bool,
    pub semantic_visual_ready: bool,
    pub embed_total_ms: f64,
    pub embed_per_doc_ms: f64,
    pub rerank_total_ms: f64,
    pub rerank_per_doc_ms: f64,
}

pub fn hardware_profiles() -> Vec<ProfileSpec> {
    vec![
        ProfileSpec {
            name: "lite".into(),
            text_embed_id: "BAAI/bge-small-en-v1.5-int8".into(),
            reranker_id: "cross-encoder/ms-marco-MiniLM-L-6-v2-int8".into(),
            visual_model_id: "color-layout-512-v1".into(),
            caption_ocr_id: "none".into(),
            dims: 384,
            min_ram_gb: 2,
            min_disk_mb: 120,
            notes: "Lightweight laptop/VPS profile (~60 MB models, fast sub-10ms CPU inference)".into(),
        },
        ProfileSpec {
            name: "standard".into(),
            text_embed_id: "BAAI/bge-small-en-v1.5-int8".into(),
            reranker_id: "cross-encoder/ms-marco-MiniLM-L-6-v2-int8".into(),
            visual_model_id: "google/siglip2-base-patch16-224".into(),
            caption_ocr_id: "none".into(),
            dims: 384,
            min_ram_gb: 6,
            min_disk_mb: 800,
            notes: "Balanced desktop profile with BGE-small, MiniLM reranker, and optional SigLIP 2 visual search".into(),
        },
        ProfileSpec {
            name: "max".into(),
            text_embed_id: "Snowflake/snowflake-arctic-embed-l-v2.0".into(),
            reranker_id: "mixedbread-ai/mxbai-rerank-base-v1".into(),
            visual_model_id: "google/siglip2-base-patch16-224".into(),
            caption_ocr_id: "microsoft/Florence-2-base".into(),
            dims: 1024,
            min_ram_gb: 16,
            min_disk_mb: 3500,
            notes: "High-accuracy workstation profile (1024d Arctic-Large v2, mxbai rerank, SigLIP 2 & Florence-2)".into(),
        },
    ]
}

pub fn vetted_custom_models() -> Vec<VettedModelSpec> {
    vec![
        VettedModelSpec {
            id: "BAAI/bge-small-en-v1.5-int8".into(),
            role: "text_embed".into(),
            license: "MIT".into(),
            license_url: "https://huggingface.co/BAAI/bge-small-en-v1.5".into(),
            dims: 384,
            pooling: "cls".into(),
            query_prefix: Some("Represent this sentence for searching relevant passages: ".into()),
            subdir: "bge-small-en-v1.5-int8".into(),
            size_mb: 33,
            source_url: Some("https://huggingface.co/Xenova/bge-small-en-v1.5/resolve/main/onnx/model_quantized.onnx".into()),
            tokenizer_url: Some("https://huggingface.co/Xenova/bge-small-en-v1.5/resolve/main/tokenizer.json".into()),
            description: "Default fast 384-dim quantized English embedder".into(),
        },
        VettedModelSpec {
            id: "Snowflake/snowflake-arctic-embed-m-v1.5".into(),
            role: "text_embed".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/Snowflake/snowflake-arctic-embed-m-v1.5".into(),
            dims: 768,
            pooling: "cls".into(),
            query_prefix: Some("Represent this sentence for searching relevant passages: ".into()),
            subdir: "snowflake-arctic-embed-m-v1.5".into(),
            size_mb: 110,
            source_url: Some("https://huggingface.co/Snowflake/snowflake-arctic-embed-m-v1.5/resolve/main/onnx/model_quantized.onnx".into()),
            tokenizer_url: Some("https://huggingface.co/Snowflake/snowflake-arctic-embed-m-v1.5/resolve/main/tokenizer.json".into()),
            description: "Medium 768-dim Matryoshka-capable retrieval embedder".into(),
        },
        VettedModelSpec {
            id: "nomic-ai/nomic-embed-text-v1.5".into(),
            role: "text_embed".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/nomic-ai/nomic-embed-text-v1.5".into(),
            dims: 768,
            pooling: "mean".into(),
            query_prefix: Some("search_query: ".into()),
            subdir: "nomic-embed-text-v1.5".into(),
            size_mb: 138,
            source_url: Some("https://huggingface.co/nomic-ai/nomic-embed-text-v1.5/resolve/main/onnx/model_quantized.onnx".into()),
            tokenizer_url: Some("https://huggingface.co/nomic-ai/nomic-embed-text-v1.5/resolve/main/tokenizer.json".into()),
            description: "Long-context 8k token 768-dim Matryoshka embedder".into(),
        },
        VettedModelSpec {
            id: "mixedbread-ai/mxbai-embed-large-v1".into(),
            role: "text_embed".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/mixedbread-ai/mxbai-embed-large-v1".into(),
            dims: 1024,
            pooling: "cls".into(),
            query_prefix: Some("Represent this sentence for searching relevant passages: ".into()),
            subdir: "mxbai-embed-large-v1".into(),
            size_mb: 335,
            source_url: Some("https://huggingface.co/mixedbread-ai/mxbai-embed-large-v1/resolve/main/onnx/model_quantized.onnx".into()),
            tokenizer_url: Some("https://huggingface.co/mixedbread-ai/mxbai-embed-large-v1/resolve/main/tokenizer.json".into()),
            description: "High-accuracy 1024-dim English retrieval embedder".into(),
        },
        VettedModelSpec {
            id: "Snowflake/snowflake-arctic-embed-l-v2.0".into(),
            role: "text_embed".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/Snowflake/snowflake-arctic-embed-l-v2.0".into(),
            dims: 1024,
            pooling: "cls".into(),
            query_prefix: Some("query: ".into()),
            subdir: "snowflake-arctic-embed-l-v2.0".into(),
            size_mb: 560,
            source_url: Some("https://huggingface.co/Snowflake/snowflake-arctic-embed-l-v2.0/resolve/main/onnx/model_quantized.onnx".into()),
            tokenizer_url: Some("https://huggingface.co/Snowflake/snowflake-arctic-embed-l-v2.0/resolve/main/tokenizer.json".into()),
            description: "Multilingual & English high-precision 1024-dim Max profile embedder".into(),
        },
        VettedModelSpec {
            id: "Qwen/Qwen3-Embedding-0.6B".into(),
            role: "text_embed".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B".into(),
            dims: 1024,
            pooling: "last_token".into(),
            query_prefix: Some("Instruct: Given a search query, retrieve relevant memories\nQuery: ".into()),
            subdir: "qwen3-embedding-0.6b".into(),
            size_mb: 610,
            source_url: None,
            tokenizer_url: None,
            description: "Code & multilingual 1024-dim instruction-tuned embedder".into(),
        },
        VettedModelSpec {
            id: "cross-encoder/ms-marco-MiniLM-L-6-v2-int8".into(),
            role: "reranker".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/cross-encoder/ms-marco-MiniLM-L-6-v2".into(),
            dims: 1,
            pooling: "cls".into(),
            query_prefix: None,
            subdir: "ms-marco-MiniLM-L-6-v2-int8".into(),
            size_mb: 23,
            source_url: Some("https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/resolve/main/onnx/model_quantized.onnx".into()),
            tokenizer_url: Some("https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/resolve/main/tokenizer.json".into()),
            description: "Fast 23 MB quantized cross-encoder reranker".into(),
        },
        VettedModelSpec {
            id: "mixedbread-ai/mxbai-rerank-base-v1".into(),
            role: "reranker".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/mixedbread-ai/mxbai-rerank-base-v1".into(),
            dims: 1,
            pooling: "cls".into(),
            query_prefix: None,
            subdir: "mxbai-rerank-base-v1".into(),
            size_mb: 185,
            source_url: None,
            tokenizer_url: None,
            description: "High-precision Max-profile cross-encoder reranker".into(),
        },
        VettedModelSpec {
            id: "google/siglip2-base-patch16-224".into(),
            role: "visual_embed".into(),
            license: "Apache-2.0".into(),
            license_url: "https://huggingface.co/google/siglip2-base-patch16-224".into(),
            dims: 768,
            pooling: "mean".into(),
            query_prefix: None,
            subdir: "siglip2-base-patch16-224".into(),
            size_mb: 380,
            source_url: None,
            tokenizer_url: None,
            description: "Dual text/vision semantic encoder for cross-modal image retrieval".into(),
        },
        VettedModelSpec {
            id: "microsoft/Florence-2-base".into(),
            role: "caption_ocr".into(),
            license: "MIT".into(),
            license_url: "https://huggingface.co/microsoft/Florence-2-base".into(),
            dims: 0,
            pooling: "seq2seq".into(),
            query_prefix: None,
            subdir: "florence-2-base".into(),
            size_mb: 480,
            source_url: None,
            tokenizer_url: None,
            description: "Vision-language OCR & captioning model for rich image/document ingestion".into(),
        },
    ]
}

fn read_total_ram_gb() -> u64 {
    #[cfg(target_os = "linux")]
    if let Ok(raw) = std::fs::read_to_string("/proc/meminfo") {
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                let kb: u64 = rest
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                if kb > 0 {
                    return (kb + 1024 * 1024 - 1) / (1024 * 1024);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
    {
        if out.status.success() {
            if let Ok(bytes) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>() {
                return (bytes + (1 << 30) - 1) >> 30;
            }
        }
    }
    8
}

fn read_free_disk_gb(path: &Path) -> u64 {
    let target = if path.exists() {
        path.to_path_buf()
    } else {
        path.parent()
            .filter(|p| p.exists())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("/"))
    };
    if let Ok(out) = std::process::Command::new("df")
        .args(["-Pk", &target.to_string_lossy()])
        .output()
    {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Some(kb) = txt
                .lines()
                .nth(1)
                .and_then(|line| line.split_whitespace().nth(3))
                .and_then(|s| s.parse::<u64>().ok())
            {
                return kb / (1024 * 1024);
            }
        }
    }
    20
}

pub fn recommend_hardware_profile(models_dir: &Path) -> HardwareRecommendation {
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let total_ram_gb = read_total_ram_gb().max(1);
    let free_disk_gb = read_free_disk_gb(models_dir);

    let (recommended_profile, text_model, reranker_model, visual_model, est_ram, est_disk, reason) =
        if total_ram_gb < 6 || free_disk_gb < 2 {
            (
                "lite",
                "BAAI/bge-small-en-v1.5-int8",
                "cross-encoder/ms-marco-MiniLM-L-6-v2-int8",
                "color-layout-512-v1",
                120,
                70,
                format!(
                    "{total_ram_gb} GiB RAM / {cpu_cores} cores / {free_disk_gb} GiB free disk -> lite profile keeps footprint <120 MB"
                ),
            )
        } else if total_ram_gb >= 16 && cpu_cores >= 8 && free_disk_gb >= 8 {
            (
                "max",
                "Snowflake/snowflake-arctic-embed-l-v2.0",
                "mixedbread-ai/mxbai-rerank-base-v1",
                "google/siglip2-base-patch16-224",
                1800,
                1600,
                format!(
                    "{total_ram_gb} GiB RAM & {cpu_cores} CPU cores & {free_disk_gb} GiB free -> max profile unlocks 1024-dim semantic + visual models"
                ),
            )
        } else {
            (
                "standard",
                "BAAI/bge-small-en-v1.5-int8",
                "cross-encoder/ms-marco-MiniLM-L-6-v2-int8",
                "google/siglip2-base-patch16-224",
                500,
                450,
                format!(
                    "{total_ram_gb} GiB RAM & {cpu_cores} CPU cores -> standard profile balances speed and quality"
                ),
            )
        };

    HardwareRecommendation {
        cpu_cores,
        total_ram_gb,
        free_disk_gb,
        recommended_profile: recommended_profile.into(),
        text_model: text_model.into(),
        reranker_model: reranker_model.into(),
        visual_model: visual_model.into(),
        estimated_ram_mb: est_ram,
        estimated_disk_mb: est_disk,
        reason,
    }
}

pub struct OnnxSiglipTextEngine {
    session: Mutex<Session>,
    tokenizer: Mutex<Tokenizer>,
    pad_id: i64,
}

impl OnnxSiglipTextEngine {
    pub fn load(dir: &Path) -> Result<Self> {
        let model_path = dir.join("text_model.onnx");
        let tok_path = dir.join("tokenizer.json");
        if !model_path.exists() || !tok_path.exists() {
            anyhow::bail!("missing SigLIP2 text_model.onnx or tokenizer.json in {}", dir.display());
        }
        let env = shared_ort_env()?;
        let session = Session::builder(&env)
            .map_err(ort_err)?
            .with_intra_threads(cpu_intra_threads())
            .map_err(ort_err)?
            .commit_from_file(&model_path)
            .map_err(ort_err)?;
        let mut tokenizer = Tokenizer::from_file(&tok_path)
            .map_err(|e| anyhow::anyhow!("SigLIP2 tokenizer load failed: {e}"))?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: 64,
                ..Default::default()
            }))
            .map_err(|e| anyhow::anyhow!("SigLIP2 truncation failed: {e}"))?;
        let pad_id = tokenizer
            .token_to_id("<pad>")
            .or_else(|| tokenizer.token_to_id("[PAD]"))
            .unwrap_or(1) as i64;
        tokenizer.with_padding(Some(PaddingParams {
            pad_id: pad_id as u32,
            ..Default::default()
        }));
        Ok(Self {
            session: Mutex::new(session),
            tokenizer: Mutex::new(tokenizer),
            pad_id,
        })
    }

    pub fn embed_text(&self, text: &str) -> Result<QuantizedVec512> {
        let enc = {
            let tok = self
                .tokenizer
                .lock()
                .map_err(|_| anyhow::anyhow!("siglip tokenizer mutex poisoned"))?;
            tok.encode(text, true)
                .map_err(|e| anyhow::anyhow!("siglip tokenize failed: {e}"))?
        };
        let ids = enc.get_ids();
        let len = ids.len().max(1);
        let mut ids_flat = vec![self.pad_id; len];
        for (i, id) in ids.iter().enumerate() {
            ids_flat[i] = *id as i64;
        }
        let mut ort_inputs: Vec<(&'static str, SessionInputValue<'static>)> = vec![(
            "input_ids",
            Tensor::from_array(([1usize, len], ids_flat))
                .map_err(ort_err)?
                .into(),
        )];
        let mut session = self
            .session
            .lock()
            .map_err(|_| anyhow::anyhow!("siglip text session mutex poisoned"))?;
        let has_mask = session
            .inputs()
            .iter()
            .any(|i| i.name() == "attention_mask");
        if has_mask {
            let mask: Vec<i64> = enc.get_attention_mask().iter().map(|&m| m as i64).collect();
            ort_inputs.push((
                "attention_mask",
                Tensor::from_array(([1usize, mask.len().max(1)], mask))
                    .map_err(ort_err)?
                    .into(),
            ));
        }
        let outputs = session.run(ort_inputs).map_err(ort_err)?;
        let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(ort_err)?;
        let dims: &[i64] = &**shape;
        let vec_f32: Vec<f32> = match dims.len() {
            2 => data[..dims[1].max(1) as usize].to_vec(),
            3 => data[..dims[2].max(1) as usize].to_vec(),
            other => anyhow::bail!("unexpected SigLIP2 text output rank: {other}"),
        };
        Ok(QuantizedVec512(quantize_vec(&l2_normalize(&vec_f32))))
    }
}

pub struct OnnxSiglipVisionEngine {
    session: Mutex<Session>,
}

impl OnnxSiglipVisionEngine {
    pub fn load(dir: &Path) -> Result<Self> {
        let model_path = dir.join("vision_model.onnx");
        if !model_path.exists() {
            anyhow::bail!("missing SigLIP2 vision_model.onnx in {}", dir.display());
        }
        let env = shared_ort_env()?;
        let session = Session::builder(&env)
            .map_err(ort_err)?
            .with_intra_threads(cpu_intra_threads())
            .map_err(ort_err)?
            .commit_from_file(&model_path)
            .map_err(ort_err)?;
        Ok(Self {
            session: Mutex::new(session),
        })
    }

    pub fn embed_rgb(&self, rgb: &[u8], w: u32, h: u32) -> Result<QuantizedVec512> {
        if rgb.len() < 3 || w == 0 || h == 0 {
            anyhow::bail!("empty RGB input for SigLIP2 vision");
        }
        let target = 224usize;
        let mut nchw = vec![0.0_f32; 3 * target * target];
        let plane = target * target;
        let max_px = rgb.len() / 3;
        for ty in 0..target {
            let sy = ((ty as u64 * h as u64) / target as u64).min(h as u64 - 1) as usize;
            for tx in 0..target {
                let sx = ((tx as u64 * w as u64) / target as u64).min(w as u64 - 1) as usize;
                let sidx = (sy * w as usize + sx).min(max_px - 1) * 3;
                let dst = ty * target + tx;
                nchw[dst] = (rgb[sidx] as f32 / 255.0 - 0.5) / 0.5;
                nchw[plane + dst] = (rgb[sidx + 1] as f32 / 255.0 - 0.5) / 0.5;
                nchw[2 * plane + dst] = (rgb[sidx + 2] as f32 / 255.0 - 0.5) / 0.5;
            }
        }
        let ort_inputs: Vec<(&'static str, SessionInputValue<'static>)> = vec![(
            "pixel_values",
            Tensor::from_array(([1usize, 3usize, target, target], nchw))
                .map_err(ort_err)?
                .into(),
        )];
        let mut session = self
            .session
            .lock()
            .map_err(|_| anyhow::anyhow!("siglip vision session mutex poisoned"))?;
        let outputs = session.run(ort_inputs).map_err(ort_err)?;
        let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(ort_err)?;
        let dims: &[i64] = &**shape;
        let vec_f32: Vec<f32> = match dims.len() {
            2 => data[..dims[1].max(1) as usize].to_vec(),
            3 => data[..dims[2].max(1) as usize].to_vec(),
            other => anyhow::bail!("unexpected SigLIP2 vision output rank: {other}"),
        };
        Ok(QuantizedVec512(quantize_vec(&l2_normalize(&vec_f32))))
    }
}

/// Fast local CPU + optional real local ONNX + optional remote OpenAI-compatible InferenceProvider.
/// Supports hardware profiles (`lite`, `standard`, `max`), curated commercial-safe ONNX models,
/// optional SigLIP 2 cross-modal vision search, and deterministic spatial `color-layout-512-v1` fallback.
pub struct CpuInferenceProvider {
    pub models_dir: PathBuf,
    pub onnx_loaded: bool,
    pub inference_cfg: InferenceSection,
    http: reqwest::Client,
    active_text_model: String,
    active_visual_model: String,
    siglip_ready: bool,
    embed_onnx: Arc<OnceLock<Option<Arc<OnnxEmbedEngine>>>>,
    rerank_onnx: Arc<OnceLock<Option<Arc<OnnxRerankEngine>>>>,
    siglip_text_onnx: Arc<OnceLock<Option<Arc<OnnxSiglipTextEngine>>>>,
    siglip_vision_onnx: Arc<OnceLock<Option<Arc<OnnxSiglipVisionEngine>>>>,
}

fn find_model_dir(models_dir: &Path, subdir: &str, required_files: &[&str]) -> Option<PathBuf> {
    if std::env::var("LOCIRA_DISABLE_ONNX").ok().as_deref() == Some("1") {
        return None;
    }
    let check_candidate = |root: &Path| -> Option<PathBuf> {
        let candidate = root.join(subdir);
        if required_files.iter().all(|f| candidate.join(f).exists()) {
            Some(candidate)
        } else {
            None
        }
    };
    if let Ok(override_dir) = std::env::var("LOCIRA_MODELS_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            if let Some(found) = check_candidate(Path::new(trimmed)) {
                return Some(found);
            }
        }
    }
    check_candidate(models_dir)
}

fn resolve_profile_embed_spec(cfg: &InferenceSection) -> Option<VettedModelSpec> {
    let models = vetted_custom_models();
    let wanted_id = match cfg.profile.trim().to_ascii_lowercase().as_str() {
        "max" if cfg.embed_model == "BAAI/bge-small-en-v1.5" => {
            "Snowflake/snowflake-arctic-embed-l-v2.0"
        }
        _ => cfg.embed_model.as_str(),
    };
    models
        .into_iter()
        .find(|m| {
            m.role == "text_embed"
                && (m.id.eq_ignore_ascii_case(wanted_id)
                    || m.subdir.eq_ignore_ascii_case(wanted_id)
                    || (wanted_id.eq_ignore_ascii_case("BAAI/bge-small-en-v1.5")
                        && m.id == "BAAI/bge-small-en-v1.5-int8"))
        })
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

        let siglip_ready = inference_cfg.visual_model.trim() != "color_hist"
            && find_model_dir(
                &models_dir,
                "siglip2-base-patch16-224",
                &["text_model.onnx", "vision_model.onnx", "tokenizer.json"],
            )
            .is_some();

        let active_visual_model = if siglip_ready {
            "google/siglip2-base-patch16-224".to_string()
        } else {
            "color-layout-512-v1".to_string()
        };

        let env_remote = std::env::var("LOCIRA_EMBED_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .is_some();
        let active_text_model = if env_remote
            || (inference_cfg.provider != "cpu_builtin"
                && !inference_cfg.effective_api_base().is_empty())
        {
            inference_cfg.embed_model.clone()
        } else if let Some(spec) = resolve_profile_embed_spec(&inference_cfg) {
            if find_model_dir(&models_dir, &spec.subdir, &["model.onnx", "tokenizer.json"])
                .is_some()
            {
                spec.id
            } else if find_model_dir(
                &models_dir,
                "bge-small-en-v1.5-int8",
                &["model.onnx", "tokenizer.json"],
            )
            .is_some()
            {
                "BAAI/bge-small-en-v1.5-int8".to_string()
            } else {
                "hash-ngram-384-v1".to_string()
            }
        } else if find_model_dir(
            &models_dir,
            "bge-small-en-v1.5-int8",
            &["model.onnx", "tokenizer.json"],
        )
        .is_some()
        {
            "BAAI/bge-small-en-v1.5-int8".to_string()
        } else {
            "hash-ngram-384-v1".to_string()
        };

        Self {
            models_dir,
            onnx_loaded: true,
            inference_cfg,
            http,
            active_text_model,
            active_visual_model,
            siglip_ready,
            embed_onnx: Arc::new(OnceLock::new()),
            rerank_onnx: Arc::new(OnceLock::new()),
            siglip_text_onnx: Arc::new(OnceLock::new()),
            siglip_vision_onnx: Arc::new(OnceLock::new()),
        }
    }

    fn resolve_model_dir(&self, subdir: &str) -> Option<PathBuf> {
        find_model_dir(&self.models_dir, subdir, &["model.onnx", "tokenizer.json"])
    }

    fn get_embed_onnx(&self) -> Option<Arc<OnnxEmbedEngine>> {
        self.embed_onnx
            .get_or_init(|| {
                if let Some(spec) = resolve_profile_embed_spec(&self.inference_cfg) {
                    if let Some(dir) = self.resolve_model_dir(&spec.subdir) {
                        let trunc = self.inference_cfg.embed_dims;
                        match OnnxEmbedEngine::load_with_options(
                            &dir,
                            &spec.pooling,
                            trunc,
                            spec.query_prefix.clone(),
                        ) {
                            Ok(engine) => return Some(Arc::new(engine)),
                            Err(e) => tracing::warn!(
                                "Failed to load ONNX embedder {} at {}: {e}",
                                spec.id,
                                dir.display()
                            ),
                        }
                    }
                }
                let dir = self.resolve_model_dir("bge-small-en-v1.5-int8")?;
                match OnnxEmbedEngine::load_with_options(
                    &dir,
                    "cls",
                    self.inference_cfg.embed_dims,
                    None,
                ) {
                    Ok(engine) => Some(Arc::new(engine)),
                    Err(e) => {
                        tracing::warn!("Failed to load ONNX embedder at {}: {e}", dir.display());
                        None
                    }
                }
            })
            .clone()
    }

    fn get_rerank_onnx(&self) -> Option<Arc<OnnxRerankEngine>> {
        self.rerank_onnx
            .get_or_init(|| {
                let subdir = if self.inference_cfg.profile.eq_ignore_ascii_case("max") {
                    if self.resolve_model_dir("mxbai-rerank-base-v1").is_some() {
                        "mxbai-rerank-base-v1"
                    } else {
                        "ms-marco-MiniLM-L-6-v2-int8"
                    }
                } else {
                    "ms-marco-MiniLM-L-6-v2-int8"
                };
                let dir = self.resolve_model_dir(subdir)?;
                match OnnxRerankEngine::load(&dir) {
                    Ok(engine) => Some(Arc::new(engine)),
                    Err(e) => {
                        tracing::warn!("Failed to load ONNX reranker at {}: {e}", dir.display());
                        None
                    }
                }
            })
            .clone()
    }

    fn get_siglip_text_onnx(&self) -> Option<Arc<OnnxSiglipTextEngine>> {
        if !self.siglip_ready {
            return None;
        }
        self.siglip_text_onnx
            .get_or_init(|| {
                let dir = find_model_dir(
                    &self.models_dir,
                    "siglip2-base-patch16-224",
                    &["text_model.onnx", "tokenizer.json"],
                )?;
                match OnnxSiglipTextEngine::load(&dir) {
                    Ok(e) => Some(Arc::new(e)),
                    Err(err) => {
                        tracing::warn!("Failed to load SigLIP2 text encoder: {err}");
                        None
                    }
                }
            })
            .clone()
    }

    fn get_siglip_vision_onnx(&self) -> Option<Arc<OnnxSiglipVisionEngine>> {
        if !self.siglip_ready {
            return None;
        }
        self.siglip_vision_onnx
            .get_or_init(|| {
                let dir = find_model_dir(
                    &self.models_dir,
                    "siglip2-base-patch16-224",
                    &["vision_model.onnx"],
                )?;
                match OnnxSiglipVisionEngine::load(&dir) {
                    Ok(e) => Some(Arc::new(e)),
                    Err(err) => {
                        tracing::warn!("Failed to load SigLIP2 vision encoder: {err}");
                        None
                    }
                }
            })
            .clone()
    }

    pub fn neural_models_active(&self) -> (bool, bool) {
        (self.get_embed_onnx().is_some(), self.get_rerank_onnx().is_some())
    }

    /// Optional caption/OCR helper using configured Ollama/OpenAI-compatible multimodal endpoint.
    pub async fn try_remote_caption(&self, data_url_or_b64_png: &str, prompt: &str) -> Option<String> {
        let mode = self.inference_cfg.caption_provider.trim().to_ascii_lowercase();
        if mode.is_empty() || mode == "none" || mode == "off" {
            return None;
        }
        let base = self.inference_cfg.effective_api_base();
        if base.is_empty() && mode == "openai_compat" {
            return None;
        }
        let url = if mode == "ollama" {
            let b = if base.is_empty() { "http://127.0.0.1:11434" } else { base.trim_end_matches('/') };
            format!("{b}/v1/chat/completions")
        } else {
            format!("{}/chat/completions", base.trim_end_matches('/'))
        };
        let caption_model = if !self.inference_cfg.visual_model.trim().is_empty()
            && self.inference_cfg.visual_model != "auto"
            && self.inference_cfg.visual_model != "color_hist"
            && self.inference_cfg.visual_model != "siglip2"
        {
            self.inference_cfg.visual_model.as_str()
        } else {
            "llava"
        };
        let payload = serde_json::json!({
            "model": caption_model,
            "messages": [{
                "role": "user",
                "content": [
                    { "type": "text", "text": prompt },
                    { "type": "image_url", "image_url": { "url": data_url_or_b64_png } }
                ]
            }],
            "max_tokens": 180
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
        body.pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    async fn try_remote_embed(&self, texts: &[&str]) -> Option<Vec<QuantizedVec384>> {
        if texts.is_empty() {
            return None;
        }
        let env_url = std::env::var("LOCIRA_EMBED_URL")
            .ok()
            .filter(|v| !v.trim().is_empty());
        let (url, model_name) = if let Some(u) = env_url {
            let trimmed = u.trim().trim_end_matches('/');
            let full = if trimmed.ends_with("/embeddings") {
                trimmed.to_string()
            } else {
                format!("{trimmed}/embeddings")
            };
            let m = std::env::var("LOCIRA_EMBED_MODEL")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| self.inference_cfg.embed_model.clone());
            (full, m)
        } else {
            if self.inference_cfg.provider == "cpu_builtin" {
                return None;
            }
            let base = self.inference_cfg.effective_api_base();
            if base.is_empty() {
                return None;
            }
            (
                format!("{}/embeddings", base.trim_end_matches('/')),
                self.inference_cfg.embed_model.clone(),
            )
        };

        let payload = serde_json::json!({
            "model": model_name,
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
            let raw_f32: Vec<f32> = emb
                .iter()
                .filter_map(|v| v.as_f64().map(|f| f as f32))
                .collect();
            if raw_f32.is_empty() {
                return None;
            }
            let normed = l2_normalize(&raw_f32);
            let final_vec = if self.inference_cfg.embed_dims > 0
                && normed.len() > self.inference_cfg.embed_dims
            {
                l2_normalize(&normed[..self.inference_cfg.embed_dims])
            } else {
                normed
            };
            out.push(QuantizedVec384(quantize_vec(&final_vec)));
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
                sha256: "6c9c6101a956d62dfb5e7190c538226c0c5bb9cb27b651234b6df063ee7dbfe4".into(),
                expected_sha256: Some(
                    "6c9c6101a956d62dfb5e7190c538226c0c5bb9cb27b651234b6df063ee7dbfe4".into(),
                ),
                path: "bge-small-en-v1.5-int8/model.onnx".into(),
                ready: false,
                source_url: Some(
                    "https://huggingface.co/Xenova/bge-small-en-v1.5/resolve/main/onnx/model_quantized.onnx"
                        .into(),
                ),
                tokenizer_url: Some(
                    "https://huggingface.co/Xenova/bge-small-en-v1.5/resolve/main/tokenizer.json"
                        .into(),
                ),
                size_bytes: Some(34_014_426),
                license: "MIT".into(),
                license_url: Some("https://huggingface.co/BAAI/bge-small-en-v1.5".into()),
                dims: 384,
                pooling: "cls".into(),
                query_prefix: Some("Represent this sentence for searching relevant passages: ".into()),
            },
            ModelManifestEntry {
                role: "reranker".into(),
                model_id: "cross-encoder/ms-marco-MiniLM-L-6-v2-int8".into(),
                sha256: "e9d8ebf845c413e981c175bfe49a3bfa9b3dcce2a3ba54875ee5df5a58639fbe".into(),
                expected_sha256: Some(
                    "e9d8ebf845c413e981c175bfe49a3bfa9b3dcce2a3ba54875ee5df5a58639fbe".into(),
                ),
                path: "ms-marco-MiniLM-L-6-v2-int8/model.onnx".into(),
                ready: false,
                source_url: Some(
                    "https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/resolve/main/onnx/model_quantized.onnx"
                        .into(),
                ),
                tokenizer_url: Some(
                    "https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/resolve/main/tokenizer.json"
                        .into(),
                ),
                size_bytes: Some(23_143_499),
                license: "Apache-2.0".into(),
                license_url: Some("https://huggingface.co/cross-encoder/ms-marco-MiniLM-L-6-v2".into()),
                dims: 1,
                pooling: "cls".into(),
                query_prefix: None,
            },
            ModelManifestEntry {
                role: "visual_embed".into(),
                model_id: "google/siglip2-base-patch16-224".into(),
                sha256: String::new(),
                expected_sha256: None,
                path: "siglip2-base-patch16-224/model.onnx".into(),
                ready: false,
                source_url: None,
                tokenizer_url: None,
                size_bytes: None,
                license: "Apache-2.0".into(),
                license_url: Some("https://huggingface.co/google/siglip2-base-patch16-224".into()),
                dims: 768,
                pooling: "mean".into(),
                query_prefix: None,
            },
            ModelManifestEntry {
                role: "caption_ocr".into(),
                model_id: "microsoft/Florence-2-base".into(),
                sha256: String::new(),
                expected_sha256: None,
                path: "florence-2-base/model.onnx".into(),
                ready: false,
                source_url: None,
                tokenizer_url: None,
                size_bytes: None,
                license: "MIT".into(),
                license_url: Some("https://huggingface.co/microsoft/Florence-2-base".into()),
                dims: 0,
                pooling: "seq2seq".into(),
                query_prefix: None,
            },
            ModelManifestEntry {
                role: "audio_stt".into(),
                model_id: "openai/whisper-tiny.en-int8".into(),
                sha256: String::new(),
                expected_sha256: None,
                path: "whisper-tiny-en-int8/model.onnx".into(),
                ready: false,
                source_url: None,
                tokenizer_url: None,
                size_bytes: None,
                license: "MIT".into(),
                license_url: Some("https://huggingface.co/openai/whisper-tiny.en".into()),
                dims: 0,
                pooling: "seq2seq".into(),
                query_prefix: None,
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
    let mut parsed: ModelManifest =
        serde_json::from_str(&raw).unwrap_or_else(|_| default_manifest());
    let def = default_manifest();
    let mut changed = false;
    for entry in &mut parsed.models {
        if let Some(d) = def.models.iter().find(|m| m.role == entry.role) {
            // Migrate legacy placeholder / non-commercial MobileCLIP entry when unpulled
            if !entry.ready
                && (entry.source_url.is_none()
                    || entry.model_id == "MobileCLIP-S1-int8"
                    || entry.sha256.starts_with("builtin-"))
            {
                entry.model_id = d.model_id.clone();
                entry.path = d.path.clone();
                entry.source_url = d.source_url.clone();
                entry.tokenizer_url = d.tokenizer_url.clone();
                entry.expected_sha256 = d.expected_sha256.clone();
                entry.sha256 = d.sha256.clone();
                entry.license = d.license.clone();
                entry.license_url = d.license_url.clone();
                entry.dims = d.dims;
                entry.pooling = d.pooling.clone();
                entry.query_prefix = d.query_prefix.clone();
                changed = true;
            } else {
                if entry.tokenizer_url.is_none() && d.tokenizer_url.is_some() {
                    entry.tokenizer_url = d.tokenizer_url.clone();
                    changed = true;
                }
                if entry.expected_sha256.is_none()
                    && d.expected_sha256.is_some()
                    && entry.model_id == d.model_id
                {
                    entry.expected_sha256 = d.expected_sha256.clone();
                    changed = true;
                }
                if entry.license == "user-supplied" && entry.model_id == d.model_id {
                    entry.license = d.license.clone();
                    entry.license_url = d.license_url.clone();
                    entry.dims = d.dims;
                    entry.pooling = d.pooling.clone();
                    changed = true;
                }
            }
        }
    }
    for d in def.models {
        if !parsed.models.iter().any(|m| m.role == d.role) {
            parsed.models.push(d);
            changed = true;
        }
    }
    if changed {
        let tmp = manifest_path.with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(&parsed)?).is_ok() {
            let _ = std::fs::rename(&tmp, &manifest_path);
        }
    }
    Ok(parsed)
}

pub fn list_model_manifest(locira_home: &Path) -> Result<ModelManifest> {
    ensure_manifest(&locira_home.join("models"))
}

pub fn verify_model_manifest(locira_home: &Path) -> Result<ModelVerifyReport> {
    let models_dir = std::env::var("LOCIRA_MODELS_DIR")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| locira_home.join("models"));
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
                let expected = m
                    .expected_sha256
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&m.sha256);
                checksum_ok =
                    !expected.is_empty() && !expected.starts_with("builtin-") && digest == expected;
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

async fn download_bytes_or_file(url: &str) -> Result<Vec<u8>> {
    if let Some(local_path) = url.strip_prefix("file://") {
        Ok(std::fs::read(local_path)?)
    } else if Path::new(url).exists() {
        Ok(std::fs::read(url)?)
    } else {
        let resp = reqwest::Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?
            .get(url)
            .send()
            .await?;
        if !resp.status().is_success() {
            anyhow::bail!("HTTP {} downloading {}", resp.status(), url);
        }
        Ok(resp.bytes().await?.to_vec())
    }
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

    if custom_url.is_none() && !is_commercial_license_allowed(&entry.license) {
        anyhow::bail!(
            "model '{}' license '{}' is not in commercial-safe allowlist",
            entry.model_id,
            entry.license
        );
    }

    let url = custom_url
        .map(|s| s.to_string())
        .or_else(|| entry.source_url.clone())
        .ok_or_else(|| anyhow::anyhow!("no source_url configured for role '{role}'; pass --url"))?;

    let bytes = download_bytes_or_file(&url).await?;
    if bytes.is_empty()
        || bytes.starts_with(b"<!DOCTYPE")
        || bytes.starts_with(b"<html")
        || bytes.starts_with(b"<HTML")
    {
        anyhow::bail!("downloaded artifact from {url} is empty or HTML error page");
    }

    let mut h = Sha256::new();
    h.update(&bytes);
    let digest = hex::encode(h.finalize());

    if custom_url.is_none() {
        if let Some(ref expected) = entry.expected_sha256 {
            if !expected.is_empty() && digest != *expected {
                anyhow::bail!(
                    "SHA-256 checksum mismatch for '{}' (expected {}, got {})",
                    entry.model_id,
                    expected,
                    digest
                );
            }
        }
    }

    let dest = models_dir.join(&entry.path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("onnx.tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &dest)?;

    if custom_url.is_none() {
        if let Some(ref tok_url) = entry.tokenizer_url {
            if let Some(parent) = dest.parent() {
                let tok_bytes = download_bytes_or_file(tok_url).await?;
                let tok_dest = parent.join("tokenizer.json");
                let tok_tmp = parent.join("tokenizer.json.tmp");
                std::fs::write(&tok_tmp, &tok_bytes)?;
                std::fs::rename(&tok_tmp, &tok_dest)?;
            }
        }
    } else {
        entry.license = "user-supplied".into();
        entry.expected_sha256 = Some(digest.clone());
    }

    entry.sha256 = digest;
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

    fn semantic_visual_ready(&self) -> bool {
        self.siglip_ready
    }

    fn active_text_model_id(&self) -> &str {
        &self.active_text_model
    }

    fn active_visual_model_id(&self) -> &str {
        &self.active_visual_model
    }

    async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(remote) = self.try_remote_embed(texts).await {
            return Ok(remote);
        }
        if let Some(engine) = self.get_embed_onnx() {
            let owned: Vec<String> = texts.iter().map(|s| (*s).to_string()).collect();
            let res = tokio::task::spawn_blocking(move || {
                let refs: Vec<&str> = owned.iter().map(|s| s.as_str()).collect();
                engine.embed_batch(&refs)
            })
            .await;
            match res {
                Ok(Ok(vecs)) if vecs.len() == texts.len() => return Ok(vecs),
                Ok(Err(e)) => tracing::warn!("ONNX embed failed, falling back to CPU hash: {e}"),
                Err(e) => tracing::warn!("ONNX embed task join error: {e}"),
                _ => {}
            }
        }
        Ok(texts.iter().map(|t| embed_text_384(t)).collect())
    }

    async fn embed_visual_text(&self, text: &str) -> Result<QuantizedVec512> {
        if let Some(engine) = self.get_siglip_text_onnx() {
            let owned = text.to_string();
            let res = tokio::task::spawn_blocking(move || engine.embed_text(&owned)).await;
            if let Ok(Ok(vec512)) = res {
                return Ok(vec512);
            }
        }
        // Without a real vision-language encoder (SigLIP 2), never compute fake text->color vectors.
        Ok(QuantizedVec512(vec![0i8; 512]))
    }

    async fn embed_visual_image(
        &self,
        rgb_bytes: &[u8],
        w: u32,
        h: u32,
    ) -> Result<QuantizedVec512> {
        if let Some(engine) = self.get_siglip_vision_onnx() {
            let owned = rgb_bytes.to_vec();
            let res = tokio::task::spawn_blocking(move || engine.embed_rgb(&owned, w, h)).await;
            if let Ok(Ok(vec512)) = res {
                return Ok(vec512);
            }
        }
        Ok(embed_rgb_512(rgb_bytes, w, h))
    }

    async fn rerank_batch(&self, query: &str, docs: &[&str]) -> Result<Vec<f32>> {
        if docs.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(engine) = self.get_rerank_onnx() {
            let q_owned = query.to_string();
            let docs_owned: Vec<String> = docs.iter().map(|s| (*s).to_string()).collect();
            let res = tokio::task::spawn_blocking(move || {
                let refs: Vec<&str> = docs_owned.iter().map(|s| s.as_str()).collect();
                engine.rerank_batch(&q_owned, &refs)
            })
            .await;
            match res {
                Ok(Ok(scores)) if scores.len() == docs.len() => return Ok(scores),
                Ok(Err(e)) => {
                    tracing::warn!("ONNX reranker failed, falling back to CPU scorer: {e}");
                }
                Err(e) => tracing::warn!("ONNX reranker task join error: {e}"),
                _ => {}
            }
        }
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

/// Deterministic spatial `color-layout-512-v1`: divides the image into a 4x4 spatial grid
/// with a 32-bin RGB color histogram per cell (16 * 32 = 512 dims), capturing layout + color.
pub fn embed_rgb_512(rgb: &[u8], w: u32, h: u32) -> QuantizedVec512 {
    let mut acc = vec![0.0_f32; 512];
    if rgb.len() < 3 || w == 0 || h == 0 {
        return quantize_512(&acc);
    }
    let total_px = (rgb.len() / 3).min((w as usize).saturating_mul(h as usize).max(1));
    let step = (total_px / 2048).max(1);
    let mut cell_counts = [0.0_f32; 16];
    let wi = w as usize;
    let hi = h as usize;
    for px in (0..total_px).step_by(step) {
        let x = px % wi;
        let y = (px / wi).min(hi - 1);
        let cx = ((x * 4) / wi.max(1)).min(3);
        let cy = ((y * 4) / hi.max(1)).min(3);
        let cell = cy * 4 + cx;
        let base = px * 3;
        let r_bin = (rgb[base] >> 6) as usize; // 0..4
        let g_bin = (rgb[base + 1] >> 6) as usize; // 0..4
        let b_bin = (rgb[base + 2] >> 7) as usize; // 0..2
        let bin = (r_bin * 8 + g_bin * 2 + b_bin).min(31);
        acc[cell * 32 + bin] += 1.0;
        cell_counts[cell] += 1.0;
    }
    for (cell, &cnt) in cell_counts.iter().enumerate() {
        if cnt > 0.0 {
            let off = cell * 32;
            for v in &mut acc[off..off + 32] {
                *v /= cnt;
            }
        }
    }
    quantize_512(&acc)
}

pub async fn benchmark_local_inference(locira_home: &Path, samples: usize) -> Result<BenchReport> {
    let sample_n = samples.clamp(4, 256);
    let cfg = locira_core::config::LociraConfig::load_or_default(&locira_home.join("config.toml"))
        .map(|c| c.inference)
        .unwrap_or_default();
    let provider = CpuInferenceProvider::with_config(locira_home, cfg);
    let docs_owned: Vec<String> = (0..sample_n)
        .map(|i| format!(
            "Project Phoenix memory #{i}: PostgreSQL connection pooler pgbouncer transaction mode avoids prepared statement drift on port 6432."
        ))
        .collect();
    let doc_refs: Vec<&str> = docs_owned.iter().map(|s| s.as_str()).collect();

    let t0 = std::time::Instant::now();
    let _vecs = provider.embed_text_batch(&doc_refs).await?;
    let embed_total_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = std::time::Instant::now();
    let _scores = provider
        .rerank_batch("PostgreSQL connection pooler transaction mode", &doc_refs)
        .await?;
    let rerank_total_ms = t1.elapsed().as_secs_f64() * 1000.0;

    Ok(BenchReport {
        samples: sample_n,
        text_model_id: provider.active_text_model_id().to_string(),
        visual_model_id: provider.active_visual_model_id().to_string(),
        model_ready: provider.model_ready(),
        semantic_visual_ready: provider.semantic_visual_ready(),
        embed_total_ms,
        embed_per_doc_ms: embed_total_ms / sample_n as f64,
        rerank_total_ms,
        rerank_per_doc_ms: rerank_total_ms / sample_n as f64,
    })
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

    #[test]
    fn project_to_384_preserves_exact_384_and_high_dim_cosine() {
        let mut a = vec![0.0_f32; 384];
        a[0] = 1.0;
        a[17] = -0.5;
        let qa = project_to_384(&a);
        assert!(qa.0[0] > 60 && qa.0[17] < -20);

        let mut v1 = vec![0.0_f32; 1024];
        let mut v2 = vec![0.0_f32; 1024];
        let mut v3 = vec![0.0_f32; 1024];
        for i in 0..256 {
            v1[i] = 1.0;
            v2[i] = 0.9;
            v3[512 + i] = 1.0;
        }
        let q1 = project_to_384(&v1);
        let q2 = project_to_384(&v2);
        let q3 = project_to_384(&v3);
        assert!(cosine_i8(&q1.0, &q2.0) > 0.85);
        assert!(cosine_i8(&q1.0, &q3.0).abs() < 0.25);
    }

    #[test]
    fn onnx_neural_embed_and_rerank_when_models_present() {
        let Ok(models_dir) = std::env::var("LOCIRA_MODELS_DIR") else {
            return;
        };
        if !Path::new(&models_dir)
            .join("bge-small-en-v1.5-int8/model.onnx")
            .exists()
        {
            return;
        }
        let tmp_home =
            std::env::temp_dir().join(format!("locira_onnx_live_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_home);
        std::fs::create_dir_all(&tmp_home).unwrap();

        let provider = CpuInferenceProvider::new(&tmp_home);
        let (has_emb, has_rerank) = provider.neural_models_active();
        assert!(has_emb, "expected ONNX embedder active");
        assert!(has_rerank, "expected ONNX reranker active");

        let rt = tokio::runtime::Runtime::new().unwrap();
        let vecs = rt
            .block_on(provider.embed_text_batch(&[
                "recommend a cyberpunk sci-fi movie",
                "I really loved watching Blade Runner last night",
                "I bought fresh apples at the grocery store",
            ]))
            .unwrap();
        let sim_match = cosine_i8(&vecs[0].0, &vecs[1].0);
        let sim_noise = cosine_i8(&vecs[0].0, &vecs[2].0);
        println!("ONNX embed sim_match={sim_match:.4}, sim_noise={sim_noise:.4}");
        assert!(sim_match > sim_noise + 0.15);

        let scores = rt
            .block_on(provider.rerank_batch(
                "What sci-fi movie do I like?",
                &[
                    "I really loved watching Blade Runner last night, it is my favorite sci-fi movie.",
                    "I bought fresh apples at the grocery store",
                ],
            ))
            .unwrap();
        println!("ONNX rerank sci-fi scores={scores:?}");
        assert!(scores[0] > scores[1] + 2.0);

        let marcos = rt
            .block_on(provider.rerank_batch(
                "What is the capital of France?",
                &[
                    "Paris is the capital and most populous city of France.",
                    "Bananas are yellow tropical fruits rich in potassium.",
                ],
            ))
            .unwrap();
        println!("ONNX rerank marco scores={marcos:?}");
        assert!(marcos[0] > 0.0 && marcos[0] > marcos[1] + 5.0);

        let tv_head = "We installed a Sanus VMF408 full-motion wall mount for the living room television with heavy duty drywall anchors and cable concealment. ".repeat(11);
        let tail_only = "On 2022/11/17 I attended the friends and family sale at Nordstrom and picked up new dresses for twenty percent off.";
        let tail_doc = format!("{tv_head} {tail_only}");
        let tail_scores = rt
            .block_on(provider.rerank_batch(
                "When did I attend the friends and family sale at Nordstrom?",
                &[
                    tail_only,
                    tail_doc.as_str(),
                    "Here are some general drywall anchor sizing tips for mounting shelves in a home office.",
                ],
            ))
            .unwrap();
        println!("ONNX rerank MaxP tail scores={tail_scores:?} (len={})", tail_doc.len());
        assert!(tail_scores[1] > tail_scores[2] + 5.0);
        let _ = std::fs::remove_dir_all(&tmp_home);
    }

    #[test]
    fn ensure_manifest_migrates_legacy_unpulled_entries() {
        let tmp_dir = std::env::temp_dir().join(format!("locira_legacy_man_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        std::fs::write(
            tmp_dir.join("manifest.json"),
            r#"{
  "models": [
    {
      "role": "text_embed",
      "model_id": "BAAI/bge-small-en-v1.5-int8",
      "sha256": "builtin-cpu-proj-v1",
      "path": "bge-small-en-v1.5-int8/model.onnx",
      "ready": false
    },
    {
      "role": "reranker",
      "model_id": "jinaai/jina-reranker-v1-tiny-en-int8",
      "sha256": "builtin-cpu-rerank-v1",
      "path": "jina-reranker-v1-tiny-en-int8/model.onnx",
      "ready": false
    }
  ]
}"#,
        )
        .unwrap();

        let migrated = ensure_manifest(&tmp_dir).unwrap();
        let emb = migrated.models.iter().find(|m| m.role == "text_embed").unwrap();
        let rer = migrated.models.iter().find(|m| m.role == "reranker").unwrap();
        assert!(emb.source_url.is_some() && emb.tokenizer_url.is_some());
        assert_eq!(rer.model_id, "cross-encoder/ms-marco-MiniLM-L-6-v2-int8");
        assert_eq!(rer.path, "ms-marco-MiniLM-L-6-v2-int8/model.onnx");
        assert!(rer.source_url.is_some() && rer.tokenizer_url.is_some());
        assert!(migrated.models.iter().any(|m| m.role == "audio_stt"));
        assert!(migrated.models.iter().any(|m| m.role == "caption_ocr"));
        let vis = migrated.models.iter().find(|m| m.role == "visual_embed").unwrap();
        assert_eq!(vis.model_id, "google/siglip2-base-patch16-224");
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn default_manifest_licenses_are_commercial_safe_and_checksum_rejects_tamper() {
        let def = default_manifest();
        for m in &def.models {
            assert!(
                is_commercial_license_allowed(&m.license),
                "model {} has non-allowed license {}",
                m.model_id,
                m.license
            );
        }
        assert!(!is_commercial_license_allowed("CC-BY-NC-4.0"));
        assert!(!is_commercial_license_allowed("GPL-3.0"));

        let tmp_home =
            std::env::temp_dir().join(format!("locira_sha_reject_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_home);
        let models_dir = tmp_home.join("models");
        std::fs::create_dir_all(&models_dir).unwrap();
        let bad_file = tmp_home.join("tampered.onnx");
        std::fs::write(&bad_file, vec![0x42u8; 4096]).unwrap();

        let mut man = default_manifest();
        let emb = man.models.iter_mut().find(|m| m.role == "text_embed").unwrap();
        emb.source_url = Some(bad_file.display().to_string());
        std::fs::write(
            models_dir.join("manifest.json"),
            serde_json::to_string_pretty(&man).unwrap(),
        )
        .unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt.block_on(pull_model_artifact(&tmp_home, "text_embed", None));
        assert!(err.is_err());
        assert!(err.unwrap_err().to_string().contains("checksum mismatch"));
        assert!(!models_dir.join("bge-small-en-v1.5-int8/model.onnx").exists());

        let _ = std::fs::remove_dir_all(&tmp_home);
    }

    #[test]
    fn color_layout_512_is_spatially_sensitive() {
        let mut top_red = vec![0u8; 16 * 16 * 3];
        let mut bottom_red = vec![0u8; 16 * 16 * 3];
        for y in 0..8 {
            for x in 0..16 {
                top_red[(y * 16 + x) * 3] = 240;
            }
        }
        for y in 8..16 {
            for x in 0..16 {
                bottom_red[(y * 16 + x) * 3] = 240;
            }
        }
        let v_top = embed_rgb_512(&top_red, 16, 16);
        let v_top2 = embed_rgb_512(&top_red, 16, 16);
        let v_bot = embed_rgb_512(&bottom_red, 16, 16);
        assert_eq!(v_top.0.len(), 512);
        assert!(cosine_i8(&v_top.0, &v_top2.0) > 0.99);
        assert!(cosine_i8(&v_top.0, &v_bot.0) < 0.7);
    }

    #[test]
    fn hardware_profile_recommendation_and_vetted_licenses() {
        let profiles = hardware_profiles();
        assert_eq!(profiles.len(), 3);
        let vetted = vetted_custom_models();
        assert!(vetted.len() >= 8);
        for m in &vetted {
            assert!(
                is_commercial_license_allowed(&m.license),
                "vetted model {} has non-allowed license {}",
                m.id,
                m.license
            );
        }
        let rec = recommend_hardware_profile(Path::new("/tmp"));
        assert!(["lite", "standard", "max"].contains(&rec.recommended_profile.as_str()));
        assert!(rec.cpu_cores >= 1);
        assert!(rec.total_ram_gb >= 1);
    }

    #[test]
    fn visual_text_returns_zero_when_siglip_unavailable() {
        let tmp_home =
            std::env::temp_dir().join(format!("locira_nosiglip_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_home);
        let mut cfg = InferenceSection::default();
        cfg.visual_model = "siglip2".into();
        let prov = CpuInferenceProvider::with_config(&tmp_home, cfg);
        assert!(!prov.semantic_visual_ready());
        assert_eq!(prov.active_visual_model_id(), "color-layout-512-v1");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let vec512 = rt.block_on(prov.embed_visual_text("sunset beach")).unwrap();
        assert_eq!(vec512.0.len(), 512);
        assert!(vec512.0.iter().all(|&b| b == 0));
        let _ = std::fs::remove_dir_all(&tmp_home);
    }
}
