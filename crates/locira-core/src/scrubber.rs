use regex::Regex;
use std::sync::LazyLock;

static PATTERNS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    vec![
        (
            "URL_BASIC_AUTH",
            Regex::new(r"(?i)\b([a-z][a-z0-9+.-]*://)([^/\s:@]+):([^/\s@]+)@").unwrap(),
        ),
        (
            "URL_QUERY_SECRET",
            Regex::new(r"(?i)([?&](?:api[-_]?key|apikey|x[-_]api[-_]key|access[-_]?token|auth[-_]?token|refresh[-_]?token|id[-_]?token|session[-_]?token|token|auth|secret|client[-_]?secret|password|passwd|pwd|private[-_]?key|sig|signature)=)([^&#\s)\]>]+)").unwrap(),
        ),
        (
            "PEM_PRIVATE_KEY",
            Regex::new(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----").unwrap(),
        ),
        ("AWS_KEY", Regex::new(r"\bAKIA[0-9A-Z]{16}\b").unwrap()),
        (
            "GITHUB_TOKEN",
            Regex::new(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b").unwrap(),
        ),
        (
            "API_TOKEN",
            Regex::new(r"\b(?:(?:sk|rk|pk)[-_](?:proj[-_]|live[-_]|test[-_])?[A-Za-z0-9_-]{20,}|hf_[A-Za-z0-9]{24,})\b").unwrap(),
        ),
        (
            "JWT",
            Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b").unwrap(),
        ),
        (
            "ENV_SECRET",
            Regex::new(r"(?i)\b(password|passwd|secret|api_key|apikey|token|private_key)\s*[:=]\s*['\x22]?([A-Za-z0-9_./+=-]{12,})['\x22]?").unwrap(),
        ),
    ]
});

static HIGH_ENTROPY_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[A-Za-z0-9+/=_-]{24,}\b").unwrap());

fn shannon_entropy(s: &str) -> f64 {
    let mut counts = [0usize; 256];
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return 0.0;
    }
    for &b in bytes {
        counts[b as usize] += 1;
    }
    let len = bytes.len() as f64;
    let mut h = 0.0_f64;
    for &c in &counts {
        if c > 0 {
            let p = c as f64 / len;
            h -= p * p.log2();
        }
    }
    h
}

/// Scrub secrets deterministically before storing or embedding any memory text.
pub fn scrub_secrets(input: &str) -> String {
    let mut out = input.to_string();
    for (kind, re) in PATTERNS.iter() {
        if *kind == "URL_BASIC_AUTH" {
            out = re
                .replace_all(&out, |caps: &regex::Captures<'_>| {
                    format!("{}[REDACTED_SECRET:URL_AUTH]@", &caps[1])
                })
                .into_owned();
        } else if *kind == "URL_QUERY_SECRET" {
            out = re
                .replace_all(&out, |caps: &regex::Captures<'_>| {
                    format!("{}[REDACTED_SECRET:URL_TOKEN]", &caps[1])
                })
                .into_owned();
        } else if *kind == "ENV_SECRET" {
            out = re
                .replace_all(&out, |caps: &regex::Captures<'_>| {
                    format!("{}=[REDACTED_SECRET:CREDENTIAL]", &caps[1])
                })
                .into_owned();
        } else {
            out = re
                .replace_all(&out, format!("[REDACTED_SECRET:{kind}]"))
                .into_owned();
        }
    }

    // High-entropy fallback for unknown raw secrets (ignore file paths & sha256 labels)
    let snapshot = out.clone();
    out = HIGH_ENTROPY_TOKEN
        .replace_all(&snapshot, |caps: &regex::Captures<'_>| {
            let tok = &caps[0];
            if tok.starts_with("REDACTED_SECRET")
                || tok.starts_with('/')
                || tok.starts_with("./")
                || tok.starts_with("../")
                || tok.starts_with("~/")
                || tok.contains("://")
                || tok.chars().all(|c| c.is_ascii_lowercase() || c == '_')
            {
                return tok.to_string();
            }
            if tok.len() >= 28 && shannon_entropy(tok) >= 4.5 {
                "[REDACTED_SECRET:HIGH_ENTROPY]".to_string()
            } else {
                tok.to_string()
            }
        })
        .into_owned();

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_known_and_high_entropy_secrets() {
        let raw = "key=AKIAIOSFODNN7EXAMPLE and gh=ghp_1234567890abcdefghijklmnopqr and api_key=supersecretvalue12345";
        let clean = scrub_secrets(raw);
        assert!(clean.contains("[REDACTED_SECRET:AWS_KEY]"));
        assert!(clean.contains("[REDACTED_SECRET:GITHUB_TOKEN]"));
        assert!(clean.contains("api_key=[REDACTED_SECRET:CREDENTIAL]"));
        assert!(!clean.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(!clean.contains("supersecretvalue12345"));
    }

    #[test]
    fn preserves_normal_prose_and_identifiers() {
        let raw = "Use snake_case fields in UniverseViewer api-adapter.js on port 8766.";
        assert_eq!(scrub_secrets(raw), raw);
    }

    #[test]
    fn scrubs_url_basic_auth_and_query_tokens_while_keeping_endpoint_intact() {
        let raw = "Local API is at http://admin:hunter2@192.168.1.50:8000/v1?page=2&api_key=my_key_12345&sort=desc and dashboard is https://status.example.com/feed?token=abc12345";
        let clean = scrub_secrets(raw);
        assert!(!clean.contains("admin:hunter2"), "basic auth leaked: {clean}");
        assert!(!clean.contains("hunter2"), "password leaked: {clean}");
        assert!(!clean.contains("my_key_12345"), "api_key leaked: {clean}");
        assert!(!clean.contains("abc12345"), "token leaked: {clean}");
        assert!(clean.contains("http://[REDACTED_SECRET:URL_AUTH]@192.168.1.50:8000/v1"));
        assert!(clean.contains("page=2"));
        assert!(clean.contains("sort=desc"));
        assert!(clean.contains("api_key=[REDACTED_SECRET:URL_TOKEN]"));
        assert!(clean.contains("https://status.example.com/feed?token=[REDACTED_SECRET:URL_TOKEN]"));
    }
}
