use crate::attention::parse_due_date;
use crate::config::{AmbientSection, SleepSection};
use crate::scrubber::scrub_secrets;
use crate::sleep_llm::{
    distill_ambient_window, rewrite_ambient_card_offline, strip_raw_internal_ids,
};
use crate::types::{AmbientExtraction, BrainRegion, ItemKind};
use chrono::Utc;
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const DEFAULT_MAX_CARD_CHARS: usize = 1020;

static MD_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\(((?:https?://|www\.)[^)\s]+)\)").unwrap());

// Keep bracketed redaction tokens like [REDACTED_SECRET:URL_TOKEN] inside URLs intact.
static URL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:https?://|www\.)[^\s)<>]+").unwrap());

// Leading-delimiter capture avoids lookbehind (not supported by Rust's regex crate)
// while keeping code indexing like `fetchone()[0]` or `arr[1]` untouched.
static CITATION_BRACKET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|[\s,.;:!?(\-])(?:\[\d+(?:\s*,\s*\d+)*\])+").unwrap());

static POINTER_PHRASE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:check (?:the )?(?:(?:official|fcc|part 97|online)\s+)?(?:docs?|documentation|manual|chart|table|band plan|reference|guide|wiki(?: page)?)|refer to (?:the |a )?(?:(?:official|fcc|part 97|online)\s+)?(?:docs?|documentation|manual|chart|table|band plan|reference|guide|wiki(?: page)?|official)|consult (?:the |a )?(?:(?:official|fcc|part 97|online)\s+)?(?:docs?|documentation|manual|chart|table|band plan|reference|guide|wiki(?: page)?|official)|look up (?:the |a )?(?:(?:official|fcc|part 97|online)\s+)?(?:docs?|documentation|manual|chart|table|band plan|reference|guide|wiki(?: page)?|value|entry|spec)?|see (?:the )?(?:(?:official|fcc|part 97|online)\s+)?(?:chart|band plan|documentation|docs?|manual|reference|wiki(?: page)?|link|website)|visit (?:the )?(?:(?:official|online)\s+)?(?:website|site|docs?|documentation|wiki(?: page)?|link|url)|read (?:the )?(?:(?:official|online)\s+)?(?:docs?|documentation|manual|wiki(?: page)?|guide))\b",
    )
    .unwrap()
});

static HOLLOW_URL_STUB_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|\b)(?:for (?:more )?(?:info|details|usage|options|flags|help)[\s,:]*|(?:see|check|refer to|consult|visit|read(?: more)?(?: at)?|more info(?: at)?|details(?: at)?|source|reference)\s*:?\s*(?:at\s+)?)(?:\[[^\]]+\]\()?(?:https?://|www\.)",
    )
    .unwrap()
});

static BOILERPLATE_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|\s|\n)(?:TRIGGER|FAILURE|FIX|VERIFY|ROOT CAUSE|AVOID)\s*:\s*")
        .unwrap()
});

static EMPTY_PARENS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|\s)\(\s*[,;:\-]*\s*\)").unwrap());

static BARE_POINTER_SENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:see|refer to|visit|consult|check)\b[^=`:{}]*$").unwrap()
});

static SPACED_PUNCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+([,.;:!?])").unwrap());

static MULTI_PUNCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([,;:])\s*[.,;:]+").unwrap());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmbientSignalKind {
    Correction,
    ToolLookup,
    Decision,
    Deadline,
}

impl AmbientSignalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Correction => "correction",
            Self::ToolLookup => "tool_lookup",
            Self::Decision => "decision",
            Self::Deadline => "deadline",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TranscriptTurn {
    pub role: String,
    pub text: String,
    pub tool_names: Vec<String>,
    pub had_error: bool,
}

#[derive(Debug, Clone)]
pub struct SignalWindow {
    pub kind: AmbientSignalKind,
    pub turns: Vec<TranscriptTurn>,
    pub scrubbed_text: String,
    pub salience: f64,
    pub due_at: Option<i64>,
}

/// Discover readable local agent transcript files under `home_dir` for enabled agents,
/// honoring `exclude_paths`. Never traverses `.locira` or hidden secret folders.
pub fn discover_transcript_files(
    home_dir: &Path,
    sources: &[String],
    exclude_paths: &[String],
) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let enabled: HashSet<String> = sources
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();

    let mut candidates: Vec<(&str, PathBuf, &[&str])> = vec![
        ("claude-code", home_dir.join(".claude/projects"), &["jsonl"]),
        ("codex", home_dir.join(".codex/sessions"), &["jsonl"]),
        ("gemini-cli", home_dir.join(".gemini/tmp"), &["json"]),
        (
            "opencode",
            home_dir.join(".local/share/opencode"),
            &["json", "jsonl"],
        ),
        (
            "hermes",
            home_dir.join(".hermes/sessions"),
            &["jsonl", "json"],
        ),
        ("pi", home_dir.join(".pi"), &["jsonl", "json"]),
        (
            "antigravity",
            home_dir.join(".gemini/antigravity/brain"),
            &["jsonl", "json"],
        ),
        ("openclaw", home_dir.join(".openclaw"), &["jsonl", "json"]),
        (
            "callosa",
            home_dir.join(".local/share/callosa/transcripts"),
            &["jsonl", "json"],
        ),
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

/// Collect `.jsonl` / `.json` transcript files directly inside a flat directory
/// (used when `locira watch --path <dir>` points at a transcript folder rather than a home dir).
pub fn collect_transcript_files_in_dir(
    dir: &Path,
    agent: &str,
    exclude_paths: &[String],
) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    if dir.exists() {
        collect_matching_files(dir, agent, &["jsonl", "json"], exclude_paths, &mut found, 0);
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
        if path_str.contains("/.locira") || path_str.contains("\\.locira") {
            continue;
        }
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

/// Returns true if `url` points to a loopback/LAN/private IP, local hostname, or explicit port.
pub fn is_local_or_lan_url(url: &str) -> bool {
    let trimmed = url
        .trim()
        .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?'));
    let after_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = after_scheme
        .split(&['/', '?', '#'][..])
        .next()
        .unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    if host_port.is_empty() {
        return false;
    }

    // Handle IPv6 bracketed hosts like [::1]:8080
    let (host, has_port) = if host_port.starts_with('[') {
        if let Some((bracketed, rest)) = host_port.split_once(']') {
            let port_ok = rest
                .strip_prefix(':')
                .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
            (bracketed.trim_start_matches('['), port_ok)
        } else {
            (host_port, false)
        }
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) {
            (h, true)
        } else {
            (host_port, false)
        }
    } else {
        (host_port, false)
    };

    if has_port {
        return true;
    }

    let h_low = host.to_ascii_lowercase();
    if h_low == "localhost"
        || h_low == "::1"
        || h_low.ends_with(".local")
        || h_low.ends_with(".lan")
        || h_low.ends_with(".internal")
        || h_low.ends_with(".home")
        || h_low.ends_with(".home.arpa")
    {
        return true;
    }

    // RFC 1918 & loopback IPv4 check
    let octets: Vec<&str> = h_low.split('.').collect();
    if octets.len() == 4 {
        if let (Ok(a), Ok(b), Ok(_c), Ok(_d)) = (
            octets[0].parse::<u8>(),
            octets[1].parse::<u8>(),
            octets[2].parse::<u8>(),
            octets[3].parse::<u8>(),
        ) {
            return a == 127 || a == 10 || (a == 192 && b == 168) || (a == 172 && (16..=31).contains(&b));
        }
    }
    false
}

fn has_operational_service_context(sentence: &str) -> bool {
    let low = sentence.to_ascii_lowercase();
    const CUES: &[&str] = &[
        "runs at",
        "listens on",
        "listening on",
        "hosted at",
        "endpoint",
        "dashboard",
        "api",
        "portal",
        " ui ",
        "web ui",
        "service",
        "server",
        "feed",
        "status",
        "proxmox",
        "home assistant",
        "nas",
        "grafana",
        "switchgear",
    ];
    CUES.iter().any(|c| low.contains(c))
}

fn is_hollow_url_sentence(sentence: &str) -> bool {
    let has_url = URL_RE.is_match(sentence) || MD_LINK_RE.is_match(sentence);
    if !has_url {
        return false;
    }
    if POINTER_PHRASE_RE.is_match(sentence) {
        return true;
    }
    let has_local_endpoint = URL_RE
        .find_iter(sentence)
        .any(|m| is_local_or_lan_url(m.as_str()));
    if HOLLOW_URL_STUB_RE.is_match(sentence) {
        if has_local_endpoint && has_operational_service_context(sentence) {
            return false;
        }
        return true;
    }
    // Reject bare unexplained link dumps (< 2 descriptive non-URL words).
    let without_md = MD_LINK_RE.replace_all(sentence, "$1");
    let without_urls = URL_RE.replace_all(&without_md, "");
    let desc_words = without_urls
        .split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_alphanumeric()))
        .count();
    desc_words < 2
}

/// Returns true if `text` contains standalone citation brackets (`[1]`), hollow knowledge-pointer
/// phrases (`"check the docs"`, `"refer to the FCC chart"`, `"see the wiki page"`), or hollow
/// URL stubs. Preserves actionable operational links, local/LAN endpoints (with descriptions),
/// and code indexing like `fetchone()[0]`.
pub fn contains_pointer(text: &str) -> bool {
    if CITATION_BRACKET_RE.is_match(text) || POINTER_PHRASE_RE.is_match(text) {
        return true;
    }
    split_sentences(text)
        .iter()
        .any(|sent| is_hollow_url_sentence(sent))
}

/// Strip boilerplate section labels (`TRIGGER:`, `FAILURE:`, `FIX:`, `VERIFY:`, etc.)
/// and raw internal `#123` ID references so Callosa's Tier-2 filter accepts natural prose.
pub fn strip_boilerplate_labels(text: &str) -> String {
    let without_labels = BOILERPLATE_PREFIX_RE.replace_all(text, " ");
    strip_raw_internal_ids(&without_labels)
}

/// Strip citation brackets and hollow knowledge pointers/stubs while preserving:
/// - concrete offline facts, commands, flags, numbers, formulas, and `fetchone()[0]`
/// - actionable operational links and local/LAN endpoints paired with descriptions.
pub fn sanitize_anti_pointer(text: &str) -> String {
    // Always strip standalone citation brackets [1], [2, 3] (preserving code like fetchone()[0]).
    let no_cites = CITATION_BRACKET_RE.replace_all(text, "$1");

    let mut kept_sentences: Vec<String> = Vec::new();
    for raw_sent in split_sentences(&no_cites) {
        let s = raw_sent.trim();
        if s.is_empty() {
            continue;
        }
        let is_phrase_ptr = POINTER_PHRASE_RE.is_match(s);
        let is_hollow_url = is_hollow_url_sentence(s);

        if is_phrase_ptr || is_hollow_url {
            let no_md = MD_LINK_RE.replace_all(s, "$1");
            let no_urls = URL_RE.replace_all(&no_md, "");
            let no_phrases = POINTER_PHRASE_RE.replace_all(&no_urls, "").into_owned();
            let cleaned = normalize_punctuation(&no_phrases);
            // Keep only if substantial concrete offline content remains after dropping the stub.
            if cleaned.split_whitespace().count() >= 5
                && has_concrete_anchor(&cleaned)
                && !BARE_POINTER_SENT_RE.is_match(&cleaned)
            {
                kept_sentences.push(cleaned);
            }
        } else {
            // Preserve actionable operational links & local/LAN endpoints intact.
            let rendered = MD_LINK_RE.replace_all(s, "$1 ($2)").into_owned();
            let cleaned = normalize_punctuation(&rendered);
            if !cleaned.is_empty() {
                kept_sentences.push(cleaned);
            }
        }
    }
    let joined = kept_sentences.join(" ");
    normalize_punctuation(&joined)
}

fn split_sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\n' {
            let seg: String = chars[start..i].iter().collect();
            if !seg.trim().is_empty() {
                out.push(seg);
            }
            start = i + 1;
            i += 1;
            continue;
        }
        if matches!(ch, '.' | '!' | '?') {
            let is_decimal = ch == '.'
                && i > 0
                && i + 1 < chars.len()
                && chars[i - 1].is_ascii_digit()
                && chars[i + 1].is_ascii_digit();
            let followed_by_boundary = i + 1 == chars.len() || chars[i + 1].is_whitespace();
            if !is_decimal && followed_by_boundary {
                let seg: String = chars[start..=i].iter().collect();
                if !seg.trim().is_empty() {
                    out.push(seg);
                }
                start = i + 1;
            }
        }
        i += 1;
    }
    if start < chars.len() {
        let seg: String = chars[start..].iter().collect();
        if !seg.trim().is_empty() {
            out.push(seg);
        }
    }
    out
}

