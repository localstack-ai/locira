use crate::config::{InternWeights, RsiSection};
use crate::types::{CapabilityTier, FailureClass, RsiGateDecision, RsiGateInput};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct InternFeedbackSignal {
    pub helpful: bool,
    pub interns: Vec<String>,
}

/// Mutually exclusive SIM failure classifier separating retrieval/contract defects from
/// frozen base-model policy ceilings (eliminating Paper Entry P8 churn).
pub fn classify_sim_failure(
    root_cause: &str,
    recalled_hit: bool,
    brief_item_count: usize,
    has_stale_conflict: bool,
) -> FailureClass {
    let low = root_cause.to_ascii_lowercase();
    if has_stale_conflict
        || low.contains("outdated")
        || low.contains("superseded")
        || low.contains("contradict")
    {
        return FailureClass::StaleContradiction;
    }
    if low.contains("schema")
        || low.contains("flag")
        || low.contains("header")
        || low.contains("json")
        || low.contains("truncat")
        || low.contains("contract")
        || low.contains("format")
    {
        return FailureClass::InterfaceContract;
    }
    if low.contains("stopped early")
        || low.contains("skipped test")
        || low.contains("unverified")
        || low.contains("completion")
    {
        return FailureClass::CompletionGate;
    }
    if low.contains("optimiz")
        || low.contains("pareto")
        || low.contains("convergence bound")
        || low.contains("theorem")
        || low.contains("routing loss")
        || low.contains("policy ceiling")
    {
        return FailureClass::PolicyCeiling;
    }
    if !recalled_hit || low.contains("not recalled") || low.contains("missing memory") {
        return FailureClass::RetrievalMiss;
    }
    if brief_item_count >= 5 || low.contains("dilut") || low.contains("distract") {
        return FailureClass::ContextDilution;
    }
    FailureClass::Unknown
}

/// Model-capability-tiered brief template defaults preventing weaker-model defensive
/// scaffolding from dragging stronger frontier models (fixes Gemini 4 Argon -0.8 drag).
pub fn default_template_for_tier(tier: CapabilityTier) -> Value {
    match tier {
        CapabilityTier::TierSmall => json!({
            "tier": "tier_small",
            "max_playbooks": 3,
            "max_memories": 5,
            "style": "imperative_bullets",
            "include_anti_pattern_first": true,
            "include_sim_rationale": true,
            "checklist_mode": "explicit_steps"
        }),
        CapabilityTier::TierMid => json!({
            "tier": "tier_mid",
            "max_playbooks": 4,
            "max_memories": 7,
            "style": "compact_structured",
            "include_anti_pattern_first": true,
            "include_sim_rationale": true,
            "checklist_mode": "concise_gates"
        }),
        CapabilityTier::TierFrontier => json!({
            "tier": "tier_frontier",
            "max_playbooks": 3,
            "max_memories": 8,
            "style": "minimal_anchors",
            "include_anti_pattern_first": false,
            "include_sim_rationale": false,
            "checklist_mode": "hard_contracts_only"
        }),
    }
}

