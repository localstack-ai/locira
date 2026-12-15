use anyhow::{Context, Result};
use image::imageops::FilterType;
use image::GenericImageView;
use locira_core::traits::InferenceProvider;
use locira_core::types::{
    EdgeRel, ItemKind, LessonStage, Modality, Origin, RememberRequest, Sensitivity, StoreTarget,
};
use locira_media::compute_dhash;
use locira_store_sqlite::DualBrainStore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone)]
pub struct FerroImportOptions {
    pub url: String,
    pub permanent: bool,
    pub auto_split: bool,
    pub include_private: bool,
    pub include_media: bool,
    pub sync_settings: bool,
    pub limit: usize,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FerroImportReport {
    pub source_url: String,
    pub fetched_items: usize,
    pub imported_items: usize,
    pub skipped_existing: usize,
    pub skipped_secrets: usize,
    pub media_downloaded: usize,
    pub links_imported: usize,
    pub settings_synced: bool,
    pub by_region: HashMap<String, usize>,
}

#[derive(Debug, Deserialize)]
struct FerroItemsPage {
    #[serde(default)]
    total: usize,
    #[serde(default)]
    items: Vec<FerroItem>,
}

fn de_opt_ts<'de, D>(deserializer: D) -> std::result::Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val: Option<Value> = Option::deserialize(deserializer)?;
    Ok(val.and_then(|v| match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.parse::<f64>().ok().map(|f| f as i64),
        _ => None,
    }))
}

#[derive(Debug, Deserialize)]
struct FerroItem {
    id: i64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    snippet: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    topic_path: Option<String>,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default, deserialize_with = "de_opt_ts")]
    ts: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_ts")]
    last_accessed: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_ts")]
    last_seen: Option<i64>,
    #[serde(default)]
    tier: Option<String>,
    #[serde(default, deserialize_with = "de_opt_ts")]
    pinned: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_ts")]
    ephemeral: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_ts")]
    event_time: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_ts")]
    expires_at: Option<i64>,
    #[serde(default)]
    decay: Option<f64>,
    #[serde(default)]
    sensitivity: Option<String>,
    #[serde(default)]
    media: Option<FerroMedia>,
}

#[derive(Debug, Deserialize)]
struct FerroMedia {
    id: i64,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    mime: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FerroLinksResp {
    #[serde(default)]
    links: Vec<FerroEdge>,
    #[serde(default)]
    edges: Vec<FerroEdge>,
}

#[derive(Debug, Deserialize)]
struct FerroEdge {
    src: i64,
    dst: i64,
    #[serde(default)]
    strength: f64,
    #[serde(default)]
    rel: Option<String>,
}

pub async fn import_from_ferro(
    store: &DualBrainStore,
    infer: &dyn InferenceProvider,
    opts: &FerroImportOptions,
) -> Result<FerroImportReport> {
    let base = opts.url.trim_end_matches('/').to_string();
    let priv_q = if opts.include_private { "1" } else { "0" };

    // 1. Page through all Ferro items
    let mut ferro_items = Vec::new();
    let mut offset = 0usize;
    while ferro_items.len() < opts.limit {
        let page_limit = (opts.limit - ferro_items.len()).min(500);
        let path = format!(
            "/v1/viewer/items?limit={page_limit}&offset={offset}&include_private={priv_q}"
        );
        let bytes = http_get_bytes(&base, &path).await?;
        let page: FerroItemsPage = serde_json::from_slice(&bytes)
            .with_context(|| format!("Invalid JSON from {base}{path}"))?;
        let n = page.items.len();
        ferro_items.extend(page.items);
        if n == 0 || ferro_items.len() >= page.total || n < page_limit {
            break;
        }
        offset += n;
    }

    let mut report = FerroImportReport {
        source_url: base.clone(),
        fetched_items: ferro_items.len(),
        ..Default::default()
    };

    let mut id_map: HashMap<i64, (StoreTarget, i64)> = HashMap::new();

    for fi in &ferro_items {
        let sens_s = fi.sensitivity.as_deref().unwrap_or("normal");
        let sens = Sensitivity::from_str(sens_s).unwrap_or(Sensitivity::Normal);
        let raw_text = fi
            .text
            .as_deref()
            .or(fi.snippet.as_deref())
            .unwrap_or("")
            .trim();

        if sens == Sensitivity::Secret
            && (raw_text.is_empty() || fi.title.as_deref() == Some("[secret]"))
        {
            report.skipped_secrets += 1;
            continue;
        }

        let clean_title = fi
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| format!("Ferro Memory #{}", fi.id));
        let clean_body = extract_ferro_text(raw_text, &clean_title);

        let topic_path = fi
            .topic_path
            .as_deref()
            .or(fi.path.as_deref())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string());

