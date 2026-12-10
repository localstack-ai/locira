use crate::config::MasterySection;
use crate::types::{LessonStage, Outcome};

/// Bayesian/EMA trust update matching SPEC Section 4.3.
pub fn update_trust(current: f64, outcome: Outcome) -> f64 {
    let next = match outcome {
        Outcome::Success => current + 0.14 * (1.0 - current),
        Outcome::Partial => current + 0.03 * (0.7 - current),
        Outcome::Failure => current - 0.28 * current,
    };
    next.clamp(0.0, 1.0)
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
    if trust_score < cfg.quarantine_threshold {
        return (LessonStage::Demoted, true);
    }

    let total = (success_count + failure_count).max(1) as f64;
    let fail_ratio = failure_count as f64 / total;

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
    base * recency + pin_boost + comet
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
}