/// Enforce the 5-invariant anti-regression gate from SPEC_SOTA_V4.md Section 8.5.
pub fn evaluate_promotion_gate(input: &RsiGateInput, cfg: &RsiSection) -> RsiGateDecision {
    let target_delta = input.candidate_target_score - input.base_target_score;
    let heldout_delta = match (input.base_heldout_score, input.candidate_heldout_score) {
        (Some(b), Some(c)) => Some(c - b),
        _ => None,
    };

    let pred_set: HashSet<String> = input
        .predicted_fixes
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let realized_predicted_fixes: Vec<String> = input
        .actual_fixed
        .iter()
        .filter(|s| pred_set.contains(&s.trim().to_ascii_lowercase()))
        .cloned()
        .collect();

    // Invariant 1: strict target improvement
    if target_delta <= cfg.min_target_gain - 1e-9 {
        return RsiGateDecision {
            accepted: false,
            reject_reason: Some(format!(
                "target gain {:.4} <= min_target_gain {:.4}",
                target_delta, cfg.min_target_gain
            )),
            target_delta,
            heldout_delta,
            realized_predicted_fixes,
        };
    }

    // Invariant 2: realized prediction check (skip only when tuning scalar CPU weights without task list)
    if cfg.require_predicted_fix
        && input.surface != "weights"
        && !pred_set.is_empty()
        && realized_predicted_fixes.is_empty()
    {
        return RsiGateDecision {
            accepted: false,
            reject_reason: Some(
                "zero-fix prediction mismatch: candidate fixed 0 of its claimed predictions"
                    .into(),
            ),
            target_delta,
            heldout_delta,
            realized_predicted_fixes,
        };
    }

    // Invariant 3: held-out retention floor
    if let Some(hd) = heldout_delta {
        if hd < -cfg.max_heldout_drop - 1e-9 {
            return RsiGateDecision {
                accepted: false,
                reject_reason: Some(format!(
                    "held-out retention dropped {:.4} > max_heldout_drop {:.4}",
                    -hd, cfg.max_heldout_drop
                )),
                target_delta,
                heldout_delta,
                realized_predicted_fixes,
            };
        }
    }

    // Invariant 4: CPU latency budget
    if input.recall_p95_ms > cfg.latency_budget_ms {
        return RsiGateDecision {
            accepted: false,
            reject_reason: Some(format!(
                "recall_p95_ms {:.2}ms exceeded latency_budget_ms {:.2}ms",
                input.recall_p95_ms, cfg.latency_budget_ms
            )),
            target_delta,
            heldout_delta,
            realized_predicted_fixes,
        };
    }

    // Invariant 5: multi-seed / replay anti-variance check
    if input.confirmed_passes < cfg.confirm_seeds.max(1) {
        return RsiGateDecision {
            accepted: false,
            reject_reason: Some(format!(
                "confirmed_passes {} < confirm_seeds {}",
                input.confirmed_passes, cfg.confirm_seeds
            )),
            target_delta,
            heldout_delta,
            realized_predicted_fixes,
        };
    }

    RsiGateDecision {
        accepted: true,
        reject_reason: None,
        target_delta,
        heldout_delta,
        realized_predicted_fixes,
    }
}

/// Fast (<2ms) zero-LLM coordinate weight optimizer for the 7 Specialist Interns.
/// Uses logged helpful/unhelpful intern signals (and defaults gracefully when history is sparse).
pub fn optimize_intern_weights_cpu(
    base: &InternWeights,
    signals: &[InternFeedbackSignal],
) -> (InternWeights, HashMap<String, f32>, f64) {
    let keys = [
        "permanent",
        "visual",
        "archivist",
        "associator",
        "connector",
        "historian",
        "auditor",
    ];
    let mut net: HashMap<&str, f64> = keys.iter().map(|k| (*k, 0.0)).collect();
    let mut counts: HashMap<&str, usize> = keys.iter().map(|k| (*k, 0)).collect();

    for sig in signals {
        let delta = if sig.helpful { 1.0 } else { -0.8 };
        for raw in &sig.interns {
            let norm = raw.trim().to_ascii_lowercase();
            if let Some(entry) = net.get_mut(norm.as_str()) {
                *entry += delta;
                if let Some(c) = counts.get_mut(norm.as_str()) {
                    *c += 1;
                }
            }
        }
    }

    let get_w = |w: &InternWeights, k: &str| -> f32 {
        match k {
            "permanent" => w.permanent,
            "visual" => w.visual,
            "archivist" => w.archivist,
            "associator" => w.associator,
            "connector" => w.connector,
            "historian" => w.historian,
            "auditor" => w.auditor,
            _ => 1.0,
        }
    };

    let mut next = base.clone();
    let mut map = HashMap::new();
    let mut total_abs_shift = 0.0_f64;
    let mut positive_alignment = 0.0_f64;

    for k in keys {
        let cur = get_w(base, k);
        let cnt = counts[k];
        let step = if cnt == 0 {
            // Subtle regularization toward balanced recall when an intern has no negative evidence
            if k == "permanent" && cur < 1.2 {
                0.03
            } else {
                0.0
            }
        } else {
            let avg = net[k] / (cnt as f64 + 2.0);
            (avg * 0.25).clamp(-0.25, 0.25) as f32
        };
        let updated = ((cur + step).clamp(0.30, 2.20) * 100.0).round() / 100.0;
        total_abs_shift += (updated - cur).abs() as f64;
        if net[k] > 0.0 && updated >= cur {
            positive_alignment += net[k];
        }
        match k {
            "permanent" => next.permanent = updated,
            "visual" => next.visual = updated,
            "archivist" => next.archivist = updated,
            "associator" => next.associator = updated,
            "connector" => next.connector = updated,
            "historian" => next.historian = updated,
            "auditor" => next.auditor = updated,
            _ => {}
        }
        map.insert(k.to_string(), updated);
    }

    let est_gain = ((positive_alignment * 0.012) + (total_abs_shift * 0.02)).clamp(0.0, 0.25);
    (next, map, (est_gain * 10000.0).round() / 10000.0)
}

