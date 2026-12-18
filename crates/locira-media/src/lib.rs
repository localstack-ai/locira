use anyhow::{Context, Result};
use chrono::Utc;
use image::imageops::FilterType;
use image::GenericImageView;
use locira_core::scrubber::scrub_secrets;
use locira_core::traits::InferenceProvider;
use locira_core::types::{EdgeRel, ItemKind, Modality, Origin, RememberRequest, Sensitivity, StoreTarget};
use locira_store_sqlite::DualBrainStore;
use sha2::{Digest, Sha256};
use std::io::{BufReader, Read};
use std::path::Path;

fn file_sha256_streaming(path: &Path) -> Result<(String, u64)> {
    let f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let mut reader = BufReader::with_capacity(65_536, f);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok((hex::encode(hasher.finalize()), size))
}

#[derive(Debug, Clone)]
pub struct IngestReport {
    pub item_id: i64,
    pub uid: String,
    pub kind: ItemKind,
    pub modality: Modality,
    pub brain_region: String,
    pub thumb_path: Option<String>,
    pub phash: Option<String>,
    pub chunks_created: usize,
}

/// Two-phase non-blocking local media & document ingestion.
pub async fn ingest_file(
    store: &DualBrainStore,
    infer: &dyn InferenceProvider,
    path: &Path,
    permanent: bool,
    topic_path: Option<&str>,
) -> Result<IngestReport> {
    let abs = path
        .canonicalize()
        .with_context(|| format!("File not found: {}", path.display()))?;
    let ext = abs
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = mime_guess::from_path(&abs)
        .first_or_octet_stream()
        .essence_str()
        .to_string();

    let (sha256, file_size) = file_sha256_streaming(&abs)?;
    let max_bytes = store.config.read().media.max_file_mb.saturating_mul(1024 * 1024);

    let title = abs
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("media")
        .to_string();

    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        anyhow::ensure!(
            file_size <= max_bytes,
            "Image {} ({} bytes) exceeds media.max_file_mb ({})",
            abs.display(),
            file_size,
            max_bytes
        );
        let file_bytes = std::fs::read(&abs)?;
        let img = image::load_from_memory(&file_bytes)
            .with_context(|| format!("Failed to decode image {}", abs.display()))?;
        let (w, h) = img.dimensions();
        let phash = compute_dhash(&img);

        let thumbs_dir = if permanent || store.project_dir.is_none() {
            store.permanent_dir.join("thumbs")
        } else {
            store.project_dir.as_ref().unwrap().join("thumbs")
        };
        std::fs::create_dir_all(&thumbs_dir)?;
        let thumb_file = thumbs_dir.join(format!("{}.png", &sha256[..16]));
        let thumb_img = img.resize(256, 256, FilterType::Triangle);
        thumb_img.save(&thumb_file)?;

        let rgb = img.resize_exact(64, 64, FilterType::Nearest).to_rgb8();
        let vec_vis = infer
            .embed_visual_image(rgb.as_raw(), 64, 64)
            .await
            .ok();
        let desc = format!("Image {title} ({w}x{h}, mime={mime})");
        let vec_txt = infer.embed_text_batch(&[desc.as_str()]).await.ok().and_then(|mut v| v.pop());

        let (target, item_id, uid, region) = store.remember(
            &RememberRequest {
                kind: ItemKind::Image,
                modality: Modality::Image,
                origin: Origin::MediaIngest,
                title,
                content: desc,
                permanent,
                topic_path: topic_path.map(|s| s.to_string()),
                project_uid: None,
                agent_id: None,
                branch: None,
                pinned: false,
                ephemeral: false,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![abs.display().to_string()],
                region_override: None,
                metadata_json: None,
            },
            vec_txt.as_ref(),
            vec_vis.as_ref(),
        )?;

        store.register_media_asset(
            target,
            item_id,
            "image",
            &mime,
            &abs.display().to_string(),
            &sha256,
            Some(&phash),
            Some(w as i64),
            Some(h as i64),
            None,
            Some(&thumb_file.display().to_string()),
            None,
            None,
        )?;

        return Ok(IngestReport {
            item_id,
            uid,
            kind: ItemKind::Image,
            modality: Modality::Image,
            brain_region: region.as_str().into(),
            thumb_path: Some(thumb_file.display().to_string()),
            phash: Some(phash),
            chunks_created: 1,
        });
    }

    if matches!(ext.as_str(), "wav" | "mp3" | "m4a" | "ogg" | "flac") {
        let desc = format!("Audio recording {title} ({file_size} bytes, mime={mime})");
        let vec_txt = infer.embed_text_batch(&[desc.as_str()]).await.ok().and_then(|mut v| v.pop());
        let (target, item_id, uid, region) = store.remember(
            &RememberRequest {
                kind: ItemKind::Audio,
                modality: Modality::Audio,
                origin: Origin::MediaIngest,
                title,
                content: desc,
                permanent,
                topic_path: topic_path.map(|s| s.to_string()),
                project_uid: None,
                agent_id: None,
                branch: None,
                pinned: false,
                ephemeral: false,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![abs.display().to_string()],
                region_override: None,
                metadata_json: None,
            },
            vec_txt.as_ref(),
            None,
        )?;
        store.register_media_asset(
            target,
            item_id,
            "audio",
            &mime,
            &abs.display().to_string(),
            &sha256,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )?;
        return Ok(IngestReport {
            item_id,
            uid,
            kind: ItemKind::Audio,
            modality: Modality::Audio,
            brain_region: region.as_str().into(),
            thumb_path: None,
            phash: None,
            chunks_created: 1,
        });
    }

    if matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv") {
        let desc = format!("Video recording {title} ({file_size} bytes, mime={mime})");
        let vec_txt = infer.embed_text_batch(&[desc.as_str()]).await.ok().and_then(|mut v| v.pop());
        let (target, item_id, uid, region) = store.remember(
            &RememberRequest {
                kind: ItemKind::Video,
                modality: Modality::Video,
                origin: Origin::MediaIngest,
                title,
                content: desc,
                permanent,
                topic_path: topic_path.map(|s| s.to_string()),
                project_uid: None,
                agent_id: None,
                branch: None,
                pinned: false,
                ephemeral: false,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![abs.display().to_string()],
                region_override: None,
                metadata_json: None,
            },
            vec_txt.as_ref(),
            None,
        )?;
        store.register_media_asset(
            target,
            item_id,
            "video",
            &mime,
            &abs.display().to_string(),
            &sha256,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )?;
        return Ok(IngestReport {
            item_id,
            uid,
            kind: ItemKind::Video,
            modality: Modality::Video,
            brain_region: region.as_str().into(),
            thumb_path: None,
            phash: None,
            chunks_created: 1,
        });
    }

    // Document ingestion (Markdown / Text / HTML / JSON / TOML) with heading-aware chunking
    anyhow::ensure!(
        file_size <= max_bytes,
        "Document {} ({} bytes) exceeds media.max_file_mb ({})",
        abs.display(),
        file_size,
        max_bytes
    );
    let file_bytes = std::fs::read(&abs)?;
    let raw_text = String::from_utf8_lossy(&file_bytes);
    let clean = scrub_secrets(&raw_text);
    let chunks = chunk_document(&clean, 1800, 200);
    let total_chunks = chunks.len().max(1);
    let mut first_id = 0_i64;
    let mut first_uid = String::new();
    let mut first_region = "temporal".to_string();

    // Batch-embed all document chunks (up to 64 per call) instead of 1-by-1
    let mut chunk_vecs: Vec<Option<locira_core::types::QuantizedVec384>> = vec![None; chunks.len()];
    for (batch_idx, batch) in chunks.chunks(64).enumerate() {
        let refs: Vec<&str> = batch.iter().map(|s| s.as_str()).collect();
        if let Ok(vecs) = infer.embed_text_batch(&refs).await {
            if vecs.len() == batch.len() {
                for (off, v) in vecs.into_iter().enumerate() {
                    chunk_vecs[batch_idx * 64 + off] = Some(v);
                }
            }
        }
    }

    for (idx, chunk) in chunks.into_iter().enumerate() {
        let chunk_title = if total_chunks == 1 {
            title.clone()
        } else {
            format!("{title} [{}/{}]", idx + 1, total_chunks)
        };
        let vec_txt = chunk_vecs[idx].take();
        let (target, item_id, uid, region) = store.remember(
            &RememberRequest {
                kind: ItemKind::Document,
                modality: Modality::Document,
                origin: Origin::MediaIngest,
                title: chunk_title,
                content: chunk,
                permanent,
                topic_path: topic_path.map(|s| s.to_string()),
                project_uid: None,
                agent_id: None,
                branch: None,
                pinned: false,
                ephemeral: false,
                event_time: None,
                expires_at: None,
                sensitivity: Sensitivity::Normal,
                file_anchors: vec![abs.display().to_string()],
                region_override: None,
                metadata_json: Some(format!("{{\"ingested_at\":{}}}", Utc::now().timestamp())),
            },
            vec_txt.as_ref(),
            None,
        )?;
        if idx == 0 {
            first_id = item_id;
            first_uid = uid;
            first_region = region.as_str().into();
            let _ = store.register_media_asset(
                target,
                item_id,
                "document",
                &mime,
                &abs.display().to_string(),
                &sha256,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            );
        } else if first_id > 0 {
            let _ = store.link_items(target, item_id, first_id, EdgeRel::PartOf, 1.0, "media_ingest");
        }
        let _ = StoreTarget::Project;
    }

    Ok(IngestReport {
        item_id: first_id,
        uid: first_uid,
        kind: ItemKind::Document,
        modality: Modality::Document,
        brain_region: first_region,
        thumb_path: None,
        phash: None,
        chunks_created: total_chunks,
    })
}