fn normalize_punctuation(s: &str) -> String {
    let s1 = EMPTY_PARENS_RE.replace_all(s, "$1");
    let s2 = SPACED_PUNCT_RE.replace_all(&s1, "$1");
    let s3 = MULTI_PUNCT_RE.replace_all(&s2, "$1");
    let collapsed = s3.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '-'))
        .trim()
        .to_string()
}

fn has_concrete_anchor(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
        || s.contains('`')
        || s.contains('=')
        || s.contains("--")
        || s.contains('/')
        || s.contains('_')
        || s.contains("()")
}

/// Collapse whitespace and trim cleanly at a UTF-8-safe sentence boundary <= `max_chars`.
pub fn trim_to_sentence_boundary(text: &str, max_chars: usize) -> String {
    let max_c = max_chars.max(40);
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_c {
        return collapsed;
    }

    let char_offsets: Vec<(usize, char)> = collapsed.char_indices().collect();
    let cutoff_char = max_c.min(char_offsets.len());
    let min_sentence_char = max_c / 2;

    // Look backward for the last clean sentence boundary inside [min_sentence_char, max_c]
    let mut best_end_byte: Option<usize> = None;
    for idx in (min_sentence_char..cutoff_char).rev() {
        let (byte_pos, ch) = char_offsets[idx];
        if !matches!(ch, '.' | '!' | '?') {
            continue;
        }
        let is_decimal = ch == '.'
            && idx > 0
            && idx + 1 < char_offsets.len()
            && char_offsets[idx - 1].1.is_ascii_digit()
            && char_offsets[idx + 1].1.is_ascii_digit();
        if is_decimal {
            continue;
        }
        let at_end_or_space =
            idx + 1 == char_offsets.len() || char_offsets[idx + 1].1.is_whitespace();
        if at_end_or_space {
            best_end_byte = Some(byte_pos + ch.len_utf8());
            break;
        }
    }

    if let Some(end_b) = best_end_byte {
        let trimmed = collapsed[..end_b].trim();
        if trimmed.chars().count() <= max_c {
            return trimmed.to_string();
        }
    }

    // Fallback: cut at the last whitespace within `max_c - 1` chars and append '.'
    let limit = max_c.saturating_sub(1);
    let mut last_space_byte: Option<usize> = None;
    for &(byte_pos, ch) in char_offsets.iter().take(limit) {
        if ch.is_whitespace() {
            last_space_byte = Some(byte_pos);
        }
    }
    let slice = if let Some(sb) = last_space_byte {
        collapsed[..sb].trim_end_matches(|c: char| matches!(c, ',' | ';' | ':' | '-'))
    } else {
        let end_b = char_offsets
            .get(limit)
            .map(|&(b, _)| b)
            .unwrap_or(collapsed.len());
        &collapsed[..end_b]
    };
    let mut out = slice.trim().to_string();
    if !out.ends_with(['.', '!', '?']) && out.chars().count() < max_c {
        out.push('.');
    }
    out
}

fn is_severe_hazard(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    const SEVERE_CUES: &[&str] = &[
        "data loss",
        "corrupt",
        "silently ignored",
        "silently fails",
        "silently drops",
        "footgun",
        "fatal",
        "deadlock",
        "security",
        "vulnerability",
        "overwrite",
        "drop table",
        "rm -rf",
        "unbounded",
        "timeout cliff",
        "memory leak",
        "leak",
        "panic",
        "catastrophic",
        "never commit",
        "production outage",
        "credential",
        "secret exposure",
    ];
    SEVERE_CUES.iter().any(|cue| low.contains(cue))
}

fn has_rule_or_command_signal(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    text.contains("--")
        || text.contains('=')
        || text.contains(">=")
        || text.contains("<=")
        || text.contains('%')
        || text.contains("://")
        || low.contains("127.0.0.1")
        || low.contains("192.168.")
        || low.contains("localhost")
        || low.contains("pragma ")
        || low.contains("cargo ")
        || low.contains("git ")
        || low.contains("sqlite3")
        || low.contains("always ")
        || low.contains("never ")
        || low.contains("must ")
        || low.contains("do not ")
        || low.contains("don't ")
        || low.contains("use ")
        || low.contains("set ")
        || low.contains("run ")
        || low.contains("instead")
        || low.contains("mhz")
        || low.contains("khz")
        || low.contains(" ms")
        || low.contains("mmhg")
}

