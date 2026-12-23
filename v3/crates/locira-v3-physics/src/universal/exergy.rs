use crate::constraints::ViolationSeverity;
use crate::universal::bond_net::{BondGraph, ElementKind};
use crate::universal::integrator::ThresholdHit;
use locira_v3_schema::PhysicalDomain;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExergyViolationCode {
    ExergyPerpetualMotion,
    ExergySecondLawViolation,
    ExergyUnroutedDissipation,
    PhaseClampPinned,
    ThresholdTriggered,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExergyViolation {
    pub code: ExergyViolationCode,
    pub severity: ViolationSeverity,
    pub nodes: Vec<String>,
    pub message: String,
    pub repair_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExergyReport {
    pub valid: bool,
    pub total_energy_dissipated_j: f64,
    pub violations: Vec<ExergyViolation>,
}

pub struct SimulationTraceSummary<'a> {
    pub duration_s: f64,
    pub total_energy_dissipated_j: f64,
    pub node_avg_dissipation_w: &'a BTreeMap<String, f64>,
    pub node_final_dissipation_w: &'a BTreeMap<String, f64>,
    pub clamp_active_time_s: &'a BTreeMap<String, f64>,
    pub threshold_hits: &'a [ThresholdHit],
    pub negative_entropy_detected: bool,
    pub non_finite_detected: bool,
}

/// Thermodynamic 1st & 2nd Law (Exergy) Auditor for any BondGraph.
pub fn audit_exergy(graph: &BondGraph, summary: &SimulationTraceSummary<'_>) -> ExergyReport {
    let mut violations = Vec::new();

    // 1. First & Second Law + finiteness validation across ALL element kinds
    for n in &graph.nodes {
        match &n.kind {
            ElementKind::EffortSource { effort } if !effort.is_finite() => {
                violations.push(ExergyViolation {
                    code: ExergyViolationCode::ExergySecondLawViolation,
                    severity: ViolationSeverity::Fatal,
                    nodes: vec![n.id.clone()],
                    message: format!("EffortSource '{}' has non-finite effort ({effort}).", n.id),
                    repair_hint: "Set a finite effort source value.".into(),
                });
            }
            ElementKind::FlowSource { flow } if !flow.is_finite() => {
                violations.push(ExergyViolation {
                    code: ExergyViolationCode::ExergySecondLawViolation,
                    severity: ViolationSeverity::Fatal,
                    nodes: vec![n.id.clone()],
                    message: format!("FlowSource '{}' has non-finite flow ({flow}).", n.id),
                    repair_hint: "Set a finite flow source value.".into(),
                });
            }
            ElementKind::Ground { reference_effort } if !reference_effort.is_finite() => {
                violations.push(ExergyViolation {
                    code: ExergyViolationCode::ExergySecondLawViolation,
                    severity: ViolationSeverity::Fatal,
                    nodes: vec![n.id.clone()],
                    message: format!("Ground '{}' has non-finite reference ({reference_effort}).", n.id),
                    repair_hint: "Set a finite ground reference effort.".into(),
                });
            }
            ElementKind::Resistor {
                resistance,
                thermal_target,
            } => {
                if *resistance <= 0.0 || !resistance.is_finite() {
                    violations.push(ExergyViolation {
                        code: ExergyViolationCode::ExergyPerpetualMotion,
                        severity: ViolationSeverity::Fatal,
                        nodes: vec![n.id.clone()],
                        message: format!(
                            "Passive resistor '{}' has non-positive or non-finite resistance ({resistance:.3}), injecting free energy (violates 1st & 2nd Laws).",
                            n.id
                        ),
                        repair_hint: "Enforce finite resistance > 0 for all passive dissipators.".into(),
                    });
                } else if n.domain != PhysicalDomain::Thermal && thermal_target.is_none() {
                    let avg_w = summary.node_avg_dissipation_w.get(&n.id).copied().unwrap_or(0.0);
                    let final_w = summary.node_final_dissipation_w.get(&n.id).copied().unwrap_or(0.0);
                    // Only flag sustained continuous unrouted dissipation (not brief transient charging/switching pulses).
                    if avg_w > 50.0 && final_w > 25.0 {
                        violations.push(ExergyViolation {
                            code: ExergyViolationCode::ExergyUnroutedDissipation,
                            severity: ViolationSeverity::Warning,
                            nodes: vec![n.id.clone()],
                            message: format!(
                                "Dissipator '{}' sheds sustained ~{avg_w:.1} W (end ~{final_w:.1} W) without a thermal_target buffer/sink (thermal runaway risk).",
                                n.id
                            ),
                            repair_hint: "Route dissipated power to a Thermal Compliance buffer and cooler.".into(),
                        });
                    }
                }
            }
            ElementKind::Compliance { capacitance, initial_effort } => {
                if *capacitance <= 0.0 || !capacitance.is_finite() || !initial_effort.is_finite() {
                    violations.push(ExergyViolation {
                        code: ExergyViolationCode::ExergyPerpetualMotion,
                        severity: ViolationSeverity::Fatal,
                        nodes: vec![n.id.clone()],
                        message: format!(
                            "Compliance '{}' has invalid parameters (capacitance={capacitance}, initial_effort={initial_effort}).",
                            n.id
                        ),
                        repair_hint: "Capacitance/thermal mass must be strictly positive and finite.".into(),
                    });
                }
            }
            ElementKind::Inertia { inertia, initial_flow, viscous_drag } => {
                if *inertia <= 0.0
                    || !inertia.is_finite()
                    || !initial_flow.is_finite()
                    || *viscous_drag < 0.0
                    || !viscous_drag.is_finite()
                {
                    violations.push(ExergyViolation {
                        code: ExergyViolationCode::ExergyPerpetualMotion,
                        severity: ViolationSeverity::Fatal,
                        nodes: vec![n.id.clone()],
                        message: format!(
                            "Inertia '{}' has invalid parameters (inertia={inertia}, initial_flow={initial_flow}, viscous_drag={viscous_drag}).",
                            n.id
                        ),
                        repair_hint: "Inertia must be > 0, viscous_drag >= 0, and all parameters finite.".into(),
                    });
                }
            }
            ElementKind::Gyrator {
                modulus,
                internal_resistance,
                ..
            } => {
                if *internal_resistance <= 0.0 || !internal_resistance.is_finite() || !modulus.is_finite() {
                    violations.push(ExergyViolation {
                        code: ExergyViolationCode::ExergyPerpetualMotion,
                        severity: ViolationSeverity::Fatal,
                        nodes: vec![n.id.clone()],
                        message: format!(
                            "Gyrator '{}' has invalid parameters (modulus={modulus}, internal_resistance={internal_resistance}).",
                            n.id
                        ),
                        repair_hint: "Gyrator internal resistance must be strictly positive and finite.".into(),
                    });
                }
            }
            ElementKind::Transformer { ratio } if !ratio.is_finite() => {
                violations.push(ExergyViolation {
                    code: ExergyViolationCode::ExergySecondLawViolation,
                    severity: ViolationSeverity::Fatal,
                    nodes: vec![n.id.clone()],
                    message: format!("Transformer '{}' has non-finite ratio ({ratio}).", n.id),
                    repair_hint: "Set a finite non-zero transformer ratio.".into(),
                });
            }
            _ => {}
        }
    }

    if summary.non_finite_detected {
        violations.push(ExergyViolation {
            code: ExergyViolationCode::ExergySecondLawViolation,
            severity: ViolationSeverity::Fatal,
            nodes: Vec::new(),
            message: "Non-finite numerical divergence detected during rollout.".into(),
            repair_hint: "Reduce timestep or add series damping/compliance to stiff coupled loops.".into(),
        });
    }

    if summary.negative_entropy_detected {
        violations.push(ExergyViolation {
            code: ExergyViolationCode::ExergySecondLawViolation,
            severity: ViolationSeverity::Fatal,
            nodes: Vec::new(),
            message: "Negative passive entropy generation detected during rollout.".into(),
            repair_hint: "Verify all passive resistive paths produce Q = dE^2 / R >= 0.".into(),
        });
    }

    // 2. Flag finite latent phase clamps that stay pinned > 40% of the active rollout (e.g. wet steak steaming!)
    for n in &graph.nodes {
        if let ElementKind::ThresholdClamp {
            latent_reservoir,
            threshold_effort,
            triggered_label,
            ..
        } = &n.kind
        {
            if *latent_reservoir > 0.0 && *latent_reservoir < 1e14 {
                let pinned_s = summary.clamp_active_time_s.get(&n.id).copied().unwrap_or(0.0);
                if summary.duration_s > 0.0 && pinned_s / summary.duration_s > 0.40 {
                    violations.push(ExergyViolation {
                        code: ExergyViolationCode::PhaseClampPinned,
                        severity: ViolationSeverity::Warning,
                        nodes: vec![n.id.clone()],
                        message: format!(
                            "{triggered_label}: '{name}' remained pinned at {threshold_effort:.1} for {pinned_s:.1}s / {:.0}s (latent reservoir absorbed input energy).",
                            summary.duration_s,
                            name = n.name
                        ),
                        repair_hint: "Remove latent phase barrier (e.g. pat surface dry) or raise sustained heat budget.".into(),
                    });
                }
            }
        }
    }

    // 3. Emit threshold sensor hits
    for hit in summary.threshold_hits {
        violations.push(ExergyViolation {
            code: ExergyViolationCode::ThresholdTriggered,
            severity: hit.severity,
            nodes: vec![hit.node_id.clone()],
            message: format!(
                "{}: node '{}' crossed {:.1} (reached {:.1} at t={:.2}s).",
                hit.label, hit.node_id, hit.threshold, hit.observed_effort, hit.at_s
            ),
            repair_hint: "Adjust thermal mass, resistance, cooling, or timing event to keep effort within target window.".into(),
        });
    }

    let valid = !violations
        .iter()
        .any(|v| v.severity == ViolationSeverity::Fatal || v.severity == ViolationSeverity::Warning);

    ExergyReport {
        valid,
        total_energy_dissipated_j: summary.total_energy_dissipated_j,
        violations,
    }
}
