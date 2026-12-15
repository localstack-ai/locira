use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedTriple {
    pub subject: String,
    pub predicate: String,
    pub object_val: String,
    pub normalized_key: String,
    pub confidence: f64,
}

fn norm_token(raw: &str) -> String {
    raw.to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn clean_clause(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c: char| matches!(c, '.' | ',' | ';' | '`' | '"' | '\''))
        .to_string()
}

fn re_kv() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?im)^\s*([a-z0-9_.\- /]{2,48})\s*[:=]\s*([^\r\n;]{1,120})").unwrap()
    })
}

fn re_pred() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b([a-z0-9_.\-]{2,40}(?:\s+[a-z0-9_.\-]{2,25}){0,3})\s+(uses|use|is\s+set\s+to|must\s+be|runs\s+on|binds\s+to|stores|targets|defaults\s+to|equals)\s+([^.;,\r\n]{1,90})",
        )
        .unwrap()
    })
}

fn re_switch() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:set|switch|update|change|migrate)\s+([a-z0-9_.\-]{2,40}(?:\s+[a-z0-9_.\-]{2,25}){0,2})\s+to\s+([^.;,\r\n]{1,90})",
        )
        .unwrap()
    })
}

fn canonical_predicate(raw: &str) -> String {
    let low = norm_token(raw);
    match low.as_str() {
        "use" | "uses" | "runs_on" | "binds_to" => "uses".into(),
        "is_set_to" | "must_be" | "defaults_to" | "equals" | "set_to" => "value".into(),
        "stores" => "stores".into(),
        "targets" => "targets".into(),
        _ => low,
    }
}

fn is_prose_heading_key(raw_key: &str) -> bool {
    const PROSE_BELIEF_STOPLIST: &[&str] = &[
        "note", "notes", "summary", "tldr", "tl;dr", "example", "ratio", "warning",
        "caveat", "todo", "fix", "bug", "issue", "context", "background", "result",
        "results", "verdict", "conclusion", "source", "sources", "reference", "citation",
        "arxiv", "doi", "url", "http", "https", "pros", "cons", "why", "how", "input", "output",
    ];
    let k = raw_key.trim().to_ascii_lowercase();
    if PROSE_BELIEF_STOPLIST.contains(&k.as_str()) {
        return true;
    }
    let first = k.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "step" | "phase" | "cycle" | "part" | "module" | "item" | "turn" | "line" | "fig" | "table" | "eq"
    )
}

/// Deterministically extract `(subject, predicate, object)` belief triples for bi-temporal
/// contradiction detection without needing an LLM round-trip.
pub fn extract_belief_triples(title: &str, content: &str) -> Vec<ExtractedTriple> {
    let mut out = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();
    let combined = format!("{title}\n{content}");

    for line in combined.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(cap) = re_kv().captures(trimmed) {
            if !is_prose_heading_key(&cap[1]) {
                let subj = clean_clause(&cap[1]);
                let obj = clean_clause(&cap[2]);
                let norm_s = norm_token(&subj);
                if !norm_s.is_empty() && !obj.is_empty() && norm_s != "http" && norm_s != "https" {
                    let nkey = format!("{norm_s}::value");
                    if seen_keys.insert(nkey.clone()) {
                        out.push(ExtractedTriple {
                            subject: subj,
                            predicate: "value".into(),
                            object_val: obj,
                            normalized_key: nkey,
                            confidence: 0.9,
                        });
                    }
                }
            }
        }

        for cap in re_switch().captures_iter(trimmed) {
            let subj = clean_clause(&cap[1]);
            let obj = clean_clause(&cap[2]);
            let norm_s = norm_token(&subj);
            if !norm_s.is_empty() && !obj.is_empty() {
                let nkey = format!("{norm_s}::value");
                if seen_keys.insert(nkey.clone()) {
                    out.push(ExtractedTriple {
                        subject: subj,
                        predicate: "value".into(),
                        object_val: obj,
                        normalized_key: nkey,
                        confidence: 0.92,
                    });
                }
            }
        }

        for cap in re_pred().captures_iter(trimmed) {
            let subj = clean_clause(&cap[1]);
            let pred = canonical_predicate(&cap[2]);
            let obj = clean_clause(&cap[3]);
            let norm_s = norm_token(&subj);
            if norm_s.len() >= 2 && !obj.is_empty() {
                let nkey = format!("{norm_s}::{pred}");
                if seen_keys.insert(nkey.clone()) {
                    out.push(ExtractedTriple {
                        subject: subj,
                        predicate: pred,
                        object_val: obj,
                        normalized_key: nkey,
                        confidence: 0.85,
                    });
                }
            }
        }
    }

    out.truncate(8);
    out
}

/// Returns true when two object values for the same `(subject, predicate)` genuinely disagree.
pub fn values_conflict(old_val: &str, new_val: &str) -> bool {
    let a = norm_token(old_val);
    let b = norm_token(new_val);
    !a.is_empty() && !b.is_empty() && a != b
}

/// Parse `--as-of` input: Unix timestamp, RFC3339, `YYYY-MM-DD`, or relative `-7d` / `-24h`.
pub fn parse_as_of_timestamp(raw: &str) -> Result<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("empty --as-of timestamp");
    }
    if let Ok(ts) = trimmed.parse::<i64>() {
        return Ok(ts);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.timestamp());
    }
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        let dt = d
            .and_hms_opt(23, 59, 59)
            .ok_or_else(|| anyhow::anyhow!("invalid date"))?;
        return Ok(dt.and_utc().timestamp());
    }
    let now = Utc::now().timestamp();
    if let Some(num) = trimmed.strip_prefix('-').and_then(|s| s.strip_suffix('d')) {
        let days: i64 = num.parse()?;
        return Ok(now - days * 86_400);
    }
    if let Some(num) = trimmed.strip_prefix('-').and_then(|s| s.strip_suffix('h')) {
        let hours: i64 = num.parse()?;
        return Ok(now - hours * 3_600);
    }
    anyhow::bail!("unsupported --as-of format '{trimmed}' (expected Unix secs, YYYY-MM-DD, RFC3339, -Nd, or -Nh)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_detects_conflicting_beliefs() {
        let t1 = extract_belief_triples("Auth scheme", "api_auth uses session_cookies.");
        let t2 = extract_belief_triples("Auth update", "Switch api_auth to jwt_ed25519.");
        assert!(!t1.is_empty());
        assert!(!t2.is_empty());
        assert!(values_conflict(&t1[0].object_val, &t2[0].object_val));
        assert!(!values_conflict("port 7412", "Port 7412."));
    }

    #[test]
    fn parses_as_of_formats() {
        assert_eq!(parse_as_of_timestamp("1700000000").unwrap(), 1700000000);
        assert!(parse_as_of_timestamp("2026-10-01").unwrap() > 1700000000);
        let rel = parse_as_of_timestamp("-7d").unwrap();
        assert!(rel < Utc::now().timestamp());
    }
}
