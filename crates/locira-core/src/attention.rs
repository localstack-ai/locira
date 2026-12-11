use crate::config::AttentionSection;
use crate::types::{AttentionDispatchResult, AttentionItem, AttentionKind, AutonomyLevel};
use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate, TimeZone, Timelike};
use regex::Regex;
use serde_json::json;
use std::sync::OnceLock;
use std::time::Duration;

fn birthday_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\b(birthday|b-?day|turns?\s+\d+)\b").unwrap())
}

fn reminder_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(remind|reminder|remember to|don'?t forget|don'?t miss|follow up|todo)\b")
            .unwrap()
    })
}

fn deadline_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(deadline|due|due by|due date|appointment|tomorrow|today|tonight|next week|next month|monday|tuesday|wednesday|thursday|friday|saturday|sunday|\d{4}-\d{2}-\d{2})\b",
        )
        .unwrap()
    })
}

fn iso_date_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(\d{4}-\d{2}-\d{2})\b").unwrap())
}

fn relative_in_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bin\s+(\d+)\s+(day|days|week|weeks)\b").unwrap())
}

pub fn is_birthday(text: &str) -> bool {
    birthday_re().is_match(text)
}

pub fn is_explicit_reminder(text: &str) -> bool {
    reminder_re().is_match(text)
}

pub fn is_time_bound(text: &str) -> bool {
    deadline_re().is_match(text) || is_birthday(text)
}

/// Deterministic CPU extraction of a local unix timestamp from unambiguous date phrases.
pub fn parse_due_date(text: &str, now_ts: i64) -> Option<i64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    let now_local: DateTime<Local> = Local
        .timestamp_opt(now_ts, 0)
        .single()
        .unwrap_or_else(Local::now);
    let today = now_local.date_naive();

    if let Some(cap) = iso_date_re().captures(trimmed) {
        if let Ok(nd) = NaiveDate::parse_from_str(&cap[1], "%Y-%m-%d") {
            let naive_dt = nd.and_hms_opt(12, 0, 0)?;
            return Local
                .from_local_datetime(&naive_dt)
                .earliest()
                .map(|dt| dt.timestamp());
        }
    }

    let low = trimmed.to_ascii_lowercase();
    if low.contains("today") || low.contains("tonight") {
        let naive_dt = today.and_hms_opt(18, 0, 0)?;
        return Local
            .from_local_datetime(&naive_dt)
            .earliest()
            .map(|dt| dt.timestamp());
    }
    if low.contains("tomorrow") {
        let d = today + ChronoDuration::days(1);
        let naive_dt = d.and_hms_opt(18, 0, 0)?;
        return Local
            .from_local_datetime(&naive_dt)
            .earliest()
            .map(|dt| dt.timestamp());
    }
    if low.contains("next week") {
        let d = today + ChronoDuration::days(7);
        let naive_dt = d.and_hms_opt(12, 0, 0)?;
        return Local
            .from_local_datetime(&naive_dt)
            .earliest()
            .map(|dt| dt.timestamp());
    }
    if low.contains("next month") {
        let d = today + ChronoDuration::days(30);
        let naive_dt = d.and_hms_opt(12, 0, 0)?;
        return Local
            .from_local_datetime(&naive_dt)
            .earliest()
            .map(|dt| dt.timestamp());
    }
    if let Some(cap) = relative_in_re().captures(&low) {
        let count: i64 = cap[1].parse().ok()?;
        let unit = &cap[2];
        let days = if unit.starts_with("week") {
            count.saturating_mul(7)
        } else {
            count
        };
        let d = today + ChronoDuration::days(days.clamp(0, 3650));
        let naive_dt = d.and_hms_opt(12, 0, 0)?;
        return Local
            .from_local_datetime(&naive_dt)
            .earliest()
            .map(|dt| dt.timestamp());
    }

    let weekdays = [
        ("monday", 0i64),
        ("tuesday", 1),
        ("wednesday", 2),
        ("thursday", 3),
        ("friday", 4),
        ("saturday", 5),
        ("sunday", 6),
    ];
    for (name, target_idx) in weekdays {
        if regex_word_match(&low, name) {
            let cur_idx = today.weekday().num_days_from_monday() as i64;
            let delta = (target_idx - cur_idx).rem_euclid(7);
            let d = today + ChronoDuration::days(delta);
            let naive_dt = d.and_hms_opt(18, 0, 0)?;
            return Local
                .from_local_datetime(&naive_dt)
                .earliest()
                .map(|dt| dt.timestamp());
        }
    }

    None
}

