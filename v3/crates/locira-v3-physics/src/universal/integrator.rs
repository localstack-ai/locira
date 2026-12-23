use crate::constraints::ViolationSeverity;
use crate::universal::bond_net::{BondGraph, ClampDirection, ElementKind, EventAction};
use crate::universal::exergy::{audit_exergy, ExergyReport, SimulationTraceSummary};
use crate::universal::scap::{analyze_scap, ScapReport};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThresholdHit {
    pub node_id: String,
    pub label: String,
    pub threshold: f64,
    pub observed_effort: f64,
    pub at_s: f64,
    pub severity: ViolationSeverity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeSnapshot {
    pub t_s: f64,
    pub efforts: BTreeMap<String, f64>,
    pub flows: BTreeMap<String, f64>,
    pub clamped_nodes: Vec<String>,
    pub total_dissipation_w: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationTrace {
    pub graph_id: String,
    pub graph_name: String,
    pub duration_s: f64,
    pub steps_executed: usize,
    pub valid: bool,
    pub scap: ScapReport,
    pub exergy: ExergyReport,
    pub snapshots: Vec<TimeSnapshot>,
    pub peak_efforts: BTreeMap<String, f64>,
    pub min_efforts: BTreeMap<String, f64>,
    pub final_efforts: BTreeMap<String, f64>,
    pub peak_flows: BTreeMap<String, f64>,
    pub final_flows: BTreeMap<String, f64>,
    pub carryover_deltas: BTreeMap<String, f64>,
    pub threshold_hits: Vec<ThresholdHit>,
    pub latency_us: u64,
}

fn is_meta_node(graph: &BondGraph, id: &str) -> bool {
    matches!(
        graph.find_node(id).map(|n| &n.kind),
        Some(ElementKind::ThresholdClamp { .. } | ElementKind::ThresholdSensor { .. })
    )
}

fn resolve_two_port(
    id: &str,
    in_map: &BTreeMap<String, Vec<String>>,
    out_map: &BTreeMap<String, Vec<String>>,
    adj: &BTreeMap<String, Vec<String>>,
) -> Option<(String, String)> {
    let ins = in_map.get(id).map(|v| v.as_slice()).unwrap_or(&[]);
    let outs = out_map.get(id).map(|v| v.as_slice()).unwrap_or(&[]);
    if !ins.is_empty() && !outs.is_empty() {
        return Some((ins[0].clone(), outs[0].clone()));
    }
    let all = adj.get(id).map(|v| v.as_slice()).unwrap_or(&[]);
    if all.len() >= 2 {
        Some((all[0].clone(), all[1].clone()))
    } else if all.len() == 1 {
        Some((all[0].clone(), "__zero__".into()))
    } else {
        None
    }
}

/// Unified symplectic / implicit-stabilized multi-timescale integrator for ANY BondGraph.
/// Handles Se, Sf, C, I (symplectic 2-port + exact exponential viscous/GY damping),
/// R (bidirectional & OneWayForward diode/check-valve), Junction0 KCL solver,
/// TF (power-conserving ratio), GY (back-EMF + stall copper heat), ThresholdClamps (Upper/Lower latent), & Sensors.
pub fn simulate_bond_graph(
    graph: &BondGraph,
    duration_s: f64,
    num_steps: usize,
) -> SimulationTrace {
    let t0 = Instant::now();
    let scap = analyze_scap(graph);
    let steps = num_steps.max(40);
    let dt = (duration_s.max(1e-6)) / (steps as f64);

    let mut node_effort: BTreeMap<String, f64> = BTreeMap::new();
    let mut node_flow: BTreeMap<String, f64> = BTreeMap::new();
    let mut clamp_rem: BTreeMap<String, f64> = BTreeMap::new();
    let mut active_res: BTreeMap<String, f64> = BTreeMap::new();
    let mut active_effort_src: BTreeMap<String, Option<f64>> = BTreeMap::new();
    let mut active_flow_src: BTreeMap<String, Option<f64>> = BTreeMap::new();

    for n in &graph.nodes {
        match &n.kind {
            ElementKind::EffortSource { effort } => {
                node_effort.insert(n.id.clone(), *effort);
                active_effort_src.insert(n.id.clone(), Some(*effort));
            }
            ElementKind::FlowSource { flow } => {
                node_flow.insert(n.id.clone(), *flow);
                active_flow_src.insert(n.id.clone(), Some(*flow));
            }
            ElementKind::Ground { reference_effort } => {
                node_effort.insert(n.id.clone(), *reference_effort);
            }
            ElementKind::Compliance { initial_effort, .. } => {
                node_effort.insert(n.id.clone(), *initial_effort);
            }
            ElementKind::Inertia { initial_flow, .. } => {
                node_flow.insert(n.id.clone(), *initial_flow);
                node_effort.insert(n.id.clone(), 0.0);
            }
            ElementKind::Resistor { resistance, .. } => {
                active_res.insert(n.id.clone(), *resistance);
                node_effort.insert(n.id.clone(), 0.0);
            }
            ElementKind::ThresholdClamp { latent_reservoir, .. } => {
                clamp_rem.insert(n.id.clone(), *latent_reservoir);
            }
            _ => {
                node_effort.insert(n.id.clone(), 0.0);
            }
        }
    }

    // Build directed and undirected power adjacency (excluding clamp/sensor meta-bonds)
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut in_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut out_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut clamps_by_target: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut sensors_by_target: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for b in &graph.bonds {
        let from_meta = is_meta_node(graph, &b.from_node);
        let to_meta = is_meta_node(graph, &b.to_node);
        if from_meta {
            match graph.find_node(&b.from_node).map(|n| &n.kind) {
                Some(ElementKind::ThresholdClamp { .. }) => {
                    clamps_by_target.entry(b.to_node.clone()).or_default().push(b.from_node.clone());
                }
                Some(ElementKind::ThresholdSensor { .. }) => {
                    sensors_by_target.entry(b.to_node.clone()).or_default().push(b.from_node.clone());
                }
                _ => {}
            }
            continue;
        }
        if to_meta {
            match graph.find_node(&b.to_node).map(|n| &n.kind) {
                Some(ElementKind::ThresholdClamp { .. }) => {
                    clamps_by_target.entry(b.from_node.clone()).or_default().push(b.to_node.clone());
                }
                Some(ElementKind::ThresholdSensor { .. }) => {
                    sensors_by_target.entry(b.from_node.clone()).or_default().push(b.to_node.clone());
                }
                _ => {}
            }
            continue;
        }
        adj.entry(b.from_node.clone()).or_default().push(b.to_node.clone());
        adj.entry(b.to_node.clone()).or_default().push(b.from_node.clone());
        out_map.entry(b.from_node.clone()).or_default().push(b.to_node.clone());
        in_map.entry(b.to_node.clone()).or_default().push(b.from_node.clone());
    }

    // Pre-resolve directed 2-port links
    let mut res_links: Vec<(String, String, String, Option<String>, Option<f64>)> = Vec::new();
    let mut inertia_links: Vec<(String, f64, f64, String, String)> = Vec::new();
    let mut tf_links: Vec<(String, f64, String, String)> = Vec::new();
    let mut gy_links: Vec<(String, f64, f64, Option<String>, String, String)> = Vec::new();
    let mut sf_links: Vec<(String, String)> = Vec::new();
    let mut j0_ids: Vec<String> = Vec::new();
    let mut j0_compliance_forward: BTreeMap<String, String> = BTreeMap::new();

    for n in &graph.nodes {
        match &n.kind {
            ElementKind::Junction0 => {
                j0_ids.push(n.id.clone());
                if let Some(nbs) = adj.get(&n.id) {
                    if let Some(cid) = nbs.iter().find(|nb| {
                        matches!(graph.find_node(nb).map(|x| &x.kind), Some(ElementKind::Compliance { .. }))
                    }) {
                        j0_compliance_forward.insert(n.id.clone(), cid.clone());
                    }
                }
            }
            ElementKind::Resistor { thermal_target, .. } => {
                if let Some((a, b)) = resolve_two_port(&n.id, &in_map, &out_map, &adj) {
                    let one_way_crack = clamps_by_target.get(&n.id).and_then(|cids| {
                        cids.iter().find_map(|cid| match graph.find_node(cid).map(|x| &x.kind) {
                            Some(ElementKind::ThresholdClamp {
                                direction: ClampDirection::OneWayForward,
                                threshold_effort,
                                ..
                            }) => Some(*threshold_effort),
                            _ => None,
                        })
                    });
                    res_links.push((n.id.clone(), a, b, thermal_target.clone(), one_way_crack));
                }
            }
            ElementKind::Inertia { inertia, viscous_drag, .. } => {
                if *inertia > 0.0 && inertia.is_finite() {
                    if let Some((a, b)) = resolve_two_port(&n.id, &in_map, &out_map, &adj) {
                        inertia_links.push((n.id.clone(), *inertia, viscous_drag.max(0.0), a, b));
                    }
                }
            }
            ElementKind::Transformer { ratio } => {
                if *ratio != 0.0 && ratio.is_finite() {
                    if let Some((a, b)) = resolve_two_port(&n.id, &in_map, &out_map, &adj) {
                        tf_links.push((n.id.clone(), *ratio, a, b));
                    }
                }
            }
            ElementKind::Gyrator {
                modulus,
                internal_resistance,
                thermal_target,
            } => {
                if let Some((a, b)) = resolve_two_port(&n.id, &in_map, &out_map, &adj) {
                    gy_links.push((
                        n.id.clone(),
                        *modulus,
                        *internal_resistance,
                        thermal_target.clone(),
                        a,
                        b,
                    ));
                }
            }
            ElementKind::FlowSource { .. } => {
                if let Some(nbs) = adj.get(&n.id) {
                    for nb in nbs {
                        match graph.find_node(nb).map(|x| &x.kind) {
                            Some(ElementKind::Compliance { .. }) => {
                                sf_links.push((n.id.clone(), nb.clone()));
                            }
                            Some(ElementKind::Junction0) => {
                                if let Some(jnbs) = adj.get(nb) {
                                    for jnb in jnbs {
                                        if matches!(
                                            graph.find_node(jnb).map(|x| &x.kind),
                                            Some(ElementKind::Compliance { .. })
                                        ) {
                                            sf_links.push((n.id.clone(), jnb.clone()));
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Build resistor neighbor lookup for algebraic Junction0 KCL solves
    let mut res_other_map: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (rid, a, b, _, _) in &res_links {
        if j0_ids.contains(a) {
            res_other_map.entry(a.clone()).or_default().push((rid.clone(), b.clone()));
        }
        if j0_ids.contains(b) {
            res_other_map.entry(b.clone()).or_default().push((rid.clone(), a.clone()));
        }
    }

    let mut applied_events: BTreeSet<usize> = BTreeSet::new();
    let mut effort_at_first_removal: Option<BTreeMap<String, f64>> = None;
    let mut peak_efforts: BTreeMap<String, f64> = BTreeMap::new();
    let mut min_efforts: BTreeMap<String, f64> = BTreeMap::new();
    let mut peak_flows: BTreeMap<String, f64> = BTreeMap::new();
    let mut node_diss_accum_j: BTreeMap<String, f64> = BTreeMap::new();
    let mut node_final_dissipation_w: BTreeMap<String, f64> = BTreeMap::new();
    let mut clamp_active_time_s: BTreeMap<String, f64> = BTreeMap::new();
    let mut threshold_hits: Vec<ThresholdHit> = Vec::new();
    let mut hit_keys: BTreeSet<String> = BTreeSet::new();
    let mut total_energy_dissipated_j = 0.0;
    let mut negative_entropy_detected = false;
    let mut non_finite_detected = false;

    let sample_every = (steps / 48).max(1);
    let mut snapshots: Vec<TimeSnapshot> = Vec::with_capacity(52);
    let mut prev_node_effort = node_effort.clone();

    let effort_of = |id: &str, efforts: &BTreeMap<String, f64>| -> f64 {
        if id == "__zero__" {
            0.0
        } else {
            efforts.get(id).copied().unwrap_or(0.0)
        }
    };

    let compliance_cap_of = |id: &str| -> Option<f64> {
        let resolved = j0_compliance_forward.get(id).map(String::as_str).unwrap_or(id);
        match graph.find_node(resolved).map(|n| &n.kind) {
            Some(ElementKind::Compliance { capacitance, .. }) if *capacitance > 0.0 && capacitance.is_finite() => {
                Some(*capacitance)
            }
            _ => None,
        }
    };

    let solve_j0_efforts = |efforts: &mut BTreeMap<String, f64>,
                            active_es: &BTreeMap<String, Option<f64>>,
                            active_fs: &BTreeMap<String, Option<f64>>,
                            active_r: &BTreeMap<String, f64>| {
        if j0_ids.is_empty() {
            return;
        }
        // Pass 1: propagate direct anchors (EffortSource, Ground, Compliance) across Junction0 groups.
        for _ in 0..4 {
            for jid in &j0_ids {
                let mut anchored: Option<f64> = None;
                if let Some(nbs) = adj.get(jid) {
                    for nb in nbs {
                        match graph.find_node(nb).map(|x| &x.kind) {
                            Some(ElementKind::EffortSource { .. }) => {
                                if let Some(Some(e)) = active_es.get(nb) {
                                    anchored = Some(*e);
                                    break;
                                }
                            }
                            Some(ElementKind::Ground { reference_effort }) => {
                                anchored = Some(*reference_effort);
                                break;
                            }
                            Some(ElementKind::Compliance { .. }) => {
                                anchored = Some(efforts.get(nb).copied().unwrap_or(0.0));
                                break;
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(e) = anchored {
                    efforts.insert(jid.clone(), e);
                }
            }
        }
        // Pass 2: solve algebraic KCL for unanchored resistor-only Junction0 nodes.
        for _ in 0..4 {
            for jid in &j0_ids {
                let has_anchor = adj.get(jid).is_some_and(|nbs| {
                    nbs.iter().any(|nb| match graph.find_node(nb).map(|x| &x.kind) {
                        Some(ElementKind::EffortSource { .. }) => active_es.get(nb).and_then(|x| *x).is_some(),
                        Some(ElementKind::Ground { .. } | ElementKind::Compliance { .. }) => true,
                        _ => false,
                    })
                });
                if has_anchor {
                    continue;
                }
                let mut g_sum = 0.0;
                let mut i_sum = 0.0;
                if let Some(nbs) = adj.get(jid) {
                    for nb in nbs {
                        if matches!(graph.find_node(nb).map(|x| &x.kind), Some(ElementKind::FlowSource { .. })) {
                            if let Some(Some(f)) = active_fs.get(nb) {
                                i_sum += *f;
                            }
                        }
                    }
                }
                if let Some(rlist) = res_other_map.get(jid) {
                    for (rid, other) in rlist {
                        let r = active_r.get(rid).copied().unwrap_or(1.0);
                        if r > 0.0 && r.is_finite() {
                            if active_es.get(other) == Some(&None) {
                                continue;
                            }
                            let g = 1.0 / r;
                            g_sum += g;
                            i_sum += g * effort_of(other, efforts);
                        }
                    }
                }
                if g_sum > 1e-12 {
                    let e_sol = i_sum / g_sum;
                    if e_sol.is_finite() {
                        efforts.insert(jid.clone(), e_sol);
                    }
                }
            }
        }
    };

    for step in 0..=steps {
        let t = (step as f64) * dt;

        // 1. Apply scheduled multi-event pulses / switches
        for (idx, ev) in graph.events.iter().enumerate() {
            if !applied_events.contains(&idx) && t + 1e-12 >= ev.at_s {
                applied_events.insert(idx);
                match ev.action {
                    EventAction::RemoveSource => {
                        if effort_at_first_removal.is_none() {
                            effort_at_first_removal = Some(node_effort.clone());
                        }
                        if active_effort_src.contains_key(&ev.target_node) {
                            active_effort_src.insert(ev.target_node.clone(), None);
                        }
                        if active_flow_src.contains_key(&ev.target_node) {
                            active_flow_src.insert(ev.target_node.clone(), None);
                        }
                    }
                    EventAction::SetEffort { effort } => {
                        active_effort_src.insert(ev.target_node.clone(), Some(effort));
                        node_effort.insert(ev.target_node.clone(), effort);
                    }
                    EventAction::SetFlow { flow } => {
                        active_flow_src.insert(ev.target_node.clone(), Some(flow));
                        node_flow.insert(ev.target_node.clone(), flow);
                    }
                    EventAction::SetResistance { resistance } => {
                        active_res.insert(ev.target_node.clone(), resistance);
                    }
                }
            }
        }

        // Solve algebraic Junction0 efforts (including t=0 so snapshots match KCL immediately)
        solve_j0_efforts(&mut node_effort, &active_effort_src, &active_flow_src, &active_res);

        let mut step_diss_w = 0.0;
        let mut clamped_now: Vec<String> = Vec::new();

        if step > 0 {
            let mut flow_sum: BTreeMap<String, f64> = BTreeMap::new();
            let mut heat_inj: BTreeMap<String, f64> = BTreeMap::new();
            let mut inertia_gy_b: BTreeMap<String, f64> = BTreeMap::new();
            let mut inertia_gy_tau0: BTreeMap<String, f64> = BTreeMap::new();

            if step == steps {
                node_final_dissipation_w.clear();
            }

            // 2a. FlowSource (Sf) injections into Compliance (C) nodes
            for (sf_id, tgt) in &sf_links {
                if let Some(Some(f)) = active_flow_src.get(sf_id) {
                    *flow_sum.entry(tgt.clone()).or_insert(0.0) += *f;
                }
            }

            // 2b. Resistor (R) flows (including OneWayForward diode / check-valve / aortic valve!)
            for (rid, a, b, therm_tgt, one_way_crack) in &res_links {
                let r = active_res.get(rid).copied().unwrap_or(1.0);
                if r <= 0.0 || !r.is_finite() {
                    negative_entropy_detected = true;
                    continue;
                }
                if active_effort_src.get(a) == Some(&None) || active_effort_src.get(b) == Some(&None) {
                    node_flow.insert(rid.clone(), 0.0);
                    if step == steps {
                        node_final_dissipation_w.insert(rid.clone(), 0.0);
                    }
                    continue;
                }
                let ea = effort_of(a, &node_effort);
                let eb = effort_of(b, &node_effort);
                let mut delta = ea - eb;

                if let Some(crack) = one_way_crack {
                    if delta <= *crack {
                        node_flow.insert(rid.clone(), 0.0);
                        if step == steps {
                            node_final_dissipation_w.insert(rid.clone(), 0.0);
                        }
                        continue;
                    }
                    delta -= *crack;
                }

                let ca = compliance_cap_of(a);
                let cb = compliance_cap_of(b);
                let f = match (ca, cb) {
                    (Some(c1), Some(c2)) => {
                        let eff_c = (c1 * c2) / (c1 + c2);
                        let alpha = 1.0 - (-(dt / (r * eff_c))).exp();
                        delta * eff_c * alpha / dt
                    }
                    (Some(c1), None) => {
                        let alpha = 1.0 - (-(dt / (r * c1))).exp();
                        delta * c1 * alpha / dt
                    }
                    (None, Some(c2)) => {
                        let alpha = 1.0 - (-(dt / (r * c2))).exp();
                        delta * c2 * alpha / dt
                    }
                    (None, None) => delta / r,
                };

                let p_diss = (ea - eb) * f;
                if !p_diss.is_finite() {
                    non_finite_detected = true;
                } else if p_diss < -1e-6 {
                    negative_entropy_detected = true;
                } else {
                    step_diss_w += p_diss;
                    total_energy_dissipated_j += p_diss * dt;
                    *node_diss_accum_j.entry(rid.clone()).or_insert(0.0) += p_diss * dt;
                    if step == steps {
                        node_final_dissipation_w.insert(rid.clone(), p_diss);
                    }
                    if let Some(tgt) = therm_tgt {
                        *heat_inj.entry(tgt.clone()).or_insert(0.0) += p_diss;
                    }
                }
                node_flow.insert(rid.clone(), f);
                *flow_sum.entry(a.clone()).or_insert(0.0) -= f;
                *flow_sum.entry(b.clone()).or_insert(0.0) += f;
            }

            // 2c. Transformer (TF) implicit-stabilized power-conserving ratio transfer (r_tf = 0.01)
            const R_TF: f64 = 0.01;
            for (tid, ratio, a, b) in &tf_links {
                if active_effort_src.get(a) == Some(&None) || active_effort_src.get(b) == Some(&None) {
                    node_flow.insert(tid.clone(), 0.0);
                    continue;
                }
                let ea = effort_of(a, &node_effort);
                let eb = effort_of(b, &node_effort);
                let delta = ratio * ea - eb;

                let ca = compliance_cap_of(a);
                let cb = compliance_cap_of(b);
                let f_b = match (ca, cb) {
                    (Some(c1), Some(c2)) => {
                        let c1_ref = c1 / (ratio * ratio).max(1e-9);
                        let eff_c = (c1_ref * c2) / (c1_ref + c2);
                        let alpha = 1.0 - (-(dt / (R_TF * eff_c))).exp();
                        delta * eff_c * alpha / dt
                    }
                    (Some(c1), None) => {
                        let c1_ref = c1 / (ratio * ratio).max(1e-9);
                        let alpha = 1.0 - (-(dt / (R_TF * c1_ref))).exp();
                        delta * c1_ref * alpha / dt
                    }
                    (None, Some(c2)) => {
                        let alpha = 1.0 - (-(dt / (R_TF * c2))).exp();
                        delta * c2 * alpha / dt
                    }
                    (None, None) => delta / R_TF,
                };
                node_flow.insert(tid.clone(), f_b);
                node_effort.insert(tid.clone(), ratio * ea);
                *flow_sum.entry(b.clone()).or_insert(0.0) += f_b;
                *flow_sum.entry(a.clone()).or_insert(0.0) -= ratio * f_b;
            }

            // 2d. Gyrator (GY) electromechanical / fluid-mechanical transducer with back-EMF & copper loss
            for (gid, modulus, r_int, therm_tgt, a, b) in &gy_links {
                if active_effort_src.get(a) == Some(&None) {
                    node_flow.insert(gid.clone(), 0.0);
                    if step == steps {
                        node_final_dissipation_w.insert(gid.clone(), 0.0);
                    }
                    continue;
                }
                let r_w = r_int.max(1e-4);
                let ea = effort_of(a, &node_effort);
                let fb = node_flow.get(b).copied().unwrap_or(0.0);
                let e_back = modulus * fb;
                let fa = (ea - e_back) / r_w;
                let e_drive = modulus * fa;
                let p_cu = (ea - e_back) * fa;
                if !p_cu.is_finite() {
                    non_finite_detected = true;
                } else if p_cu >= 0.0 {
                    step_diss_w += p_cu;
                    total_energy_dissipated_j += p_cu * dt;
                    *node_diss_accum_j.entry(gid.clone()).or_insert(0.0) += p_cu * dt;
                    if step == steps {
                        node_final_dissipation_w.insert(gid.clone(), p_cu);
                    }
                    if let Some(tgt) = therm_tgt {
                        *heat_inj.entry(tgt.clone()).or_insert(0.0) += p_cu;
                    }
                }
                node_flow.insert(gid.clone(), fa);
                node_effort.insert(gid.clone(), e_drive);
                // Register exact implicit linear coupling for GY-driven inertia:
                // tau_net = tau_0 - (K^2 / R_w) * f
                *inertia_gy_b.entry(b.clone()).or_insert(0.0) += (modulus * modulus) / r_w;
                *inertia_gy_tau0.entry(b.clone()).or_insert(0.0) += (modulus * ea) / r_w;
            }

            // 2e. Symplectic 2-port Inertia (I) update with exact exponential step for viscous/GY damping
            for (iid, inertia, viscous_drag, a, b) in &inertia_links {
                let f_old = node_flow.get(iid).copied().unwrap_or(0.0);
                let ea = if active_effort_src.get(a) == Some(&None)
                    || matches!(graph.find_node(a).map(|x| &x.kind), Some(ElementKind::Gyrator { .. }))
                {
                    0.0
                } else {
                    effort_of(a, &node_effort)
                };
                let eb = if active_effort_src.get(b) == Some(&None)
                    || matches!(graph.find_node(b).map(|x| &x.kind), Some(ElementKind::Gyrator { .. }))
                {
                    0.0
                } else {
                    effort_of(b, &node_effort)
                };
                let b_eff = *viscous_drag + inertia_gy_b.get(iid).copied().unwrap_or(0.0);
                let tau_0 = inertia_gy_tau0.get(iid).copied().unwrap_or(0.0);

                // Check if rotor/inertia is mechanically stalled via attached clamp @ 0
                let is_stalled = clamps_by_target.get(iid).is_some_and(|cids| {
                    cids.iter().any(|cid| {
                        matches!(
                            graph.find_node(cid).map(|x| &x.kind),
                            Some(ElementKind::ThresholdClamp { threshold_effort, .. }) if *threshold_effort == 0.0
                        )
                    })
                });
                let f_new = if is_stalled {
                    clamped_now.push(iid.clone());
                    0.0
                } else if b_eff > 1e-9 {
                    // Exact exponential step for I * df/dt + b_eff * f = (ea - eb + tau_0)
                    let f_ss = (ea - eb + tau_0) / b_eff;
                    let decay = (-(b_eff / inertia) * dt).exp();
                    f_ss + (f_old - f_ss) * decay
                } else {
                    // Pure symplectic step (zero numerical damping -> exact undamped LC resonance)
                    f_old + ((ea - eb) / inertia) * dt
                };
                let f_safe = if f_new.is_finite() {
                    f_new
                } else {
                    non_finite_detected = true;
                    f_old
                };
                node_flow.insert(iid.clone(), f_safe);
                *flow_sum.entry(a.clone()).or_insert(0.0) -= f_safe;
                *flow_sum.entry(b.clone()).or_insert(0.0) += f_safe;
            }

            // Forward any net flow arriving at a Compliance-anchored Junction0 directly onto its Compliance
            for (jid, cid) in &j0_compliance_forward {
                if let Some(jf) = flow_sum.remove(jid) {
                    *flow_sum.entry(cid.clone()).or_insert(0.0) += jf;
                }
            }

            // 2f. Compliance (C) update using symplectic f_new + implicit R flows + ThresholdClamps
            for n in &graph.nodes {
                match &n.kind {
                    ElementKind::EffortSource { .. } => {
                        if let Some(Some(e)) = active_effort_src.get(&n.id) {
                            node_effort.insert(n.id.clone(), *e);
                        }
                    }
                    ElementKind::Ground { reference_effort } => {
                        node_effort.insert(n.id.clone(), *reference_effort);
                    }
                    ElementKind::Compliance { capacitance, .. } => {
                        if *capacitance <= 0.0 || !capacitance.is_finite() {
                            continue;
                        }
                        let e_old = node_effort.get(&n.id).copied().unwrap_or(0.0);
                        let net_f = flow_sum.get(&n.id).copied().unwrap_or(0.0)
                            + heat_inj.get(&n.id).copied().unwrap_or(0.0);
                        let mut e_new = e_old + (net_f / capacitance) * dt;

                        if let Some(clamp_ids) = clamps_by_target.get(&n.id) {
                            for cid in clamp_ids {
                                if let Some(ElementKind::ThresholdClamp {
                                    threshold_effort,
                                    direction,
                                    ..
                                }) = graph.find_node(cid).map(|x| &x.kind)
                                {
                                    let rem = clamp_rem.get(cid).copied().unwrap_or(0.0);
                                    if rem <= 0.0 {
                                        continue;
                                    }
                                    match direction {
                                        ClampDirection::UpperCeiling if e_new > *threshold_effort => {
                                            let excess_j = (e_new - threshold_effort) * capacitance;
                                            if rem < 1e14 {
                                                let drained = excess_j.min(rem);
                                                clamp_rem.insert(cid.clone(), (rem - drained).max(0.0));
                                                e_new -= drained / capacitance;
                                            } else {
                                                e_new = *threshold_effort;
                                            }
                                            *clamp_active_time_s.entry(cid.clone()).or_insert(0.0) += dt;
                                            clamped_now.push(n.id.clone());
                                        }
                                        ClampDirection::LowerFloor if e_new < *threshold_effort => {
                                            let deficit_j = (threshold_effort - e_new) * capacitance;
                                            if rem < 1e14 {
                                                let drained = deficit_j.min(rem);
                                                clamp_rem.insert(cid.clone(), (rem - drained).max(0.0));
                                                e_new += drained / capacitance;
                                            } else {
                                                e_new = *threshold_effort;
                                            }
                                            *clamp_active_time_s.entry(cid.clone()).or_insert(0.0) += dt;
                                            clamped_now.push(n.id.clone());
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }

                        if !e_new.is_finite() {
                            non_finite_detected = true;
                            e_new = prev_node_effort.get(&n.id).copied().unwrap_or(0.0);
                        }
                        node_effort.insert(n.id.clone(), e_new);
                    }
                    _ => {}
                }
            }

            // Refresh Junction0 efforts after Compliance updates
            solve_j0_efforts(&mut node_effort, &active_effort_src, &active_flow_src, &active_res);
        }

        // 3. Record peaks, mins, and ThresholdSensor triggers
        for (nid, &e) in &node_effort {
            peak_efforts
                .entry(nid.clone())
                .and_modify(|v| *v = v.max(e))
                .or_insert(e);
            min_efforts
                .entry(nid.clone())
                .and_modify(|v| *v = v.min(e))
                .or_insert(e);

            if let Some(sensor_ids) = sensors_by_target.get(nid) {
                for sid in sensor_ids {
                    if let Some(ElementKind::ThresholdSensor {
                        threshold_effort,
                        direction_above,
                        label,
                        severity_on_hit,
                    }) = graph.find_node(sid).map(|x| &x.kind)
                    {
                        let triggered = if *direction_above {
                            e >= *threshold_effort
                        } else {
                            e <= *threshold_effort
                        };
                        if triggered && hit_keys.insert(format!("{sid}:{nid}")) {
                            threshold_hits.push(ThresholdHit {
                                node_id: nid.clone(),
                                label: label.clone(),
                                threshold: *threshold_effort,
                                observed_effort: e,
                                at_s: t,
                                severity: *severity_on_hit,
                            });
                        }
                    }
                }
            }
        }
        for (nid, &f) in &node_flow {
            peak_flows
                .entry(nid.clone())
                .and_modify(|v| *v = v.max(f))
                .or_insert(f);
        }

        if step == 0 || step == steps || step % sample_every == 0 {
            snapshots.push(TimeSnapshot {
                t_s: t,
                efforts: node_effort.clone(),
                flows: node_flow.clone(),
                clamped_nodes: clamped_now,
                total_dissipation_w: step_diss_w,
            });
        }
        prev_node_effort = node_effort.clone();
    }

    let mut carryover_deltas = BTreeMap::new();
    if let Some(ref base) = effort_at_first_removal {
        for (nid, &ef) in &node_effort {
            if let Some(&eb) = base.get(nid) {
                carryover_deltas.insert(nid.clone(), ef - eb);
            }
        }
    }

    let mut node_avg_dissipation_w = BTreeMap::new();
    for (nid, &ej) in &node_diss_accum_j {
        node_avg_dissipation_w.insert(nid.clone(), ej / duration_s.max(1e-6));
    }

    let exergy = audit_exergy(
        graph,
        &SimulationTraceSummary {
            duration_s,
            total_energy_dissipated_j,
            node_avg_dissipation_w: &node_avg_dissipation_w,
            node_final_dissipation_w: &node_final_dissipation_w,
            clamp_active_time_s: &clamp_active_time_s,
            threshold_hits: &threshold_hits,
            negative_entropy_detected,
            non_finite_detected,
        },
    );

    let valid = scap.valid && exergy.valid;

    SimulationTrace {
        graph_id: graph.id.clone(),
        graph_name: graph.name.clone(),
        duration_s,
        steps_executed: steps,
        valid,
        scap,
        exergy,
        snapshots,
        peak_efforts,
        min_efforts,
        final_efforts: node_effort,
        peak_flows,
        final_flows: node_flow,
        carryover_deltas,
        threshold_hits,
        latency_us: t0.elapsed().as_micros() as u64,
    }
}
