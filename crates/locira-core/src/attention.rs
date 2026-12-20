use crate::config::AttentionSection;
use crate::types::{AttentionDispatchResult, AttentionItem, AttentionKind, AutonomyLevel};
use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate, TimeZone, Timelike};
use regex::Regex;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

fn birthday_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:birthday|b-?day|turns?\s+\d{1,3}\s+(?:years?\s+old|today|tomorrow|on\b))\b")
            .unwrap()
    })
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

fn deadline_cue_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(deadline|due|due by|due date|appointment|scheduled for|auto-renewal|expires|expiring|overdue)\b",
        )
        .unwrap()
    })
}

pub fn has_deadline_cue(text: &str) -> bool {
    deadline_cue_re().is_match(text)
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
            let mut delta = (target_idx - cur_idx).rem_euclid(7);
            if delta == 0 && low.contains("next ") {
                delta = 7;
            }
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

/// Smoothly down-weights curiosity candidates whose local semantic neighborhood
/// (`semantic_neighbors` with high cosine similarity) or topic cluster (`topic_share`)
/// is already saturated, nudging exploration toward under-covered regions.
pub fn curiosity_diversity_multiplier(semantic_neighbors: usize, topic_share: f64) -> f64 {
    let sem_decay = 1.0 / (1.0 + 0.35 * (semantic_neighbors as f64));
    let excess_share = (topic_share.clamp(0.0, 1.0) - 0.15).max(0.0);
    let topic_decay = 1.0 / (1.0 + 2.5 * excess_share);
    (sem_decay * topic_decay).clamp(0.20, 1.0)
}

pub fn score_curiosity_gap_diverse(
    salience: f64,
    edge_count: usize,
    recency: f64,
    is_seed: bool,
    score_cap: f64,
    semantic_neighbors: usize,
    topic_share: f64,
) -> f64 {
    let base = score_curiosity_gap(salience, edge_count, recency, is_seed, score_cap);
    (base * curiosity_diversity_multiplier(semantic_neighbors, topic_share))
        .clamp(0.0, score_cap.clamp(0.05, 1.0))
}

/// Compute normalized Shannon entropy `[0.0..=1.0]`, max topic share, and
/// dominant topic path across non-empty topic buckets.
pub fn compute_topic_coverage_metrics(
    topic_counts: &[(String, usize)],
) -> (f64, f64, Option<String>) {
    let non_zero: Vec<(&str, usize)> = topic_counts
        .iter()
        .filter(|(_, c)| *c > 0)
        .map(|(t, c)| (t.as_str(), *c))
        .collect();
    let total: usize = non_zero.iter().map(|(_, c)| *c).sum();
    if total == 0 {
        return (1.0, 0.0, None);
    }

    let mut top_topic: Option<&str> = None;
    let mut max_count: usize = 0;
    for &(topic, count) in &non_zero {
        let replace = match top_topic {
            None => true,
            Some(prev) => count > max_count || (count == max_count && topic < prev),
        };
        if replace {
            top_topic = Some(topic);
            max_count = count;
        }
    }

    let max_share = (max_count as f64) / (total as f64);
    let normalized_entropy = if non_zero.len() <= 1 {
        0.0
    } else {
        let total_f = total as f64;
        let h: f64 = non_zero
            .iter()
            .map(|(_, c)| {
                let p = (*c as f64) / total_f;
                -p * p.ln()
            })
            .sum();
        (h / (non_zero.len() as f64).ln()).clamp(0.0, 1.0)
    };

    (
        normalized_entropy,
        max_share,
        top_topic.map(str::to_string),
    )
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
    build_poke_prompt_for_home(item, autonomy, None)
}

pub fn build_poke_prompt_for_home(
    item: &AttentionItem,
    autonomy: AutonomyLevel,
    locira_home: Option<&str>,
) -> String {
    let clean_home = locira_home.map(str::trim).filter(|s| !s.is_empty());
    let home_line = clean_home
        .map(|h| {
            format!(
                "Target Brain Home: {h} (IMPORTANT: pass `--home \"{h}\"` or set `LOCIRA_HOME=\"{h}\"` on any `locira` CLI command so memories, blames, links, and pokes hit this exact brain instead of ~/.locira).\n"
            )
        })
        .unwrap_or_default();
    let cli_home_flag = clean_home
        .map(|h| format!(" --home \"{h}\""))
        .unwrap_or_default();

    if item.kind == AttentionKind::CuriosityGap {
        let propose_step = if autonomy == AutonomyLevel::Propose {
            "\n7. In your final reply in Hermes, summarize what you discovered, what you empirically tested (and whether it worked or failed), and any suggested next steps, ending with an explicit question asking the user if they want you to proceed (for example: \"Would you like me to proceed with any of these next steps?\") so they see it and can reply to approve."
        } else {
            ""
        };
        return format!(
            "[LOCIRA CURIOSITY RESEARCH POKE #{id} (curiosity_gap, score={score:.2})]\n\
Topic: {title}\n\
Gap Details: {body}\n\
{home_line}\
Constraint: STRICTLY READ-ONLY ON WORKSPACE SOURCE FILES (do NOT edit, create, or delete code/files in any repository). You MAY run empirical verification experiments inside /tmp and use your real research/dev tools freely — check already-installed local tools/runtimes (or an existing local Docker image) first to save time, and if needed for testing, you may download docs, packages, or toolchains into /tmp. Leaving /tmp files behind is fine if rm is restricted; never retry blocked rm/cleanup commands. Only persist distilled knowledge and test results back to Locira memory (via the `memory_*` / `locira_*` tools; NEVER run raw SQLite queries or inserts against `brain.db`).\n\
Study Playbook:\n\
1. Call `memory_recall` (or `locira_recall`) on this topic to check existing memories, Amygdala warnings, and Locira's `self_context` taste.\n\
2. Research 2+ diverse sources (using web search when available) focusing on underlying mechanisms (WHY it works), functional roles/pairings/contrasts, substitutions, and common failure modes.\n\
3. Empirically test the theory whenever testable (compile/run a minimal probe in /tmp, run a check/query, or test against real state using local runtimes/containers or `/tmp` installs) to verify whether it actually works or fails here — do not log untested guesses as confirmed fact. If something still cannot be tested locally, rely on authoritative source/web verification and mark the verdict `PARTIAL`.\n\
4. Log both the mechanism and an explicit verdict line (`VERDICT: VERIFIED`, `VERDICT: REFUTED`, or `PARTIAL`) via `memory_remember` / `locira_remember` (with `kind=\"fact\"`, `origin=\"self_researched\"`, `sources=[...]`, `novelty_score=...`, `relevance_score=...`) — Locira auto-validates explicit empirical verdicts without manual review, and you can also call `locira_discovery_verify` / `memory_discovery_verify` to verify or debunk an existing discovery directly. Wire graph edges (`caused_by`, `supports`, `relates_to`, `contradicts`, `fixes`) using `memory_link` / `locira_link` or `locira{cli_home_flag} link <src_id> <dst_id> --rel <rel>`; never edit SQLite directly. If a test disproves a theory or hits a pitfall, explicitly save an Amygdala warning via `memory_remember` / `locira_remember` (`kind=\"warning\"`, `origin=\"self_researched\"`, ...) so future sessions avoid it. Record a provisional rule via `memory_lesson_add` / `locira_record_lesson` only for verified repeatable procedures.\n\
5. Optionally queue at most 1-2 crisp follow-up questions with `memory_curiosity_seed` / `locira_curiosity_seed` if further depth or a follow-up experiment is warranted.\n\
6. If `locira_poke_resolve` / `memory_poke_resolve` is available, resolve this poke when finished (`status=\"done\"`, `note=\"<concise summary + test verdict>\"`), or run `locira{cli_home_flag} poke resolve {id} --done --note \"...\"`; otherwise Locira marks it Done automatically when your run finishes cleanly.{propose_step}",
            id = item.id,
            score = item.score,
            title = item.title,
            body = item.body,
            home_line = home_line,
            cli_home_flag = cli_home_flag,
            propose_step = propose_step,
        );
    }

    if item.kind == AttentionKind::DiscoveryShare {
        return format!(
            "[LOCIRA DISCOVERY SHARE #{id} (discovery_share, score={score:.2})]\n\
Discovery: {title}\n\
Details: {body}\n\
{home_line}\
Instruction: Share this newly researched insight concisely with the user in 2-3 collaborative sentences, framing it as an experimental idea/hypothesis tied to their interests rather than an absolute rule. When surfaced, resolve with `locira_poke_resolve(id={id}, status=\"done\")`.",
            id = item.id,
            score = item.score,
            title = item.title,
            body = item.body,
            home_line = home_line,
        );
    }

    let mode_line = match autonomy {
        AutonomyLevel::Notify => {
            "Surface this alert concisely to the user and do not modify files automatically."
        }
        AutonomyLevel::Propose => {
            "READ-ONLY INVESTIGATION MODE: inspect relevant context/files, draft a concise summary of your findings and an actionable plan, save notes via Locira if useful, and do NOT modify code or run destructive commands. In your reply in Hermes, present the proposed work clearly and end with an explicit question asking the user if they want you to proceed (for example: \"Would you like me to go ahead and do this?\") so they see it and can reply to approve."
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
        "[LOCIRA ATTENTION POKE #{id} ({kind}, score={score:.2})]\nTitle: {title}\nDetails: {body}{proj}\n{home_line}Instruction: {mode}\nIf you delegate sub-tasks to other bots and are still waiting for their replies when your turn ends, snooze this poke with `locira_poke_resolve(id={id}, status=\"snoozed\", snooze_hours=1, note=\"Waiting on delegated bots\")` so Locira checks back automatically.\nWhen done, resolve this poke with `locira_poke_resolve(id={id}, status=\"done\", note=\"<concise summary>\")` (or `locira{cli_home_flag} poke resolve {id} --done`).",
        id = item.id,
        kind = item.kind.as_str(),
        score = item.score,
        title = item.title,
        body = item.body,
        proj = proj_line,
        home_line = home_line,
        cli_home_flag = cli_home_flag,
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
        "openclaw" => {
            let url = webhook_url.trim();
            if !url.is_empty() {
                Some(("POST".into(), vec![url.to_string()]))
            } else {
                Some((
                    "openclaw".into(),
                    vec!["agent".into(), "--message".into(), prompt.to_string()],
                ))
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

pub fn resolve_program_path(prog: &str) -> (String, bool) {
    let trimmed = prog.trim();
    if trimmed.is_empty() {
        return (String::new(), false);
    }
    if trimmed.contains('/') {
        let p = Path::new(trimmed);
        return (trimmed.to_string(), p.is_file());
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    let home = crate::brains::user_home_dir();
    let mut extras = vec![
        home.join(".local/bin"),
        home.join(".npm-global/bin"),
        home.join(".local/share/pnpm"),
        home.join(".bun/bin"),
        home.join(".cargo/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
    ];
    if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut nvm_bins: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path().join("bin"))
            .filter(|p| p.is_dir())
            .collect();
        nvm_bins.sort();
        nvm_bins.reverse();
        extras.extend(nvm_bins);
    }
    for extra in extras {
        if !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    for dir in dirs {
        let cand = dir.join(trimmed);
        if cand.is_file() {
            return (cand.to_string_lossy().into_owned(), true);
        }
    }
    (trimmed.to_string(), false)
}

pub fn build_hermes_desktop_title(item: &AttentionItem) -> String {
    let cleaned: String = item
        .title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(38)
        .collect();
    if item.attempt_count > 0 {
        format!(
            "Locira #{} (Run {}): {}",
            item.id,
            item.attempt_count + 1,
            cleaned
        )
    } else {
        format!("Locira #{}: {}", item.id, cleaned)
    }
}

pub fn build_executor_command(
    cfg: &AttentionSection,
    prompt: &str,
    project_root: Option<&str>,
) -> Option<(String, Vec<String>)> {
    build_executor_command_with_title(cfg, prompt, project_root, None)
}

pub fn build_executor_command_with_title(
    cfg: &AttentionSection,
    prompt: &str,
    project_root: Option<&str>,
    session_title: Option<&str>,
) -> Option<(String, Vec<String>)> {
    let norm = cfg.executor.trim().to_ascii_lowercase();
    let bin_override = cfg.executor_bin.trim();
    let model = cfg.executor_model.trim();
    let extra_args: Vec<String> = cfg
        .executor_args
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let bin_or = |default_bin: &str| -> String {
        if bin_override.is_empty() {
            default_bin.to_string()
        } else {
            bin_override.to_string()
        }
    };

    match norm.as_str() {
        "none" | "" => None,
        "hermes" => {
            let mut args = Vec::new();
            let prof = cfg.hermes_profile.trim();
            if !prof.is_empty() && !prof.eq_ignore_ascii_case("default") {
                args.push("-p".into());
                args.push(prof.to_string());
            }
            args.push("chat".into());
            if cfg.hermes_desktop {
                let use_bot_chat = cfg.hermes_session_mode.trim().eq_ignore_ascii_case("bot_chat");
                if use_bot_chat {
                    let home_dir = crate::brains::user_home_dir().to_string_lossy().into_owned();
                    args.push("--in".into());
                    args.push(home_dir);
                    args.push("--source".into());
                    args.push("desktop".into());
                    args.push("-c".into());
                    args.push("Bot Chat".into());
                    args.push("--create-if-missing".into());
                } else {
                    args.push("--source".into());
                    args.push("desktop".into());
                    if let Some(title) = session_title.map(str::trim).filter(|s| !s.is_empty()) {
                        args.push("-c".into());
                        args.push(title.to_string());
                        args.push("--create-if-missing".into());
                    }
                }
            }
            args.push("--oneshot".into());
            if cfg.hermes_yolo && !extra_args.iter().any(|a| a == "--yolo") {
                args.push("--yolo".into());
            }
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.to_string());
            }
            args.extend(extra_args);
            args.push("-q".into());
            args.push(prompt.to_string());
            Some((bin_or("hermes"), args))
        }
        "claude-code" => {
            let mut args = Vec::new();
            if !model.is_empty() {
                args.push("--model".into());
                args.push(model.to_string());
            }
            args.extend(extra_args);
            args.push("-p".into());
            args.push(prompt.to_string());
            Some((bin_or("claude"), args))
        }
        "codex" => {
            let mut args = vec!["exec".to_string()];
            if let Some(root) = project_root.filter(|r| !r.trim().is_empty()) {
                args.push("-C".into());
                args.push(root.to_string());
            }
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.to_string());
            }
            args.extend(extra_args);
            args.push(prompt.to_string());
            Some((bin_or("codex"), args))
        }
        "gemini-cli" => {
            let mut args = Vec::new();
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.to_string());
            }
            args.extend(extra_args);
            args.push("-p".into());
            args.push(prompt.to_string());
            Some((bin_or("gemini"), args))
        }
        "opencode" => {
            let mut args = vec!["run".to_string()];
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.to_string());
            }
            args.extend(extra_args);
            args.push(prompt.to_string());
            Some((bin_or("opencode"), args))
        }
        "pi" => {
            let mut args = Vec::new();
            if !model.is_empty() {
                args.push("--model".into());
                args.push(model.to_string());
            }
            args.extend(extra_args);
            args.push("-p".into());
            args.push(prompt.to_string());
            Some((bin_or("pi"), args))
        }
        "antigravity" => {
            let url = cfg.webhook_url.trim();
            if !url.is_empty() {
                Some(("POST".into(), vec![url.to_string()]))
            } else {
                let mut args = vec!["chat".to_string()];
                args.extend(extra_args);
                args.push(prompt.to_string());
                Some((bin_or("agy"), args))
            }
        }
        "openclaw" => {
            let url = cfg.webhook_url.trim();
            if !url.is_empty() {
                Some(("POST".into(), vec![url.to_string()]))
            } else {
                let mut args = vec!["agent".to_string()];
                if !model.is_empty() {
                    args.push("--model".into());
                    args.push(model.to_string());
                }
                args.extend(extra_args);
                args.push("--message".into());
                args.push(prompt.to_string());
                Some((bin_or("openclaw"), args))
            }
        }
        "webhook" => {
            let url = cfg.webhook_url.trim();
            if url.is_empty() {
                None
            } else {
                Some(("POST".into(), vec![url.to_string()]))
            }
        }
        "custom" => {
            let cmd = cfg.executor_cmd.trim();
            if cmd.is_empty() {
                None
            } else {
                Some(("sh".into(), vec!["-lc".into(), cmd.to_string()]))
            }
        }
        _ => None,
    }
}

