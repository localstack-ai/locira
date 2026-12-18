//! Full brain + settings `.tar.gz` backup and restore (POSIX USTAR + SHA-256 manifest).
use crate::dual_brain::DualBrainStore;
use anyhow::{bail, Context, Result};
use chrono::Utc;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use locira_core::config::LociraConfig;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

const MAX_BACKUP_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupFileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainBackupManifest {
    pub format_version: u32,
    pub locira_version: String,
    pub created_at: i64,
    pub brain_id: String,
    pub has_project_brain: bool,
    pub item_count: usize,
    pub link_count: usize,
    pub media_files: usize,
    pub total_files: usize,
    pub files: Vec<BackupFileEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer_settings: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct BrainBackupResult {
    pub bytes: Vec<u8>,
    pub filename: String,
    pub manifest: BrainBackupManifest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainRestoreReport {
    pub restored_files: usize,
    pub permanent_items: usize,
    pub links: usize,
    pub media_files: usize,
    pub project_restored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_backup_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer_settings: Option<Value>,
    pub settings: HashMap<String, Value>,
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn validate_rel_archive_path(raw: &str) -> Result<String> {
    let clean = raw.trim_start_matches("./");
    if clean.is_empty()
        || clean.starts_with('/')
        || clean.contains('\\')
        || clean.contains('\0')
    {
        bail!("Invalid archive entry path: {raw}");
    }
    let p = Path::new(clean);
    let mut parts = Vec::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg
                    .to_str()
                    .with_context(|| format!("Non-UTF-8 path segment in archive: {raw}"))?;
                parts.push(s);
            }
            _ => bail!("Unsafe archive entry path: {raw}"),
        }
    }
    if parts.is_empty() {
        bail!("Empty archive entry path");
    }
    Ok(parts.join("/"))
}

fn split_ustar_path(rel_path: &str) -> Result<(&str, &str)> {
    if rel_path.len() <= 100 {
        return Ok((rel_path, ""));
    }
    if rel_path.len() > 256 {
        bail!("Archive path exceeds USTAR limit (256 bytes): {rel_path}");
    }
    for (idx, ch) in rel_path.char_indices() {
        if ch == '/' && idx > 0 && idx <= 155 {
            let prefix = &rel_path[..idx];
            let name = &rel_path[idx + 1..];
            if !name.is_empty() && name.len() <= 100 {
                return Ok((name, prefix));
            }
        }
    }
    bail!("Archive path cannot fit into USTAR name/prefix fields: {rel_path}");
}

fn write_octal(dst: &mut [u8], val: u64) {
    let width = dst.len() - 1;
    let s = format!("{val:0width$o}");
    let bytes = s.as_bytes();
    let start = bytes.len().saturating_sub(width);
    dst[..width].copy_from_slice(&bytes[start..]);
    dst[width] = 0;
}

fn write_tar_entry(out: &mut impl Write, rel_path: &str, data: &[u8], mtime: i64) -> Result<()> {
    let clean = validate_rel_archive_path(rel_path)?;
    let (name, prefix) = split_ustar_path(&clean)?;

    let mut hdr = [0u8; 512];
    hdr[..name.len()].copy_from_slice(name.as_bytes());
    write_octal(&mut hdr[100..108], 0o644);
    write_octal(&mut hdr[108..116], 0);
    write_octal(&mut hdr[116..124], 0);
    write_octal(&mut hdr[124..136], data.len() as u64);
    write_octal(&mut hdr[136..148], mtime.max(0) as u64);
    hdr[148..156].fill(b' ');
    hdr[156] = b'0';
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    if !prefix.is_empty() {
        hdr[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
    }

    let cksum: u32 = hdr.iter().map(|&b| b as u32).sum();
    let ck_str = format!("{cksum:06o}\0 ");
    hdr[148..156].copy_from_slice(ck_str.as_bytes());

    out.write_all(&hdr)?;
    out.write_all(data)?;
    let rem = data.len() % 512;
    if rem != 0 {
        let pad = [0u8; 512];
        out.write_all(&pad[..512 - rem])?;
    }
    Ok(())
}

fn parse_octal(field: &[u8]) -> Result<u64> {
    let trimmed: Vec<u8> = field
        .iter()
        .copied()
        .take_while(|&b| b != 0 && b != b' ')
        .collect();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let s = std::str::from_utf8(&trimmed).context("Invalid octal field in tar header")?;
    let mut val = 0u64;
    for ch in s.trim().chars() {
        let d = ch
            .to_digit(8)
            .with_context(|| format!("Invalid octal digit '{ch}' in tar header"))?;
        val = val
            .checked_mul(8)
            .and_then(|v| v.checked_add(d as u64))
            .context("Octal field overflow in tar header")?;
    }
    Ok(val)
}

fn cstr_slice(field: &[u8]) -> Result<&str> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    Ok(std::str::from_utf8(&field[..end])?)
}