/// Smart brain region routing preventing bulk `amygdala` inflation:
/// - `Deadline` -> `(Comet, Pfc)`
/// - `Amygdala` (`Warning`) strictly only when severe hazard/footgun cues are present
/// - `Pfc` (`Rule` / `Decision`) for exact rules, commands, flags, formulas, thresholds, verified fixes
/// - `Neocortex` (`Fact`) for concepts, mechanisms, and explanatory lookups
pub fn route_ambient_region(
    kind_hint: Option<&str>,
    signal_kind: AmbientSignalKind,
    llm_region: Option<&str>,
    title: &str,
    content: &str,
) -> (ItemKind, BrainRegion) {
    if signal_kind == AmbientSignalKind::Deadline {
        return (ItemKind::Comet, BrainRegion::Pfc);
    }

    let combined = format!("{title} {content}");
    let severe = is_severe_hazard(&combined);
    let llm_reg = llm_region.map(|s| s.trim().to_ascii_lowercase());
    let kh = kind_hint.map(|s| s.trim().to_ascii_lowercase());

    // Reserve amygdala strictly for genuine high-severity footguns/data-loss/silent traps.
    if severe
        && (llm_reg.as_deref() == Some("amygdala")
            || kh.as_deref() == Some("warning")
            || combined.to_ascii_lowercase().contains("data loss")
            || combined.to_ascii_lowercase().contains("rm -rf")
            || combined.to_ascii_lowercase().contains("drop table")
            || combined.to_ascii_lowercase().contains("silently ignored"))
    {
        return (ItemKind::Warning, BrainRegion::Amygdala);
    }

    // Downgrade over-eager LLM `amygdala` suggestions on ordinary rules/facts to `pfc`.
    if llm_reg.as_deref() == Some("amygdala") || kh.as_deref() == Some("warning") {
        return (ItemKind::Rule, BrainRegion::Pfc);
    }

    if signal_kind == AmbientSignalKind::Decision || kh.as_deref() == Some("decision") {
        return (ItemKind::Decision, BrainRegion::Pfc);
    }

    if llm_reg.as_deref() == Some("neocortex") || kh.as_deref() == Some("fact") {
        if signal_kind == AmbientSignalKind::Correction && has_rule_or_command_signal(&combined) {
            return (ItemKind::Rule, BrainRegion::Pfc);
        }
        return (ItemKind::Fact, BrainRegion::Neocortex);
    }

    if signal_kind == AmbientSignalKind::Correction
        || llm_reg.as_deref() == Some("pfc")
        || kh.as_deref() == Some("rule")
        || has_rule_or_command_signal(&combined)
    {
        return (ItemKind::Rule, BrainRegion::Pfc);
    }

    (ItemKind::Fact, BrainRegion::Neocortex)
}

fn is_locira_noise(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    low.contains("[locira ")
        || low.contains("locira_home")
        || low.contains("brain.db")
        || low.contains("hermes-gateway")
        || low.contains("probe: target")
        || low.contains("research objective:")
}

fn is_small_talk(text: &str) -> bool {
    let clean = text
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace())
        .to_ascii_lowercase();
    if clean.is_empty() {
        return true;
    }
    const EXACT_FILLER: &[&str] = &[
        "hi",
        "hello",
        "hey",
        "thanks",
        "thank you",
        "thx",
        "ok",
        "okay",
        "cool",
        "great",
        "awesome",
        "nice",
        "sounds good",
        "got it",
        "sure",
        "yes",
        "no",
        "yep",
        "nope",
        "done",
        "lgtm",
        "good morning",
        "good afternoon",
        "good evening",
        "bye",
        "goodbye",
        "youre welcome",
        "you are welcome",
        "no problem",
        "np",
        "perfect",
        "makes sense",
        "understood",
        "roger",
        "copy that",
    ];
    if EXACT_FILLER.contains(&clean.as_str()) {
        return true;
    }
    let words: Vec<&str> = clean.split_whitespace().collect();
    if words.len() <= 5
        && !has_concrete_anchor(text)
        && words.iter().all(|w| {
            matches!(
                *w,
                "hi" | "hello"
                    | "hey"
                    | "thanks"
                    | "thank"
                    | "you"
                    | "so"
                    | "much"
                    | "ok"
                    | "okay"
                    | "great"
                    | "awesome"
                    | "nice"
                    | "sounds"
                    | "good"
                    | "got"
                    | "it"
                    | "sure"
                    | "yes"
                    | "yep"
                    | "cool"
                    | "happy"
                    | "to"
                    | "help"
                    | "let"
                    | "me"
                    | "know"
                    | "if"
                    | "need"
                    | "anything"
                    | "else"
                    | "have"
                    | "a"
                    | "day"
                    | "bye"
                    | "looks"
                    | "all"
                    | "set"
                    | "welcome"
            )
        })
    {
        return true;
    }
    false
}

fn is_lookup_tool_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    const TOOLS: &[&str] = &[
        "search_web",
        "web_search",
        "websearch",
        "web_fetch",
        "webfetch",
        "fetch",
        "curl",
        "read_file",
        "read",
        "view_file",
        "grep",
        "rg",
        "ripgrep",
        "find_by_name",
        "glob",
        "read_url",
        "browse",
        "navigate",
        "docs",
        "man",
        "inspect",
        "cat",
        "ls",
    ];
    TOOLS.iter().any(|t| low == *t || low.ends_with(&format!("__{t}")))
}

fn is_error_text(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    const ERR_CUES: &[&str] = &[
        "exit code",
        "error[",
        "traceback",
        "panic:",
        "panicked at",
        "failed",
        "command not found",
        "permission denied",
        "assertion failed",
        "syntax error",
        "connection refused",
        "status 4",
        "status 5",
        "silently ignored",
        "errno",
        "exception:",
        "cannot find",
        "no such file",
        "undefined reference",
    ];
    ERR_CUES.iter().any(|c| low.contains(c))
}

fn is_resolution_text(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    const FIX_CUES: &[&str] = &[
        "fixed",
        "resolved",
        "works now",
        "passed",
        "test result: ok",
        "root cause",
        "the fix",
        "fix:",
        "switched to",
        "instead",
        "changed",
        "set ",
        "run ",
        "use ",
        "because ",
        "connect with",
        "pass ",
        "add ",
    ];
    FIX_CUES.iter().any(|c| low.contains(c))
}

fn is_user_correction_text(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    const CORR_CUES: &[&str] = &[
        "no, ",
        "actually",
        "that's wrong",
        "that is wrong",
        "don't ",
        "do not ",
        "instead of",
        "instead use",
        "not like that",
        "you missed",
        "you forgot",
        "wrong flag",
        "wrong port",
        "wrong command",
        "incorrect",
        "stop using",
        "never ",
        "always ",
        "must use ",
        "must ",
        "correction:",
    ];
    CORR_CUES.iter().any(|c| low.contains(c))
}

fn is_discovery_text(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    const DISC_CUES: &[&str] = &[
        "according to",
        "found in ",
        "turns out",
        "discovered that",
        "documentation shows",
        "the config requires",
        "the default is",
        "requires flag",
        "formula is",
        "works by",
        "spec says",
    ];
    DISC_CUES.iter().any(|c| low.contains(c))
}

fn is_decision_text(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    low.contains("decided to ")
        || low.contains("we switched to ")
        || low.contains("switch to ")
        || low.contains("architecture:")
        || low.contains("rule:")
}

fn is_deadline_text(role: &str, text: &str, now_ts: i64) -> (bool, Option<i64>) {
    let low = text.to_ascii_lowercase();
    if low.contains("how can i help") || low.contains("how may i help") || low.contains("what can i help") {
        return (false, None);
    }
    let has_explicit_cue = low.contains("remind me")
        || low.contains("deadline")
        || low.contains("todo:")
        || low.contains("due ")
        || low.contains("due:")
        || low.contains("schedule")
        || low.contains("appointment")
        || low.contains("don't forget")
        || low.contains("remember to")
        || low.contains("need to")
        || low.contains("follow up")
        || low.contains("tomorrow")
        || low.contains("next week")
        || low.contains("next month")
        || low.contains("by monday")
        || low.contains("by tuesday")
        || low.contains("by wednesday")
        || low.contains("by thursday")
        || low.contains("by friday");
    let due_at = parse_due_date(text, now_ts);
    if has_explicit_cue {
        return (true, due_at);
    }
    if role == "user" && due_at.is_some() && !low.trim_end().ends_with('?') {
        return (true, due_at);
    }
    (false, None)
}

