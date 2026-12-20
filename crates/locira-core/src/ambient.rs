use crate::attention::parse_due_date;
use crate::scrubber::scrub_secrets;
use crate::types::AmbientExtraction;
use chrono::Utc;
use std::path::{Path, PathBuf};

/// Discover readable local agent transcript files under `home_dir` for enabled agents,
/// honoring `exclude_paths`. Never traverses `.locira` or hidden secret folders.
pub fn discover_transcript_files(
    home_dir: &Path,
    sources: &[String],
    exclude_paths: &[String],
) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let enabled: std::collections::HashSet<String> =
        sources.iter().map(|s| s.trim().to_ascii_lowercase()).collect();

    let mut candidates: Vec<(&str, PathBuf, &[&str])> = vec![
        ("claude-code", home_dir.join(".claude/projects"), &["jsonl"]),
        ("codex", home_dir.join(".codex/sessions"), &["jsonl"]),
        ("gemini-cli", home_dir.join(".gemini/tmp"), &["json"]),
        ("opencode", home_dir.join(".local/share/opencode"), &["json", "jsonl"]),
        ("hermes", home_dir.join(".hermes/sessions"), &["jsonl", "json"]),
        ("pi", home_dir.join(".pi"), &["jsonl", "json"]),
        ("antigravity", home_dir.join(".gemini/antigravity/brain"), &["jsonl", "json"]),
        ("openclaw", home_dir.join(".openclaw"), &["jsonl", "json"]),
    ];

    if let Ok(entries) = std::fs::read_dir(home_dir.join(".hermes/profiles")) {
        for ent in entries.flatten() {
            let p = ent.path().join("sessions");
            if p.is_dir() {
                candidates.push(("hermes", p, &["jsonl", "json"]));
            }
        }
    }

    for (agent, root, exts) in candidates {
        if !enabled.is_empty() && !enabled.contains(agent) {
            continue;
        }
        if !root.exists() {
            continue;
        }
        collect_matching_files(&root, agent, exts, exclude_paths, &mut found, 0);
    }
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found
}

fn collect_matching_files(
    dir: &Path,
    agent: &str,
    exts: &[&str],
    exclude_paths: &[String],
    out: &mut Vec<(String, PathBuf)>,
    depth: usize,
) {
    if depth > 6 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let path_str = path.to_string_lossy();
        if exclude_paths.iter().any(|pat| {
            let needle = pat.trim_matches('*').trim_matches('/');
            !needle.is_empty() && path_str.contains(needle)
        }) {
            continue;
        }
        if path.is_dir() {
            collect_matching_files(&path, agent, exts, exclude_paths, out, depth + 1);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if exts.iter().any(|wanted| wanted.eq_ignore_ascii_case(ext)) {
                out.push((agent.to_string(), path));
            }
        }
    }
}

/// Extract text lines from JSONL / JSON transcript chunks (or plain text), immediately
/// scrubbing secrets BEFORE heuristic salience filtering. Raw transcripts are never stored.
pub fn extract_ambient_signals(
    agent: &str,
    raw_chunk: &str,
    min_salience: f64,
) -> Vec<AmbientExtraction> {
    let now_ts = Utc::now().timestamp();
    let mut text_blocks: Vec<String> = Vec::new();

    for line in raw_chunk.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('{') {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                for key in ["content", "text", "message", "summary", "prompt"] {
                    if let Some(s) = val.get(key).and_then(|v| v.as_str()) {
                        text_blocks.push(s.to_string());
                    }
                }
                if let Some(arr) = val
                    .get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(|c| c.as_array())
                {
                    for part in arr {
                        if let Some(s) = part.get("text").and_then(|v| v.as_str()) {
                            text_blocks.push(s.to_string());
                        }
                    }
                }
                continue;
            }
        }
        text_blocks.push(trimmed.to_string());
    }

    let mut extractions = Vec::new();
    let mut seen_titles = std::collections::HashSet::new();

    for raw in text_blocks {
        // Stage 1: Secret Scrubber BEFORE anything leaves memory or hits storage
        let scrubbed = scrub_secrets(&raw);
        for sent in scrubbed.lines() {
            let s = sent.trim();
            if s.len() < 14 || s.len() > 380 {
                continue;
            }
            let low = s.to_ascii_lowercase();
            if low.contains("[locira ")
                || low.contains("locira_home")
                || low.contains("brain.db")
                || low.contains("hermes-gateway")
                || low.contains("probe: target")
                || low.contains("research objective:")
            {
                continue;
            }
            let mut salience: f64 = 0.25;
            let mut is_lesson = false;
            let mut is_poke = false;
            let mut kind = "episode";

            if low.contains("always ")
                || low.contains("never ")
                || low.contains("don't ")
                || low.contains("do not ")
                || low.contains("must use ")
            {
                salience += 0.45;
                is_lesson = true;
                kind = "lesson";
            }
            if low.contains("decided to ")
                || low.contains("we switched to ")
                || low.contains("switch to ")
                || low.contains("architecture:")
                || low.contains("rule:")
            {
                salience += 0.40;
                kind = "decision";
            }
            let due_at = parse_due_date(s, now_ts);
            if due_at.is_some()
                || low.contains("remind me")
                || low.contains("deadline")
                || low.contains("todo:")
            {
                salience += 0.40;
                is_poke = true;
                if kind == "episode" {
                    kind = "comet";
                }
            }

            if salience < min_salience {
                continue;
            }
            let title: String = s.chars().take(72).collect();
            if !seen_titles.insert(title.to_ascii_lowercase()) {
                continue;
            }

            let trigger_pattern = if is_lesson {
                let kw = title
                    .split_whitespace()
                    .take(6)
                    .collect::<Vec<_>>()
                    .join(" ");
                (!kw.is_empty()).then_some(kw)
            } else {
                None
            };

            extractions.push(AmbientExtraction {
                agent: agent.to_string(),
                kind: kind.to_string(),
                title,
                content: s.to_string(),
                salience: salience.min(1.0),
                trigger_pattern,
                procedure_text: if is_lesson {
                    Some(s.to_string())
                } else {
                    None
                },
                due_at,
                is_poke,
                is_lesson,
            });
        }
    }

    extractions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_secrets_and_extracts_lessons_and_deadlines() {
        let sample = r#"
{"role":"user","content":"Always run cargo test --workspace before committing API token sk-1234567890abcdefghij1234567890."}
{"role":"user","content":"Remind me tomorrow to rotate the staging webhook key."}
"#;
        let out = extract_ambient_signals("claude-code", sample, 0.55);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|e| !e.content.contains("sk-1234567890")));
        assert!(out.iter().any(|e| e.is_lesson && e.content.contains("cargo test")));
        assert!(out.iter().any(|e| e.is_poke && e.due_at.is_some()));
    }
}