fn read_tar_entries(gz_bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut dec = GzDecoder::new(gz_bytes).take(MAX_BACKUP_UNCOMPRESSED_BYTES + 1);
    let mut tar_bytes = Vec::new();
    dec.read_to_end(&mut tar_bytes)
        .context("Failed to decompress .tar.gz backup archive")?;
    if tar_bytes.len() as u64 > MAX_BACKUP_UNCOMPRESSED_BYTES {
        bail!("Backup archive exceeds 512 MiB uncompressed limit");
    }

    let mut entries = BTreeMap::new();
    let mut offset = 0usize;
    while offset + 512 <= tar_bytes.len() {
        let hdr = &tar_bytes[offset..offset + 512];
        offset += 512;

        if hdr.iter().all(|&b| b == 0) {
            break;
        }

        let stored_ck = parse_octal(&hdr[148..156])?;
        let mut sum: u64 = 0;
        for (i, &b) in hdr.iter().enumerate() {
            sum += if (148..156).contains(&i) {
                b' ' as u64
            } else {
                b as u64
            };
        }
        if stored_ck != sum {
            bail!("Invalid tar header checksum at offset {offset}");
        }

        let name = cstr_slice(&hdr[..100])?;
        let prefix = cstr_slice(&hdr[345..500])?;
        let raw_path = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        let size = parse_octal(&hdr[124..136])? as usize;
        let typeflag = hdr[156];

        let padded = size.div_ceil(512) * 512;
        if offset + padded > tar_bytes.len() {
            bail!("Truncated tar entry '{raw_path}'");
        }
        let data = tar_bytes[offset..offset + size].to_vec();
        offset += padded;

        match typeflag {
            b'5' => {
                // Validate directory names too for safety, then skip.
                let trimmed = raw_path.trim_end_matches('/');
                if !trimmed.is_empty() {
                    let _ = validate_rel_archive_path(trimmed)?;
                }
            }
            b'0' | 0 => {
                let clean = validate_rel_archive_path(&raw_path)?;
                entries.insert(clean, data);
            }
            other => {
                bail!(
                    "Unsupported tar entry type '{}' for '{}'",
                    other as char,
                    raw_path
                );
            }
        }
    }

    Ok(entries)
}

