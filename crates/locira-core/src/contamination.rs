//! System & harness contamination detection for isolated domain brains.

const HARD_META_MARKERS: &[(&str, &str)] = &[
    ("probe: target test", "test probe marker"),
    ("placement-test", "test placement marker"),
    ("[locira curiosity", "Locira curiosity prompt leak"),
    ("[locira attention", "Locira attention prompt leak"),
    ("[locira discovery", "Locira discovery prompt leak"),
    ("research objective:", "training curriculum objective leak"),
];

const HARNESS_META_MARKERS: &[(&str, &str)] = &[
    ("locira_poke_resolve", "Locira internal tool reference"),
    ("locira_link", "Locira internal tool reference"),
    ("locira_home", "Locira internal environment reference"),
    ("brain.db", "Locira SQLite database reference"),
    ("hermes-gateway", "Hermes gateway harness reference"),
    ("hermes ddgs", "Hermes tool/backend reference"),
    ("attention row id", "Locira attention queue reference"),
    ("session warning (", "auto-distilled session warning"),
    ("incomplete session (", "auto-distilled session limit warning"),
    ("[kanban] task", "Kanban harness status noise"),
];

const SYSTEM_INFRA_MARKERS: &[(&str, &str)] = &[
    ("amdmigraphx", "host GPU/MIGraphX system issue"),
    ("gfx1201", "host GPU architecture system issue"),
    ("systemd", "host systemd service issue"),
    ("pipewire", "host audio/PipeWire system issue"),
    ("switchgear", "local Switchgear router/LLM infra"),
    ("ollama", "local Ollama server infra"),
    ("vllm", "local vLLM server infra"),
    ("apt-get", "host OS package management"),
    ("nvidia-smi", "host NVIDIA GPU diagnostics"),
    ("rocm", "host ROCm GPU stack"),
    ("kernel panic", "host Linux kernel panic"),
    ("oom killer", "host Linux OOM killer"),
    ("docker exec", "container harness command"),
    ("cargo test", "Rust test runner harness output"),
];

const TECH_BRAIN_KEYWORDS: &[&str] = &[
    "coding",
    "code",
    "devops",
    "linux",
    "system",
    "locira",
    "hermes",
    "infra",
    "core",
    "shared",
    "software",
    "rust",
    "python",
    "frontend",
];

fn is_system_or_coding_brain(
    brain_id: &str,
    brain_description: &str,
    domain_keywords: &[String],
) -> bool {
    let mut hay = format!("{} {}", brain_id, brain_description).to_ascii_lowercase();
    for kw in domain_keywords {
        hay.push(' ');
        hay.push_str(&kw.to_ascii_lowercase());
    }
    TECH_BRAIN_KEYWORDS.iter().any(|k| hay.contains(k))
}

/// Detect whether a candidate memory is system/harness/meta contamination for the target brain.
/// Returns `Some(reason)` if the item should be flagged or blocked, or `None` if clean.
pub fn detect_system_contamination(
    title: &str,
    content: &str,
    brain_id: &str,
    brain_description: &str,
    domain_keywords: &[String],
) -> Option<String> {
    let combined = format!("{}\n{}", title, content).to_ascii_lowercase();
    if combined.trim().is_empty() {
        return None;
    }

    for (needle, reason) in HARD_META_MARKERS {
        if combined.contains(needle) {
            return Some(format!("Blocked {reason} ('{needle}')"));
        }
    }

    if is_system_or_coding_brain(brain_id, brain_description, domain_keywords) {
        return None;
    }

    let has_domain_anchor = domain_keywords
        .iter()
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty())
        .any(|k| combined.contains(&k));
    if has_domain_anchor {
        return None;
    }

    for (needle, reason) in HARNESS_META_MARKERS {
        if combined.contains(needle) {
            return Some(format!("Blocked {reason} ('{needle}') for domain brain '{brain_id}'"));
        }
    }

    for (needle, reason) in SYSTEM_INFRA_MARKERS {
        if combined.contains(needle) {
            return Some(format!("Blocked {reason} ('{needle}') for domain brain '{brain_id}'"));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_valid_cad_memories_and_blocks_system_noise() {
        let desc = "CAD, CadQuery, OpenCASCADE (OCCT) Topology & STEP/STL Export Brain";
        assert_eq!(
            detect_system_contamination(
                "CadQuery Sketch face() selector pitfalls",
                "face() on flat sketch selects all faces; use tag/select instead.",
                "cad-cadquery-v1",
                desc,
                &[],
            ),
            None
        );

        assert!(detect_system_contamination(
            "PROBE: target test",
            "testing brain targeting",
            "cad-cadquery-v1",
            desc,
            &[],
        )
        .is_some());

        assert!(detect_system_contamination(
            "RESEARCH OBJECTIVE: Build a high-signal CadQuery brain",
            "Phase 1 study curriculum",
            "cad-cadquery-v1",
            desc,
            &[],
        )
        .is_some());

        assert!(detect_system_contamination(
            "AMDMIGraphX 2.12.0 adds gfx1201 support; hard GPU hang bug reported",
            "ROCm hipBLASLt kernel issue",
            "cad-cadquery-v1",
            desc,
            &[],
        )
        .is_some());

        assert!(detect_system_contamination(
            "systemd service restart failure",
            "hermes-gateway failed on port 8777",
            "cad-cadquery-v1",
            desc,
            &[],
        )
        .is_some());

        assert!(detect_system_contamination(
            "Hermes ddgs backend rule",
            "Always set ddgs timeout",
            "cad-cadquery-v1",
            desc,
            &[],
        )
        .is_some());
    }

    #[test]
    fn coding_brain_allows_infra_but_blocks_hard_test_junk() {
        let desc = "Distilled Coding & Debugging Brain";
        assert_eq!(
            detect_system_contamination(
                "cargo test workspace tip",
                "Run cargo test --workspace before committing.",
                "coding-core-v1",
                desc,
                &[],
            ),
            None
        );
        assert!(detect_system_contamination(
            "PROBE: target test",
            "testing",
            "coding-core-v1",
            desc,
            &[],
        )
        .is_some());
    }

    #[test]
    fn domain_keywords_whitelist_legitimate_domain_terms() {
        assert_eq!(
            detect_system_contamination(
                "Ollama API call inside CadQuery script",
                "Using cadquery parametric macro with local endpoint.",
                "cad-cadquery-v1",
                "CAD Brain",
                &["cadquery".into()],
            ),
            None
        );
    }
}