fn regex_word_match(haystack_low: &str, word: &str) -> bool {
    haystack_low
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == word)
}

pub fn urgency(due_at: Option<i64>, now_ts: i64, is_birthday_item: bool) -> f64 {
    let Some(due) = due_at else {
        return 0.0;
    };
    let days_until = (due - now_ts) as f64 / 86400.0;
    if days_until <= 0.0 {
        return 1.0;
    }
    if is_birthday_item {
        if days_until <= 3.0 {
            return (1.0 - days_until * 0.15).max(0.5);
        }
        if days_until <= 14.0 {
            return 0.6;
        }
        return 0.2;
    }
    if days_until <= 1.0 {
        1.0
    } else if days_until <= 7.0 {
        0.7
    } else if days_until <= 30.0 {
        0.4
    } else {
        0.1
    }
}

pub fn importance(pinned: bool, explicit_reminder: bool, source_salience: f64) -> f64 {
    let mut score = 0.3;
    if pinned {
        score += 0.3;
    }
    if explicit_reminder {
        score += 0.2;
    }
    if source_salience > 0.0 {
        score += (source_salience * 0.3).clamp(0.0, 0.3);
    }
    score.clamp(0.0, 1.0)
}

pub fn recency(last_accessed: i64, created_at: i64, now_ts: i64) -> f64 {
    let ts = last_accessed.max(created_at);
    let age_days = ((now_ts - ts).max(0) as f64) / 86400.0;
    (1.0 / (1.0 + age_days * 0.08)).clamp(0.05, 1.0)
}

pub fn score_poke(u: f64, imp: f64, rec: f64) -> f64 {
    (0.55 * u + 0.28 * imp + 0.17 * rec).clamp(0.0, 1.0)
}

pub fn score_curiosity_gap(
    salience: f64,
    edge_count: usize,
    recency: f64,
    is_seed: bool,
    score_cap: f64,
) -> f64 {
    let thinness = 1.0 / (1.0 + edge_count as f64);
    let seed_bonus = if is_seed { 0.15 } else { 0.0 };
    let raw = 0.40 * salience.clamp(0.0, 1.0)
        + 0.30 * thinness
        + 0.20 * recency.clamp(0.0, 1.0)
        + seed_bonus;
    raw.min(score_cap.clamp(0.05, 1.0)).clamp(0.0, 1.0)
}

pub fn score_discovery(novelty: f64, relevance: f64, cross_topic_bridge: bool) -> f64 {
    let bridge_bonus = if cross_topic_bridge { 0.15 } else { 0.0 };
    (0.45 * novelty.clamp(0.0, 1.0) + 0.45 * relevance.clamp(0.0, 1.0) + bridge_bonus)
        .clamp(0.0, 1.0)
}

pub fn in_quiet_hours(hour: u8, start_hour: u8, end_hour: u8) -> bool {
    if start_hour == end_hour {
        return false;
    }
    if start_hour > end_hour {
        hour >= start_hour || hour < end_hour
    } else {
        hour >= start_hour && hour < end_hour
    }
}

pub fn local_hour(now_ts: i64) -> u8 {
    Local
        .timestamp_opt(now_ts, 0)
        .single()
        .unwrap_or_else(Local::now)
        .hour() as u8
}