/// 64-bit perceptual difference hash (dHash) over 9x8 grayscale thumbnail.
pub fn compute_dhash(img: &image::DynamicImage) -> String {
    let gray = img.resize_exact(9, 8, FilterType::Triangle).to_luma8();
    let mut hash: u64 = 0;
    for y in 0..8 {
        for x in 0..8 {
            let left = gray.get_pixel(x, y)[0];
            let right = gray.get_pixel(x + 1, y)[0];
            if left > right {
                hash |= 1 << (y * 8 + x);
            }
        }
    }
    format!("{hash:016x}")
}

pub fn chunk_document(text: &str, max_chars: usize, overlap: usize) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return vec!["(empty document)".into()];
    }
    if trimmed.len() <= max_chars {
        return vec![trimmed.to_string()];
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    let bytes = trimmed.as_bytes();
    while start < bytes.len() {
        let mut end = (start + max_chars).min(bytes.len());
        while end < bytes.len() && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        if end < bytes.len() {
            if let Some(nl) = trimmed[start..end].rfind('\n') {
                if nl > max_chars / 2 {
                    end = start + nl + 1;
                }
            }
        }
        out.push(trimmed[start..end].trim().to_string());
        if end >= bytes.len() {
            break;
        }
        let mut next = end.saturating_sub(overlap);
        while next > 0 && !trimmed.is_char_boundary(next) {
            next -= 1;
        }
        if next <= start {
            next = end;
        }
        start = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use locira_infer_onnx::CpuInferenceProvider;

    #[tokio::test]
    async fn ingests_image_generates_thumb_phash_and_occipital_region() {
        let base = std::env::temp_dir().join(format!("locira_media_{}", Utc::now().timestamp_nanos_opt().unwrap_or(1)));
        let home = base.join("home");
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let img_path = proj.join("sample.png");
        let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(32, 32, |x, y| {
            Rgb([(x * 8) as u8, (y * 8) as u8, 128])
        });
        buf.save(&img_path).unwrap();

        let store = DualBrainStore::init_project(&home, &proj, "media-proj", None).unwrap();
        let infer = CpuInferenceProvider::new(&home);
        let rep = ingest_file(&store, &infer, &img_path, false, Some("media/screenshots"))
            .await
            .unwrap();

        assert_eq!(rep.brain_region, "occipital");
        assert!(rep.phash.is_some());
        assert!(Path::new(rep.thumb_path.as_ref().unwrap()).exists());

        // Batched document ingest across multiple chunks without per-write JSONL rewrites
        let doc_path = proj.join("multi_chunk.md");
        let long_doc = "# Architecture\n\n".to_string() + &"Locira stores memories in SQLite WAL with VectorSlab indexing. ".repeat(120);
        std::fs::write(&doc_path, &long_doc).unwrap();
        let doc_rep = ingest_file(&store, &infer, &doc_path, false, Some("docs/arch"))
            .await
            .unwrap();
        assert!(doc_rep.chunks_created >= 3);
        let mem_jsonl = proj.join(".locira/memories.jsonl");
        assert_eq!(std::fs::read_to_string(&mem_jsonl).unwrap(), "");
        let exported = store.export_items_jsonl(None, false).unwrap();
        assert!(exported.contains("multi_chunk.md [1/"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