/// Normalize a `verification_check` string at lesson-add time so structured DSL predicates
/// stay intact, short literal markers become `contains:<marker>`, and natural-language
/// checklists become `manual:<text>` instead of failing as literal substring oracles.
pub fn normalize_verification_check(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut normalized = Vec::new();
    for part in trimmed.split(';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if p.starts_with("contains:")
            || p.starts_with("not_contains:")
            || p.starts_with("regex:")
            || p.starts_with("json_keys:")
            || p.starts_with("manual:")
        {
            normalized.push(p.to_string());
        } else if p.split_whitespace().count() <= 4 && p.chars().count() <= 48 {
            normalized.push(format!("contains:{p}"));
        } else {
            normalized.push(format!("manual:{p}"));
        }
    }
    if normalized.is_empty() {
        None
    } else {
        Some(normalized.join("; "))
    }
}

/// Deterministic matcher for lesson `trigger_pattern` against an incoming query.
/// Supports `regex:<pattern>`, direct case-insensitive phrase inclusion, or >=60%
/// significant token overlap (requiring at least 2 matching significant tokens).
pub fn matches_trigger_pattern(query: &str, trigger_pattern: &str) -> bool {
    let pat = trigger_pattern.trim();
    if pat.len() < 3 {
        return false;
    }
    if let Some(re_pat) = pat.strip_prefix("regex:") {
        let re_s = re_pat.trim();
        if re_s.is_empty() {
            return false;
        }
        return Regex::new(&format!("(?i){re_s}"))
            .map(|re| re.is_match(query))
            .unwrap_or(false);
    }
    let query_low = query.to_ascii_lowercase();
    let pat_low = pat.to_ascii_lowercase();
    if query_low.contains(&pat_low) {
        return true;
    }
    const STOP_WORDS: &[&str] = &[
        "when", "with", "from", "that", "this", "into", "before", "after", "using", "about",
        "have", "should", "must", "always", "never", "your",
    ];
    let query_tokens: HashSet<String> = query_low
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 4 && !STOP_WORDS.contains(t))
        .map(|s| s.to_string())
        .collect();
    let pat_tokens: Vec<String> = pat_low
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 4 && !STOP_WORDS.contains(t))
        .map(|s| s.to_string())
        .collect();
    if pat_tokens.len() < 2 {
        return false;
    }
    let hits = pat_tokens
        .iter()
        .filter(|t| query_tokens.contains(*t) || query_low.contains(t.as_str()))
        .count();
    hits >= 2 && (hits * 100 >= pat_tokens.len() * 60)
}

