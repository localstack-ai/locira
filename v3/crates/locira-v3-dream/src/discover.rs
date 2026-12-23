use crate::analogy::sleep_discover_analogies;
use anyhow::Result;
use locira_v3_physics::{
    build_cnc_tool_thermal_graph, build_dc_motor_graph, build_ev_battery_graph,
    build_hvac_room_graph, build_rocket_nozzle_graph, build_snubber_bond_graph,
    build_steak_bond_graph, build_suspension_graph, build_transmission_bond_graph,
    simulate_bond_graph, BondEdge, BondGraph, BondNode, ClampDirection, ElementKind, SteakMode,
    ViolationSeverity,
};
use locira_v3_schema::{PhysicalDomain, StoredHypothesis, V3Store};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamDiscoveryRequest {
    pub problem: String,
    pub base_scenario: String,
    #[serde(default = "default_mutations")]
    pub num_mutations: usize,
}

fn default_mutations() -> usize {
    48
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateEvaluation {
    pub id: String,
    pub title: String,
    pub source_analogy: Option<String>,
    pub accepted: bool,
    pub reject_reason: Option<String>,
    pub novelty_score: f64,
    pub simplicity_score: f64,
    pub performance_score: f64,
    pub combined_score: f64,
    pub falsification_test: String,
    pub graph: BondGraph,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamDiscoveryReport {
    pub problem: String,
    pub total_evaluated: usize,
    pub accepted_count: usize,
    pub rejected_physics_count: usize,
    pub eval_latency_us: u64,
    pub evals_per_sec: f64,
    pub top_hypotheses: Vec<StoredHypothesis>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingElementHypothesis {
    pub element_description: String,
    pub predicted_effort: f64,
    pub observed_effort: f64,
    pub error: f64,
    pub simplicity_penalty: f64,
    pub score: f64,
}

struct MutationCandidate {
    id: String,
    title: String,
    source_analogy: Option<String>,
    novelty: f64,
    added_elements: usize,
    graph: BondGraph,
    duration_s: f64,
    falsification: String,
}

/// AlphaEvolve-style parallel CPU Dream Hypothesis Discovery Engine.
/// Supports all major physical domains, rejects 100% of physically impossible proposals
/// (SCAP conflicts or any Fatal/Warning Exergy violation), computes Pareto-dominance boosts,
/// and stages only survivors in the quarantined `v3_hypotheses` table.
pub fn run_dream_discovery(
    store: &V3Store,
    req: &DreamDiscoveryRequest,
) -> Result<DreamDiscoveryReport> {
    let t0 = Instant::now();
    if store.list_analogies(None)?.is_empty() {
        sleep_discover_analogies(store, 0.55)?;
    }

    let n_mut = req.num_mutations.clamp(12, 512);
    let mut candidates: Vec<MutationCandidate> = Vec::with_capacity(n_mut);
    let low = req.base_scenario.to_ascii_lowercase();

    let (base_graph, base_dur, target_node, domain, sc_kind) =
        if low.contains("steak") || low.contains("thermal") {
            let (g, d) = build_steak_bond_graph(SteakMode::ThinPanCollapse);
            (g, d, "skillet".to_string(), "thermal".to_string(), "thermal")
        } else if low.contains("trans") || low.contains("drivetrain") {
            let (g, d) = build_transmission_bond_graph(false, false);
            (g, d, "atf_mass".to_string(), "mechanical_rotation".to_string(), "trans")
        } else if low.contains("battery") || low.contains("ev") {
            let (g, d) = build_ev_battery_graph(true);
            (g, d, "cell_temp".to_string(), "ev_battery".to_string(), "battery")
        } else if low.contains("susp") || low.contains("shock") {
            let (g, d) = build_suspension_graph(true);
            (g, d, "body_mass".to_string(), "vehicle_suspension".to_string(), "suspension")
        } else if low.contains("motor") || low.contains("rotor") {
            let (g, d) = build_dc_motor_graph(false);
            (g, d, "winding_t".to_string(), "electromechanical".to_string(), "motor")
        } else if low.contains("rocket") || low.contains("nozzle") {
            let (g, d) = build_rocket_nozzle_graph(true);
            (g, d, "wall_c".to_string(), "aerospace_rocket".to_string(), "rocket")
        } else if low.contains("cnc") || low.contains("endmill") {
            let (g, d) = build_cnc_tool_thermal_graph(true);
            (g, d, "tip_c".to_string(), "cnc_machining".to_string(), "cnc")
        } else if low.contains("hvac") || low.contains("shed") {
            let (g, d) = build_hvac_room_graph(true);
            (g, d, "room".to_string(), "building_hvac".to_string(), "hvac")
        } else {
            let dom = if low.contains("electr") || low.contains("rc") {
                PhysicalDomain::Electrical
            } else {
                PhysicalDomain::Hydraulic
            };
            let (g, d) = build_snubber_bond_graph(dom, false);
            (g, d, "node_c".to_string(), dom.as_str().to_string(), "snubber")
        };

    let base_trace = simulate_bond_graph(&base_graph, base_dur, 200);
    let base_peak = base_trace.peak_efforts.get(&target_node).copied().unwrap_or(100.0);

    for idx in 0..n_mut {
        let mut g = base_graph.clone();
        // Deliberately inject ~20% invalid mutations to verify Tier 1 kills 100% of impossible physics.
        if idx % 10 == 0 {
            g.nodes.push(BondNode::new(
                "r_perpetual",
                "Free-Energy Negative R",
                PhysicalDomain::MechanicalRotation,
                ElementKind::Resistor { resistance: -4.0, thermal_target: None },
            ));
            g.bonds.push(BondEdge::new("b_bad_pm", &target_node, "r_perpetual", PhysicalDomain::MechanicalRotation));
            candidates.push(MutationCandidate {
                id: format!("hyp_{}_{idx}", req.base_scenario),
                title: format!("Invalid Negative-R Mutation #{idx}"),
                source_analogy: None,
                novelty: 0.9,
                added_elements: 1,
                graph: g,
                duration_s: base_dur,
                falsification: "Immediately falsified by 1st/2nd Law (negative passive resistance).".into(),
            });
            continue;
        }
        if idx % 10 == 5 {
            g.nodes.push(BondNode::new("j1_bad", "Conflicting 1-Junction", PhysicalDomain::MechanicalRotation, ElementKind::Junction1));
            g.nodes.push(BondNode::new("sf_a", "Drive A (300)", PhysicalDomain::MechanicalRotation, ElementKind::FlowSource { flow: 300.0 }));
            g.nodes.push(BondNode::new("sf_b", "Brake B (0)", PhysicalDomain::MechanicalRotation, ElementKind::FlowSource { flow: 0.0 }));
            g.bonds.push(BondEdge::new("bc1", "sf_a", "j1_bad", PhysicalDomain::MechanicalRotation));
            g.bonds.push(BondEdge::new("bc2", "sf_b", "j1_bad", PhysicalDomain::MechanicalRotation));
            candidates.push(MutationCandidate {
                id: format!("hyp_{}_{idx}", req.base_scenario),
                title: format!("Invalid SCAP Bind-Up Mutation #{idx}"),
                source_analogy: None,
                novelty: 0.85,
                added_elements: 3,
                graph: g,
                duration_s: base_dur,
                falsification: "Immediately falsified by SCAP flow conflict on Junction1.".into(),
            });
            continue;
        }

        match sc_kind {
            "thermal" => {
                let cap_boost = 400.0 + ((idx * 173) % 1600) as f64;
                let pan_r_new = 0.08 + ((idx % 6) as f64) * 0.08;
                if let Some(n) = g.find_node_mut("skillet") {
                    n.kind = ElementKind::Compliance { capacitance: cap_boost, initial_effort: 240.0 };
                }
                if let Some(n) = g.find_node_mut("r_burner") {
                    n.kind = ElementKind::Resistor { resistance: pan_r_new, thermal_target: None };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_therm_{idx}"),
                    title: format!("High-Inertia Thermal Buffer (C={cap_boost:.0} J/K, R={pan_r_new:.2})"),
                    source_analogy: Some("flywheel <-> thermal_mass (Inertia/Compliance buffering)".into()),
                    novelty: 0.72,
                    added_elements: 1,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify pan stays >= 165 C during cold meat contact at C={cap_boost:.0} J/K."),
                });
            }
            "trans" => {
                let cooler_r = 0.02 + ((idx % 8) as f64) * 0.02;
                if let Some(n) = g.find_node_mut("r_clutch_slip") {
                    n.kind = ElementKind::Resistor { resistance: 8.0, thermal_target: Some("atf_mass".into()) };
                }
                if let Some(n) = g.find_node_mut("r_cooler") {
                    n.kind = ElementKind::Resistor { resistance: cooler_r, thermal_target: None };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_trans_{idx}"),
                    title: format!("Active ATF Cooler Loop (R_cool={cooler_r:.3})"),
                    source_analogy: Some("heat_sink_fins <-> oil_cooler_heat_exchanger".into()),
                    novelty: 0.68,
                    added_elements: 1,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify routed clutch slip heat holds ATF < 140 C at R_cool={cooler_r:.3}."),
                });
            }
            "battery" => {
                let r_cool = 0.04 + ((idx % 8) as f64) * 0.025;
                let r_int = 0.04 + ((idx % 4) as f64) * 0.03;
                if let Some(n) = g.find_node_mut("i_src") {
                    n.kind = ElementKind::EffortSource { effort: 2.0 + ((idx % 3) as f64) * 0.5 };
                }
                if let Some(n) = g.find_node_mut("r_cool_plate") {
                    n.kind = ElementKind::Resistor { resistance: r_cool, thermal_target: None };
                }
                if let Some(n) = g.find_node_mut("r_internal") {
                    n.kind = ElementKind::Resistor { resistance: r_int, thermal_target: Some("cell_temp".into()) };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_bat_{idx}"),
                    title: format!("Liquid Cool Plate + Low-ESR (R_cool={r_cool:.2}, ESR={r_int:.2})"),
                    source_analogy: Some("oil_cooler <-> battery_cold_plate".into()),
                    novelty: 0.74,
                    added_elements: 1,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify cell stays < 65 C under current-limited charge with cold plate."),
                });
            }
            "suspension" => {
                let c_damp = 1800.0 + ((idx * 311) % 3600) as f64;
                if let Some(n) = g.find_node_mut("shock_damper") {
                    n.kind = ElementKind::Resistor { resistance: 1.0 / c_damp, thermal_target: None };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_susp_{idx}"),
                    title: format!("Tuned Shock Damping (c={c_damp:.0} N*s/m)"),
                    source_analogy: Some("rc_snubber <-> quarter_car_damper".into()),
                    novelty: 0.70,
                    added_elements: 1,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify rebound settles < 0.2 m/s within 4s at c={c_damp:.0}."),
                });
            }
            "motor" => {
                let r_case = 0.08 + ((idx % 8) as f64) * 0.06;
                if let Some(n) = g.find_node_mut("r_case") {
                    n.kind = ElementKind::Resistor { resistance: r_case, thermal_target: None };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_motor_{idx}"),
                    title: format!("Finned Stator Cooling (R_case={r_case:.2})"),
                    source_analogy: Some("heat_sink_fins <-> motor_housing_ribs".into()),
                    novelty: 0.69,
                    added_elements: 1,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify winding temp stays < 110 C at R_case={r_case:.2}."),
                });
            }
            "rocket" => {
                let r_post = 0.03 + ((idx % 8) as f64) * 0.015;
                g.events.clear();
                if let Some(n) = g.find_node_mut("r_regen") {
                    n.kind = ElementKind::Resistor { resistance: r_post, thermal_target: None };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_rocket_{idx}"),
                    title: format!("Anti-Vapor-Lock Regen Bypass (R={r_post:.3})"),
                    source_analogy: Some("hydraulic_check_valve <-> anti_cavitation_manifold".into()),
                    novelty: 0.79,
                    added_elements: 2,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify Inconel wall stays < 1000 C over 15s burn."),
                });
            }
            "cnc" => {
                let r_cool = 0.2 + ((idx % 8) as f64) * 0.1;
                if let Some(n) = g.find_node_mut("r_cool") {
                    n.kind = ElementKind::Resistor { resistance: r_cool, thermal_target: None };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_cnc_{idx}"),
                    title: format!("High-Pressure Coolant Jet (R_cool={r_cool:.2})"),
                    source_analogy: Some("regen_cooling <-> through_spindle_coolant".into()),
                    novelty: 0.71,
                    added_elements: 1,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify carbide tip stays < 500 C during continuous 650 W cut."),
                });
            }
            "hvac" => {
                let c_room = 2000.0 + ((idx * 1013) % 14000) as f64;
                let r_env = 0.18 + ((idx % 6) as f64) * 0.08;
                if let Some(n) = g.find_node_mut("room") {
                    n.kind = ElementKind::Compliance { capacitance: c_room, initial_effort: 21.0 };
                }
                if let Some(n) = g.find_node_mut("r_wall") {
                    n.kind = ElementKind::Resistor { resistance: r_env, thermal_target: None };
                }
                if let Some(n) = g.find_node_mut("solar") {
                    n.kind = ElementKind::FlowSource { flow: 25.0 };
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_hvac_{idx}"),
                    title: format!("Phase-Mass Envelope (C={c_room:.0}, R={r_env:.2})"),
                    source_analogy: Some("cast_iron_skillet <-> concrete_thermal_slab".into()),
                    novelty: 0.73,
                    added_elements: 2,
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!("Verify room peak stays < 32 C under 38 C afternoon solar load."),
                });
            }
            _ => {
                let c_val = 0.2 + ((idx * 13) % 120) as f64 * 0.015;
                let r_val = 0.6 + ((idx * 7) % 30) as f64 * 0.1;
                let use_clamp = idx % 2 == 0;
                // Route snubber & valve dissipation into an explicit thermal sink so valid survivors pass Exergy audit
                let snub_dom = if domain == "electrical" { PhysicalDomain::Electrical } else { PhysicalDomain::Hydraulic };
                if g.find_node("snub_sink").is_none() {
                    g.nodes.push(BondNode::new("snub_sink", "Snubber Thermal Sink", PhysicalDomain::Thermal, ElementKind::Compliance { capacitance: 8000.0, initial_effort: 25.0 }));
                    g.nodes.push(BondNode::new("r_snub_air", "Sink Cooling R", PhysicalDomain::Thermal, ElementKind::Resistor { resistance: 0.2, thermal_target: None }));
                    g.nodes.push(BondNode::new("snub_air", "Ambient Air (25 C)", PhysicalDomain::Thermal, ElementKind::Ground { reference_effort: 25.0 }));
                    g.bonds.push(BondEdge::new("b_ss1", "snub_sink", "r_snub_air", PhysicalDomain::Thermal));
                    g.bonds.push(BondEdge::new("b_ss2", "r_snub_air", "snub_air", PhysicalDomain::Thermal));
                }
                if let Some(n) = g.find_node_mut("r_sw") {
                    if let ElementKind::Resistor { resistance, .. } = n.kind {
                        n.kind = ElementKind::Resistor { resistance, thermal_target: Some("snub_sink".into()) };
                    }
                }
                if let Some(n) = g.find_node_mut("node_c") {
                    n.kind = ElementKind::Compliance { capacitance: c_val, initial_effort: 0.0 };
                }
                if let Some(n) = g.find_node_mut("r_bleed") {
                    n.kind = ElementKind::Resistor { resistance: r_val, thermal_target: Some("snub_sink".into()) };
                }
                if use_clamp {
                    g.nodes.push(BondNode::new(
                        "clamp_snub",
                        "Transfer-Imported Clamp",
                        snub_dom,
                        ElementKind::ThresholdClamp {
                            threshold_effort: 108.0,
                            latent_reservoir: 1e18,
                            direction: ClampDirection::UpperCeiling,
                            triggered_label: "SNUBBER_CLAMP".into(),
                        },
                    ));
                    g.bonds.push(BondEdge::new("b_cl_snub", "clamp_snub", "node_c", snub_dom));
                }
                candidates.push(MutationCandidate {
                    id: format!("hyp_snub_{domain}_{idx}"),
                    title: format!(
                        "Bisociated {} Snubber (C={c_val:.2}, R={r_val:.2}{})",
                        if domain == "electrical" { "RC-Zener" } else { "Accumulator-Relief" },
                        if use_clamp { " + Clamp" } else { "" }
                    ),
                    source_analogy: Some("capacitor <-> hydraulic_accumulator; diode/Zener <-> relief_valve".into()),
                    novelty: if use_clamp { 0.82 } else { 0.66 },
                    added_elements: if use_clamp { 3 } else { 2 },
                    graph: g,
                    duration_s: base_dur,
                    falsification: format!(
                        "Verify C={c_val:.2} + R={r_val:.2} drops transient peak below raw baseline ({base_peak:.1})."
                    ),
                });
            }
        }
    }

    // Parallel CPU evaluation via Rayon across all available cores.
    let mut evals: Vec<CandidateEvaluation> = candidates
        .into_par_iter()
        .map(|cand| {
            let trace = simulate_bond_graph(&cand.graph, cand.duration_s, 180);
            let hard_fail = !trace.scap.valid
                || trace.exergy.violations.iter().any(|v| {
                    matches!(v.severity, ViolationSeverity::Fatal | ViolationSeverity::Warning)
                });
            if hard_fail {
                return CandidateEvaluation {
                    id: cand.id,
                    title: cand.title,
                    source_analogy: cand.source_analogy,
                    accepted: false,
                    reject_reason: Some("Killed by Tier 1 SCAP/Exergy physical law filter".into()),
                    novelty_score: cand.novelty,
                    simplicity_score: 0.0,
                    performance_score: 0.0,
                    combined_score: 0.0,
                    falsification_test: cand.falsification,
                    graph: cand.graph,
                };
            }

            let perf = match sc_kind {
                "thermal" => {
                    let min_pan = trace.min_efforts.get("skillet").copied().unwrap_or(0.0);
                    ((min_pan - 100.0) / 140.0).clamp(0.0, 1.0)
                }
                "trans" => {
                    let peak_atf = trace.peak_efforts.get("atf_mass").copied().unwrap_or(200.0);
                    ((180.0 - peak_atf) / 120.0).clamp(0.0, 1.0)
                }
                "battery" => {
                    let t_pk = trace.peak_efforts.get("cell_temp").copied().unwrap_or(100.0);
                    ((80.0 - t_pk) / 55.0).clamp(0.0, 1.0)
                }
                "suspension" => {
                    let v_end = trace.final_efforts.get("body_mass").copied().unwrap_or(1.5).abs();
                    ((1.5 - v_end) / 1.5).clamp(0.0, 1.0)
                }
                "motor" => {
                    let t_pk = trace.peak_efforts.get("winding_t").copied().unwrap_or(140.0);
                    ((140.0 - t_pk) / 115.0).clamp(0.0, 1.0)
                }
                "rocket" => {
                    let t_pk = trace.peak_efforts.get("wall_c").copied().unwrap_or(1600.0);
                    ((1400.0 - t_pk) / 1000.0).clamp(0.0, 1.0)
                }
                "cnc" => {
                    let t_pk = trace.peak_efforts.get("tip_c").copied().unwrap_or(1000.0);
                    ((850.0 - t_pk) / 650.0).clamp(0.0, 1.0)
                }
                "hvac" => {
                    let t_pk = trace.peak_efforts.get("room").copied().unwrap_or(50.0);
                    ((50.0 - t_pk) / 28.0).clamp(0.0, 1.0)
                }
                _ => {
                    let peak_e = trace.peak_efforts.get("node_c").copied().unwrap_or(base_peak);
                    ((base_peak - peak_e + 10.0) / (base_peak * 0.6 + 10.0)).clamp(0.0, 1.0)
                }
            };
            let simplicity = (1.0 / (1.0 + 0.2 * cand.added_elements as f64)).clamp(0.2, 1.0);
            let combined = 0.50 * perf + 0.25 * simplicity + 0.25 * cand.novelty;
            CandidateEvaluation {
                id: cand.id,
                title: cand.title,
                source_analogy: cand.source_analogy,
                accepted: true,
                reject_reason: None,
                novelty_score: cand.novelty,
                simplicity_score: simplicity,
                performance_score: perf,
                combined_score: combined,
                falsification_test: cand.falsification,
                graph: cand.graph,
            }
        })
        .collect();

    // Apply Pareto-dominance boost (+0.08) to non-dominated survivors across (perf, simplicity, novelty).
    let acc_metrics: Vec<(f64, f64, f64)> = evals
        .iter()
        .filter(|e| e.accepted)
        .map(|e| (e.performance_score, e.simplicity_score, e.novelty_score))
        .collect();
    for ev in &mut evals {
        if !ev.accepted {
            continue;
        }
        let dominated = acc_metrics.iter().any(|&(p, s, n)| {
            p >= ev.performance_score
                && s >= ev.simplicity_score
                && n >= ev.novelty_score
                && (p > ev.performance_score || s > ev.simplicity_score || n > ev.novelty_score)
        });
        if !dominated {
            ev.combined_score = (ev.combined_score + 0.08).min(1.0);
        }
    }

    let eval_latency_us = t0.elapsed().as_micros() as u64;
    let total_evaluated = evals.len();
    let mut rejected_physics_count = 0usize;
    let mut survivors: Vec<CandidateEvaluation> = Vec::new();
    for ev in evals {
        if ev.accepted {
            survivors.push(ev);
        } else {
            rejected_physics_count += 1;
        }
    }
    survivors.sort_by(|a, b| b.combined_score.partial_cmp(&a.combined_score).unwrap_or(std::cmp::Ordering::Equal));

    let accepted_count = survivors.len();
    let now = chrono::Utc::now().to_rfc3339();
    let mut top_hypotheses = Vec::new();
    for s in survivors.into_iter().take(6) {
        let sh = StoredHypothesis {
            id: s.id,
            title: s.title,
            problem: req.problem.clone(),
            domain: domain.clone(),
            source_analogy: s.source_analogy,
            graph_json: serde_json::to_string(&s.graph)?,
            novelty_score: s.novelty_score,
            simplicity_score: s.simplicity_score,
            performance_score: s.performance_score,
            combined_score: s.combined_score,
            falsification_test: s.falsification_test,
            status: "quarantined".into(),
            created_at: now.clone(),
        };
        store.save_hypothesis(&sh)?;
        top_hypotheses.push(sh);
    }

    let evals_per_sec = if eval_latency_us > 0 {
        (total_evaluated as f64) / (eval_latency_us as f64 / 1_000_000.0)
    } else {
        total_evaluated as f64 * 1_000_000.0
    };

    Ok(DreamDiscoveryReport {
        problem: req.problem.clone(),
        total_evaluated,
        accepted_count,
        rejected_physics_count,
        eval_latency_us,
        evals_per_sec,
        top_hypotheses,
    })
}

