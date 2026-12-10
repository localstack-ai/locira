use crate::dual_brain::DualBrainStore;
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackImportResult {
    pub imported: usize,
    pub skipped: usize,
}

pub fn export_ctxpack(
    store: &DualBrainStore,
    out_path: &Path,
    topic_filter: Option<&str>,
    graduated_only: bool,
) -> Result<PackExportResult> {
    let items_jsonl = store.export_items_jsonl(topic_filter, graduated_only)?;
    let count = items_jsonl.lines().filter(|l| !l.trim().is_empty()).count();
    let mut hasher = Sha256::new();
    hasher.update(items_jsonl.as_bytes());
    let sha_items = hex::encode(hasher.finalize());

    let bundle = CtxPackBundle {
        manifest: CtxPackManifest {
            format_version: 1,
            created_at: chrono::Utc::now().timestamp(),
            item_count: count,
            sha256_items: sha_items.clone(),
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
    })
}

pub fn import_ctxpack(store: &DualBrainStore, in_path: &Path) -> Result<PackImportResult> {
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

    store.import_items_jsonl(&bundle.items_jsonl)
}