pub fn build_poke_prompt(item: &AttentionItem, autonomy: AutonomyLevel) -> String {
    if item.kind == AttentionKind::CuriosityGap {
        return format!(
            "[LOCIRA CURIOSITY RESEARCH POKE #{id} (curiosity_gap, score={score:.2})]\n\
Topic: {title}\n\
Gap Details: {body}\n\
Constraint: STRICTLY READ-ONLY ON WORKSPACE SOURCE FILES (do NOT edit, create, or delete code/files in any repository). Only write distilled knowledge back to Locira memory.\n\
Study Playbook:\n\
1. Call `locira_recall` on this topic to check existing memories, Amygdala warnings, and Locira's `self_context` taste.\n\
2. Research 2+ diverse sources focusing on underlying mechanisms (WHY it works), functional roles/pairings/contrasts, substitutions, and common failure modes.\n\
3. Save concise mechanistic principles (not raw copied articles) via `locira_remember(kind=\"fact\", origin=\"self_researched\", sources=[...], novelty_score=..., relevance_score=...)` and wire graph edges via `locira_link` (`caused_by`, `supports`, `relates_to`, `contradicts`). Record a provisional rule via `locira_record_lesson` if a clear repeatable procedure emerges.\n\
4. Optionally queue at most 1-2 crisp follow-up questions with `locira_curiosity_seed` if further depth is warranted.\n\
5. Resolve this poke when finished: `locira_poke_resolve(id={id}, status=\"done\", note=\"<concise summary>\")`.",
            id = item.id,
            score = item.score,
            title = item.title,
            body = item.body,
        );
    }

    if item.kind == AttentionKind::DiscoveryShare {
        return format!(
            "[LOCIRA DISCOVERY SHARE #{id} (discovery_share, score={score:.2})]\n\
Discovery: {title}\n\
Details: {body}\n\
Instruction: Share this newly researched insight concisely with the user in 2-3 collaborative sentences, framing it as an experimental idea/hypothesis tied to their interests rather than an absolute rule. When surfaced, resolve with `locira_poke_resolve(id={id}, status=\"done\")`.",
            id = item.id,
            score = item.score,
            title = item.title,
            body = item.body,
        );
    }

    let mode_line = match autonomy {
        AutonomyLevel::Notify => {
            "Surface this alert concisely to the user and do not modify files automatically."
        }
        AutonomyLevel::Propose => {
            "READ-ONLY INVESTIGATION MODE: inspect relevant context/files, draft an actionable recommendation or plan, save notes via Locira if useful, and do NOT modify code or run destructive commands."
        }
        AutonomyLevel::AutoAct => {
            "AUTONOMOUS ACTION MODE: resolve this item cleanly inside the target project using Locira memory/SIM, verify your work, and call locira_poke_resolve when finished."
        }
    };
    let proj_line = item
        .project_root
        .as_deref()
        .map(|p| format!("\nProject Directory: {p}"))
        .unwrap_or_default();
    format!(
        "[LOCIRA ATTENTION POKE #{id} ({kind}, score={score:.2})]\nTitle: {title}\nDetails: {body}{proj}\nInstruction: {mode}\nWhen done or deferred, resolve this poke with `locira_poke_resolve(id={id}, status=\"done\" | \"snoozed\")` (or `locira poke resolve {id} --done`).",
        id = item.id,
        kind = item.kind.as_str(),
        score = item.score,
        title = item.title,
        body = item.body,
        proj = proj_line,
        mode = mode_line
    )
}