        let pinned = fi.pinned.unwrap_or(0) != 0;
        let ephemeral = fi.ephemeral.unwrap_or(0) != 0;
        let tier = fi
            .tier
            .as_deref()
            .unwrap_or(if pinned { "core" } else { "active" });
        let decay = fi.decay.unwrap_or(0.0);

        let media_kind = fi
            .media
            .as_ref()
            .and_then(|m| m.kind.as_deref())
            .unwrap_or("");

        let title_low = clean_title.to_ascii_lowercase();
        let topic_low = topic_path.as_deref().unwrap_or("").to_ascii_lowercase();

        let (kind, modality, lesson_stage, trust_score, quarantined) = match media_kind {
            "image" => (ItemKind::Image, Modality::Image, None, 1.0, false),
            "video" => (ItemKind::Video, Modality::Video, None, 1.0, false),
            "audio" => (ItemKind::Audio, Modality::Audio, None, 1.0, false),
            _ if ephemeral => (ItemKind::Comet, Modality::Text, None, 1.0, false),
            _ if title_low.contains("lesson")
                || topic_low.contains("lesson")
                || title_low.contains("playbook")
                || topic_low.split('/').any(|seg| seg == "sim") =>
            {
                let is_grad = tier == "core" || pinned;
                let st = if is_grad {
                    LessonStage::Graduated
                } else {
                    LessonStage::Candidate
                };
                (
                    ItemKind::Playbook,
                    Modality::Text,
                    Some(st),
                    if is_grad { 0.90 } else { 0.65 },
                    false,
                )
            }
            _ if tier == "decaying" || decay >= 0.70 => (
                ItemKind::Warning,
                Modality::Text,
                None,
                (1.0 - decay).clamp(0.25, 0.7),
                decay >= 0.85,
            ),
            _ if pinned => (ItemKind::Rule, Modality::Text, None, 1.0, false),
            _ => (ItemKind::Fact, Modality::Text, None, 1.0, false),
        };

        let permanent = if opts.permanent {
            true
        } else if opts.auto_split {
            pinned || tier == "core"
        } else {
            store.project_db.is_none()
        };

        if opts.dry_run {
            let simulated_reg = locira_core::region::assign_brain_region(
                kind,
                modality,
                if permanent {
                    StoreTarget::Permanent
                } else {
                    StoreTarget::Project
                },
                lesson_stage,
                quarantined,
                trust_score,
                ephemeral,
                pinned,
                None,
            );
            *report
                .by_region
                .entry(simulated_reg.as_str().into())
                .or_default() += 1;
            report.imported_items += 1;
            continue;
        }

        let embed_txt = format!("{clean_title}\n{clean_body}");
        let vec_text = infer
            .embed_text_batch(&[embed_txt.as_str()])
            .await
            .ok()
            .and_then(|mut v| v.pop());

        let uid = format!("ferro:{}", fi.id);
        let req = RememberRequest {
            kind,
            modality,
            origin: Origin::Consolidation,
            title: clean_title.clone(),
            content: clean_body,
            permanent,
            topic_path,
            project_uid: None,
            agent_id: fi.agent_id.clone(),
            branch: None,
            pinned,
            ephemeral,
            event_time: fi.event_time,
            expires_at: fi.expires_at,
            sensitivity: sens,
            file_anchors: vec![],
            region_override: None,
            metadata_json: Some(format!("{{\"ferro_id\":{}}}", fi.id)),
        };