/// Occam's Razor multi-domain abductive search: find the simplest missing element
/// (latent phase clamp near observed effort, parasitic leak R, thermal-mass collapse, or none)
/// explaining an anomalous observed peak effort compared to the baseline model.
pub fn abduce_missing_element(
    base_graph: &BondGraph,
    target_node: &str,
    observed_effort: f64,
    duration_s: f64,
) -> Option<MissingElementHypothesis> {
    let mut best: Option<MissingElementHypothesis> = None;

    let target_dom = base_graph
        .find_node(target_node)
        .map(|n| n.domain)
        .unwrap_or(PhysicalDomain::Thermal);
    let clamp_threshold = observed_effort.round();

    let trials: Vec<(String, BondGraph, f64)> = vec![
        {
            let mut g = base_graph.clone();
            g.nodes.push(BondNode::new(
                "missing_clamp",
                format!("Hidden Phase/Relief Clamp @ {clamp_threshold:.0}"),
                target_dom,
                ElementKind::ThresholdClamp {
                    threshold_effort: clamp_threshold,
                    latent_reservoir: 80_000.0,
                    direction: ClampDirection::UpperCeiling,
                    triggered_label: "HIDDEN_PHASE_CLAMP".into(),
                },
            ));
            g.bonds.push(BondEdge::new("b_mc", "missing_clamp", target_node, target_dom));
            (format!("Hidden latent phase-change clamp / ceiling near {clamp_threshold:.0}"), g, 0.1)
        },
        {
            let mut g = base_graph.clone();
            g.nodes.push(BondNode::new(
                "missing_leak",
                "Unmodeled Parasitic Leak R=0.6",
                target_dom,
                ElementKind::Resistor { resistance: 0.6, thermal_target: None },
            ));
            g.nodes.push(BondNode::new("leak_gnd", "Hidden Sink", target_dom, ElementKind::Ground { reference_effort: 22.0 }));
            g.bonds.push(BondEdge::new("b_ml1", target_node, "missing_leak", target_dom));
            g.bonds.push(BondEdge::new("b_ml2", "missing_leak", "leak_gnd", target_dom));
            ("Unmodeled parasitic leak resistor to ambient sink".into(), g, 0.2)
        },
        {
            let mut g = base_graph.clone();
            if let Some(n) = g.find_node_mut(target_node) {
                if let ElementKind::Compliance { capacitance, initial_effort } = n.kind {
                    n.kind = ElementKind::Compliance {
                        capacitance: (capacitance * 0.15).max(1.0),
                        initial_effort,
                    };
                }
            }
            ("Hidden compliance / thermal-mass collapse (~15% of nominal)".into(), g, 0.15)
        },
        (
            "No missing element (baseline already matches observation)".into(),
            base_graph.clone(),
            0.0,
        ),
    ];

    for (desc, g, penalty) in trials {
        let trace = simulate_bond_graph(&g, duration_s, 180);
        let pred = trace.peak_efforts.get(target_node).copied().unwrap_or(0.0);
        let err = (pred - observed_effort).abs();
        let score = 1.0 / (1.0 + err * 0.05 + penalty);
        let cand = MissingElementHypothesis {
            element_description: desc,
            predicted_effort: pred,
            observed_effort,
            error: err,
            simplicity_penalty: penalty,
            score,
        };
        if best.as_ref().map(|b| cand.score > b.score).unwrap_or(true) {
            best = Some(cand);
        }
    }
    best
}
