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
    let items_jsonl = store.export_items_jsonl(topic_filter, graduated_only)?;
    let count = items_jsonl.lines().filter(|l| !l.trim().is_empty()).count();
    let mut hasher = Sha256::new();
    hasher.update(items_jsonl.as_bytes());
    let sha_items = hex::encode(hasher.finalize());

    let resolved_pack_id = pack_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            out_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("locira-pack")
                .to_string()
        });

    let bundle = CtxPackBundle {
        manifest: CtxPackManifest {
            format_version: 2,
            created_at: chrono::Utc::now().timestamp(),
            item_count: count,
            sha256_items: sha_items.clone(),
            pack_id: resolved_pack_id.clone(),
            version: "1.0.0".into(),
            domain: domain.map(|s| s.to_string()),
            min_trust: Some(0.75),
            tested_models,
            graduated_only,
        },
        items_jsonl,
    };

    let raw_json = serde_json::to_vec(&bundle)?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let f = std::fs::File::create(out_path)?;
    let mut enc = GzEncoder::new(f, Compression::default());
    enc.write_all(&raw_json)?;
    enc.finish()?;

    let file_bytes = std::fs::read(out_path)?;
    let mut fhash = Sha256::new();
    fhash.update(&file_bytes);
    let file_sha = hex::encode(fhash.finalize());

    Ok(PackExportResult {
        path: out_path.display().to_string(),
        item_count: count,
        sha256: file_sha,
        pack_id: resolved_pack_id,
    })
}

pub fn inspect_ctxpack(in_path: &Path) -> Result<CtxPackInspectResult> {
    let f = std::fs::File::open(in_path)?;
    let mut dec = GzDecoder::new(f);
    let mut buf = Vec::new();
    dec.read_to_end(&mut buf)?;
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
    let f = std::fs::File::open(in_path)?;
    let mut dec = GzDecoder::new(f);
    let mut buf = Vec::new();
    dec.read_to_end(&mut buf)?;
    let bundle: CtxPackBundle = serde_json::from_slice(&buf)?;

    let mut hasher = Sha256::new();
    hasher.update(bundle.items_jsonl.as_bytes());
    let actual = hex::encode(hasher.finalize());
    if actual != bundle.manifest.sha256_items {
        anyhow::bail!("ctxpack checksum mismatch");
    }

    store.import_items_jsonl_with_trust(&bundle.items_jsonl, trust_pack)
}