        let (target, new_id, inserted, region) = store.upsert_imported_item(
            &uid,
            &req,
            fi.ts.unwrap_or(0),
            fi.last_accessed.or(fi.last_seen).unwrap_or(0),
            tier,
            decay,
            trust_score,
            quarantined,
            lesson_stage,
            vec_text.as_ref(),
            None,
        )?;

        id_map.insert(fi.id, (target, new_id));
        *report.by_region.entry(region.as_str().into()).or_default() += 1;

        if inserted {
            report.imported_items += 1;
            if opts.include_media {
                if let Some(ref fm) = fi.media {
                    if download_and_attach_media(store, infer, &base, target, new_id, fm)
                        .await
                        .unwrap_or(false)
                    {
                        report.media_downloaded += 1;
                    }
                }
            }
        } else {
            report.skipped_existing += 1;
        }
    }

    if !opts.dry_run {
        for ep in [
            format!("/v1/viewer/links?min_strength=0.15&limit=5000&include_private={priv_q}"),
            format!("/v1/viewer/edges?k=6&min_strength=0.60&include_private={priv_q}"),
        ] {
            if let Ok(bytes) = http_get_bytes(&base, &ep).await {
                if let Ok(resp) = serde_json::from_slice::<FerroLinksResp>(&bytes) {
                    for edge in resp.links.into_iter().chain(resp.edges.into_iter()) {
                        if let (Some(&(t_src, id_src)), Some(&(t_dst, id_dst))) =
                            (id_map.get(&edge.src), id_map.get(&edge.dst))
                        {
                            if t_src == t_dst && id_src != id_dst {
                                let rel = map_ferro_rel(edge.rel.as_deref());
                                if store
                                    .link_items(
                                        t_src,
                                        id_src,
                                        id_dst,
                                        rel,
                                        edge.strength.clamp(0.05, 1.0),
                                        if rel == EdgeRel::SimilarTo {
                                            "similarity"
                                        } else {
                                            "curated"
                                        },
                                    )
                                    .is_ok()
                                {
                                    report.links_imported += 1;
                                }
                            }
                        }
                    }
                }
            }
        }

        if opts.sync_settings {
            if let Ok(bytes) = http_get_bytes(&base, "/v1/settings").await {
                if let Ok(map) = serde_json::from_slice::<HashMap<String, Value>>(&bytes) {
                    if store.patch_settings(&map).is_ok() {
                        report.settings_synced = true;
                    }
                }
            }
        }
    }

    Ok(report)
}