fn send_desktop_notification_sync(
    notify_cmd: &str,
    title: &str,
    body: &str,
) -> Result<String, String> {
    let custom = notify_cmd.trim();
    if !custom.is_empty() {
        let out = if custom.contains(char::is_whitespace) {
            std::process::Command::new("sh")
                .args(["-lc", custom])
                .env("LOCIRA_ALERT_TITLE", title)
                .env("LOCIRA_ALERT_BODY", body)
                .output()
        } else {
            let (prog, _) = resolve_program_path(custom);
            std::process::Command::new(&prog)
                .args([title, body])
                .env("LOCIRA_ALERT_TITLE", title)
                .env("LOCIRA_ALERT_BODY", body)
                .output()
        };
        return match out {
            Ok(o) if o.status.success() => Ok(format!("Sent via custom notify_cmd ({custom})")),
            Ok(o) => Err(format!(
                "notify_cmd '{custom}' exited {}: {}",
                o.status,
                String::from_utf8_lossy(&o.stderr).trim()
            )),
            Err(e) => Err(format!("Failed to launch notify_cmd '{custom}': {e}")),
        };
    }

    let (notify_prog, exists) = resolve_program_path("notify-send");
    if !exists {
        return Err("notify-send binary not found on PATH".into());
    }
    match std::process::Command::new(&notify_prog)
        .args([title, body])
        .output()
    {
        Ok(o) if o.status.success() => Ok("Sent via notify-send".into()),
        Ok(o) => Err(format!(
            "notify-send exited {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(format!("Failed to launch notify-send: {e}")),
    }
}

/// Dispatch an attention poke through the configured autonomous channel (or return dry-run preview).
pub async fn dispatch_poke(
    item: &AttentionItem,
    cfg: &AttentionSection,
    dry_run: bool,
) -> AttentionDispatchResult {
    dispatch_poke_with_log(item, cfg, dry_run, None).await
}

pub async fn dispatch_poke_with_log(
    item: &AttentionItem,
    cfg: &AttentionSection,
    dry_run: bool,
    on_chunk: Option<Arc<dyn Fn(&str) + Send + Sync>>,
) -> AttentionDispatchResult {
    dispatch_poke_with_log_and_env(item, cfg, dry_run, on_chunk, None).await
}

pub async fn dispatch_poke_with_log_and_env(
    item: &AttentionItem,
    cfg: &AttentionSection,
    dry_run: bool,
    on_chunk: Option<Arc<dyn Fn(&str) + Send + Sync>>,
    extra_env: Option<&[(String, String)]>,
) -> AttentionDispatchResult {
    let autonomy = item
        .autonomy
        .unwrap_or_else(|| AutonomyLevel::from_str(&cfg.default_autonomy));
    let executor = cfg.executor.trim().to_ascii_lowercase();
    let target_home = extra_env.and_then(|pairs| {
        pairs
            .iter()
            .find(|(k, v)| k == "LOCIRA_HOME_OVERRIDE" && !v.trim().is_empty())
            .or_else(|| pairs.iter().find(|(k, v)| k == "LOCIRA_HOME" && !v.trim().is_empty()))
            .map(|(_, v)| v.as_str())
    });
    let prompt = build_poke_prompt_for_home(item, autonomy, target_home);

    if !dry_run && cfg.desktop_notify {
        let title = format!("Locira Alert ({})", item.kind.as_str());
        let body = item.title.clone();
        let notify_cmd = cfg.notify_cmd.clone();
        tokio::task::spawn_blocking(move || {
            let _ = send_desktop_notification_sync(&notify_cmd, &title, &body);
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

    let desktop_title = build_hermes_desktop_title(item);
    let Some((prog, args)) =
        build_executor_command_with_title(cfg, &prompt, item.project_root.as_deref(), Some(&desktop_title))
    else {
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

    let hermes_prof = cfg.hermes_profile.trim().to_string();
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
    let (resolved_prog, _) = resolve_program_path(&prog);
    let args_run = args.clone();
    let prompt_env = prompt.clone();
    let exec_name = executor.clone();
    let hermes_prof_env = hermes_prof.clone();
    let timeout_secs = cfg.dispatch_timeout_secs.clamp(60, 7200);
    let exec_prog_err = prog.clone();
    let launched_preview_line = format!("[Launched] {preview}\n");
    let extra_env_owned: Vec<(String, String)> = extra_env.unwrap_or(&[]).to_vec();

    let exec_res = tokio::task::spawn_blocking(move || {
        use std::io::Read;
        fn spawn_stream_reader<R: Read + Send + 'static>(
            pipe: Option<R>,
            cb: Option<Arc<dyn Fn(&str) + Send + Sync>>,
        ) -> std::thread::JoinHandle<Vec<u8>> {
            std::thread::spawn(move || -> Vec<u8> {
                let mut buf = Vec::new();
                if let Some(mut r) = pipe {
                    let mut tmp = [0u8; 512];
                    loop {
                        match r.read(&mut tmp) {
                            Ok(0) => break,
                            Ok(n) => {
                                buf.extend_from_slice(&tmp[..n]);
                                if let Some(ref f) = cb {
                                    f(&String::from_utf8_lossy(&tmp[..n]));
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                buf
            })
        }

        let mut cmd = std::process::Command::new(&resolved_prog);
        cmd.args(&args_run)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env("PYTHONUNBUFFERED", "1")
            .env("NO_COLOR", "1")
            .env("LOCIRA_POKE_ID", &item_id_str)
            .env("LOCIRA_POKE_TITLE", &item_title)
            .env("LOCIRA_POKE_PROMPT", &prompt_env)
            .env("LOCIRA_POKE_JSON", &item_json)
            .env("LOCIRA_POKE_AUTONOMY", &autonomy_str);
        for (k, v) in &extra_env_owned {
            cmd.env(k, v);
        }
        if exec_name == "hermes"
            && !hermes_prof_env.is_empty()
            && !hermes_prof_env.eq_ignore_ascii_case("default")
        {
            cmd.env("HERMES_PROFILE", &hermes_prof_env);
        }
        if let Some(dir) = cwd.filter(|d| !d.trim().is_empty() && std::path::Path::new(d).is_dir()) {
            cmd.current_dir(dir);
        }

        let mut child = cmd.spawn().map_err(|e| format!("Failed to execute '{exec_prog_err}': {e}"))?;
        if let Some(ref f) = on_chunk {
            f(&launched_preview_line);
        }
        let out_reader = spawn_stream_reader(child.stdout.take(), on_chunk.clone());
        let err_reader = spawn_stream_reader(child.stderr.take(), on_chunk);

        let started = std::time::Instant::now();
        let deadline = Duration::from_secs(timeout_secs);
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Ok(st),
                Ok(None) => {
                    if started.elapsed() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        break Err(format!(
                            "Timed out after {timeout_secs}s waiting for agent process to exit — if Hermes delegated work to other bots, check Hermes Desktop or increase Agent Wait Timeout in Settings."
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(e) => {
                    let _ = child.kill();
                    break Err(format!("Failed while waiting for '{exec_prog_err}': {e}"));
                }
            }
        }?;

        let stdout = out_reader.join().unwrap_or_default();
        let stderr = err_reader.join().unwrap_or_default();
        Ok::<(std::process::ExitStatus, Vec<u8>, Vec<u8>), String>((status, stdout, stderr))
    })
    .await;

    match exec_res {
        Ok(Ok((status, stdout, stderr))) => {
            fn tail_chars(s: &str, max_chars: usize) -> String {
                let total = s.chars().count();
                if total <= max_chars {
                    s.to_string()
                } else {
                    let skip = total - max_chars;
                    format!("…{}", s.chars().skip(skip).collect::<String>())
                }
            }
            let stdout_s = String::from_utf8_lossy(&stdout);
            let stderr_s = String::from_utf8_lossy(&stderr);
            let stdout_t = stdout_s.trim();
            let stderr_t = stderr_s.trim();
            if status.success() {
                let src = if !stdout_t.is_empty() { stdout_t } else { stderr_t };
                let excerpt = tail_chars(src, 600);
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
                let err_tail = if !stderr_t.is_empty() && !stdout_t.is_empty() {
                    format!(
                        "{} | {}",
                        tail_chars(stderr_t, 360),
                        tail_chars(stdout_t, 240)
                    )
                } else if !stderr_t.is_empty() {
                    tail_chars(stderr_t, 600)
                } else {
                    tail_chars(stdout_t, 600)
                };
                AttentionDispatchResult {
                    poke_id: item.id,
                    executor,
                    autonomy,
                    dry_run: false,
                    launched: false,
                    command_preview: preview,
                    output_excerpt: Some(err_tail.clone()),
                    error: Some(if err_tail.is_empty() {
                        format!("Exited with status {status}")
                    } else {
                        format!("Exited with status {status}: {err_tail}")
                    }),
                }
            }
        }
        Ok(Err(err_msg)) => AttentionDispatchResult {
            poke_id: item.id,
            executor,
            autonomy,
            dry_run: false,
            launched: false,
            command_preview: preview,
            output_excerpt: None,
            error: Some(err_msg),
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

pub async fn test_attention_channel(cfg: &AttentionSection, mode: &str) -> serde_json::Value {
    let norm_mode = mode.trim().to_ascii_lowercase();
    let test_item = AttentionItem {
        id: 0,
        dedupe_key: "locira:test_ping".into(),
        kind: AttentionKind::Reminder,
        brain_region: crate::types::BrainRegion::Pfc,
        title: "Locira Test Ping".into(),
        body: "Connectivity test from Locira Control Center. Reply with OK.".into(),
        project_uid: None,
        project_root: None,
        source_store: None,
        source_item_id: None,
        due_at: None,
        score: 1.0,
        status: crate::types::AttentionStatus::Open,
        autonomy: Some(AutonomyLevel::Propose),
        last_poked_at: None,
        snoozed_until: None,
        attempt_count: 0,
        last_dispatch_result: None,
        created_at: 0,
        updated_at: 0,
    };

    if norm_mode == "notify" {
        let notify_cmd = cfg.notify_cmd.clone();
        let res = tokio::task::spawn_blocking(move || {
            send_desktop_notification_sync(
                &notify_cmd,
                "Locira Test Notification",
                "3D Living Brain notifications are active ✓",
            )
        })
        .await;
        return match res {
            Ok(Ok(msg)) => json!({
                "ok": true,
                "mode": "notify",
                "desktop_notify_enabled": cfg.desktop_notify,
                "notify_cmd": cfg.notify_cmd,
                "message": format!("{msg} (plus 3D PFC pulse)")
            }),
            Ok(Err(err)) => json!({
                "ok": false,
                "mode": "notify",
                "desktop_notify_enabled": cfg.desktop_notify,
                "notify_cmd": cfg.notify_cmd,
                "error": err
            }),
            Err(e) => json!({
                "ok": false,
                "mode": "notify",
                "error": e.to_string()
            }),
        };
    }

    if norm_mode == "live" {
        let exec_norm = cfg.executor.trim().to_ascii_lowercase();
        if exec_norm == "none" || exec_norm.is_empty() {
            return json!({
                "ok": false,
                "mode": "live",
                "error": "Select an Executor (for example Hermes Agent, OpenClaw, Claude Code, HTTP Webhook, or Custom) before running Live Test."
            });
        }
        let mut live_item = test_item.clone();
        live_item.title = format!("Live Test {}", Local::now().format("%H:%M:%S"));
        let res = dispatch_poke(&live_item, cfg, false).await;
        return json!({
            "ok": res.launched && res.error.is_none(),
            "mode": "live",
            "hermes_desktop": cfg.hermes_desktop,
            "hermes_yolo": cfg.hermes_yolo,
            "hermes_session_mode": cfg.hermes_session_mode,
            "dispatch_result": res,
        });
    }

    // Default: dry_run preview + binary existence check
    let res = dispatch_poke(&test_item, cfg, true).await;
    let prompt_preview = build_poke_prompt(&test_item, AutonomyLevel::Propose);
    let preview_title = build_hermes_desktop_title(&test_item);
    let (binary_resolved, binary_exists) =
        match build_executor_command_with_title(cfg, &prompt_preview, None, Some(&preview_title)) {
            Some((prog, _)) if prog == "POST" => {
                (cfg.webhook_url.clone(), !cfg.webhook_url.trim().is_empty())
            }
            Some((prog, _)) => resolve_program_path(&prog),
            None => (String::new(), false),
        };
    json!({
        "ok": true,
        "mode": "dry_run",
        "executor": cfg.executor,
        "hermes_profile": cfg.hermes_profile,
        "hermes_desktop": cfg.hermes_desktop,
        "hermes_yolo": cfg.hermes_yolo,
        "hermes_session_mode": cfg.hermes_session_mode,
        "desktop_notify": cfg.desktop_notify,
        "command_preview": res.command_preview,
        "binary_resolved": binary_resolved,
        "binary_exists": binary_exists,
        "output_excerpt": res.output_excerpt,
        "error": res.error,
    })
}

/// Launch the Hermes Electron Desktop app (unless already running) so live Locira turns are visible on screen.
pub fn launch_hermes_desktop(cfg: &AttentionSection) -> serde_json::Value {
    let bin_cand = if cfg.executor.trim().eq_ignore_ascii_case("hermes")
        && !cfg.executor_bin.trim().is_empty()
    {
        cfg.executor_bin.trim().to_string()
    } else {
        "hermes".to_string()
    };
    let (resolved_bin, exists) = resolve_program_path(&bin_cand);
    if !exists {
        return json!({
            "ok": false,
            "error": format!("Hermes executable '{bin_cand}' was not found on your system.")
        });
    }

    let already_running = std::process::Command::new("pgrep")
        .args(["-f", r"apps/desktop/release.*Hermes|hermes desktop"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if already_running {
        return json!({
            "ok": true,
            "already_running": true,
            "launched": false,
            "message": "Hermes Desktop is already running — watch your active Locira sessions stream in its sidebar."
        });
    }

    let mut cmd = std::process::Command::new(&resolved_bin);
    cmd.args(["desktop", "--skip-build"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    match cmd.spawn() {
        Ok(_child) => json!({
            "ok": true,
            "already_running": false,
            "launched": true,
            "message": "Launched Hermes Desktop App (--skip-build). Active Locira sessions will stream live in its sidebar."
        }),
        Err(e) => json!({
            "ok": false,
            "error": format!("Failed to launch Hermes Desktop via '{resolved_bin}': {e}")
        }),
    }
}

pub fn discover_harnesses(cfg: &crate::config::LociraConfig, user_home: &Path) -> serde_json::Value {
    struct HarnessSpec {
        id: &'static str,
        name: &'static str,
        kind: &'static str,
        default_bin: &'static str,
        ambient_rel: Option<&'static str>,
        mcp_snippet: &'static str,
    }
    const SPECS: [HarnessSpec; 10] = [
        HarnessSpec {
            id: "hermes",
            name: "Hermes Agent",
            kind: "cli",
            default_bin: "hermes",
            ambient_rel: Some(".hermes/sessions"),
            mcp_snippet: "memory:\n  provider: locira\n  # locira brains assign-hermes <brain-id> --hermes-profile boss",
        },
        HarnessSpec {
            id: "claude-code",
            name: "Claude Code",
            kind: "cli",
            default_bin: "claude",
            ambient_rel: Some(".claude/projects"),
            mcp_snippet: "claude mcp add locira -- locira mcp",
        },
        HarnessSpec {
            id: "codex",
            name: "OpenAI Codex CLI",
            kind: "cli",
            default_bin: "codex",
            ambient_rel: Some(".codex/sessions"),
            mcp_snippet: "codex mcp add locira -- locira mcp",
        },
        HarnessSpec {
            id: "gemini-cli",
            name: "Gemini CLI",
            kind: "cli",
            default_bin: "gemini",
            ambient_rel: Some(".gemini/tmp"),
            mcp_snippet: "gemini mcp add locira locira mcp",
        },
        HarnessSpec {
            id: "opencode",
            name: "OpenCode",
            kind: "cli",
            default_bin: "opencode",
            ambient_rel: Some(".local/share/opencode"),
            mcp_snippet: "\"mcp\": { \"locira\": { \"type\": \"local\", \"command\": [\"locira\", \"mcp\"] } }",
        },
        HarnessSpec {
            id: "pi",
            name: "Pi Coding Agent",
            kind: "cli",
            default_bin: "pi",
            ambient_rel: Some(".pi"),
            mcp_snippet: "locira mcp  # configure MCP command: [\"locira\", \"mcp\"]",
        },
        HarnessSpec {
            id: "antigravity",
            name: "Antigravity (AGY)",
            kind: "cli",
            default_bin: "agy",
            ambient_rel: Some(".gemini/antigravity/brain"),
            mcp_snippet: "{\"mcpServers\":{\"locira\":{\"command\":\"locira\",\"args\":[\"mcp\"]}}}",
        },
        HarnessSpec {
            id: "openclaw",
            name: "OpenClaw",
            kind: "cli",
            default_bin: "openclaw",
            ambient_rel: Some(".openclaw"),
            mcp_snippet: "{\"mcpServers\":{\"locira\":{\"command\":\"locira\",\"args\":[\"mcp\"]}}}",
        },
        HarnessSpec {
            id: "webhook",
            name: "HTTP Webhook",
            kind: "webhook",
            default_bin: "",
            ambient_rel: None,
            mcp_snippet: "POST JSON { poke_id, kind, title, body, prompt } -> webhook_url",
        },
        HarnessSpec {
            id: "custom",
            name: "Custom Shell Cmd",
            kind: "shell",
            default_bin: "sh",
            ambient_rel: None,
            mcp_snippet: "Receives $LOCIRA_POKE_PROMPT, $LOCIRA_POKE_TITLE, $LOCIRA_POKE_JSON",
        },
    ];

    let active_exec = cfg.attention.executor.trim().to_ascii_lowercase();
    let ambient_set: std::collections::HashSet<String> = cfg
        .ambient
        .sources
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();

    let harnesses: Vec<serde_json::Value> = SPECS
        .iter()
        .map(|sp| {
            let (resolved_bin, installed) = match sp.kind {
                "webhook" => {
                    let url = cfg.attention.webhook_url.trim();
                    (url.to_string(), !url.is_empty())
                }
                "shell" => {
                    let cmd = cfg.attention.executor_cmd.trim();
                    (cmd.to_string(), !cmd.is_empty())
                }
                _ => {
                    let bin = if active_exec == sp.id && !cfg.attention.executor_bin.trim().is_empty() {
                        cfg.attention.executor_bin.trim()
                    } else {
                        sp.default_bin
                    };
                    resolve_program_path(bin)
                }
            };
            let ambient_dir_exists = sp
                .ambient_rel
                .map(|rel| {
                    user_home.join(rel).exists()
                        || (sp.id == "hermes" && user_home.join(".hermes/profiles").exists())
                })
                .unwrap_or(false);
            json!({
                "id": sp.id,
                "name": sp.name,
                "kind": sp.kind,
                "default_bin": sp.default_bin,
                "resolved_bin": resolved_bin,
                "installed": installed,
                "active": active_exec == sp.id,
                "ambient_supported": sp.ambient_rel.is_some(),
                "ambient_enabled": ambient_set.contains(sp.id),
                "ambient_dir_exists": ambient_dir_exists,
                "mcp_snippet": sp.mcp_snippet,
            })
        })
        .collect();

    let hermes_profiles = crate::brains::discover_hermes_profiles(user_home);
    let (notify_send_path, notify_send_installed) = resolve_program_path("notify-send");
    let custom_nc = cfg.attention.notify_cmd.trim();
    let (notify_cmd_resolved, notify_cmd_exists) = if custom_nc.is_empty() {
        (String::new(), false)
    } else if custom_nc.contains(char::is_whitespace) {
        (custom_nc.to_string(), true)
    } else {
        resolve_program_path(custom_nc)
    };

    json!({
        "harnesses": harnesses,
        "hermes_profiles": hermes_profiles,
        "notify": {
            "notify_send_path": notify_send_path,
            "notify_send_installed": notify_send_installed,
            "notify_cmd": cfg.attention.notify_cmd,
            "notify_cmd_resolved": notify_cmd_resolved,
            "notify_cmd_exists": notify_cmd_exists,
        }
    })
}

fn read_proc_loadavg_1m() -> Option<f64> {
    let raw = std::fs::read_to_string("/proc/loadavg").ok()?;
    raw.split_whitespace().next()?.parse::<f64>().ok()
}

fn json_value_is_active(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_f64().map(|x| x != 0.0).unwrap_or(true),
        serde_json::Value::String(s) => !s.trim().is_empty(),
        serde_json::Value::Array(a) => !a.is_empty(),
        serde_json::Value::Object(m) => !m.is_empty(),
    }
}

fn detect_system_idle_with_load(
    user_home: &Path,
    sleep_running: bool,
    last_activity_ts: i64,
    now_ts: i64,
    load1_opt: Option<f64>,
) -> (bool, String) {
    if sleep_running {
        return (false, "Sleep consolidation is running".into());
    }
    if last_activity_ts > 0 && now_ts.saturating_sub(last_activity_ts) < 60 {
        return (false, "Recent recall or MCP activity detected".into());
    }
    let gw_path = user_home.join(".hermes/gateway_state.json");
    if let Ok(raw) = std::fs::read_to_string(&gw_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(aw) = val.get("active_work") {
                if json_value_is_active(aw) {
                    return (false, "Hermes gateway has active work in progress".into());
                }
            }
        }
    }
    if let Some(load1) = load1_opt {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4) as f64;
        if load1 > cpus * 0.55 {
            return (
                false,
                format!("System busy (1m load {load1:.2} across {cpus:.0} threads)"),
            );
        }
    }
    (true, "System idle — parallel burst enabled".into())
}

/// Checks sleep state, recent Locira activity, Hermes gateway active work, and CPU load
/// to decide whether up to `idle_max_concurrent` attention pokes may run in parallel.
pub fn detect_system_idle(
    user_home: &Path,
    sleep_running: bool,
    last_activity_ts: i64,
    now_ts: i64,
) -> (bool, String) {
    detect_system_idle_with_load(
        user_home,
        sleep_running,
        last_activity_ts,
        now_ts,
        read_proc_loadavg_1m(),
    )
}

/// Computes effective concurrent dispatch slots given idle status and single-poke mode.
pub fn effective_attention_concurrency(
    cfg: &AttentionSection,
    idle: bool,
    specific_poke: bool,
) -> usize {
    if specific_poke {
        1
    } else if idle {
        cfg.idle_max_concurrent.max(cfg.max_concurrent).clamp(1, 8)
    } else {
        cfg.max_concurrent.clamp(1, 8)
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
        assert!(has_deadline_cue("Deadline tomorrow 18:00"));
        assert!(!has_deadline_cue("mychart-health-snapshot-2026-11-29.md"));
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
            "openclaw",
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
        let excerpt = res.output_excerpt.unwrap();
        assert!(excerpt.contains("READ-ONLY INVESTIGATION MODE"));
        assert!(excerpt.contains("asking the user if they want you to proceed"));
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
        assert!(prompt.contains("Empirically test"));
        assert!(prompt.contains("/tmp"));
        assert!(prompt.contains("asking the user if they want you to proceed"));

        let auto_prompt = build_poke_prompt(&item, AutonomyLevel::AutoAct);
        assert!(!auto_prompt.contains("asking the user if they want you to proceed"));

        let mut share = sample_item();
        share.kind = AttentionKind::DiscoveryShare;
        let share_prompt = build_poke_prompt(&share, AutonomyLevel::Notify);
        assert!(share_prompt.contains("LOCIRA DISCOVERY SHARE"));

        let capped = score_curiosity_gap(1.0, 0, 1.0, true, 0.62);
        assert!((capped - 0.62).abs() < 1e-9);
        assert!((score_discovery(0.8, 0.8, true) - 0.87).abs() < 1e-9);
    }

    #[tokio::test]
    async fn hermes_profile_and_all_harnesses_build_expected_commands() {
        let mut cfg = AttentionSection::default();
        cfg.executor = "hermes".into();
        cfg.hermes_profile = "boss".into();
        cfg.executor_model = "qwen4".into();
        cfg.default_autonomy = "propose".into();

        let item = sample_item();
        let res = dispatch_poke(&item, &cfg, true).await;
        assert!(res.dry_run);
        assert!(res.command_preview.contains("hermes -p boss chat --source desktop -c \"Locira #42:"));
        assert!(res.command_preview.contains("--create-if-missing --oneshot -m qwen4 -q"));
        assert!(build_hermes_desktop_title(&item).chars().count() <= 60);

        let dry_json = test_attention_channel(&cfg, "dry_run").await;
        assert_eq!(dry_json["ok"], true);
        assert_eq!(dry_json["mode"], "dry_run");
        assert_eq!(dry_json["hermes_profile"], "boss");
        assert_eq!(dry_json["hermes_desktop"], true);
        assert_eq!(dry_json["hermes_session_mode"], "per_poke");
        assert!(dry_json["command_preview"]
            .as_str()
            .unwrap()
            .contains("-c \"Locira #0:"));

        // Optional canonical Bot Chat mode
        cfg.hermes_session_mode = "bot_chat".into();
        let res_bot = dispatch_poke(&item, &cfg, true).await;
        assert!(res_bot.command_preview.contains("hermes -p boss chat --in "));
        assert!(res_bot.command_preview.contains("--source desktop -c \"Bot Chat\" --create-if-missing --oneshot -m qwen4 -q"));

        // When hermes_desktop is disabled, revert to classic headless oneshot command
        cfg.hermes_desktop = false;
        let res_silent = dispatch_poke(&item, &cfg, true).await;
        assert!(!res_silent.command_preview.contains("--source desktop"));
        assert!(!res_silent.command_preview.contains("--in "));
        assert!(!res_silent.command_preview.contains("--create-if-missing"));
        assert!(res_silent
            .command_preview
            .contains("hermes -p boss chat --oneshot -m qwen4 -q"));

        // Verify OpenClaw & other harness command builders with model/args overrides
        for (ex, flag_check) in [
            ("openclaw", "openclaw agent"),
            ("claude-code", "claude --model"),
            ("codex", "codex exec"),
            ("gemini-cli", "gemini -m"),
            ("opencode", "opencode run"),
            ("pi", "pi --model"),
            ("antigravity", "agy chat"),
        ] {
            let mut hcfg = AttentionSection::default();
            hcfg.executor = ex.into();
            hcfg.executor_model = "test-model".into();
            hcfg.executor_args = "--fast".into();
            let (prog, args) = build_executor_command(&hcfg, "ping", Some("/tmp/repo")).unwrap();
            let joined = format!("{prog} {}", args.join(" "));
            assert!(joined.contains(flag_check), "expected {flag_check} in {joined}");
            assert!(joined.contains("--fast"), "expected --fast in {joined}");
        }

        let full_cfg = crate::config::LociraConfig::default();
        let disc = discover_harnesses(&full_cfg, Path::new("/tmp"));
        assert_eq!(disc["harnesses"].as_array().unwrap().len(), 10);
    }

    #[test]
    fn idle_detection_and_concurrency_scaling() {
        let base = std::env::temp_dir().join(format!("locira_idle_{}", uuid::Uuid::now_v7()));
        let hermes_dir = base.join(".hermes");
        std::fs::create_dir_all(&hermes_dir).unwrap();
        let cfg = AttentionSection::default();
        assert_eq!(effective_attention_concurrency(&cfg, true, false), 4);
        assert_eq!(effective_attention_concurrency(&cfg, false, false), 4);
        assert_eq!(effective_attention_concurrency(&cfg, true, true), 1);

        let mut custom = cfg.clone();
        custom.max_concurrent = 1;
        assert_eq!(effective_attention_concurrency(&custom, false, false), 1);
        assert_eq!(effective_attention_concurrency(&custom, true, false), 4);

        // Sleep running forces busy
        let (idle_sleep, msg_sleep) = detect_system_idle_with_load(&base, true, 0, 1000, Some(0.1));
        assert!(!idle_sleep);
        assert!(msg_sleep.contains("Sleep"));

        // Recent recall/MCP activity (< 60s) forces busy
        let (idle_act, msg_act) = detect_system_idle_with_load(&base, false, 970, 1000, Some(0.1));
        assert!(!idle_act);
        assert!(msg_act.contains("Recent recall"));

        // Gateway active_work non-null forces busy
        std::fs::write(
            hermes_dir.join("gateway_state.json"),
            r#"{"active_work": {"session": "x"}}"#,
        )
        .unwrap();
        let (idle_gw, msg_gw) = detect_system_idle_with_load(&base, false, 100, 1000, Some(0.1));
        assert!(!idle_gw);
        assert!(msg_gw.contains("Hermes gateway"));

        // Gateway active_work null + low load -> idle
        std::fs::write(hermes_dir.join("gateway_state.json"), r#"{"active_work": null}"#).unwrap();
        let (idle_ok, _) = detect_system_idle_with_load(&base, false, 100, 1000, Some(0.1));
        assert!(idle_ok);

        // High load forces busy
        let (idle_load, msg_load) =
            detect_system_idle_with_load(&base, false, 100, 1000, Some(9999.0));
        assert!(!idle_load);
        assert!(msg_load.contains("System busy"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn curiosity_guardrail_and_tail_error_excerpt() {
        let mut item = sample_item();
        item.kind = AttentionKind::CuriosityGap;
        let prompt = build_poke_prompt(&item, AutonomyLevel::Propose);
        assert!(prompt.contains("use your real research/dev tools freely"));
        assert!(prompt.contains("download docs, packages, or toolchains into /tmp"));
        assert!(prompt.contains("never retry blocked rm/cleanup commands"));
        assert!(prompt.contains("NEVER run raw SQLite queries or inserts"));
        assert!(prompt.contains("`memory_remember`"));
        assert!(prompt.contains("locira link"));
        assert!(prompt.contains("PARTIAL"));

        let targeted_prompt =
            build_poke_prompt_for_home(&item, AutonomyLevel::Propose, Some("/tmp/cad-brain"));
        assert!(targeted_prompt.contains("Target Brain Home: /tmp/cad-brain"));
        assert!(targeted_prompt.contains("--home \"/tmp/cad-brain\""));

        let mut cfg = AttentionSection::default();
        cfg.executor = "custom".into();
        // Emit >700 chars of prefix banner before failing with the true error at the tail.
        cfg.executor_cmd = "printf '%0.sX' {1..700}; echo ''; echo 'REAL_TAIL_FAILURE' >&2; exit 1".into();
        cfg.default_autonomy = "propose".into();
        let res = dispatch_poke_with_log(&item, &cfg, false, None).await;
        assert!(!res.launched);
        let err = res.error.unwrap_or_default();
        assert!(
            err.contains("REAL_TAIL_FAILURE"),
            "expected tail error to survive instead of prefix, got: {err}"
        );

        let mut env_cfg = AttentionSection::default();
        env_cfg.executor = "custom".into();
        env_cfg.executor_cmd = "printf '%s|%s' \"$LOCIRA_HOME_OVERRIDE\" \"$LOCIRA_PROJECT_ROOT_OVERRIDE\"".into();
        env_cfg.default_autonomy = "propose".into();
        let env_pairs = vec![
            ("LOCIRA_HOME_OVERRIDE".into(), "/tmp/override_lh".into()),
            ("LOCIRA_PROJECT_ROOT_OVERRIDE".into(), "/tmp/override_proj".into()),
        ];
        let env_res = dispatch_poke_with_log_and_env(&item, &env_cfg, false, None, Some(&env_pairs)).await;
        assert!(env_res.launched);
        assert!(
            env_res.output_excerpt.unwrap_or_default().contains("/tmp/override_lh|/tmp/override_proj"),
            "expected extra_env override values to propagate to spawned executor"
        );
    }

    #[test]
    fn hermes_yolo_flag_toggles_cleanly_without_duplication() {
        let mut cfg = AttentionSection::default();
        cfg.executor = "hermes".into();
        cfg.hermes_desktop = false;
        cfg.hermes_yolo = false;
        let (prog, args_off) =
            build_executor_command_with_title(&cfg, "hello", None, None).expect("command");
        assert_eq!(prog, "hermes");
        assert!(args_off.contains(&"--oneshot".to_string()));
        assert!(!args_off.contains(&"--yolo".to_string()));

        cfg.hermes_yolo = true;
        let (_, args_on) =
            build_executor_command_with_title(&cfg, "hello", None, None).expect("command");
        let oneshot_idx = args_on.iter().position(|a| a == "--oneshot").unwrap();
        assert_eq!(args_on.get(oneshot_idx + 1).map(String::as_str), Some("--yolo"));
        assert_eq!(args_on.iter().filter(|a| *a == "--yolo").count(), 1);

        cfg.executor_args = "--yolo --verbose".into();
        let (_, args_dedup) =
            build_executor_command_with_title(&cfg, "hello", None, None).expect("command");
        assert_eq!(args_dedup.iter().filter(|a| *a == "--yolo").count(), 1);
    }

    #[test]
    fn curiosity_diversity_and_topic_coverage_metrics() {
        assert!((curiosity_diversity_multiplier(0, 0.0) - 1.0).abs() < 1e-9);
        assert!((curiosity_diversity_multiplier(0, 0.15) - 1.0).abs() < 1e-9);
        let saturated = curiosity_diversity_multiplier(8, 0.50);
        assert!(saturated < 0.30 && saturated >= 0.20, "got {saturated}");

        let sparse_score = score_curiosity_gap_diverse(0.8, 0, 0.9, false, 0.62, 0, 0.10);
        let dense_score = score_curiosity_gap_diverse(0.8, 0, 0.9, false, 0.62, 5, 0.45);
        assert!(sparse_score > dense_score);
        assert!(sparse_score <= 0.62);

        let (e_empty, s_empty, top_empty) = compute_topic_coverage_metrics(&[]);
        assert!((e_empty - 1.0).abs() < 1e-9);
        assert!((s_empty - 0.0).abs() < 1e-9);
        assert!(top_empty.is_none());

        let (e_single, s_single, top_single) =
            compute_topic_coverage_metrics(&[("only".into(), 12)]);
        assert!((e_single - 0.0).abs() < 1e-9);
        assert!((s_single - 1.0).abs() < 1e-9);
        assert_eq!(top_single.as_deref(), Some("only"));

        let (e_bal, s_bal, top_bal) = compute_topic_coverage_metrics(&[
            ("a".into(), 10),
            ("b".into(), 10),
            ("c".into(), 10),
            ("d".into(), 10),
        ]);
        assert!((e_bal - 1.0).abs() < 1e-6);
        assert!((s_bal - 0.25).abs() < 1e-9);
        assert_eq!(top_bal.as_deref(), Some("a"));

        let (e_skew, s_skew, top_skew) = compute_topic_coverage_metrics(&[
            ("maillard".into(), 42),
            ("safety".into(), 6),
            ("knife".into(), 6),
            ("emulsion".into(), 6),
        ]);
        assert!(e_skew < 0.70, "expected low entropy, got {e_skew}");
        assert!((s_skew - 0.70).abs() < 1e-9);
        assert_eq!(top_skew.as_deref(), Some("maillard"));
    }
}
