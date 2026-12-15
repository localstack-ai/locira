use crate::dual_brain::DualBrainStore;
use crate::jsonl::JsonlRecord;
use anyhow::Result;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

const MAX_CTXPACK_UNCOMPRESSED_BYTES: u64 = 128 * 1024 * 1024;

fn decode_gzip_bounded(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut dec = GzDecoder::new(bytes).take(MAX_CTXPACK_UNCOMPRESSED_BYTES + 1);
    let mut buf = Vec::new();
    dec.read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_CTXPACK_UNCOMPRESSED_BYTES {
        anyhow::bail!("ctxpack exceeds 128 MiB uncompressed limit");
    }
    Ok(buf)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CtxPackManifest {
    pub format_version: u32,
    pub created_at: i64,
    pub item_count: usize,
    pub sha256_items: String,
    #[serde(default)]
    pub pack_id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub min_trust: Option<f64>,
    #[serde(default)]
    pub tested_models: Vec<String>,
    #[serde(default)]
    pub graduated_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CtxPackBundle {
    pub manifest: CtxPackManifest,
    pub items_jsonl: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackExportResult {
    pub path: String,
    pub item_count: usize,
    pub sha256: String,
    pub pack_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackImportResult {
    pub imported: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CtxPackInspectResult {
    pub manifest: CtxPackManifest,
    pub checksum_valid: bool,
    pub lesson_count: usize,
    pub preview_titles: Vec<String>,
}

pub fn export_ctxpack(
    store: &DualBrainStore,
    out_path: &Path,
    topic_filter: Option<&str>,
    graduated_only: bool,
) -> Result<PackExportResult> {
    export_ctxpack_with_meta(
        store,
        out_path,
        topic_filter,
        graduated_only,
        None,
        None,
        Vec::new(),
    )
}

pub fn export_ctxpack_with_meta(
    store: &DualBrainStore,
    out_path: &Path,
    topic_filter: Option<&str>,
    graduated_only: bool,
    pack_id: Option<&str>,
    domain: Option<&str>,
    tested_models: Vec<String>,
) -> Result<PackExportResult> {
    export_ctxpack_full(
        store,
        out_path,
        topic_filter,
        graduated_only,
        pack_id,
        domain,
        None,
        Vec::new(),
        tested_models,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn export_ctxpack_full(
    store: &DualBrainStore,
    out_path: &Path,
    topic_filter: Option<&str>,
    graduated_only: bool,
    pack_id: Option<&str>,
    domain: Option<&str>,
    summary: Option<&str>,
    tags: Vec<String>,
    tested_models: Vec<String>,
) -> Result<PackExportResult> {
    let fallback_id = out_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("locira-pack");
    let eff_pack_id = pack_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_id);

    let (bytes, mut res) = export_ctxpack_bytes(
        store,
        topic_filter,
        graduated_only,
        Some(eff_pack_id),
        domain,
        summary,
        tags,
        tested_models,
    )?;

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(out_path, &bytes)?;
    res.path = out_path.display().to_string();
    Ok(res)
}

#[allow(clippy::too_many_arguments)]
pub fn export_ctxpack_bytes(
    store: &DualBrainStore,
    topic_filter: Option<&str>,
    graduated_only: bool,
    pack_id: Option<&str>,
    domain: Option<&str>,
    summary: Option<&str>,
    tags: Vec<String>,
    tested_models: Vec<String>,
) -> Result<(Vec<u8>, PackExportResult)> {
    let items_jsonl = store.export_items_jsonl(topic_filter, graduated_only)?;
    let count = items_jsonl.lines().filter(|l| !l.trim().is_empty()).count();
    let mut hasher = Sha256::new();
    hasher.update(items_jsonl.as_bytes());
    let sha_items = hex::encode(hasher.finalize());

    let resolved_pack_id = pack_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "locira-pack".to_string());

    let clean_summary = summary
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clean_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    let bundle = CtxPackBundle {
        manifest: CtxPackManifest {
            format_version: 2,
            created_at: chrono::Utc::now().timestamp(),
            item_count: count,
            sha256_items: sha_items.clone(),
            pack_id: resolved_pack_id.clone(),
            version: "1.0.0".into(),
            domain: domain.map(|s| s.to_string()),
            summary: clean_summary,
            tags: clean_tags,
            min_trust: Some(0.75),
            tested_models,
            graduated_only,
        },
        items_jsonl,
    };

    let raw_json = serde_json::to_vec(&bundle)?;
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw_json)?;
    let gz_bytes = enc.finish()?;

    let mut fhash = Sha256::new();
    fhash.update(&gz_bytes);
    let file_sha = hex::encode(fhash.finalize());

    let res = PackExportResult {
        path: String::new(),
        item_count: count,
        sha256: file_sha,
        pack_id: resolved_pack_id,
    };
    Ok((gz_bytes, res))
}

pub fn inspect_ctxpack(in_path: &Path) -> Result<CtxPackInspectResult> {
    let bytes = std::fs::read(in_path)?;
    inspect_ctxpack_bytes(&bytes)
}

pub fn inspect_ctxpack_bytes(bytes: &[u8]) -> Result<CtxPackInspectResult> {
    let buf = decode_gzip_bounded(bytes)?;
    let bundle: CtxPackBundle = serde_json::from_slice(&buf)?;

    let mut hasher = Sha256::new();
    hasher.update(bundle.items_jsonl.as_bytes());
    let actual = hex::encode(hasher.finalize());
    let checksum_valid = actual == bundle.manifest.sha256_items;

    let mut lesson_count = 0usize;
    let mut preview_titles = Vec::new();
    for line in bundle.items_jsonl.lines().filter(|l| !l.trim().is_empty()) {
        if let Ok(rec) = serde_json::from_str::<JsonlRecord>(line) {
            if rec.lesson.is_some() {
                lesson_count += 1;
            }
            if preview_titles.len() < 12 {
                preview_titles.push(rec.title);
            }
        }
    }

    Ok(CtxPackInspectResult {
        manifest: bundle.manifest,
        checksum_valid,
        lesson_count,
        preview_titles,
    })
}

pub fn import_ctxpack(store: &DualBrainStore, in_path: &Path) -> Result<PackImportResult> {
    import_ctxpack_with_trust(store, in_path, false)
}

pub fn import_ctxpack_with_trust(
    store: &DualBrainStore,
    in_path: &Path,
    trust_pack: bool,
) -> Result<PackImportResult> {
    let bytes = std::fs::read(in_path)?;
    let (res, _) = import_ctxpack_bytes_with_trust(store, &bytes, trust_pack)?;
    Ok(res)
}

pub fn import_ctxpack_bytes_with_trust(
    store: &DualBrainStore,
    bytes: &[u8],
    trust_pack: bool,
) -> Result<(PackImportResult, CtxPackManifest)> {
    let buf = decode_gzip_bounded(bytes)?;
    let bundle: CtxPackBundle = serde_json::from_slice(&buf)?;

    let mut hasher = Sha256::new();
    hasher.update(bundle.items_jsonl.as_bytes());
    let actual = hex::encode(hasher.finalize());
    if actual != bundle.manifest.sha256_items {
        anyhow::bail!("ctxpack checksum mismatch");
    }

    let res = store.import_items_jsonl_with_trust(&bundle.items_jsonl, trust_pack)?;
    Ok((res, bundle.manifest))
}