fn looks_like_raw_dump(text: &str) -> bool {
    let line_count = text.lines().count();
    let avg_len = if line_count > 0 {
        text.len() / line_count
    } else {
        text.len()
    };
    if line_count >= 12 && avg_len < 120 {
        let log_lines = text
            .lines()
            .filter(|l| {
                let lt = l.trim();
                lt.starts_with('[')
                    || lt.starts_with("at ")
                    || lt.starts_with("DEBUG")
                    || lt.starts_with("INFO")
                    || lt.starts_with("TRACE")
                    || lt.starts_with("WARN")
                    || lt.starts_with("    at ")
                    || lt.chars().take(4).all(|c| c.is_ascii_digit())
            })
            .count();
        if log_lines * 2 >= line_count {
            return true;
        }
    }
    text.len() > 2500 && !is_resolution_text(text) && !is_discovery_text(text)
}

/// Stage 1: Parse JSON documents, JSONL lines, or plain text into turns,
/// scrubbing secrets STRICTLY FIRST on every string before anything else touches it.
pub fn parse_transcript_turns(raw_chunk: &str) -> Vec<TranscriptTurn> {
    let trimmed = raw_chunk.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    // Try full-document JSON first (for `.json` transcripts containing arrays of turns/messages).
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            if let Some(arr) = val.as_array() {
                let turns: Vec<TranscriptTurn> = arr.iter().filter_map(turn_from_json).collect();
                if !turns.is_empty() {
                    return turns;
                }
            }
            for key in ["messages", "turns", "history", "events"] {
                if let Some(arr) = val.get(key).and_then(|v| v.as_array()) {
                    let turns: Vec<TranscriptTurn> =
                        arr.iter().filter_map(turn_from_json).collect();
                    if !turns.is_empty() {
                        return turns;
                    }
                }
            }
            if let Some(t) = turn_from_json(&val) {
                return vec![t];
            }
        }
    }

    // Otherwise parse line-by-line (JSONL or plain text).
    let mut turns = Vec::new();
    for line in raw_chunk.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with('{') {
            if let Ok(val) = serde_json::from_str::<Value>(t) {
                if let Some(turn) = turn_from_json(&val) {
                    turns.push(turn);
                    continue;
                }
            }
        }

        // Plain-text turn with optional role prefix (User: / Assistant: / Tool:)
        let scrubbed_line = scrub_secrets(t);
        if is_locira_noise(&scrubbed_line) {
            continue;
        }
        let low = scrubbed_line.to_ascii_lowercase();
        let (role, body) = if let Some(rest) = strip_role_prefix(&scrubbed_line, "user:") {
            ("user", rest)
        } else if let Some(rest) = strip_role_prefix(&scrubbed_line, "assistant:") {
            ("assistant", rest)
        } else if let Some(rest) = strip_role_prefix(&scrubbed_line, "tool:") {
            ("tool", rest)
        } else if let Some(rest) = strip_role_prefix(&scrubbed_line, "system:") {
            ("system", rest)
        } else {
            ("user", scrubbed_line.as_str())
        };
        let had_error = role == "tool" && is_error_text(body) || low.contains("exit code ");
        let mut tool_names = Vec::new();
        if role == "tool" {
            tool_names.push("tool".to_string());
        }
        if !body.trim().is_empty() {
            turns.push(TranscriptTurn {
                role: role.to_string(),
                text: body.trim().to_string(),
                tool_names,
                had_error,
            });
        }
    }

    turns
}

fn strip_role_prefix<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(s[prefix.len()..].trim())
    } else {
        None
    }
}