pub fn executor_command_preview(
    executor: &str,
    executor_cmd: &str,
    webhook_url: &str,
    prompt: &str,
    project_root: Option<&str>,
) -> Option<(String, Vec<String>)> {
    let norm = executor.trim().to_ascii_lowercase();
    match norm.as_str() {
        "none" | "" => None,
        "claude-code" => Some(("claude".into(), vec!["-p".into(), prompt.to_string()])),
        "codex" => {
            let mut args = vec!["exec".to_string()];
            if let Some(root) = project_root.filter(|r| !r.trim().is_empty()) {
                args.push("-C".into());
                args.push(root.to_string());
            }
            args.push(prompt.to_string());
            Some(("codex".into(), args))
        }
        "gemini-cli" => Some(("gemini".into(), vec!["-p".into(), prompt.to_string()])),
        "opencode" => Some(("opencode".into(), vec!["run".into(), prompt.to_string()])),
        "pi" => Some(("pi".into(), vec!["-p".into(), prompt.to_string()])),
        "hermes" => Some((
            "hermes".into(),
            vec![
                "chat".into(),
                "-Q".into(),
                "--oneshot".into(),
                "-q".into(),
                prompt.to_string(),
            ],
        )),
        "antigravity" => {
            let url = webhook_url.trim();
            if !url.is_empty() {
                Some(("POST".into(), vec![url.to_string()]))
            } else {
                Some(("agy".into(), vec!["chat".into(), prompt.to_string()]))
            }
        }
        "webhook" => {
            let url = webhook_url.trim();
            if url.is_empty() {
                None
            } else {
                Some(("POST".into(), vec![url.to_string()]))
            }
        }
        "custom" => {
            let cmd = executor_cmd.trim();
            if cmd.is_empty() {
                None
            } else {
                Some(("sh".into(), vec!["-lc".into(), cmd.to_string()]))
            }
        }
        _ => None,
    }
}

fn format_preview(program: &str, args: &[String]) -> String {
    let mut parts = vec![program.to_string()];
    for a in args {
        if a.len() > 80 {
            parts.push(format!("\"{}…\"", &a[..78]));
        } else if a.contains(' ') {
            parts.push(format!("\"{a}\""));
        } else {
            parts.push(a.clone());
        }
    }
    parts.join(" ")
}