fn collect_dir_files(
    dir: &Path,
    archive_prefix: &str,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<usize> {
    if !dir.exists() {
        return Ok(0);
    }
    let mut stack = vec![dir.to_path_buf()];
    let mut count = 0usize;
    while let Some(cur) = stack.pop() {
        for entry in std::fs::read_dir(&cur)? {
            let entry = entry?;
            let ft = entry.file_type()?;
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() {
                let rel = path.strip_prefix(dir)?;
                let rel_slash = rel.to_string_lossy().replace('\\', "/");
                let archive_path = validate_rel_archive_path(&format!("{archive_prefix}/{rel_slash}"))?;
                files.insert(archive_path, std::fs::read(&path)?);
                count += 1;
            }
        }
    }
    Ok(count)
}

fn write_file_atomic(dest: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("locira");
    let tmp = dest.with_file_name(format!(".{file_name}.tmp-{}", Uuid::now_v7()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

fn reset_and_populate_dir(
    dir: &Path,
    archive_prefix: &str,
    entries: &BTreeMap<String, Vec<u8>>,
) -> Result<usize> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    std::fs::create_dir_all(dir)?;
    let prefix_slash = format!("{archive_prefix}/");
    let mut count = 0usize;
    for (path, data) in entries {
        if let Some(rel) = path.strip_prefix(&prefix_slash) {
            let safe_rel = validate_rel_archive_path(rel)?;
            write_file_atomic(&dir.join(&safe_rel), data)?;
            count += 1;
        }
    }
    Ok(count)
}

fn sanitize_filename_part(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "core".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Create a complete `.tar.gz` backup containing databases, JSONL mirrors, media assets/thumbnails,
/// global/project settings, brain registry, and optional 3D viewer settings.
pub fn create_brain_backup(
    store: &DualBrainStore,
    brain_id: &str,
    viewer_settings: Option<Value>,
) -> Result<BrainBackupResult> {
    let tmp = TempDirGuard::new("locira-backup")?;
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    // Global settings (`config.toml` scrubbed of literal secrets) and multi-brain registry (`brains.json`)
    let global_cfg_path = store.locira_home.join("config.toml");
    let clean_global_cfg = if global_cfg_path.exists() {
        locira_core::LociraConfig::load_or_default(&global_cfg_path)
            .unwrap_or_else(|_| store.config.read().clone())
            .without_secrets()
    } else {
        store.config.read().without_secrets()
    };
    let tmp_cfg = tmp.path().join("config.toml");
    clean_global_cfg.save_atomic(&tmp_cfg)?;
    let cfg_bytes = std::fs::read(&tmp_cfg)?;
    files.insert("config.toml".into(), cfg_bytes);

    let brains_path = store.locira_home.join("brains.json");
    if brains_path.exists() {
        files.insert("brains.json".into(), std::fs::read(&brains_path)?);
    }

    // Permanent SQLite snapshot, JSONL mirror, media assets & thumbnails
    let perm_snap = tmp.path().join("permanent.db");
    store.permanent_db.snapshot_to(&perm_snap)?;
    files.insert("permanent/brain.db".into(), std::fs::read(&perm_snap)?);

    let perm_jsonl = store.permanent_dir.join("permanent.jsonl");
    if perm_jsonl.exists() {
        files.insert("permanent/permanent.jsonl".into(), std::fs::read(&perm_jsonl)?);
    }

    let mut media_files = 0usize;
    media_files += collect_dir_files(
        &store.permanent_dir.join("assets"),
        "permanent/assets",
        &mut files,
    )?;
    media_files += collect_dir_files(
        &store.permanent_dir.join("thumbs"),
        "permanent/thumbs",
        &mut files,
    )?;

    // Optional project brain
    let mut has_project_brain = false;
    if let (Some(proj_dir), Some(proj_db)) = (&store.project_dir, &store.project_db) {
        has_project_brain = true;
        let proj_snap = tmp.path().join("project.db");
        proj_db.snapshot_to(&proj_snap)?;
        files.insert("project/memory.db".into(), std::fs::read(&proj_snap)?);

        let proj_cfg = proj_dir.join("config.toml");
        if proj_cfg.exists() {
            if let Ok(clean_pcfg) = locira_core::LociraConfig::load_or_default(&proj_cfg) {
                let tmp_pcfg = tmp.path().join("proj_config.toml");
                if clean_pcfg.without_secrets().save_atomic(&tmp_pcfg).is_ok() {
                    if let Ok(bytes) = std::fs::read(&tmp_pcfg) {
                        files.insert("project/config.toml".into(), bytes);
                    }
                }
            }
        }
        let proj_jsonl = proj_dir.join("memories.jsonl");
        if proj_jsonl.exists() {
            files.insert("project/memories.jsonl".into(), std::fs::read(&proj_jsonl)?);
        }
        media_files += collect_dir_files(&proj_dir.join("assets"), "project/assets", &mut files)?;
        media_files += collect_dir_files(&proj_dir.join("thumbs"), "project/thumbs", &mut files)?;
    }

    let stats = store.viewer_stats()?;
    let now_dt = Utc::now();
    let created_at = now_dt.timestamp();

    let file_entries: Vec<BackupFileEntry> = files
        .iter()
        .map(|(path, data)| BackupFileEntry {
            path: path.clone(),
            size: data.len() as u64,
            sha256: sha256_hex(data),
        })
        .collect();

    let manifest = BrainBackupManifest {
        format_version: 1,
        locira_version: env!("CARGO_PKG_VERSION").to_string(),
        created_at,
        brain_id: brain_id.to_string(),
        has_project_brain,
        item_count: stats.items,
        link_count: stats.links,
        media_files,
        total_files: file_entries.len(),
        files: file_entries,
        viewer_settings,
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    let mut raw_gz = Vec::new();
    {
        let mut enc = GzEncoder::new(&mut raw_gz, Compression::default());
        write_tar_entry(&mut enc, "manifest.json", &manifest_bytes, created_at)?;
        for (path, data) in &files {
            write_tar_entry(&mut enc, path, data, created_at)?;
        }
        // End-of-archive two 512-byte zero blocks.
        enc.write_all(&[0u8; 1024])?;
        enc.finish()?;
    }

    let safe_id = sanitize_filename_part(brain_id);
    let stamp = now_dt.format("%Y%m%d-%H%M%S");
    let filename = format!("locira-backup-{safe_id}-{stamp}.tar.gz");

    Ok(BrainBackupResult {
        bytes: raw_gz,
        filename,
        manifest,
    })
}

fn verify_sqlite_snapshot(path: &Path) -> Result<()> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let status: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if !status.eq_ignore_ascii_case("ok") {
        bail!("Backup SQLite integrity_check failed: {status}");
    }
    Ok(())
}

fn reload_store_config(store: &DualBrainStore) -> Result<()> {
    let global_cfg = LociraConfig::load_or_default(&store.locira_home.join("config.toml"))?;
    let mut cfg = global_cfg.clone();
    if let Some(proj_dir) = &store.project_dir {
        let p_cfg_path = proj_dir.join("config.toml");
        if p_cfg_path.exists() {
            let p_cfg = LociraConfig::load_or_default(&p_cfg_path)?;
            let uid = if !p_cfg.project.uid.is_empty() {
                p_cfg.project.uid.clone()
            } else {
                store.project_uid.clone().unwrap_or_default()
            };
            cfg = p_cfg;
            cfg.project.uid = uid;
            if cfg.sleep.provider == "cpu_default"
                && cfg.sleep.model == "cpu_default"
                && global_cfg.sleep.is_llm_enabled()
            {
                cfg.sleep = global_cfg.sleep.clone();
            }
            if cfg.attention.executor == "none"
                && (global_cfg.attention.executor != "none"
                    || global_cfg.attention.default_autonomy != "notify")
            {
                cfg.attention = global_cfg.attention.clone();
            }
            if cfg.inference.provider == "cpu_builtin" && global_cfg.inference.provider != "cpu_builtin"
            {
                cfg.inference = global_cfg.inference.clone();
            }
            if cfg.rsi.auto_apply_cpu_weights != global_cfg.rsi.auto_apply_cpu_weights {
                cfg.rsi = global_cfg.rsi.clone();
            }
            if !cfg.ambient.enabled && global_cfg.ambient.enabled {
                cfg.ambient = global_cfg.ambient.clone();
            }
            if !cfg.curiosity.enabled && global_cfg.curiosity.enabled {
                cfg.curiosity = global_cfg.curiosity.clone();
            }
        }
    }
    *store.config.write() = cfg;
    Ok(())
}

/// Verify and restore an entire brain + settings `.tar.gz` backup into `store`.
pub fn restore_brain_backup(
    store: &DualBrainStore,
    archive_bytes: &[u8],
    save_safety_backup: bool,
) -> Result<BrainRestoreReport> {
    let entries = read_tar_entries(archive_bytes)?;
    let manifest_raw = entries
        .get("manifest.json")
        .context("Backup archive is missing manifest.json")?;
    let manifest: BrainBackupManifest = serde_json::from_slice(manifest_raw)
        .context("Invalid manifest.json inside backup archive")?;

    if manifest.format_version != 1 {
        bail!(
            "Unsupported backup format version {}",
            manifest.format_version
        );
    }

    // Verify checksums and exact sizes before mutating any live state.
    for fe in &manifest.files {
        let rel = validate_rel_archive_path(&fe.path)?;
        let data = entries
            .get(&rel)
            .with_context(|| format!("Backup missing listed file: {rel}"))?;
        if data.len() as u64 != fe.size {
            bail!(
                "Size mismatch for '{}': expected {}, got {}",
                rel,
                fe.size,
                data.len()
            );
        }
        let actual = sha256_hex(data);
        if actual != fe.sha256 {
            bail!("Checksum mismatch for '{rel}'");
        }
    }

    let perm_db_bytes = entries
        .get("permanent/brain.db")
        .context("Backup archive missing permanent/brain.db")?;

    let tmp = TempDirGuard::new("locira-restore")?;
    let staged_perm_db = tmp.path().join("permanent.db");
    std::fs::write(&staged_perm_db, perm_db_bytes)?;
    verify_sqlite_snapshot(&staged_perm_db)?;

    let staged_proj_db = if let Some(proj_bytes) = entries.get("project/memory.db") {
        let p = tmp.path().join("project.db");
        std::fs::write(&p, proj_bytes)?;
        verify_sqlite_snapshot(&p)?;
        Some(p)
    } else {
        None
    };

    // Automatic pre-restore safety backup when current brain contains memories.
    let mut safety_backup_path = None;
    if save_safety_backup {
        if let Ok(cur_stats) = store.viewer_stats() {
            if cur_stats.items > 0 {
                if let Ok(pre) = create_brain_backup(store, &manifest.brain_id, None) {
                    let backups_dir = store.locira_home.join("backups");
                    let name = format!("pre-restore-{}.tar.gz", Utc::now().format("%Y%m%d-%H%M%S"));
                    let dest = backups_dir.join(name);
                    if write_file_atomic(&dest, &pre.bytes).is_ok() {
                        safety_backup_path = Some(dest.display().to_string());
                    }
                }
            }
        }
    }

    let mut restored_files = 0usize;
    let mut media_files = 0usize;

    if let Some(cfg_bytes) = entries.get("config.toml") {
        write_file_atomic(&store.locira_home.join("config.toml"), cfg_bytes)?;
        restored_files += 1;
    }
    if let Some(brains_bytes) = entries.get("brains.json") {
        write_file_atomic(&store.locira_home.join("brains.json"), brains_bytes)?;
        restored_files += 1;
    }

    media_files += reset_and_populate_dir(
        &store.permanent_dir.join("assets"),
        "permanent/assets",
        &entries,
    )?;
    media_files += reset_and_populate_dir(
        &store.permanent_dir.join("thumbs"),
        "permanent/thumbs",
        &entries,
    )?;
    restored_files += media_files;

    let perm_jsonl_dest = store.permanent_dir.join("permanent.jsonl");
    if let Some(jsonl_bytes) = entries.get("permanent/permanent.jsonl") {
        write_file_atomic(&perm_jsonl_dest, jsonl_bytes)?;
        restored_files += 1;
    } else if perm_jsonl_dest.exists() {
        let _ = std::fs::remove_file(&perm_jsonl_dest);
    }

    store
        .permanent_db
        .replace_from_snapshot(&staged_perm_db, "permanent", None)?;
    restored_files += 1;

    let mut project_restored = false;
    let mut project_note = None;
    if let Some(staged_proj) = staged_proj_db {
        if let (Some(proj_dir), Some(proj_db)) = (&store.project_dir, &store.project_db) {
            if let Some(proj_cfg) = entries.get("project/config.toml") {
                write_file_atomic(&proj_dir.join("config.toml"), proj_cfg)?;
                restored_files += 1;
            }
            let proj_jsonl_dest = proj_dir.join("memories.jsonl");
            if let Some(proj_jsonl) = entries.get("project/memories.jsonl") {
                write_file_atomic(&proj_jsonl_dest, proj_jsonl)?;
                restored_files += 1;
            } else if proj_jsonl_dest.exists() {
                let _ = std::fs::remove_file(&proj_jsonl_dest);
            }
            let pa = reset_and_populate_dir(&proj_dir.join("assets"), "project/assets", &entries)?;
            let pt = reset_and_populate_dir(&proj_dir.join("thumbs"), "project/thumbs", &entries)?;
            media_files += pa + pt;
            restored_files += pa + pt;

            proj_db.replace_from_snapshot(
                &staged_proj,
                "project",
                store.project_uid.as_deref(),
            )?;
            restored_files += 1;
            project_restored = true;
        } else {
            project_note = Some(
                "Archive also contains project-scoped memories; run `locira restore` inside a project workspace to restore project files too."
                    .into(),
            );
        }
    }

    reload_store_config(store)?;
    let stats = store.viewer_stats()?;
    let settings = store.get_settings_map();

    Ok(BrainRestoreReport {
        restored_files,
        permanent_items: stats.items,
        links: stats.links,
        media_files,
        project_restored,
        project_note,
        safety_backup_path,
        viewer_settings: manifest.viewer_settings,
        settings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use locira_core::types::{EdgeRel, ItemKind, Modality, Origin, RememberRequest, Sensitivity, StoreTarget};
    use serde_json::json;

    fn sample_req(kind: ItemKind, title: &str, content: &str, permanent: bool, pinned: bool) -> RememberRequest {
        RememberRequest {
            kind,
            modality: Modality::Text,
            origin: Origin::UserExplicit,
            title: title.into(),
            content: content.into(),
            permanent,
            topic_path: Some("backup".into()),
            project_uid: None,
            agent_id: None,
            branch: None,
            pinned,
            ephemeral: false,
            event_time: None,
            expires_at: None,
            sensitivity: Sensitivity::Normal,
            file_anchors: Vec::new(),
            region_override: None,
            metadata_json: None,
        }
    }

    #[test]
    fn full_backup_and_restore_roundtrip_recovers_memories_media_and_settings() {
        let root = std::env::temp_dir().join(format!("locira-bk-rt-{}", Uuid::now_v7()));
        let home = root.join("home");
        let proj = root.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "demo-proj", Some("desc")).unwrap();
        let (_, perm_id, _, _) = store
            .remember(
                &sample_req(
                    ItemKind::Rule,
                    "Core backup rule",
                    "Keep every setting and memory backed up cleanly.",
                    true,
                    true,
                ),
                None,
                None,
            )
            .unwrap();
        let (_, proj_id, _, _) = store
            .remember(
                &sample_req(
                    ItemKind::Decision,
                    "Project decision",
                    "Use TAR gzip bundles for full snapshots.",
                    false,
                    false,
                ),
                None,
                None,
            )
            .unwrap();
        store
            .link_items(
                StoreTarget::Permanent,
                perm_id,
                perm_id,
                EdgeRel::Supports,
                0.9,
                "test",
            )
            .unwrap();

        // Media files in both stores
        let perm_asset = store.permanent_dir.join("assets").join("sample.jpg");
        let perm_thumb = store.permanent_dir.join("thumbs").join("sample.jpg");
        std::fs::write(&perm_asset, b"fake-jpeg-asset-bytes").unwrap();
        std::fs::write(&perm_thumb, b"fake-jpeg-thumb-bytes").unwrap();
        let proj_asset = store.project_dir.as_ref().unwrap().join("assets").join("p.png");
        std::fs::write(&proj_asset, b"fake-png-bytes").unwrap();

        let mut patch = HashMap::new();
        patch.insert("attention.idle_max_concurrent".into(), json!(6));
        patch.insert("sleep.model".into(), json!("custom-test-model"));
        store.patch_settings(&patch).unwrap();

        let viewer_cfg = json!({ "autoRotate": false, "defRideSpeed": 0.25 });
        let backup = create_brain_backup(&store, "core", Some(viewer_cfg.clone())).unwrap();
        assert!(backup.filename.starts_with("locira-backup-core-"));
        assert!(backup.filename.ends_with(".tar.gz"));
        assert_eq!(backup.manifest.media_files, 3);
        assert!(backup.manifest.has_project_brain);

        // Mutate live brain: wipe media, reset config, clear items
        std::fs::remove_file(&perm_asset).unwrap();
        std::fs::remove_file(&perm_thumb).unwrap();
        std::fs::remove_file(&proj_asset).unwrap();
        store.reset_settings_to_factory_defaults().unwrap();
        assert_eq!(
            store.get_settings_map()["attention.idle_max_concurrent"],
            json!(4)
        );
        store
            .permanent_db
            .write(|conn| {
                conn.execute("DELETE FROM items WHERE id = ?1", rusqlite::params![perm_id])?;
                Ok(())
            })
            .unwrap();
        store
            .project_db
            .as_ref()
            .unwrap()
            .write(|conn| {
                conn.execute("DELETE FROM items WHERE id = ?1", rusqlite::params![proj_id])?;
                Ok(())
            })
            .unwrap();

        let report = restore_brain_backup(&store, &backup.bytes, true).unwrap();
        assert!(report.project_restored);
        assert_eq!(report.media_files, 3);
        assert_eq!(report.viewer_settings, Some(viewer_cfg));
        assert_eq!(report.settings["attention.idle_max_concurrent"], json!(6));
        assert_eq!(report.settings["sleep.model"], json!("custom-test-model"));
        assert_eq!(std::fs::read(&perm_asset).unwrap(), b"fake-jpeg-asset-bytes");
        assert_eq!(std::fs::read(&perm_thumb).unwrap(), b"fake-jpeg-thumb-bytes");
        assert_eq!(std::fs::read(&proj_asset).unwrap(), b"fake-png-bytes");

        let (_, items) = store.viewer_items(100, 0, true, None).unwrap();
        assert!(items.iter().any(|it| it.title == "Core backup rule"));
        assert!(items.iter().any(|it| it.title == "Project decision"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_rejects_tampered_checksum_and_path_traversal() {
        let root = std::env::temp_dir().join(format!("locira-bk-sec-{}", Uuid::now_v7()));
        let home = root.join("home");
        let store = DualBrainStore::open(&home, None).unwrap();
        store
            .remember(
                &sample_req(
                    ItemKind::Fact,
                    "Keep safe",
                    "Must survive failed restore",
                    true,
                    false,
                ),
                None,
                None,
            )
            .unwrap();

        let backup = create_brain_backup(&store, "core", None).unwrap();
        let mut entries = read_tar_entries(&backup.bytes).unwrap();
        // Tamper with config.toml without updating manifest.json
        entries.insert("config.toml".into(), b"# tampered".to_vec());
        let mut tampered_gz = Vec::new();
        {
            let mut enc = GzEncoder::new(&mut tampered_gz, Compression::default());
            for (p, d) in &entries {
                write_tar_entry(&mut enc, p, d, 0).unwrap();
            }
            enc.write_all(&[0u8; 1024]).unwrap();
            enc.finish().unwrap();
        }
        let err = restore_brain_backup(&store, &tampered_gz, false).unwrap_err();
        assert!(err.to_string().contains("mismatch"));

        // Craft path traversal tar archive directly
        let mut bad_gz = Vec::new();
        {
            let mut enc = GzEncoder::new(&mut bad_gz, Compression::default());
            let mut hdr = [0u8; 512];
            let evil = b"../evil.txt";
            hdr[..evil.len()].copy_from_slice(evil);
            write_octal(&mut hdr[100..108], 0o644);
            write_octal(&mut hdr[124..136], 2);
            hdr[148..156].fill(b' ');
            hdr[156] = b'0';
            hdr[257..263].copy_from_slice(b"ustar\0");
            hdr[263..265].copy_from_slice(b"00");
            let ck: u32 = hdr.iter().map(|&b| b as u32).sum();
            hdr[148..156].copy_from_slice(format!("{ck:06o}\0 ").as_bytes());
            enc.write_all(&hdr).unwrap();
            let mut data = [0u8; 512];
            data[..2].copy_from_slice(b"hi");
            enc.write_all(&data).unwrap();
            enc.write_all(&[0u8; 1024]).unwrap();
            enc.finish().unwrap();
        }
        assert!(read_tar_entries(&bad_gz).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }
}