/// Deterministic machine-checkable verification contract engine (fixes Paper Entry P3).
/// Supports semicolon-separated predicates:
/// `contains:<txt>`, `not_contains:<txt>`, `regex:<pattern>`, `json_keys:<a,b,c>`, `manual:<note>`.
pub fn evaluate_verification_check(check: &str, output: &str) -> (bool, String) {
    let trimmed = check.trim();
    if trimmed.is_empty() {
        return (true, "no verification_check defined".into());
    }

    let low = output.to_ascii_lowercase();
    let mut clauses = Vec::new();

    for part in trimmed.split(';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some(arg) = p.strip_prefix("manual:") {
            clauses.push(format!("manual({})", arg.trim()));
        } else if let Some(arg) = p.strip_prefix("contains:") {
            if !low.contains(&arg.trim().to_ascii_lowercase()) {
                return (false, format!("missing required substring '{}'", arg.trim()));
            }
            clauses.push(format!("contains({}) ok", arg.trim()));
        } else if let Some(arg) = p.strip_prefix("not_contains:") {
            if low.contains(&arg.trim().to_ascii_lowercase()) {
                return (false, format!("forbidden substring '{}' present", arg.trim()));
            }
            clauses.push(format!("not_contains({}) ok", arg.trim()));
        } else if let Some(arg) = p.strip_prefix("regex:") {
            match Regex::new(arg.trim()) {
                Ok(re) => {
                    if !re.is_match(output) {
                        return (false, format!("regex '{}' did not match", arg.trim()));
                    }
                    clauses.push("regex ok".into());
                }
                Err(e) => return (false, format!("invalid regex '{}': {e}", arg.trim())),
            }
        } else if let Some(arg) = p.strip_prefix("json_keys:") {
            let parsed: Result<Value, _> = serde_json::from_str(output.trim());
            match parsed {
                Ok(Value::Object(obj)) => {
                    for k in arg.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        if !obj.contains_key(k) {
                            return (false, format!("missing required JSON key '{k}'"));
                        }
                    }
                    clauses.push("json_keys ok".into());
                }
                _ => return (false, "output is not a valid JSON object".into()),
            }
        } else if !low.contains(&p.to_ascii_lowercase()) {
            return (false, format!("check clause '{p}' did not match output"));
        } else {
            clauses.push("substring ok".into());
        }
    }

    (true, clauses.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_rejects_p8_zero_fix_and_heldout_forgetting() {
        let cfg = RsiSection::default();
        let p8_zero_fix = RsiGateInput {
            base_target_score: 0.40,
            candidate_target_score: 0.55,
            base_heldout_score: Some(0.90),
            candidate_heldout_score: Some(0.90),
            predicted_fixes: vec!["photonic-waveguide-routing".into()],
            actual_fixed: vec!["unrelated-task".into()],
            recall_p95_ms: 4.2,
            confirmed_passes: 2,
            surface: "brief_template".into(),
        };
        let dec = evaluate_promotion_gate(&p8_zero_fix, &cfg);
        assert!(!dec.accepted);
        assert!(dec.reject_reason.unwrap().contains("zero-fix"));

        let forgetting = RsiGateInput {
            base_target_score: 0.40,
            candidate_target_score: 0.55,
            base_heldout_score: Some(0.90),
            candidate_heldout_score: Some(0.84),
            predicted_fixes: vec!["task_a".into()],
            actual_fixed: vec!["task_a".into()],
            recall_p95_ms: 4.2,
            confirmed_passes: 2,
            surface: "brief_template".into(),
        };
        let dec2 = evaluate_promotion_gate(&forgetting, &cfg);
        assert!(!dec2.accepted);
        assert!(dec2.reject_reason.unwrap().contains("held-out retention"));

        let good = RsiGateInput {
            candidate_heldout_score: Some(0.90),
            ..forgetting
        };
        assert!(evaluate_promotion_gate(&good, &cfg).accepted);
    }

    #[test]
    fn cpu_weight_optimizer_boosts_helpful_interns() {
        let base = InternWeights::default();
        let signals = vec![
            InternFeedbackSignal {
                helpful: true,
                interns: vec!["associator".into(), "permanent".into()],
            },
            InternFeedbackSignal {
                helpful: true,
                interns: vec!["associator".into()],
            },
            InternFeedbackSignal {
                helpful: false,
                interns: vec!["historian".into()],
            },
        ];
        let (next, _, gain) = optimize_intern_weights_cpu(&base, &signals);
        assert!(next.associator > base.associator);
        assert!(next.historian < base.historian);
        assert!(gain > 0.0);
    }

    #[test]
    fn verification_check_enforces_contracts() {
        let spec = "contains:--quorum-seal 4; not_contains:--fast-sync 1; regex:quorum-seal\\s+4";
        let (ok, _) = evaluate_verification_check(spec, "Run locira-sync --quorum-seal 4 now.");
        assert!(ok);
        let (bad, msg) = evaluate_verification_check(spec, "Run --fast-sync 1");
        assert!(!bad);
        assert!(msg.contains("missing required"));
    }

    #[test]
    fn normalize_verification_check_distinguishes_markers_and_prose() {
        assert_eq!(
            normalize_verification_check("POKE509OK"),
            Some("contains:POKE509OK".into())
        );
        assert_eq!(
            normalize_verification_check(
                "Target state read back directly matches intended state before resolving"
            ),
            Some("manual:Target state read back directly matches intended state before resolving".into())
        );
        let mixed = normalize_verification_check(
            "contains:passed=true; Target state read back directly matches intended state",
        )
        .unwrap();
        let (ok, detail) = evaluate_verification_check(&mixed, "result: passed=true");
        assert!(ok, "expected manual clause not to fail check: {detail}");
    }

    #[test]
    fn matches_trigger_pattern_supports_regex_phrase_and_tokens() {
        assert!(matches_trigger_pattern(
            "please run lean4 insertionSort proof",
            "regex:insertionSort"
        ));
        assert!(matches_trigger_pattern(
            "When editing frontend routes, check API schema",
            "editing frontend"
        ));
        assert!(matches_trigger_pattern(
            "How do I configure concurrent sqlite WAL?",
            "configuring concurrent sqlite"
        ));
        assert!(!matches_trigger_pattern(
            "What temperature should I roast chicken?",
            "configuring concurrent sqlite"
        ));
    }
}
