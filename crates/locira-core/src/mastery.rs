use crate::config::MasterySection;
use crate::types::{LessonStage, Outcome};

/// Bayesian/EMA trust update matching SPEC Section 4.3.
pub fn update_trust(current: f64, outcome: Outcome) -> f64 {
    let next = match outcome {
        Outcome::Success => current + 0.14 * (1.0 - current),
        // Multiplicative near-miss decay (~25% of failure severity; half-life ~9.55 events).
        Outcome::Partial => current * 0.93,
        Outcome::Failure => current - 0.28 * current,
    };
    next.clamp(0.0, 1.0)
}

/// Time-based exponential idle trust decay toward `idle_decay_floor`.
/// Semigroup-exact (`exp(-(dt1+dt2)/tau) == exp(-dt1/tau)*exp(-dt2/tau)`), so
/// re-anchoring `last_decay_at = now` on sleep runs is idempotent and never quarantines.
pub fn apply_idle_trust_decay(
    trust: f64,
    anchor_ts: i64,
    now_ts: i64,
    cfg: &MasterySection,
) -> f64 {
    if cfg.idle_decay_days <= 0.0 || anchor_ts <= 0 || now_ts <= anchor_ts {
        return trust.clamp(0.0, 1.0);
    }
    let floor = cfg
        .idle_decay_floor
        .clamp((cfg.quarantine_threshold + 0.05).min(0.95), 0.95);
    if trust <= floor {
        return trust.clamp(0.0, 1.0);
    }
    let dt_days = (now_ts - anchor_ts) as f64 / 86_400.0;
    let factor = (-dt_days / cfg.idle_decay_days).exp();
    (floor + (trust - floor) * factor).clamp(0.0, 1.0)
}

/// Evaluate Mastery Gate state transition from accumulated evidence.
pub fn evaluate_mastery_stage(
    current_stage: LessonStage,
    success_count: i64,
    failure_count: i64,
    distinct_sessions: i64,
    trust_score: f64,
    cfg: &MasterySection,
) -> (LessonStage, bool) {
    evaluate_mastery_stage_with_partials(
        current_stage,
        success_count,
        failure_count,
        0,
        distinct_sessions,
        trust_score,
        cfg,
    )
}

/// Evaluate Mastery Gate state transition including partial (near-miss) outcomes
/// weighted at 25% of a failure in the effective failure ratio.
pub fn evaluate_mastery_stage_with_partials(
    current_stage: LessonStage,
    success_count: i64,
    failure_count: i64,
    partial_count: i64,
    distinct_sessions: i64,
    trust_score: f64,
    cfg: &MasterySection,
) -> (LessonStage, bool) {
    if trust_score < cfg.quarantine_threshold {
        return (LessonStage::Demoted, true);
    }

    let weighted_partial = 0.25 * (partial_count.max(0) as f64);
    let total = ((success_count + failure_count) as f64 + weighted_partial).max(1.0);
    let fail_ratio = (failure_count as f64 + weighted_partial) / total;

    if success_count >= cfg.min_successes
        && distinct_sessions >= cfg.min_distinct_sessions
        && trust_score >= cfg.min_trust
        && fail_ratio <= cfg.max_failure_ratio
    {
        return (LessonStage::Graduated, false);
    }

    if current_stage == LessonStage::Graduated && fail_ratio > cfg.max_failure_ratio {
        return (LessonStage::Probationary, false);
    }

    if success_count >= 2 {
        (LessonStage::Probationary, false)
    } else {
        (LessonStage::Candidate, false)
    }
}

pub fn mastery_multiplier(stage: Option<LessonStage>, quarantined: bool) -> f64 {
    if quarantined {
        return 0.0;
    }
    match stage {
        Some(LessonStage::Graduated) => 1.25,
        Some(LessonStage::Probationary) => 1.00,
        Some(LessonStage::Candidate) => 0.75,
        Some(LessonStage::Demoted) => 0.0,
        None => 1.0,
    }
}

pub fn compute_comet_urgency(now_ts: i64, event_time: Option<i64>, ephemeral: bool) -> f64 {
    if !ephemeral {
        return 0.0;
    }
    let Some(ev) = event_time else {
        return 0.0;
    };
    let dt_days = (now_ts - ev) as f64 / 86400.0;
    let sigma = 3.0_f64;
    0.60 * (-((dt_days * dt_days) / (2.0 * sigma * sigma))).exp()
}

