use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

static JSONL_TMP_NONCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonlLesson {
    pub scope: String,
    pub stage: String,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonlRecord {
    pub uid: String,
    pub kind: String,
    pub modality: String,
    pub origin: String,
    pub title: String,
    pub content: String,
    pub summary_l0: String,
    pub summary_l1: String,
    pub content_hash: String,
    pub topic_path: Option<String>,
    pub brain_region: String,
    pub project_uid: Option<String>,
    pub agent_id: String,
    pub branch: Option<String>,
    pub pinned: bool,
    pub ephemeral: bool,
    pub event_time: Option<i64>,
    pub expires_at: Option<i64>,
    pub sensitivity: String,
    pub freshness: String,
    pub valid_from: i64,
    pub valid_until: Option<i64>,
    pub trust_score: f64,
    pub quarantined: bool,
    pub deleted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub lesson: Option<JsonlLesson>,
    #[serde(default)]
    pub anchors: Vec<String>,
    #[serde(default = "default_metadata_json")]
    pub metadata_json: String,
}

fn default_metadata_json() -> String {
    "{}".to_string()
}

pub fn append_line_fast(path: &Path, rec: &JsonlRecord) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    let line = serde_json::to_string(rec)?;
    f.write_all(line.as_bytes())?;
    f.write_all(b"\n")?;
    Ok(())
}

pub fn append_record_atomic(path: &Path, rec: &JsonlRecord) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut records = read_records_dedup(path)?;
    records.insert(rec.uid.clone(), rec.clone());
    write_records_atomic(path, &records)
}

pub fn write_records_atomic(path: &Path, records: &HashMap<String, JsonlRecord>) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut list: Vec<&JsonlRecord> = records.values().collect();
    list.sort_by(|a, b| a.uid.cmp(&b.uid).then_with(|| a.created_at.cmp(&b.created_at)));

    let tmp = path.with_extension(format!(
        "jsonl.{}.{}.tmp",
        std::process::id(),
        JSONL_TMP_NONCE.fetch_add(1, AtomicOrdering::Relaxed)
    ));
    {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        for r in list {
            let line = serde_json::to_string(r)?;
            f.write_all(line.as_bytes())?;
            f.write_all(b"\n")?;
        }
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn read_records_dedup(path: &Path) -> Result<HashMap<String, JsonlRecord>> {
    let mut map: HashMap<String, JsonlRecord> = HashMap::new();
    if !path.exists() {
        return Ok(map);
    }
    let f = File::open(path)?;
    let reader = BufReader::new(f);
    for (line_idx, line) in reader.lines().enumerate() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<JsonlRecord>(trimmed) {
            Ok(rec) => match map.get(&rec.uid) {
                Some(existing) if existing.updated_at > rec.updated_at => {}
                _ => {
                    map.insert(rec.uid.clone(), rec);
                }
            },
            Err(err) => {
                eprintln!(
                    "Warning: skipping malformed JSONL line {} in {}: {err}",
                    line_idx + 1,
                    path.display()
                );
            }
        }
    }
    Ok(map)
}

pub fn file_sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}

pub fn str_sha256(s: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(s.as_bytes());
    hex::encode(hasher.finalize())
}