/// Dispatch an attention poke through the configured autonomous channel (or return dry-run preview).
pub async fn dispatch_poke(
    item: &AttentionItem,
    cfg: &AttentionSection,
    dry_run: bool,
) -> AttentionDispatchResult {
    let autonomy = item
        .autonomy
        .unwrap_or_else(|| AutonomyLevel::from_str(&cfg.default_autonomy));
    let executor = cfg.executor.trim().to_ascii_lowercase();
    let prompt = build_poke_prompt(item, autonomy);

    if !dry_run && cfg.desktop_notify {
        let title = format!("Locira Alert ({})", item.kind.as_str());
        let body = item.title.clone();
        tokio::task::spawn_blocking(move || {
            let _ = std::process::Command::new("notify-send")
                .args([&title, &body])
                .output();
        });
    }

    if autonomy == AutonomyLevel::Notify || executor == "none" || executor.is_empty() {
        return AttentionDispatchResult {
            poke_id: item.id,
            executor: if executor.is_empty() {
                "none".into()
            } else {
                executor
            },
            autonomy,
            dry_run,
            launched: false,
            command_preview: "Notification only (MCP piggyback / 3D PFC pulse / desktop alert)"
                .into(),
            output_excerpt: Some("No external agent spawned in notify-only mode.".into()),
            error: None,
        };
    }

    let Some((prog, args)) = executor_command_preview(
        &executor,
        &cfg.executor_cmd,
        &cfg.webhook_url,
        &prompt,
        item.project_root.as_deref(),
    ) else {
        return AttentionDispatchResult {
            poke_id: item.id,
            executor,
            autonomy,
            dry_run,
            launched: false,
            command_preview: "(incomplete executor configuration)".into(),
            output_excerpt: None,
            error: Some("Missing webhook_url or executor_cmd for selected executor.".into()),
        };
    };

    let preview = format_preview(&prog, &args);
    if dry_run {
        return AttentionDispatchResult {
            poke_id: item.id,
            executor,
            autonomy,
            dry_run: true,
            launched: false,
            command_preview: preview,
            output_excerpt: Some(prompt),
            error: None,
        };
    }

    if prog == "POST" {
        let url = args[0].clone();
        let payload = json!({
            "poke_id": item.id,
            "kind": item.kind.as_str(),
            "title": item.title,
            "body": item.body,
            "score": item.score,
            "autonomy": autonomy.as_str(),
            "project_uid": item.project_uid,
            "project_root": item.project_root,
            "prompt": prompt,
        });
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build();
        return match client {
            Ok(c) => match c.post(&url).json(&payload).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    let excerpt = text.chars().take(240).collect::<String>();
                    if status.is_success() {
                        AttentionDispatchResult {
                            poke_id: item.id,
                            executor,
                            autonomy,
                            dry_run: false,
                            launched: true,
                            command_preview: preview,
                            output_excerpt: Some(format!("HTTP {}: {excerpt}", status.as_u16())),
                            error: None,
                        }
                    } else {
                        AttentionDispatchResult {
                            poke_id: item.id,
                            executor,
                            autonomy,
                            dry_run: false,
                            launched: false,
                            command_preview: preview,
                            output_excerpt: Some(excerpt),
                            error: Some(format!("Webhook returned HTTP {}", status.as_u16())),
                        }
                    }
                }
                Err(e) => AttentionDispatchResult {
                    poke_id: item.id,
                    executor,
                    autonomy,
                    dry_run: false,
                    launched: false,
                    command_preview: preview,
                    output_excerpt: None,
                    error: Some(e.to_string()),
                },
            },
            Err(e) => AttentionDispatchResult {
                poke_id: item.id,
                executor,
                autonomy,
                dry_run: false,
                launched: false,
                command_preview: preview,
                output_excerpt: None,
                error: Some(e.to_string()),
            },
        };
    }

    let item_json = serde_json::to_string(item).unwrap_or_else(|_| "{}".into());
    let item_id_str = item.id.to_string();
    let item_title = item.title.clone();
    let autonomy_str = autonomy.as_str().to_string();
    let cwd = item.project_root.clone();
    let prog_run = prog.clone();
    let args_run = args.clone();
    let prompt_env = prompt.clone();

    let exec_res = tokio::task::spawn_blocking(move || {
        let mut cmd = std::process::Command::new(&prog_run);
        cmd.args(&args_run)
            .env("LOCIRA_POKE_ID", &item_id_str)
            .env("LOCIRA_POKE_TITLE", &item_title)
            .env("LOCIRA_POKE_PROMPT", &prompt_env)
            .env("LOCIRA_POKE_JSON", &item_json)
            .env("LOCIRA_POKE_AUTONOMY", &autonomy_str);
        if let Some(dir) = cwd.filter(|d| !d.trim().is_empty() && std::path::Path::new(d).is_dir()) {
            cmd.current_dir(dir);
        }
        cmd.output()
    })
    .await;

    match exec_res {
        Ok(Ok(out)) => {
            let stdout_s = String::from_utf8_lossy(&out.stdout);
            let stderr_s = String::from_utf8_lossy(&out.stderr);
            let combined = format!("{}{}", stdout_s.trim(), if stderr_s.trim().is_empty() { "" } else { " | " });
            let combined_full = format!("{combined}{}", stderr_s.trim());
            let excerpt = combined_full.chars().take(280).collect::<String>();
            if out.status.success() {
                AttentionDispatchResult {
                    poke_id: item.id,
                    executor,
                    autonomy,
                    dry_run: false,
                    launched: true,
                    command_preview: preview,
                    output_excerpt: Some(excerpt),
                    error: None,
                }
            } else {
                AttentionDispatchResult {
                    poke_id: item.id,
                    executor,
                    autonomy,
                    dry_run: false,
                    launched: false,
                    command_preview: preview,
                    output_excerpt: Some(excerpt),
                    error: Some(format!("Exited with status {}", out.status)),
                }
            }
        }
        Ok(Err(e)) => AttentionDispatchResult {
            poke_id: item.id,
            executor,
            autonomy,
            dry_run: false,
            launched: false,
            command_preview: preview,
            output_excerpt: None,
            error: Some(format!("Failed to execute '{prog}': {e}")),
        },
        Err(e) => AttentionDispatchResult {
            poke_id: item.id,
            executor,
            autonomy,
            dry_run: false,
            launched: false,
            command_preview: preview,
            output_excerpt: None,
            error: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AttentionKind, AttentionStatus, BrainRegion};

    fn sample_item() -> AttentionItem {
        AttentionItem {
            id: 42,
            dedupe_key: "deadline:project:42".into(),
            kind: AttentionKind::Deadline,
            brain_region: BrainRegion::Pfc,
            title: "Ship release checklist tomorrow".into(),
            body: "Verify integration suite before release.".into(),
            project_uid: Some("p1".into()),
            project_root: Some("/tmp/proj".into()),
            source_store: Some("project".into()),
            source_item_id: Some(7),
            due_at: Some(1_800_000_000),
            score: 0.91,
            status: AttentionStatus::Open,
            autonomy: None,
            last_poked_at: None,
            snoozed_until: None,
            attempt_count: 0,
            last_dispatch_result: None,
            created_at: 1_799_990_000,
            updated_at: 1_799_990_000,
        }
    }

    #[test]
    fn parses_dates_and_scores_urgency() {
        let now = 1_700_000_000i64;
        assert!(is_time_bound("Release deadline 2026-12-20"));
        assert!(parse_due_date("Release deadline 2026-12-20", now).is_some());
        assert!(parse_due_date("Reminder tomorrow morning", now).unwrap() > now);
        assert!(parse_due_date("Check in 3 days", now).unwrap() > now + 2 * 86400);
        assert_eq!(urgency(Some(now - 60), now, false), 1.0);
        assert_eq!(urgency(Some(now + 4 * 86400), now, false), 0.7);
        assert!(in_quiet_hours(23, 22, 8));
        assert!(in_quiet_hours(6, 22, 8));
        assert!(!in_quiet_hours(14, 22, 8));
    }

    #[test]
    fn executor_preview_builds_all_adapters() {
        for ex in [
            "claude-code",
            "codex",
            "gemini-cli",
            "opencode",
            "pi",
            "hermes",
            "antigravity",
        ] {
            let p = executor_command_preview(ex, "", "", "hello", Some("/tmp/repo"));
            assert!(p.is_some(), "missing adapter for {ex}");
        }
        assert!(executor_command_preview("webhook", "", "http://127.0.0.1:9999/hook", "hello", None).is_some());
        assert!(executor_command_preview("custom", "echo ok", "", "hello", None).is_some());
        assert_eq!(
            executor_command_preview("hermes", "", "", "hello", None),
            Some((
                "hermes".into(),
                vec![
                    "chat".into(),
                    "-Q".into(),
                    "--oneshot".into(),
                    "-q".into(),
                    "hello".into()
                ]
            ))
        );
    }

    #[tokio::test]
    async fn dry_run_respects_autonomy_and_never_executes() {
        let item = sample_item();
        let mut cfg = AttentionSection::default();
        cfg.default_autonomy = "propose".into();
        cfg.executor = "claude-code".into();
        let res = dispatch_poke(&item, &cfg, true).await;
        assert!(res.dry_run);
        assert!(!res.launched);
        assert!(res.command_preview.starts_with("claude -p"));
        assert!(res.output_excerpt.unwrap().contains("READ-ONLY INVESTIGATION MODE"));
    }

    #[test]
    fn curiosity_prompt_and_scoring_behave_as_specified() {
        let mut item = sample_item();
        item.kind = AttentionKind::CuriosityGap;
        item.title = "Deepen mechanism: Pan sauces".into();
        let prompt = build_poke_prompt(&item, AutonomyLevel::Propose);
        assert!(prompt.contains("LOCIRA CURIOSITY RESEARCH POKE"));
        assert!(prompt.contains("STRICTLY READ-ONLY ON WORKSPACE SOURCE FILES"));
        assert!(prompt.contains("self_researched"));

        let mut share = sample_item();
        share.kind = AttentionKind::DiscoveryShare;
        let share_prompt = build_poke_prompt(&share, AutonomyLevel::Notify);
        assert!(share_prompt.contains("LOCIRA DISCOVERY SHARE"));

        let capped = score_curiosity_gap(1.0, 0, 1.0, true, 0.62);
        assert!((capped - 0.62).abs() < 1e-9);
        assert!((score_discovery(0.8, 0.8, true) - 0.87).abs() < 1e-9);
    }
}