async fn download_and_attach_media(
    store: &DualBrainStore,
    infer: &dyn InferenceProvider,
    base_url: &str,
    target: StoreTarget,
    item_id: i64,
    fm: &FerroMedia,
) -> Result<bool> {
    let media_path = fm
        .url
        .clone()
        .filter(|u| u.starts_with('/'))
        .unwrap_or_else(|| format!("/v1/viewer/media/{}", fm.id));

    let bytes = http_get_bytes(base_url, &media_path).await?;
    if bytes.is_empty() || bytes.len() > 25 * 1024 * 1024 {
        return Ok(false);
    }

    let kind = fm.kind.as_deref().unwrap_or("image");
    let mime = fm
        .mime
        .clone()
        .unwrap_or_else(|| "application/octet-stream".into());
    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "video/mp4" => "mp4",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        _ => "bin",
    };

    let base_dir = match target {
        StoreTarget::Permanent => store.permanent_dir.clone(),
        StoreTarget::Project => store
            .project_dir
            .clone()
            .unwrap_or_else(|| store.permanent_dir.clone()),
    };
    let assets_dir = base_dir.join("assets");
    let thumbs_dir = base_dir.join("thumbs");
    std::fs::create_dir_all(&assets_dir)?;
    std::fs::create_dir_all(&thumbs_dir)?;

    let out_file = assets_dir.join(format!("ferro_{}.{ext}", fm.id));
    std::fs::write(&out_file, &bytes)?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = hex::encode(hasher.finalize());

    let mut phash = None;
    let mut width = None;
    let mut height = None;
    let mut thumb_path = None;

    if kind == "image" && ext != "svg" {
        if let Ok(img) = image::load_from_memory(&bytes) {
            let (w, h) = img.dimensions();
            width = Some(w as i64);
            height = Some(h as i64);
            phash = Some(compute_dhash(&img));
            let tf = thumbs_dir.join(format!("ferro_{}.png", fm.id));
            img.resize(256, 256, FilterType::Triangle).save(&tf)?;
            thumb_path = Some(tf.display().to_string());

            let rgb = img.resize_exact(64, 64, FilterType::Nearest).to_rgb8();
            if let Ok(vv) = infer.embed_visual_image(rgb.as_raw(), 64, 64).await {
                let _ = store.upsert_visual_embedding(target, item_id, &vv);
            }
        }
    }

    store.register_media_asset(
        target,
        item_id,
        kind,
        &mime,
        &out_file.display().to_string(),
        &sha256,
        phash.as_deref(),
        width,
        height,
        None,
        thumb_path.as_deref(),
        None,
        None,
    )?;

    Ok(true)
}

fn extract_ferro_text(raw: &str, fallback_title: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback_title.to_string();
    }
    if trimmed.starts_with('{') {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
            let mut parts = Vec::new();
            if let Some(Value::String(s)) = map.get("summary") {
                parts.push(s.clone());
            }
            for (k, v) in map {
                if k == "summary" || k == "title" {
                    continue;
                }
                match v {
                    Value::String(s) if !s.is_empty() => parts.push(format!("{k}: {s}")),
                    Value::Array(arr) if !arr.is_empty() => {
                        parts.push(format!("{k}: {}", serde_json::Value::Array(arr)))
                    }
                    _ => {}
                }
            }
            if !parts.is_empty() {
                return parts.join("\n");
            }
        }
    }
    trimmed.to_string()
}

fn map_ferro_rel(rel: Option<&str>) -> EdgeRel {
    match rel.unwrap_or("") {
        "fixes" => EdgeRel::Fixes,
        "supports" => EdgeRel::Supports,
        "part_of" => EdgeRel::PartOf,
        "depicts" => EdgeRel::Depicts,
        "caused_by" => EdgeRel::CausedBy,
        "contradicts" => EdgeRel::Contradicts,
        "supersedes" => EdgeRel::Supersedes,
        "same_event" => EdgeRel::SameEvent,
        "similar_to" => EdgeRel::SimilarTo,
        "references_project" => EdgeRel::ReferencesProject,
        _ => EdgeRel::RelatesTo,
    }
}

