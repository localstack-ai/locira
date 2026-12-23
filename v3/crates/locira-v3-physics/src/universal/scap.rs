use crate::constraints::ViolationSeverity;
use crate::universal::bond_net::{BondGraph, ElementKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BondCausality {
    EffortFromTo,
    EffortToFrom,
    Conflict,
    Unassigned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScapViolationCode {
    ScapFlowConflict,
    ScapEffortConflict,
    ScapFloatingDof,
    ScapDerivativeCausality,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScapViolation {
    pub code: ScapViolationCode,
    pub severity: ViolationSeverity,
    pub nodes: Vec<String>,
    pub message: String,
    pub repair_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScapReport {
    pub valid: bool,
    pub bond_causality: BTreeMap<String, BondCausality>,
    pub violations: Vec<ScapViolation>,
}

fn fixed_effort_of(kind: &ElementKind) -> Option<f64> {
    match kind {
        ElementKind::EffortSource { effort } => Some(*effort),
        ElementKind::Ground { reference_effort } => Some(*reference_effort),
        _ => None,
    }
}

/// Domain-independent Sequential Causality Assignment Procedure (SCAP).
/// Detects direct and multi-hop junction bind-ups / conflicting flow sources,
/// dead-shorts / conflicting effort sources & grounds, invalid transformer source ratios,
/// derivative causality impulses, and floating ungrounded DOFs across ANY physical domain.
pub fn analyze_scap(graph: &BondGraph) -> ScapReport {
    let mut causality: BTreeMap<String, BondCausality> = BTreeMap::new();
    let mut violations: Vec<ScapViolation> = Vec::new();
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut node_map: BTreeMap<&str, &ElementKind> = BTreeMap::new();

    for n in &graph.nodes {
        node_map.insert(n.id.as_str(), &n.kind);
        adj.entry(n.id.as_str()).or_default();
    }
    for b in &graph.bonds {
        causality.insert(b.id.clone(), BondCausality::Unassigned);
        adj.entry(b.from_node.as_str()).or_default().push(b.to_node.as_str());
        adj.entry(b.to_node.as_str()).or_default().push(b.from_node.as_str());
    }

    // Track fixed efforts known for EffortSource, Ground, and Junction0 components.
    let mut node_fixed_effort: BTreeMap<&str, f64> = BTreeMap::new();
    for n in &graph.nodes {
        if let Some(e) = fixed_effort_of(&n.kind) {
            node_fixed_effort.insert(n.id.as_str(), e);
        }
    }

    let mark_incident_conflict = |nodes_set: &BTreeSet<&str>, causality: &mut BTreeMap<String, BondCausality>| {
        for b in &graph.bonds {
            if nodes_set.contains(b.from_node.as_str()) || nodes_set.contains(b.to_node.as_str()) {
                causality.insert(b.id.clone(), BondCausality::Conflict);
            }
        }
    };

    // 1. Direct source-to-source conflicts on single BondEdges
    for b in &graph.bonds {
        let Some(fk) = node_map.get(b.from_node.as_str()).copied() else { continue };
        let Some(tk) = node_map.get(b.to_node.as_str()).copied() else { continue };
        if let (Some(e1), Some(e2)) = (fixed_effort_of(fk), fixed_effort_of(tk)) {
            if (e1 - e2).abs() > 1e-4 {
                violations.push(ScapViolation {
                    code: ScapViolationCode::ScapEffortConflict,
                    severity: ViolationSeverity::Fatal,
                    nodes: vec![b.from_node.clone(), b.to_node.clone()],
                    message: format!(
                        "Direct SCAP effort conflict on bond '{}': '{}' ({e1}) shorted to '{}' ({e2}).",
                        b.id, b.from_node, b.to_node
                    ),
                    repair_hint: "Insert series resistance/impedance between unequal effort sources or ground references.".into(),
                });
                causality.insert(b.id.clone(), BondCausality::Conflict);
            }
        }
        if let (ElementKind::FlowSource { flow: f1 }, ElementKind::FlowSource { flow: f2 }) = (fk, tk) {
            if (f1 - f2).abs() > 1e-4 {
                violations.push(ScapViolation {
                    code: ScapViolationCode::ScapFlowConflict,
                    severity: ViolationSeverity::Fatal,
                    nodes: vec![b.from_node.clone(), b.to_node.clone()],
                    message: format!(
                        "Direct SCAP flow conflict on bond '{}': '{}' ({f1}) directly opposes '{}' ({f2}).",
                        b.id, b.from_node, b.to_node
                    ),
                    repair_hint: "Release one conflicting flow constraint or insert compliance/slip resistance.".into(),
                });
                causality.insert(b.id.clone(), BondCausality::Conflict);
            }
        }
    }

    // 2. Multi-hop Junction1 connected components (common flow)
    let mut visited_j1: BTreeSet<&str> = BTreeSet::new();
    for n in &graph.nodes {
        if !matches!(n.kind, ElementKind::Junction1) || !visited_j1.insert(n.id.as_str()) {
            continue;
        }
        let mut stack = vec![n.id.as_str()];
        let mut comp_j1: BTreeSet<&str> = BTreeSet::new();
        while let Some(cur) = stack.pop() {
            comp_j1.insert(cur);
            if let Some(nbs) = adj.get(cur) {
                for &nb in nbs {
                    if matches!(node_map.get(nb), Some(ElementKind::Junction1)) && visited_j1.insert(nb) {
                        stack.push(nb);
                    }
                }
            }
        }
        let mut flow_sources: Vec<(String, f64)> = Vec::new();
        let mut seen_sf: BTreeSet<&str> = BTreeSet::new();
        let mut seen_inertia: BTreeSet<&str> = BTreeSet::new();
        for &jid in &comp_j1 {
            if let Some(nbs) = adj.get(jid) {
                for &nb in nbs {
                    match node_map.get(nb) {
                        Some(ElementKind::FlowSource { flow }) if seen_sf.insert(nb) => {
                            flow_sources.push((nb.to_string(), *flow));
                        }
                        Some(ElementKind::Inertia { .. }) => {
                            seen_inertia.insert(nb);
                        }
                        _ => {}
                    }
                }
            }
        }
        if flow_sources.len() >= 2 {
            let first_f = flow_sources[0].1;
            if flow_sources.iter().any(|(_, f)| (f - first_f).abs() > 1e-4) {
                let mut nodes: Vec<String> = comp_j1.iter().map(|s| (*s).to_string()).collect();
                nodes.extend(flow_sources.iter().map(|(id, _)| id.clone()));
                violations.push(ScapViolation {
                    code: ScapViolationCode::ScapFlowConflict,
                    severity: ViolationSeverity::Fatal,
                    nodes,
                    message: format!(
                        "SCAP flow conflict on 1-junction group {:?}: conflicting FlowSources {:?}",
                        comp_j1, flow_sources
                    ),
                    repair_hint: "Remove one conflicting flow constraint (e.g., release conflicting clutch/brake) or insert compliance/slip resistance.".into(),
                });
                mark_incident_conflict(&comp_j1, &mut causality);
            }
        }
        if !flow_sources.is_empty() {
            for in_id in seen_inertia {
                violations.push(ScapViolation {
                    code: ScapViolationCode::ScapDerivativeCausality,
                    severity: ViolationSeverity::Info,
                    nodes: vec![n.id.clone(), in_id.to_string()],
                    message: format!(
                        "Derivative causality: inertia '{}' is rigidly coupled to a flow source on 1-junction group {:?}.",
                        in_id, comp_j1
                    ),
                    repair_hint: "Add compliance/slip resistance if transient impulse spikes matter.".into(),
                });
            }
        }
    }

    // 3. Multi-hop Junction0 connected components (common effort)
    let mut visited_j0: BTreeSet<&str> = BTreeSet::new();
    for n in &graph.nodes {
        if !matches!(n.kind, ElementKind::Junction0) || !visited_j0.insert(n.id.as_str()) {
            continue;
        }
        let mut stack = vec![n.id.as_str()];
        let mut comp_j0: BTreeSet<&str> = BTreeSet::new();
        while let Some(cur) = stack.pop() {
            comp_j0.insert(cur);
            if let Some(nbs) = adj.get(cur) {
                for &nb in nbs {
                    if matches!(node_map.get(nb), Some(ElementKind::Junction0)) && visited_j0.insert(nb) {
                        stack.push(nb);
                    }
                }
            }
        }
        let mut effort_sources: Vec<(String, f64)> = Vec::new();
        let mut seen_es: BTreeSet<&str> = BTreeSet::new();
        let mut seen_comp: BTreeSet<&str> = BTreeSet::new();
        for &jid in &comp_j0 {
            if let Some(nbs) = adj.get(jid) {
                for &nb in nbs {
                    if let Some(kind) = node_map.get(nb).copied() {
                        if let Some(e) = fixed_effort_of(kind) {
                            if seen_es.insert(nb) {
                                effort_sources.push((nb.to_string(), e));
                            }
                        } else if matches!(kind, ElementKind::Compliance { .. }) {
                            seen_comp.insert(nb);
                        }
                    }
                }
            }
        }
        if !effort_sources.is_empty() {
            let first_e = effort_sources[0].1;
            let differs = effort_sources.len() >= 2
                && effort_sources.iter().any(|(_, e)| (e - first_e).abs() > 1e-4);
            if differs {
                let mut nodes: Vec<String> = comp_j0.iter().map(|s| (*s).to_string()).collect();
                nodes.extend(effort_sources.iter().map(|(id, _)| id.clone()));
                violations.push(ScapViolation {
                    code: ScapViolationCode::ScapEffortConflict,
                    severity: ViolationSeverity::Fatal,
                    nodes,
                    message: format!(
                        "SCAP effort conflict on 0-junction group {:?}: conflicting EffortSource/Ground values {:?} (short circuit / pressure fight).",
                        comp_j0, effort_sources
                    ),
                    repair_hint: "Insert series resistance or isolate one source with a check valve/diode.".into(),
                });
                mark_incident_conflict(&comp_j0, &mut causality);
            } else {
                for &jid in &comp_j0 {
                    node_fixed_effort.insert(jid, first_e);
                }
            }
            for cid in seen_comp {
                violations.push(ScapViolation {
                    code: ScapViolationCode::ScapDerivativeCausality,
                    severity: ViolationSeverity::Info,
                    nodes: vec![n.id.clone(), cid.to_string()],
                    message: format!(
                        "Derivative causality: compliance '{}' sits directly across an effort source on 0-junction group {:?}.",
                        cid, comp_j0
                    ),
                    repair_hint: "Add small series resistance to avoid ideal inrush impulses.".into(),
                });
            }
        }
    }

    // 4. Transformer (TF) ratio sanity & fixed-effort conflict check
    let mut in_map: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut out_map: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for b in &graph.bonds {
        out_map.entry(b.from_node.as_str()).or_default().push(b.to_node.as_str());
        in_map.entry(b.to_node.as_str()).or_default().push(b.from_node.as_str());
    }
    for n in &graph.nodes {
        if let ElementKind::Transformer { ratio } = n.kind {
            if ratio == 0.0 || !ratio.is_finite() {
                violations.push(ScapViolation {
                    code: ScapViolationCode::ScapEffortConflict,
                    severity: ViolationSeverity::Fatal,
                    nodes: vec![n.id.clone()],
                    message: format!("Transformer '{}' has invalid ratio ({ratio}).", n.id),
                    repair_hint: "Use a finite non-zero transformer ratio.".into(),
                });
                continue;
            }
            let ins = in_map.get(n.id.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);
            let outs = out_map.get(n.id.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);
            let pair = if !ins.is_empty() && !outs.is_empty() {
                Some((ins[0], outs[0]))
            } else {
                let all = adj.get(n.id.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);
                if all.len() >= 2 { Some((all[0], all[1])) } else { None }
            };
            if let Some((a, b)) = pair {
                if let (Some(&ea), Some(&eb)) = (node_fixed_effort.get(a), node_fixed_effort.get(b)) {
                    if (ratio * ea - eb).abs() > 1e-3 {
                        violations.push(ScapViolation {
                            code: ScapViolationCode::ScapEffortConflict,
                            severity: ViolationSeverity::Fatal,
                            nodes: vec![n.id.clone(), a.to_string(), b.to_string()],
                            message: format!(
                                "Transformer '{}' ratio conflict: {ratio:.3} * {ea:.3} = {:.3} != {eb:.3} on fixed-effort ports '{}' / '{}'.",
                                n.id, ratio * ea, a, b
                            ),
                            repair_hint: "Insert series impedance or compliance between transformer and fixed-effort source/ground.".into(),
                        });
                        let mut s = BTreeSet::new();
                        s.insert(n.id.as_str());
                        mark_incident_conflict(&s, &mut causality);
                    }
                }
            }
        }
    }

    // 5. Assign directional causalities for non-conflicting bonds
    for b in &graph.bonds {
        if causality.get(&b.id) == Some(&BondCausality::Conflict) {
            continue;
        }
        let from_k = node_map.get(b.from_node.as_str()).copied();
        let to_k = node_map.get(b.to_node.as_str()).copied();
        let assigned = match (from_k, to_k) {
            (Some(ElementKind::EffortSource { .. } | ElementKind::Ground { .. } | ElementKind::Compliance { .. }), _) => {
                BondCausality::EffortFromTo
            }
            (_, Some(ElementKind::EffortSource { .. } | ElementKind::Ground { .. } | ElementKind::Compliance { .. })) => {
                BondCausality::EffortToFrom
            }
            (Some(ElementKind::FlowSource { .. } | ElementKind::Inertia { .. }), _) => {
                BondCausality::EffortToFrom
            }
            (_, Some(ElementKind::FlowSource { .. } | ElementKind::Inertia { .. })) => {
                BondCausality::EffortFromTo
            }
            _ => BondCausality::EffortFromTo,
        };
        causality.insert(b.id.clone(), assigned);
    }

    // 6. Connected-component check: every dynamic element (I/C/R) must share a component
    //    with at least one Ground, EffortSource, or FlowSource (otherwise floating DOF).
    let mut visited: BTreeSet<&str> = BTreeSet::new();
    for n in &graph.nodes {
        if matches!(n.kind, ElementKind::ThresholdSensor { .. } | ElementKind::ThresholdClamp { .. }) {
            continue;
        }
        if !visited.insert(n.id.as_str()) {
            continue;
        }
        let mut stack = vec![n.id.as_str()];
        let mut comp: Vec<&str> = Vec::new();
        while let Some(cur) = stack.pop() {
            comp.push(cur);
            if let Some(nbs) = adj.get(cur) {
                for &nb in nbs {
                    if visited.insert(nb) {
                        stack.push(nb);
                    }
                }
            }
        }
        let has_anchor = comp.iter().any(|id| {
            matches!(
                node_map.get(id),
                Some(
                    ElementKind::Ground { .. }
                        | ElementKind::EffortSource { .. }
                        | ElementKind::FlowSource { .. }
                )
            )
        });
        let has_dynamic = comp.iter().any(|id| {
            matches!(
                node_map.get(id),
                Some(ElementKind::Inertia { .. } | ElementKind::Compliance { .. } | ElementKind::Resistor { .. })
            )
        });
        if has_dynamic && !has_anchor {
            violations.push(ScapViolation {
                code: ScapViolationCode::ScapFloatingDof,
                severity: ViolationSeverity::Fatal,
                nodes: comp.iter().map(|s| (*s).to_string()).collect(),
                message: format!(
                    "Floating ungrounded subnetwork {:?}: no Ground, EffortSource, or FlowSource anchor.",
                    comp
                ),
                repair_hint: "Connect a Ground reference or active source/reaction member.".into(),
            });
        }
    }

    let valid = !violations
        .iter()
        .any(|v| v.severity == ViolationSeverity::Fatal || v.severity == ViolationSeverity::Warning);

    ScapReport {
        valid,
        bond_causality: causality,
        violations,
    }
}