pub fn compute_salience(
    access_count: i64,
    last_accessed_ts: i64,
    now_ts: i64,
    pinned: bool,
    ephemeral: bool,
    event_time: Option<i64>,
) -> f64 {
    let dt_days = ((now_ts - last_accessed_ts).max(0) as f64) / 86400.0;
    let base = (0.5 + 0.12 * (1.0 + access_count.max(0) as f64).ln()).clamp(0.5, 1.5);
    let recency = (-dt_days / 69.0).exp();
    let pin_boost = if pinned { 0.35 } else { 0.0 };
    let comet = compute_comet_urgency(now_ts, event_time, ephemeral);
    (base * recency + pin_boost + comet).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mastery_gate_requires_more_than_a_couple_successes_and_distinct_sessions() {
        let cfg = MasterySection::default();

        // 1 win -> candidate
        let t1 = update_trust(0.65, Outcome::Success);
        let (s1, q1) = evaluate_mastery_stage(LessonStage::Candidate, 1, 0, 1, t1, &cfg);
        assert_eq!(s1, LessonStage::Candidate);
        assert!(!q1);

        // 2 wins -> probationary (still not permanent!)
        let t2 = update_trust(t1, Outcome::Success);
        let (s2, q2) = evaluate_mastery_stage(s1, 2, 0, 2, t2, &cfg);
        assert_eq!(s2, LessonStage::Probationary);
        assert!(!q2);

        // 3 wins in only 1 session -> stays probationary (anti-gaming)
        let t3 = update_trust(t2, Outcome::Success);
        let (s3_same_session, _) = evaluate_mastery_stage(s2, 3, 0, 1, t3, &cfg);
        assert_eq!(s3_same_session, LessonStage::Probationary);

        // 3 wins across >= 2 sessions & high trust -> graduated!
        let (s3, q3) = evaluate_mastery_stage(s2, 3, 0, 2, t3, &cfg);
        assert_eq!(s3, LessonStage::Graduated);
        assert!(!q3);
    }

    #[test]
    fn repeated_failures_trigger_quarantine() {
        let cfg = MasterySection::default();
        let mut trust = 0.65;
        trust = update_trust(trust, Outcome::Failure);
        trust = update_trust(trust, Outcome::Failure);
        let (stage, quarantined) =
            evaluate_mastery_stage(LessonStage::Candidate, 1, 2, 2, trust, &cfg);
        assert!(quarantined);
        assert_eq!(stage, LessonStage::Demoted);
    }

    #[test]
    fn partial_outcome_strictly_decays_below_and_above_0_7() {
        let low = update_trust(0.30, Outcome::Partial);
        assert!(low < 0.30, "expected decay below 0.30, got {low}");
        let high = update_trust(0.78, Outcome::Partial);
        assert!(high < 0.78, "expected decay below 0.78, got {high}");
    }

    #[test]
    fn chronic_near_misses_block_graduation() {
        let cfg = MasterySection::default();
        let (stage, quarantined) = evaluate_mastery_stage_with_partials(
            LessonStage::Probationary,
            3,
            0,
            4,
            3,
            0.80,
            &cfg,
        );
        assert!(!quarantined);
        assert_eq!(stage, LessonStage::Probationary);
    }

    #[test]
    fn idle_trust_decay_cools_unused_lessons_without_quarantine() {
        let cfg = MasterySection::default();
        assert!((apply_idle_trust_decay(0.90, 1_000_000, 1_000_000, &cfg) - 0.90).abs() < 1e-9);

        let base_ts = 1_700_000_000_i64;
        let after_90d = apply_idle_trust_decay(0.90, base_ts, base_ts + 90 * 86_400, &cfg);
        let expected_90d = 0.55 + (0.90 - 0.55) * (-1.0_f64).exp();
        assert!((after_90d - expected_90d).abs() < 1e-9);

        // Semigroup idempotency: 45d + 45d == 90d
        let after_45d = apply_idle_trust_decay(0.90, base_ts, base_ts + 45 * 86_400, &cfg);
        let after_45_plus_45 =
            apply_idle_trust_decay(after_45d, base_ts + 45 * 86_400, base_ts + 90 * 86_400, &cfg);
        assert!((after_45_plus_45 - after_90d).abs() < 1e-9);

        // Never decays below floor / into quarantine
        let after_1000d = apply_idle_trust_decay(0.90, base_ts, base_ts + 1000 * 86_400, &cfg);
        assert!(after_1000d >= cfg.idle_decay_floor - 1e-9);
        assert!(after_1000d > cfg.quarantine_threshold);
    }
}
