use crate::kinematics::{solve_kinematics, DofStatus, KinematicSolution};
use crate::model::{ClutchState, CouplingKind, MentalModel};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViolationSeverity {
    Fatal,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ViolationCode {
    BindUpOverconstrained,
    FreewheelUnderconstrained,
    MissingTorqueReaction,
    UnactuatedClutch,
    UncooledSlipHeat,
    UnsupportedRotatingShaft,
    UnsealedFluidBoundary,
    EnergyImbalance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsViolation {
    pub code: ViolationCode,
    pub severity: ViolationSeverity,
    pub message: String,
    pub parts: Vec<String>,
    pub repair_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsCheckReport {
    pub valid: bool,
    pub kinematics: KinematicSolution,
    pub violations: Vec<PhysicsViolation>,
    pub latency_us: u64,
}

/// Run the deterministic 8-rule Physical Conscience Checker over a MentalModel.
pub fn check_mental_model(model: &MentalModel) -> PhysicsCheckReport {
    let t0 = Instant::now();
    let kin = solve_kinematics(model);
    let mut violations: Vec<PhysicsViolation> = Vec::new();

    let grounded_parts: BTreeSet<&str> = model
        .parts
        .iter()
        .filter(|p| p.grounded)
        .map(|p| p.id.as_str())
        .collect();
    let has_fluid_housing = model.parts.iter().any(|p| p.grounded && p.contains_fluid);

    // 1. BIND_UP_OVERCONSTRAINED
    if kin.dof_status == DofStatus::OverconstrainedBindUp {
        let joined = kin.conflict_details.join("; ");
        let involved: Vec<String> = model
            .parts
            .iter()
            .filter(|p| joined.contains(&p.id) || kin.conflict_details.iter().any(|d| d.contains(&p.id)))
            .map(|p| p.id.clone())
            .collect();
        violations.push(PhysicsViolation {
            code: ViolationCode::BindUpOverconstrained,
            severity: ViolationSeverity::Fatal,
            message: joined,
            parts: involved,
            repair_hint: "Release one conflicting brake band or lockup clutch before applying the next gear path.".into(),
        });
    }

    // 2. FREEWHEEL_UNDERCONSTRAINED
    if kin.dof_status == DofStatus::UnderconstrainedFreewheel {
        violations.push(PhysicsViolation {
            code: ViolationCode::FreewheelUnderconstrained,
            severity: ViolationSeverity::Fatal,
            message: "Input is rotating, yet output angular velocity is unconstrained (freewheeling / zero torque transfer).".into(),
            parts: model
                .parts
                .iter()
                .filter(|p| p.is_output && !kin.part_omega.contains_key(&p.id))
                .map(|p| p.id.clone())
                .collect(),
            repair_hint: "Hold a reaction member (e.g., ring gear or carrier via brake band/clutch) or lock two planetary members together.".into(),
        });
    }

    // 3. MISSING_TORQUE_REACTION
    if let Some(ratio) = kin.overall_ratio {
        if (ratio - 1.0).abs() > 0.02 {
            let has_reaction_path = model.connections.iter().any(|c| match &c.kind {
                CouplingKind::ReactsToHousing => true,
                CouplingKind::ClutchElement { state, .. } if *state != ClutchState::Open => {
                    grounded_parts.contains(c.from_part.as_str())
                        || grounded_parts.contains(c.to_part.as_str())
                }
                CouplingKind::RigidLock => {
                    grounded_parts.contains(c.from_part.as_str())
                        || grounded_parts.contains(c.to_part.as_str())
                }
                _ => false,
            }) || model.parts.iter().any(|p| p.grounded && !p.archetype_id.contains("housing"));

            let has_non_housing_reaction_link = model.connections.iter().any(|c| {
                matches!(c.kind, CouplingKind::ReactsToHousing)
                    || (matches!(
                        c.kind,
                        CouplingKind::ClutchElement {
                            state: ClutchState::Locked | ClutchState::Slipping,
                            ..
                        }
                    ) && (grounded_parts.contains(c.from_part.as_str())
                        || grounded_parts.contains(c.to_part.as_str())))
            });

            if !has_reaction_path || (!has_non_housing_reaction_link && !model.planetary_sets.is_empty()) {
                violations.push(PhysicsViolation {
                    code: ViolationCode::MissingTorqueReaction,
                    severity: ViolationSeverity::Fatal,
                    message: format!(
                        "Overall ratio is {ratio:.2}:1 (reaction torque {:.1} N*m required), but no grounded reaction torque path reaches the housing.",
                        kin.reaction_torque_nm
                    ),
                    parts: model.parts.iter().filter(|p| p.archetype_id.contains("housing") || p.archetype_id.contains("ring")).map(|p| p.id.clone()).collect(),
                    repair_hint: "Connect a grounded brake band, locked reaction clutch, or ReactsToHousing support from the reaction gear/countershaft to the case.".into(),
                });
            }
        }
    }

    // 4. UNACTUATED_CLUTCH & 5. UNCOOLED_SLIP_HEAT
    let has_any_cooler_link = |part_id: &str| {
        model.connections.iter().any(|c| {
            matches!(c.kind, CouplingKind::DissipatesHeatTo)
                && (c.from_part == part_id || c.to_part == part_id)
        })
    };
    let has_any_actuator_link = |part_id: &str| {
        model.connections.iter().any(|c| {
            matches!(c.kind, CouplingKind::Actuates)
                && (c.from_part == part_id || c.to_part == part_id)
        })
    };

    for c in &model.connections {
        if let CouplingKind::ClutchElement { state, .. } = &c.kind {
            if matches!(state, ClutchState::Locked | ClutchState::Slipping) {
                let actuated = has_any_actuator_link(&c.from_part)
                    || has_any_actuator_link(&c.to_part)
                    || has_any_actuator_link(&c.id);
                if !actuated {
                    violations.push(PhysicsViolation {
                        code: ViolationCode::UnactuatedClutch,
                        severity: ViolationSeverity::Warning,
                        message: format!(
                            "Clutch coupling '{}' ({} <-> {}) is {:?} without an Actuates control link (e.g., hydraulic piston or servo).",
                            c.id, c.from_part, c.to_part, state
                        ),
                        parts: vec![c.from_part.clone(), c.to_part.clone()],
                        repair_hint: "Add a hydraulic apply piston or servo actuator connected via CouplingKind::Actuates.".into(),
                    });
                }
            }
            if *state == ClutchState::Slipping {
                let cooled = has_any_cooler_link(&c.from_part)
                    || has_any_cooler_link(&c.to_part)
                    || has_any_cooler_link(&c.id);
                if !cooled {
                    let watts = kin.slip_heat_watts.get(&c.id).copied().unwrap_or(0.0);
                    violations.push(PhysicsViolation {
                        code: ViolationCode::UncooledSlipHeat,
                        severity: ViolationSeverity::Fatal,
                        message: format!(
                            "Slipping clutch '{}' dissipates ~{watts:.0} W with no DissipatesHeatTo cooler path (thermal runaway/glazing risk).",
                            c.id
                        ),
                        parts: vec![c.from_part.clone(), c.to_part.clone()],
                        repair_hint: "Route ATF flow from the slipping clutch pack to an oil_cooler_heat_exchanger via DissipatesHeatTo.".into(),
                    });
                }
            }
        }
    }

    // 6. UNSUPPORTED_ROTATING_SHAFT & 7. UNSEALED_FLUID_BOUNDARY
    for p in &model.parts {
        if p.archetype_id == "rotating_shaft" && !p.grounded {
            let has_bearing = model.connections.iter().any(|c| {
                matches!(c.kind, CouplingKind::BearingSupport)
                    && (c.from_part == p.id || c.to_part == p.id)
            });
            if !has_bearing {
                violations.push(PhysicsViolation {
                    code: ViolationCode::UnsupportedRotatingShaft,
                    severity: ViolationSeverity::Warning,
                    message: format!(
                        "Rotating shaft '{}' has no BearingSupport connecting it to the grounded housing.",
                        p.id
                    ),
                    parts: vec![p.id.clone()],
                    repair_hint: "Add rolling_bearing or journal_bearing linked via CouplingKind::BearingSupport.".into(),
                });
            }
            if p.is_external_port && has_fluid_housing {
                let has_seal = model.connections.iter().any(|c| {
                    matches!(c.kind, CouplingKind::DynamicSeal)
                        && (c.from_part == p.id || c.to_part == p.id)
                });
                if !has_seal {
                    violations.push(PhysicsViolation {
                        code: ViolationCode::UnsealedFluidBoundary,
                        severity: ViolationSeverity::Warning,
                        message: format!(
                            "External rotating shaft '{}' exits a fluid-filled housing without a DynamicSeal.",
                            p.id
                        ),
                        parts: vec![p.id.clone()],
                        repair_hint: "Install a lip_seal at the housing bore via CouplingKind::DynamicSeal.".into(),
                    });
                }
            }
        }
    }

    // 8. ENERGY_IMBALANCE (per-part power p = torque * omega; flag if output > input + 2%)
    let p_in = model
        .parts
        .iter()
        .filter(|p| !p.is_output)
        .filter_map(|p| {
            let t = p.driven_torque_nm?;
            let w = kin.part_omega.get(&p.id).copied().or(kin.input_omega_rad_s)?;
            Some((t * w).abs())
        })
        .sum::<f64>();
    let p_out_explicit = model
        .parts
        .iter()
        .filter(|p| p.is_output)
        .filter_map(|p| {
            let t = p.driven_torque_nm?;
            let w = kin.part_omega.get(&p.id).copied().or(kin.output_omega_rad_s)?;
            Some((t * w).abs())
        })
        .sum::<f64>();
    if p_in > 1e-3 && p_out_explicit > p_in * 1.02 {
        violations.push(PhysicsViolation {
            code: ViolationCode::EnergyImbalance,
            severity: ViolationSeverity::Fatal,
            message: format!(
                "Output power ({p_out_explicit:.1} W) exceeds input power ({p_in:.1} W) violating conservation of energy."
            ),
            parts: model.parts.iter().filter(|p| p.is_output).map(|p| p.id.clone()).collect(),
            repair_hint: "Verify torque-ratio scaling (tau_out = tau_in * omega_in / omega_out) or declare an auxiliary power source.".into(),
        });
    }

    let valid = !violations
        .iter()
        .any(|v| v.severity == ViolationSeverity::Fatal || v.severity == ViolationSeverity::Warning);

    PhysicsCheckReport {
        valid,
        kinematics: kin,
        violations,
        latency_us: t0.elapsed().as_micros() as u64,
    }
}