fn turn_from_json(val: &Value) -> Option<TranscriptTurn> {
    let mut role = val
        .get("role")
        .or_else(|| val.get("type"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            val.get("message")
                .and_then(|m| m.get("role"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("user")
        .trim()
        .to_ascii_lowercase();

    if role == "human" {
        role = "user".to_string();
    } else if role == "model" || role == "ai" {
        role = "assistant".to_string();
    } else if role == "tool_result" || role == "function" {
        role = "tool".to_string();
    }

    let mut parts: Vec<String> = Vec::new();
    let mut tool_names: Vec<String> = Vec::new();
    let mut had_error = val
        .get("is_error")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || val
            .get("exit_code")
            .and_then(|v| v.as_i64())
            .is_some_and(|c| c != 0)
        || val
            .get("error")
            .is_some_and(|v| !v.is_null() && v.as_str() != Some(""));

    if let Some(name) = val
        .get("tool")
        .or_else(|| val.get("tool_name"))
        .or_else(|| val.get("name"))
        .and_then(|v| v.as_str())
    {
        let tn = name.trim().to_string();
        if !tn.is_empty() {
            tool_names.push(tn);
        }
    }

    if let Some(tc_arr) = val.get("tool_calls").and_then(|v| v.as_array()) {
        for tc in tc_arr {
            if let Some(name) = tc
                .get("name")
                .or_else(|| tc.get("function").and_then(|f| f.get("name")))
                .and_then(|v| v.as_str())
            {
                let tn = name.trim().to_string();
                if !tn.is_empty() {
                    tool_names.push(tn);
                }
            }
        }
    }

    for key in ["content", "text", "message", "summary", "prompt", "output"] {
        if let Some(s) = val.get(key).and_then(|v| v.as_str()) {
            let clean = scrub_secrets(s);
            if !clean.trim().is_empty() {
                parts.push(clean);
            }
        }
    }

    // Claude Code / Anthropic structured message.content[] blocks
    let content_arr = val
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_array())
        .or_else(|| val.get("content").and_then(|c| c.as_array()));
    if let Some(arr) = content_arr {
        for part in arr {
            let ptype = part
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("text")
                .to_ascii_lowercase();
            match ptype.as_str() {
                "tool_use" => {
                    if let Some(name) = part.get("name").and_then(|v| v.as_str()) {
                        tool_names.push(name.trim().to_string());
                    }
                    if let Some(inp) = part.get("input") {
                        if let Some(q) = inp
                            .get("query")
                            .or_else(|| inp.get("command"))
                            .or_else(|| inp.get("path"))
                            .and_then(|v| v.as_str())
                        {
                            let clean = scrub_secrets(q);
                            if !clean.trim().is_empty() {
                                parts.push(clean);
                            }
                        }
                    }
                }
                "tool_result" => {
                    if part
                        .get("is_error")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        had_error = true;
                    }
                    if let Some(s) = part.get("content").and_then(|v| v.as_str()) {
                        let clean = scrub_secrets(s);
                        if !clean.trim().is_empty() {
                            parts.push(clean);
                        }
                    } else if let Some(inner) = part.get("content").and_then(|v| v.as_array()) {
                        for sub in inner {
                            if let Some(s) = sub.get("text").and_then(|v| v.as_str()) {
                                let clean = scrub_secrets(s);
                                if !clean.trim().is_empty() {
                                    parts.push(clean);
                                }
                            }
                        }
                    }
                }
                _ => {
                    if let Some(s) = part.get("text").and_then(|v| v.as_str()) {
                        let clean = scrub_secrets(s);
                        if !clean.trim().is_empty() {
                            parts.push(clean);
                        }
                    }
                }
            }
        }
    }

    if let Some(err_s) = val.get("error").and_then(|v| v.as_str()) {
        let clean = scrub_secrets(err_s);
        if !clean.trim().is_empty() {
            parts.push(clean);
            had_error = true;
        }
    }

    if parts.is_empty() && tool_names.is_empty() {
        return None;
    }

    let joined = parts.join("\n");
    // Final secret-scrub safety pass before returning turn
    let scrubbed = scrub_secrets(&joined);
    if is_locira_noise(&scrubbed) {
        return None;
    }
    if !had_error && (role == "tool" || !tool_names.is_empty()) && is_error_text(&scrubbed) {
        had_error = true;
    }

    Some(TranscriptTurn {
        role,
        text: scrubbed,
        tool_names,
        had_error,
    })
}

fn format_window_text(turns: &[TranscriptTurn]) -> String {
    turns
        .iter()
        .map(|t| {
            let tool_tag = if !t.tool_names.is_empty() {
                format!(" [tools: {}]", t.tool_names.join(", "))
            } else {
                String::new()
            };
            let err_tag = if t.had_error { " [ERROR]" } else { "" };
            let snippet = if t.text.chars().count() > 1400 {
                let end_b = t
                    .text
                    .char_indices()
                    .nth(1400)
                    .map(|(b, _)| b)
                    .unwrap_or(t.text.len());
                format!("{}...", &t.text[..end_b])
            } else {
                t.text.clone()
            };
            format!("{}{}{}: {}", t.role, tool_tag, err_tag, snippet)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Stage 2: Detect high-signal turn windows (`M4` corrections/error->fix, `M10` external lookups/discoveries,
/// explicit decisions, and deadlines), skipping small talk and raw transcript dumps.
pub fn detect_signal_windows(
    turns: &[TranscriptTurn],
    ambient_cfg: &AmbientSection,
    now_ts: i64,
) -> Vec<SignalWindow> {
    let mut windows = Vec::new();
    let mut i = 0;

    while i < turns.len() {
        let cur = &turns[i];
        let trimmed = cur.text.trim();
        if (trimmed.is_empty() && cur.tool_names.is_empty())
            || is_locira_noise(trimmed)
            || is_small_talk(trimmed)
        {
            i += 1;
            continue;
        }

        // 1. Deadline / Poke (always keep as a crisp single-turn window)
        let (is_dl, due_at) = is_deadline_text(&cur.role, trimmed, now_ts);
        if is_dl && !cur.had_error && cur.tool_names.is_empty() {
            windows.push(SignalWindow {
                kind: AmbientSignalKind::Deadline,
                turns: vec![cur.clone()],
                scrubbed_text: format_window_text(std::slice::from_ref(cur)),
                salience: 0.75,
                due_at,
            });
            i += 1;
            continue;
        }

        // 2. M4: Error -> Fix window (2..=6 turns)
        if ambient_cfg.capture_corrections && (cur.had_error || is_error_text(trimmed)) {
            let max_end = (i + 6).min(turns.len());
            let mut end = i + 1;
            let mut found_fix = false;
            while end < max_end {
                let next = &turns[end];
                if !next.had_error
                    && next.role == "assistant"
                    && !is_small_talk(&next.text)
                    && next.text.trim().len() >= 18
                    && is_resolution_text(&next.text)
                {
                    found_fix = true;
                    end += 1;
                    break;
                }
                if !next.had_error
                    && next.role == "user"
                    && is_user_correction_text(&next.text)
                    && next.text.trim().len() >= 18
                {
                    found_fix = true;
                    end += 1;
                    break;
                }
                if next.role == "user" && !is_user_correction_text(&next.text) {
                    break;
                }
                end += 1;
            }
            if found_fix {
                let slice = &turns[i..end];
                windows.push(SignalWindow {
                    kind: AmbientSignalKind::Correction,
                    turns: slice.to_vec(),
                    scrubbed_text: format_window_text(slice),
                    salience: 0.90,
                    due_at: None,
                });
                i = end;
                continue;
            }
        }

        // 3. M4: Direct user correction / directive (single turn, or paired with assistant ack/synthesis)
        if ambient_cfg.capture_corrections
            && cur.role == "user"
            && trimmed.len() >= 14
            && is_user_correction_text(trimmed)
        {
            let mut slice_end = i + 1;
            if slice_end < turns.len()
                && turns[slice_end].role == "assistant"
                && !is_small_talk(&turns[slice_end].text)
                && !is_error_text(&turns[slice_end].text)
                && is_resolution_text(&turns[slice_end].text)
                && turns[slice_end].text.len() <= 1200
            {
                slice_end += 1;
            }
            let slice = &turns[i..slice_end];
            windows.push(SignalWindow {
                kind: AmbientSignalKind::Correction,
                turns: slice.to_vec(),
                scrubbed_text: format_window_text(slice),
                salience: 0.85,
                due_at: None,
            });
            i = slice_end;
            continue;
        }

        // 4. M10: External tool lookup / discovery window (web search, docs, code/config inspection)
        let has_lookup_tool = cur.tool_names.iter().any(|t| is_lookup_tool_name(t));
        if ambient_cfg.capture_tool_lookups && (has_lookup_tool || is_discovery_text(trimmed)) {
            let max_end = (i + 5).min(turns.len());
            let mut end = i + 1;
            if has_lookup_tool {
                // Collect tool result + synthesizing assistant turn
                while end < max_end {
                    let next = &turns[end];
                    if next.role == "user" {
                        break;
                    }
                    let is_synth = next.role == "assistant"
                        && next.tool_names.is_empty()
                        && next.text.trim().len() >= 40
                        && !is_small_talk(&next.text)
                        && !looks_like_raw_dump(&next.text);
                    end += 1;
                    if is_synth {
                        break;
                    }
                }
            }
            let slice = &turns[i..end];
            let has_substantive = slice.iter().any(|t| {
                let txt = t.text.trim();
                txt.len() >= 40
                    && !is_small_talk(txt)
                    && !looks_like_raw_dump(txt)
                    && (t.role == "assistant" || is_discovery_text(txt) || t.role == "tool")
            });
            if has_substantive {
                windows.push(SignalWindow {
                    kind: AmbientSignalKind::ToolLookup,
                    turns: slice.to_vec(),
                    scrubbed_text: format_window_text(slice),
                    salience: 0.78,
                    due_at: None,
                });
                i = end;
                continue;
            }
        }

        // 5. Explicit decision / rule
        if trimmed.len() >= 14 && !looks_like_raw_dump(trimmed) && is_decision_text(trimmed) {
            windows.push(SignalWindow {
                kind: AmbientSignalKind::Decision,
                turns: vec![cur.clone()],
                scrubbed_text: format_window_text(std::slice::from_ref(cur)),
                salience: 0.72,
                due_at: None,
            });
            i += 1;
            continue;
        }

        i += 1;
    }

    windows
}

fn build_canonical_title(content: &str, max_chars: usize) -> String {
    let first_sent = split_sentences(content)
        .into_iter()
        .next()
        .unwrap_or_else(|| content.to_string());
    let words: Vec<&str> = first_sent.split_whitespace().take(10).collect();
    let mut title = words.join(" ");
    if title.chars().count() > max_chars {
        title = title.chars().take(max_chars).collect();
    }
    title
        .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ':'))
        .to_string()
}

fn heuristic_distill_window(window: &SignalWindow) -> Option<(String, String, Option<String>, f64)> {
    match window.kind {
        AmbientSignalKind::Deadline => {
            let text = window.turns.first()?.text.trim().to_string();
            let title = build_canonical_title(&text, 72);
            Some((title, text, Some("pfc".to_string()), window.salience))
        }
        AmbientSignalKind::Correction => {
            // Prefer the resolving assistant synthesis or user correction sentence; avoid raw error dump.
            let best_parts: Vec<String> = window
                .turns
                .iter()
                .filter(|t| {
                    let txt = t.text.trim();
                    !txt.is_empty()
                        && !is_small_talk(txt)
                        && !looks_like_raw_dump(txt)
                        && (!t.had_error || t.role == "user" || t.text.len() <= 220)
                })
                .map(|t| {
                    // For error turns in an Error->Fix sequence, keep only the concise error line.
                    if t.had_error {
                        t.text
                            .lines()
                            .find(|l| is_error_text(l) || !l.trim().is_empty())
                            .unwrap_or(&t.text)
                            .trim()
                            .chars()
                            .take(200)
                            .collect::<String>()
                    } else {
                        t.text.trim().to_string()
                    }
                })
                .collect();
            if best_parts.is_empty() {
                return None;
            }
            let combined = best_parts.join(" ");
            let clean = strip_boilerplate_labels(&combined);
            let title_seed = window
                .turns
                .iter()
                .rev()
                .find(|t| !t.had_error && !is_small_talk(&t.text) && t.text.trim().len() >= 14)
                .map(|t| t.text.trim())
                .unwrap_or(&clean);
            let title = build_canonical_title(&strip_boilerplate_labels(title_seed), 72);
            Some((title, clean, None, window.salience))
        }
        AmbientSignalKind::ToolLookup => {
            // Prefer assistant synthesis over raw tool output.
            let synth: Vec<String> = window
                .turns
                .iter()
                .filter(|t| {
                    t.role == "assistant"
                        && t.tool_names.is_empty()
                        && !is_small_talk(&t.text)
                        && !looks_like_raw_dump(&t.text)
                        && t.text.trim().len() >= 30
                })
                .map(|t| t.text.trim().to_string())
                .collect();
            let chosen = if !synth.is_empty() {
                synth.join(" ")
            } else {
                let fallback: Vec<String> = window
                    .turns
                    .iter()
                    .filter(|t| {
                        !is_small_talk(&t.text)
                            && !looks_like_raw_dump(&t.text)
                            && t.text.trim().len() >= 30
                            && (t.role != "tool" || has_concrete_anchor(&t.text))
                    })
                    .map(|t| t.text.trim().to_string())
                    .collect();
                if fallback.is_empty() {
                    return None;
                }
                fallback.join(" ")
            };
            let clean = strip_boilerplate_labels(&chosen);
            let title = build_canonical_title(&clean, 72);
            Some((title, clean, None, window.salience))
        }
        AmbientSignalKind::Decision => {
            let text = window.turns.first()?.text.trim();
            let clean = strip_boilerplate_labels(text);
            let title = build_canonical_title(&clean, 72);
            Some((title, clean, Some("pfc".to_string()), window.salience))
        }
    }
}

fn finalize_extraction(
    agent: &str,
    signal_kind: AmbientSignalKind,
    raw_title: &str,
    raw_content: &str,
    llm_region: Option<&str>,
    llm_kind: Option<&str>,
    topic_path: Option<String>,
    salience: f64,
    due_at: Option<i64>,
    distilled_by_llm: bool,
    ambient_cfg: &AmbientSection,
) -> Option<AmbientExtraction> {
    // Defense-in-depth secret scrub
    let title_scrub = scrub_secrets(raw_title);
    let content_scrub = scrub_secrets(raw_content);

    let title_clean = strip_boilerplate_labels(&title_scrub);
    let content_no_bp = strip_boilerplate_labels(&content_scrub);

    let content_clean = if ambient_cfg.anti_pointer_strict {
        let sanitized = sanitize_anti_pointer(&content_no_bp);
        if contains_pointer(&sanitized) {
            return None;
        }
        sanitized
    } else {
        content_no_bp
    };

    let title_final = if ambient_cfg.anti_pointer_strict {
        let t = sanitize_anti_pointer(&title_clean);
        if t.is_empty() {
            build_canonical_title(&content_clean, 72)
        } else {
            t
        }
    } else {
        title_clean
    };

    let max_chars = ambient_cfg.max_card_chars.clamp(120, 2400);
    let trimmed_content = trim_to_sentence_boundary(&content_clean, max_chars);
    if trimmed_content.len() < 14 {
        return None;
    }
    let trimmed_title = if title_final.trim().is_empty() {
        build_canonical_title(&trimmed_content, 72)
    } else {
        trim_to_sentence_boundary(&title_final, 80)
            .trim_end_matches('.')
            .to_string()
    };

    let (kind, region) = route_ambient_region(
        llm_kind,
        signal_kind,
        llm_region,
        &trimmed_title,
        &trimmed_content,
    );

    let is_poke = signal_kind == AmbientSignalKind::Deadline;
    let is_lesson = matches!(
        signal_kind,
        AmbientSignalKind::Correction | AmbientSignalKind::Decision
    ) && matches!(region, BrainRegion::Pfc | BrainRegion::Amygdala);

    let trigger_pattern = if is_lesson {
        let kw = trimmed_title
            .split_whitespace()
            .take(6)
            .collect::<Vec<_>>()
            .join(" ");
        (!kw.is_empty()).then_some(kw)
    } else {
        None
    };

    let eff_salience = salience.clamp(0.0, 1.0);
    if eff_salience < ambient_cfg.min_salience {
        return None;
    }

    let procedure_text = is_lesson.then(|| trimmed_content.clone());
    Some(AmbientExtraction {
        agent: agent.to_string(),
        kind: kind.as_str().to_string(),
        title: trimmed_title,
        content: trimmed_content,
        salience: eff_salience,
        trigger_pattern,
        procedure_text,
        due_at,
        is_poke,
        is_lesson,
        brain_region: Some(region.as_str().to_string()),
        signal_type: Some(signal_kind.as_str().to_string()),
        topic_path: topic_path.or_else(|| Some(format!("ambient/{agent}"))),
        distilled_by_llm,
    })
}

/// Full benchmark-aligned async ambient distillation pipeline:
/// 1. Secret scrubbing FIRST on every parsed turn.
/// 2. Turn-window high-signal detection (`M4` corrections/error->fix + `M10` external tool/web lookups).
/// 3. LLM-backed standalone card distillation via `[sleep]` config (`reasoning_effort: "low"`),
///    with graceful heuristic fallback when LLM is disabled or unreachable.
/// 4. Strict `0.0%` anti-pointer enforcement, `<= max_card_chars` UTF-8 sentence-boundary trimming,
///    and smart `pfc`/`neocortex`/`amygdala` routing.
pub async fn distill_ambient_chunk(
    agent: &str,
    raw_chunk: &str,
    ambient_cfg: &AmbientSection,
    sleep_cfg: &SleepSection,
) -> Vec<AmbientExtraction> {
    let now_ts = Utc::now().timestamp();
    let turns = parse_transcript_turns(raw_chunk);
    let windows = detect_signal_windows(&turns, ambient_cfg, now_ts);

    let mut extractions = Vec::new();
    let mut seen_titles = HashSet::new();

    for window in windows {
        let mut produced: Vec<AmbientExtraction> = Vec::new();

        let use_llm = window.kind != AmbientSignalKind::Deadline
            && ambient_cfg.llm_distill_enabled
            && sleep_cfg.is_llm_enabled();

        if use_llm {
            match distill_ambient_window(
                sleep_cfg,
                agent,
                &window.scrubbed_text,
                window.kind.as_str(),
            )
            .await
            {
                Ok(cards) => {
                    for mut card in cards {
                        if ambient_cfg.anti_pointer_strict && contains_pointer(&card.content) {
                            if let Ok(rewritten) =
                                rewrite_ambient_card_offline(sleep_cfg, &card.title, &card.content)
                                    .await
                            {
                                if !rewritten.trim().is_empty() {
                                    card.content = rewritten;
                                }
                            }
                        }
                        let sig_kind = match card.signal_type.as_deref() {
                            Some("correction") | Some("error_fix") => AmbientSignalKind::Correction,
                            Some("tool_lookup") | Some("lookup") | Some("discovery") => {
                                AmbientSignalKind::ToolLookup
                            }
                            Some("decision") => AmbientSignalKind::Decision,
                            _ => window.kind,
                        };
                        let sal = card.salience.unwrap_or(window.salience);
                        if let Some(ext) = finalize_extraction(
                            agent,
                            sig_kind,
                            &card.title,
                            &card.content,
                            card.brain_region.as_deref(),
                            card.kind.as_deref(),
                            card.topic_path,
                            sal,
                            window.due_at,
                            true,
                            ambient_cfg,
                        ) {
                            produced.push(ext);
                        }
                    }
                }
                Err(_) => {
                    // Graceful heuristic fallback when LLM is unreachable or fails to parse.
                    if let Some((title, content, reg_hint, sal)) =
                        heuristic_distill_window(&window)
                    {
                        if let Some(ext) = finalize_extraction(
                            agent,
                            window.kind,
                            &title,
                            &content,
                            reg_hint.as_deref(),
                            None,
                            None,
                            sal,
                            window.due_at,
                            false,
                            ambient_cfg,
                        ) {
                            produced.push(ext);
                        }
                    }
                }
            }
        } else if let Some((title, content, reg_hint, sal)) = heuristic_distill_window(&window) {
            if let Some(ext) = finalize_extraction(
                agent,
                window.kind,
                &title,
                &content,
                reg_hint.as_deref(),
                None,
                None,
                sal,
                window.due_at,
                false,
                ambient_cfg,
            ) {
                produced.push(ext);
            }
        }

        for ext in produced {
            if seen_titles.insert(ext.title.to_ascii_lowercase()) {
                extractions.push(ext);
            }
        }
    }

    extractions
}

/// Synchronous heuristic wrapper preserving backwards compatibility with callers/tests.
pub fn extract_ambient_signals(
    agent: &str,
    raw_chunk: &str,
    min_salience: f64,
) -> Vec<AmbientExtraction> {
    let now_ts = Utc::now().timestamp();
    let cfg = AmbientSection {
        min_salience,
        llm_distill_enabled: false,
        max_card_chars: DEFAULT_MAX_CARD_CHARS,
        ..Default::default()
    };
    let turns = parse_transcript_turns(raw_chunk);
    let windows = detect_signal_windows(&turns, &cfg, now_ts);

    let mut extractions = Vec::new();
    let mut seen_titles = HashSet::new();

    for window in windows {
        if let Some((title, content, reg_hint, sal)) = heuristic_distill_window(&window) {
            if let Some(ext) = finalize_extraction(
                agent,
                window.kind,
                &title,
                &content,
                reg_hint.as_deref(),
                None,
                None,
                sal,
                window.due_at,
                false,
                &cfg,
            ) {
                if seen_titles.insert(ext.title.to_ascii_lowercase()) {
                    extractions.push(ext);
                }
            }
        }
    }

    extractions
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn scrubs_secrets_and_extracts_lessons_and_deadlines() {
        let sample = r#"
{"role":"user","content":"Always run cargo test --workspace before committing API token sk-1234567890abcdefghij1234567890."}
{"role":"user","content":"Remind me tomorrow to rotate the staging webhook key."}
"#;
        let out = extract_ambient_signals("claude-code", sample, 0.55);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|e| !e.content.contains("sk-1234567890")));
        assert!(out
            .iter()
            .any(|e| e.is_lesson && e.content.contains("cargo test")));
        assert!(out.iter().any(|e| e.is_poke && e.due_at.is_some()));
    }

    #[test]
    fn discovers_optional_callosa_transcripts() {
        let base =
            std::env::temp_dir().join(format!("locira_callosa_disc_{}", uuid::Uuid::now_v7()));
        let callosa_dir = base.join(".local/share/callosa/transcripts");
        std::fs::create_dir_all(&callosa_dir).unwrap();
        let file = callosa_dir.join("session_001.jsonl");
        std::fs::write(&file, "{\"role\":\"user\",\"content\":\"hello\"}\n").unwrap();

        let default_sources = AmbientSection::default().sources;
        let found = discover_transcript_files(&base, &default_sources, &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "callosa");
        assert_eq!(found[0].1, file);

        let excluded = discover_transcript_files(&base, &default_sources, &["callosa".into()]);
        assert!(excluded.is_empty());

        let only_claude = discover_transcript_files(&base, &["claude-code".into()], &[]);
        assert!(only_claude.is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn scrubs_secrets_strictly_before_llm_call() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let api_tok = "sk-live-secret9876543210abcdefghijkl";
        let aws_tok = "AKIAIOSFODNN7EXAMPLE";

        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 32768];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
            assert!(!body.contains(api_tok), "API token leaked to LLM: {body}");
            assert!(!body.contains(aws_tok), "AWS key leaked to LLM: {body}");
            assert!(
                body.contains("REDACTED_SECRET"),
                "expected redacted markers in body: {body}"
            );
            let inner = serde_json::json!({
                "cards": [{
                    "title": "Run cargo test before commit",
                    "content": "Always run cargo test --workspace before committing changes so regressions are caught locally.",
                    "brain_region": "pfc",
                    "kind": "rule",
                    "signal_type": "correction",
                    "salience": 0.9
                }]
            });
            let resp = serde_json::json!({
                "choices": [{ "message": { "content": inner.to_string() } }]
            })
            .to_string();
            let http = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp.len(),
                resp
            );
            let _ = stream.write_all(http.as_bytes()).await;
        });

        let sample = format!(
            r#"{{"role":"user","content":"No, don't commit with token {api_tok} or {aws_tok}; always run cargo test --workspace first."}}"#
        );
        let amb_cfg = AmbientSection::default();
        let sleep_cfg = SleepSection {
            provider: "switchgear".into(),
            model: "mistral-nano".into(),
            api_base: format!("http://{addr}/v1"),
            ..Default::default()
        };
        let out = distill_ambient_chunk("claude-code", &sample, &amb_cfg, &sleep_cfg).await;
        handle.await.unwrap();
        assert_eq!(out.len(), 1);
        assert!(out[0].distilled_by_llm);
        assert_eq!(out[0].brain_region.as_deref(), Some("pfc"));
        assert!(!out[0].content.contains(api_tok));
    }

    #[test]
    fn extracts_mistake_correction_and_web_lookup_and_skips_small_talk() {
        let transcript = r#"
{"role":"user","content":"Hey there!"}
{"role":"assistant","content":"Hello! How can I help you today?"}
{"role":"user","content":"Thanks!"}
{"role":"tool","tool_name":"bash","exit_code":1,"content":"error[E0382]: borrow of moved value: conn"}
{"role":"assistant","content":"Fixed by cloning the Arc<SqliteDb> handle before spawning the blocking task so ownership stays valid across awaits."}
{"role":"user","content":"Actually, wrong port: Switchgear listens on 127.0.0.1:8899/v1, not 8080."}
{"role":"assistant","tool_calls":[{"name":"search_web"}],"content":"Python 3.12 sqlite3 foreign_keys autocommit"}
{"role":"tool","tool_name":"search_web","content":"In Python 3.12 sqlite3.connect(path, autocommit=False) opens an implicit transaction where PRAGMA foreign_keys = ON is silently ignored."}
{"role":"assistant","content":"In Python 3.12+, connect with autocommit=True, execute PRAGMA foreign_keys = ON, verify fetchone()[0] == 1, then switch conn.autocommit = False."}
"#;
        let out = extract_ambient_signals("claude-code", transcript, 0.55);
        assert_eq!(out.len(), 3, "got: {out:#?}");
        for e in &out {
            assert!(!e.content.to_ascii_lowercase().contains("hey there"));
            assert!(!e.content.contains("TRIGGER:"));
            assert!(!e.content.contains("FAILURE:"));
            assert!(!e.content.contains("FIX:"));
            assert!(e.content.chars().count() <= 1020);
        }
        assert!(out
            .iter()
            .any(|e| e.signal_type.as_deref() == Some("correction")
                && e.content.contains("Arc<SqliteDb>")));
        assert!(out
            .iter()
            .any(|e| e.signal_type.as_deref() == Some("correction")
                && e.content.contains("8899")));
        assert!(out
            .iter()
            .any(|e| e.signal_type.as_deref() == Some("tool_lookup")
                && e.content.contains("fetchone()[0] == 1")));
    }

    #[test]
    fn enforces_max_card_chars_sentence_boundary_trimming_utf8() {
        let sentence = "For angle θ = 45° the invariant a^φ(n) ≡ 1 (mod n) holds with PaCO2 = 1.5 * [HCO3-] + 8 ± 2 mmHg across 14.225–14.350 MHz. ";
        let long_text = sentence.repeat(18);
        assert!(long_text.chars().count() > 1500);
        let trimmed = trim_to_sentence_boundary(&long_text, 1020);
        assert!(
            trimmed.chars().count() <= 1020,
            "trimmed len = {}",
            trimmed.chars().count()
        );
        assert!(trimmed.ends_with('.'), "expected sentence boundary: {trimmed}");
        assert!(trimmed.contains('θ') && trimmed.contains('≡') && trimmed.contains('±'));
    }

    #[test]
    fn enforces_strict_zero_percent_anti_pointer_rule() {
        let dirty = "See https://docs.python.org/3.12/library/sqlite3.html and [SQLite Docs](https://sqlite.org/pragma.html) [1][2, 3]. Check the docs at https://example.com/docs for the flags. Refer to the FCC chart. See the wiki page. In Python 3.12+, call PRAGMA foreign_keys = ON and verify fetchone()[0] == 1 before setting conn.autocommit = False. Refer to www.example.com/chart for details.";
        assert!(contains_pointer(dirty));
        assert!(contains_pointer(
            "Check the docs at https://example.com/docs for the flags."
        ));
        assert!(contains_pointer("Refer to the FCC chart."));
        assert!(contains_pointer("See the wiki page."));
        let clean = sanitize_anti_pointer(dirty);
        assert!(!contains_pointer(&clean), "pointer remained in: {clean}");
        assert!(!clean.contains("https://docs.python.org"));
        assert!(!clean.contains("https://example.com/docs"));
        assert!(!clean.contains("www.example.com"));
        assert!(!clean.contains("[1]") && !clean.contains("[2, 3]"));
        assert!(clean.contains("fetchone()[0] == 1"));
        assert!(clean.contains("PRAGMA foreign_keys = ON"));
        assert!(!contains_pointer("Use fetchone()[0] == 1 and arr[1] safely."));
    }

    #[test]
    fn preserves_operational_links_and_local_lan_endpoints_while_scrubbing_url_secrets() {
        assert!(is_local_or_lan_url("http://127.0.0.1:8777"));
        assert!(is_local_or_lan_url("http://localhost:8000/v1"));
        assert!(is_local_or_lan_url("http://10.0.0.5/api"));
        assert!(is_local_or_lan_url("http://172.16.4.12/status"));
        assert!(is_local_or_lan_url("http://172.31.255.1"));
        assert!(!is_local_or_lan_url("http://172.32.0.1/status"));
        assert!(is_local_or_lan_url("http://192.168.1.50:8000/v1"));
        assert!(is_local_or_lan_url("http://nas.local/web"));
        assert!(is_local_or_lan_url("http://proxmox.lan"));
        assert!(is_local_or_lan_url("https://metrics.example.com:8443/dash"));
        assert!(!is_local_or_lan_url("https://status.example.com"));

        let operational = "Local Switchgear LLM API runs at http://192.168.1.50:8000/v1 and status dashboard is at https://status.example.com";
        assert!(
            !contains_pointer(operational),
            "operational links falsely flagged as hollow pointers"
        );
        let cleaned = sanitize_anti_pointer(operational);
        assert!(cleaned.contains("http://192.168.1.50:8000/v1"), "got: {cleaned}");
        assert!(cleaned.contains("https://status.example.com"), "got: {cleaned}");

        // Ensure credentials in operational URLs are scrubbed while preserving host/port/path.
        let with_creds = r#"{"role":"user","content":"Always note that Switchgear API runs at http://admin:hunter2@192.168.1.50:8000/v1?api_key=my_key_12345 and status dashboard is at https://status.example.com?token=supersecret99"}"#;
        let out = extract_ambient_signals("claude-code", with_creds, 0.55);
        assert_eq!(out.len(), 1, "got: {out:#?}");
        let c = &out[0].content;
        assert!(!c.contains("hunter2"), "password leaked: {c}");
        assert!(!c.contains("my_key_12345"), "api_key leaked: {c}");
        assert!(!c.contains("supersecret99"), "token leaked: {c}");
        assert!(c.contains("192.168.1.50:8000/v1"), "endpoint lost: {c}");
        assert!(c.contains("https://status.example.com"), "dashboard URL lost: {c}");
        assert!(c.contains("[REDACTED_SECRET:URL_AUTH]"), "missing auth redaction: {c}");
        assert!(c.contains("[REDACTED_SECRET:URL_TOKEN]"), "missing token redaction: {c}");

        // Ensure bare unexplained URL dump is still flagged as a hollow pointer.
        assert!(contains_pointer("https://example.com/random-page"));
    }

    #[tokio::test]
    async fn llm_distill_rewrites_hollow_stub_but_keeps_operational_endpoint() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let handle = tokio::spawn(async move {
            // Request 1: distill_ambient_window returns 1 hollow stub card and 1 operational endpoint card.
            let (mut s1, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 32768];
            let _ = s1.read(&mut buf).await.unwrap_or(0);
            let inner = serde_json::json!({
                "cards": [
                    {
                        "title": "CLI watch flags",
                        "content": "Check the docs at https://example.com/docs for the flags.",
                        "brain_region": "pfc",
                        "kind": "rule",
                        "signal_type": "tool_lookup",
                        "salience": 0.85
                    },
                    {
                        "title": "Local Switchgear API and status dashboard",
                        "content": "Local Switchgear LLM API runs at http://192.168.1.50:8000/v1 and status dashboard is at https://status.example.com.",
                        "brain_region": "pfc",
                        "kind": "fact",
                        "signal_type": "tool_lookup",
                        "salience": 0.85
                    }
                ]
            });
            let resp1 = serde_json::json!({
                "choices": [{ "message": { "content": inner.to_string() } }]
            })
            .to_string();
            let http1 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp1.len(),
                resp1
            );
            let _ = s1.write_all(http1.as_bytes()).await;

            // Request 2: rewrite_ambient_card_offline MUST be called ONLY for the hollow stub card.
            let (mut s2, _) = listener.accept().await.unwrap();
            let n2 = s2.read(&mut buf).await.unwrap_or(0);
            let req2 = String::from_utf8_lossy(&buf[..n2]).to_string();
            assert!(
                req2.contains("CLI watch flags"),
                "expected rewrite call for hollow stub, got: {req2}"
            );
            assert!(
                !req2.contains("192.168.1.50"),
                "operational endpoint should not trigger rewrite: {req2}"
            );
            let resp2 = serde_json::json!({
                "choices": [{
                    "message": {
                        "content": "Run locira watch with --direct --once to process local transcripts in a single pass."
                    }
                }]
            })
            .to_string();
            let http2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp2.len(),
                resp2
            );
            let _ = s2.write_all(http2.as_bytes()).await;

            // Ensure no 3rd rewrite call arrives for the operational endpoint card.
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(120), listener.accept())
                    .await
                    .is_err(),
                "unexpected rewrite call for operational endpoint card"
            );
        });

        let transcript = r#"
{"role":"assistant","tool_calls":[{"name":"search_web"}],"content":"cli flags and local switchgear endpoint"}
{"role":"assistant","content":"Local Switchgear LLM API runs at http://192.168.1.50:8000/v1 and status dashboard is at https://status.example.com. Run locira watch with --direct --once."}
"#;
        let amb_cfg = AmbientSection::default();
        let sleep_cfg = SleepSection {
            provider: "switchgear".into(),
            model: "mistral-nano".into(),
            api_base: format!("http://{addr}/v1"),
            ..Default::default()
        };
        let out = distill_ambient_chunk("claude-code", transcript, &amb_cfg, &sleep_cfg).await;
        handle.await.unwrap();
        assert_eq!(out.len(), 2, "got: {out:#?}");
        let cli_card = out.iter().find(|e| e.title == "CLI watch flags").unwrap();
        assert!(cli_card.content.contains("--direct --once"));
        assert!(!contains_pointer(&cli_card.content));
        let ep_card = out
            .iter()
            .find(|e| e.title == "Local Switchgear API and status dashboard")
            .unwrap();
        assert!(ep_card.content.contains("http://192.168.1.50:8000/v1"));
        assert!(ep_card.content.contains("https://status.example.com"));
    }

    #[test]
    fn routes_regions_smartly_without_bulk_amygdala_noise() {
        // Exact rule/command/formula -> pfc
        let (k1, r1) = route_ambient_region(
            Some("rule"),
            AmbientSignalKind::Correction,
            Some("pfc"),
            "SQLite WAL PRAGMA",
            "Set PRAGMA journal_mode=WAL and busy_timeout=5000 on connection open.",
        );
        assert_eq!((k1, r1), (ItemKind::Rule, BrainRegion::Pfc));

        // Over-eager LLM amygdala on ordinary rule -> downgraded to pfc
        let (k2, r2) = route_ambient_region(
            Some("warning"),
            AmbientSignalKind::Correction,
            Some("amygdala"),
            "Cargo check flag",
            "Run cargo check --workspace to verify all crates compile cleanly.",
        );
        assert_eq!((k2, r2), (ItemKind::Rule, BrainRegion::Pfc));

        // Concept / mechanism lookup -> neocortex
        let (k3, r3) = route_ambient_region(
            Some("fact"),
            AmbientSignalKind::ToolLookup,
            Some("neocortex"),
            "SQLite B-tree page layout",
            "Internal B-tree pages store separator keys and child page pointers while leaf pages hold row payloads.",
        );
        assert_eq!((k3, r3), (ItemKind::Fact, BrainRegion::Neocortex));

        // Genuine severe footgun -> amygdala
        let (k4, r4) = route_ambient_region(
            Some("warning"),
            AmbientSignalKind::Correction,
            Some("amygdala"),
            "rm -rf data loss risk",
            "Running rm -rf on brain_db while locira ui holds open handles causes silent data loss and database corruption.",
        );
        assert_eq!((k4, r4), (ItemKind::Warning, BrainRegion::Amygdala));
    }

    #[tokio::test]
    async fn falls_back_to_heuristics_when_llm_unreachable() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_port = listener.local_addr().unwrap().port();
        drop(listener);

        let sample = r#"{"role":"user","content":"Always pass --direct when inspecting an isolated brain directory with locira CLI."}"#;
        let amb_cfg = AmbientSection::default();
        let sleep_cfg = SleepSection {
            provider: "switchgear".into(),
            model: "mistral-nano".into(),
            api_base: format!("http://127.0.0.1:{closed_port}/v1"),
            timeout_secs: 5,
            ..Default::default()
        };
        let out = distill_ambient_chunk("codex", sample, &amb_cfg, &sleep_cfg).await;
        assert_eq!(out.len(), 1);
        assert!(!out[0].distilled_by_llm);
        assert!(out[0].content.contains("--direct"));
        assert_eq!(out[0].brain_region.as_deref(), Some("pfc"));
    }
}