/// Lightweight HTTP/1.1 GET client supporting Content-Length, chunked, and Connection: close.
async fn http_get_bytes(base_url: &str, path: &str) -> Result<Vec<u8>> {
    let stripped = base_url
        .trim()
        .strip_prefix("http://")
        .with_context(|| format!("Unsupported URL scheme (expected http://): {base_url}"))?;
    let (host_port, base_prefix) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], stripped[idx..].trim_end_matches('/')),
        None => (stripped, ""),
    };
    let full_path = format!("{base_prefix}{path}");
    let req_path = full_path.clone();

    let raw = tokio::time::timeout(Duration::from_secs(15), async move {
        let mut stream = TcpStream::connect(host_port)
            .await
            .with_context(|| format!("Failed to connect to Ferro API at {host_port}"))?;
        let req = format!(
            "GET {req_path} HTTP/1.1\r\nHost: {host_port}\r\nAccept: */*\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await?;
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await?;
        Ok::<Vec<u8>, anyhow::Error>(buf)
    })
    .await
    .context("Ferro HTTP request timed out")??;

    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .context("Malformed HTTP response from Ferro")?;
    let headers_str = String::from_utf8_lossy(&raw[..sep]);
    let status_line = headers_str.lines().next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status_code < 200 || status_code >= 300 {
        anyhow::bail!("GET {full_path} returned HTTP {status_code}");
    }

    let body = &raw[(sep + 4)..];
    let is_chunked = headers_str
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    if is_chunked {
        decode_chunked(body)
    } else {
        Ok(body.to_vec())
    }
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_str = std::str::from_utf8(&data[..pos])?
            .split(';')
            .next()
            .unwrap_or("0")
            .trim();
        let size = usize::from_str_radix(size_str, 16).unwrap_or(0);
        data = &data[(pos + 2)..];
        if size == 0 || data.len() < size {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = if data.len() >= size + 2 {
            &data[(size + 2)..]
        } else {
            &[]
        };
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;
    use axum::{Json, Router};
    use locira_infer_onnx::CpuInferenceProvider;
    use serde_json::json;

    #[tokio::test]
    async fn ferro_importer_imports_and_is_idempotent() {
        let app = Router::new()
            .route(
                "/v1/viewer/items",
                get(|| async {
                    Json(json!({
                        "total": 4,
                        "items": [
                            { "id": 101, "title": "SIM lesson: avoid blind edits", "text": "Always inspect backend keys first", "topic_path": "self-improvement/sim-lessons", "tier": "core", "pinned": 1, "ephemeral": 0, "ts": 1700000000, "sensitivity": "normal" },
                            { "id": 102, "title": "Release Comet", "text": "Upcoming milestone", "topic_path": "milestones", "tier": "active", "pinned": 0, "ephemeral": 1, "event_time": 1800000000, "sensitivity": "normal" },
                            { "id": 103, "title": "Stale scratch", "text": "Old failure log", "topic_path": "logs", "tier": "decaying", "decay": 0.90, "pinned": 0, "ephemeral": 0, "sensitivity": "normal" },
                            { "id": 104, "title": "[secret]", "text": null, "sensitivity": "secret" }
                        ]
                    }))
                }),
            )
            .route(
                "/v1/viewer/links",
                get(|| async {
                    Json(json!({ "links": [ { "src": 101, "dst": 102, "strength": 0.85, "rel": "supports" } ] }))
                }),
            )
            .route(
                "/v1/viewer/edges",
                get(|| async { Json(json!({ "edges": [] })) }),
            )
            .route(
                "/v1/settings",
                get(|| async { Json(json!({ "media.near_dup": 0.91 })) }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let base = std::env::temp_dir().join(format!("locira_ferro_test_{}", uuid::Uuid::now_v7()));
        let home = base.join("home");
        let store = DualBrainStore::open(&home, None).unwrap();
        let infer = CpuInferenceProvider::new(&home);

        let opts = FerroImportOptions {
            url: format!("http://{addr}"),
            permanent: true,
            auto_split: false,
            include_private: false,
            include_media: false,
            sync_settings: true,
            limit: 500,
            dry_run: false,
        };

        // 1st run imports 3 items + 1 secret skipped + 1 link + settings
        let rep1 = import_from_ferro(&store, &infer, &opts).await.unwrap();
        assert_eq!(rep1.fetched_items, 4);
        assert_eq!(rep1.imported_items, 3);
        assert_eq!(rep1.skipped_secrets, 1);
        assert_eq!(rep1.links_imported, 1);
        assert!(rep1.settings_synced);
        assert_eq!(rep1.by_region.get("basal_ganglia").copied(), Some(1));
        assert_eq!(rep1.by_region.get("pfc").copied(), Some(1));
        assert_eq!(rep1.by_region.get("amygdala").copied(), Some(1));

        // 2nd run is 100% idempotent
        let rep2 = import_from_ferro(&store, &infer, &opts).await.unwrap();
        assert_eq!(rep2.imported_items, 0);
        assert_eq!(rep2.skipped_existing, 3);

        let _ = std::fs::remove_dir_all(&base);
    }
}
