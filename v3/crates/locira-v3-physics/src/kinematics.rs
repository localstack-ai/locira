use crate::model::{ClutchState, CouplingKind, MentalModel};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const OMEGA_TOL: f64 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DofStatus {
    Deterministic,
    UnderconstrainedFreewheel,
    OverconstrainedBindUp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KinematicSolution {
    pub part_omega: BTreeMap<String, f64>,
    pub part_torque: BTreeMap<String, f64>,
    pub overall_ratio: Option<f64>,
    pub input_omega_rad_s: Option<f64>,
    pub output_omega_rad_s: Option<f64>,
    pub reaction_torque_nm: f64,
    pub slip_heat_watts: BTreeMap<String, f64>,
    pub total_slip_heat_watts: f64,
    pub dof_status: DofStatus,
    pub conflict_details: Vec<String>,
}

fn assign_omega(
    omegas: &mut BTreeMap<String, f64>,
    part_id: &str,
    val: f64,
    source: &str,
    conflicts: &mut Vec<String>,
) -> bool {
    if let Some(&existing) = omegas.get(part_id) {
        if (existing - val).abs() > OMEGA_TOL {
            let msg = format!(
                "BIND-UP on '{part_id}': existing omega={existing:.3} rad/s conflicts with {val:.3} rad/s from {source}"
            );
            if !conflicts.contains(&msg) {
                conflicts.push(msg);
            }
        }
        false
    } else {
        omegas.insert(part_id.to_string(), val);
        true
    }
}

/// Collect equivalence classes of rigidly linked parts (RigidLock + Locked ClutchElement).
fn build_rigid_union_groups(model: &MentalModel) -> BTreeMap<String, usize> {
    let mut parent: BTreeMap<String, String> = BTreeMap::new();
    for p in &model.parts {
        parent.insert(p.id.clone(), p.id.clone());
    }
    fn find(parent: &mut BTreeMap<String, String>, x: &str) -> String {
        let mut cur = x.to_string();
        while let Some(p) = parent.get(&cur) {
            if p == &cur {
                break;
            }
            cur = p.clone();
        }
        cur
    }
    for c in &model.connections {
        let rigid = matches!(
            c.kind,
            CouplingKind::RigidLock
                | CouplingKind::ClutchElement {
                    state: ClutchState::Locked,
                    ..
                }
        );
        if rigid && parent.contains_key(&c.from_part) && parent.contains_key(&c.to_part) {
            let ra = find(&mut parent, &c.from_part);
            let rb = find(&mut parent, &c.to_part);
            if ra != rb {
                parent.insert(ra, rb);
            }
        }
    }
    let mut root_to_gid: BTreeMap<String, usize> = BTreeMap::new();
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    let ids: Vec<String> = model.parts.iter().map(|p| p.id.clone()).collect();
    for id in ids {
        let r = find(&mut parent, &id);
        let next_gid = root_to_gid.len();
        let gid = *root_to_gid.entry(r).or_insert(next_gid);
        out.insert(id, gid);
    }
    out
}

/// Solve angular velocities, Willis planetary constraints, torques, reaction torque,
/// and slipping clutch heat deterministically on CPU.
pub fn solve_kinematics(model: &MentalModel) -> KinematicSolution {
    let mut omegas: BTreeMap<String, f64> = BTreeMap::new();
    let mut conflicts: Vec<String> = Vec::new();

    // Seed grounded parts (omega = 0) and driven inputs.
    let mut input_omega: Option<f64> = None;
    let mut input_torque: Option<f64> = None;
    let mut output_ids: Vec<String> = Vec::new();

    for p in &model.parts {
        if p.grounded {
            assign_omega(&mut omegas, &p.id, 0.0, "grounded", &mut conflicts);
        }
        if let Some(w) = p.driven_omega_rad_s {
            assign_omega(&mut omegas, &p.id, w, "driven_input", &mut conflicts);
            if input_omega.is_none() {
                input_omega = Some(w);
            }
        }
        if let Some(t) = p.driven_torque_nm {
            if input_torque.is_none() {
                input_torque = Some(t);
            }
        }
        if p.is_output {
            // Only enforce rotary omega propagation on rotational outputs; linear/hydraulic
            // actuators driven via SuppliesFluidTo/Actuates are checked structurally instead.
            let is_non_rotary_actuated = p.domain != locira_v3_schema::PhysicalDomain::MechanicalRotation
                && model.connections.iter().any(|c| {
                    matches!(c.kind, CouplingKind::Actuates | CouplingKind::SuppliesFluidTo)
                        && (c.to_part == p.id || c.from_part == p.id)
                });
            if !is_non_rotary_actuated {
                output_ids.push(p.id.clone());
            }
        }
    }

    let rigid_groups = build_rigid_union_groups(model);

    // Fixed-point constraint propagation across gear meshes, rigid/locked clutches, and Willis sets.
    for _iter in 0..64 {
        let mut changed = false;

        // 1. Rigid & locked-clutch couplings + gear meshes
        for c in &model.connections {
            let a = &c.from_part;
            let b = &c.to_part;
            match &c.kind {
                CouplingKind::RigidLock
                | CouplingKind::ClutchElement {
                    state: ClutchState::Locked,
                    ..
                } => {
                    if let Some(&wa) = omegas.get(a) {
                        changed |= assign_omega(&mut omegas, b, wa, &c.id, &mut conflicts);
                    }
                    if let Some(&wb) = omegas.get(b) {
                        changed |= assign_omega(&mut omegas, a, wb, &c.id, &mut conflicts);
                    }
                }
                CouplingKind::ExternalGearMesh { teeth_a, teeth_b } => {
                    let na = (*teeth_a).max(1) as f64;
                    let nb = (*teeth_b).max(1) as f64;
                    if let Some(&wa) = omegas.get(a) {
                        changed |= assign_omega(&mut omegas, b, -wa * na / nb, &c.id, &mut conflicts);
                    }
                    if let Some(&wb) = omegas.get(b) {
                        changed |= assign_omega(&mut omegas, a, -wb * nb / na, &c.id, &mut conflicts);
                    }
                }
                CouplingKind::InternalGearMesh { teeth_a, teeth_b } => {
                    let na = (*teeth_a).max(1) as f64;
                    let nb = (*teeth_b).max(1) as f64;
                    if let Some(&wa) = omegas.get(a) {
                        changed |= assign_omega(&mut omegas, b, wa * na / nb, &c.id, &mut conflicts);
                    }
                    if let Some(&wb) = omegas.get(b) {
                        changed |= assign_omega(&mut omegas, a, wb * nb / na, &c.id, &mut conflicts);
                    }
                }
                _ => {}
            }
        }

        // 2. Willis planetary sets: Zs * ws + Zr * wr = (Zs + Zr) * wc
        for ps in &model.planetary_sets {
            let zs = ps.z_sun as f64;
            let zr = ps.z_ring as f64;
            let zsum = zs + zr;
            if zs <= 0.0 || zr <= 0.0 {
                continue;
            }

            // If ANY two members of the same planetary set share a rigid group,
            // Willis forces all three to spin at identical omega (1:1 direct lock).
            let gs = rigid_groups.get(&ps.sun_id);
            let gc = rigid_groups.get(&ps.carrier_id);
            let gr = rigid_groups.get(&ps.ring_id);
            let two_locked = (gs.is_some() && gs == gc)
                || (gs.is_some() && gs == gr)
                || (gc.is_some() && gc == gr);
            if two_locked {
                let known = omegas
                    .get(&ps.sun_id)
                    .or_else(|| omegas.get(&ps.carrier_id))
                    .or_else(|| omegas.get(&ps.ring_id))
                    .copied();
                if let Some(w) = known {
                    changed |= assign_omega(&mut omegas, &ps.sun_id, w, &format!("{}:direct_lock", ps.id), &mut conflicts);
                    changed |= assign_omega(&mut omegas, &ps.carrier_id, w, &format!("{}:direct_lock", ps.id), &mut conflicts);
                    changed |= assign_omega(&mut omegas, &ps.ring_id, w, &format!("{}:direct_lock", ps.id), &mut conflicts);
                }
            }

            let ws = omegas.get(&ps.sun_id).copied();
            let wc = omegas.get(&ps.carrier_id).copied();
            let wr = omegas.get(&ps.ring_id).copied();

            match (ws, wc, wr) {
                (Some(s), Some(c), Some(r)) => {
                    let residual = zs * s + zr * r - zsum * c;
                    if residual.abs() > OMEGA_TOL * zsum {
                        let msg = format!(
                            "BIND-UP on planetary '{}': Willis residual={residual:.3} (sun={s:.2}, carrier={c:.2}, ring={r:.2})",
                            ps.id
                        );
                        if !conflicts.contains(&msg) {
                            conflicts.push(msg);
                        }
                    }
                }
                (Some(s), Some(c), None) => {
                    let r = (zsum * c - zs * s) / zr;
                    changed |= assign_omega(&mut omegas, &ps.ring_id, r, &format!("{}:willis_ring", ps.id), &mut conflicts);
                }
                (Some(s), None, Some(r)) => {
                    let c = (zs * s + zr * r) / zsum;
                    changed |= assign_omega(&mut omegas, &ps.carrier_id, c, &format!("{}:willis_carrier", ps.id), &mut conflicts);
                }
                (None, Some(c), Some(r)) => {
                    let s = (zsum * c - zr * r) / zs;
                    changed |= assign_omega(&mut omegas, &ps.sun_id, s, &format!("{}:willis_sun", ps.id), &mut conflicts);
                }
                _ => {}
            }
        }

        if !changed {
            break;
        }
    }

    // 3. Linear Gaussian-elimination fallback for coupled planetary trains (e.g., Simpson/Ravigneaux)
    //    where no single equation has two known speeds during fixed-point propagation.
    let unknown_ids: Vec<String> = model
        .parts
        .iter()
        .filter(|p| {
            !omegas.contains_key(&p.id)
                && (p.is_output
                    || p.domain == locira_v3_schema::PhysicalDomain::MechanicalRotation
                    || model.planetary_sets.iter().any(|ps| {
                        ps.sun_id == p.id || ps.carrier_id == p.id || ps.ring_id == p.id
                    }))
        })
        .map(|p| p.id.clone())
        .collect();

    if !unknown_ids.is_empty() && conflicts.is_empty() {
        let idx_of: BTreeMap<&str, usize> = unknown_ids
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        let n = unknown_ids.len();
        let mut rows: Vec<(Vec<f64>, f64, String)> = Vec::new();

        let mut add_eq = |terms: &[(&str, f64)], rhs_base: f64, label: String| {
            let mut row = vec![0.0; n];
            let mut rhs = rhs_base;
            let mut any_unknown = false;
            for &(pid, coeff) in terms {
                if let Some(&known) = omegas.get(pid) {
                    rhs -= coeff * known;
                } else if let Some(&col) = idx_of.get(pid) {
                    row[col] += coeff;
                    any_unknown = true;
                } else {
                    return;
                }
            }
            if any_unknown && row.iter().any(|&v| v.abs() > 1e-12) {
                rows.push((row, rhs, label));
            }
        };

        for c in &model.connections {
            match &c.kind {
                CouplingKind::RigidLock
                | CouplingKind::ClutchElement {
                    state: ClutchState::Locked,
                    ..
                } => {
                    add_eq(&[(&c.from_part, 1.0), (&c.to_part, -1.0)], 0.0, c.id.clone());
                }
                CouplingKind::ExternalGearMesh { teeth_a, teeth_b } => {
                    add_eq(
                        &[(&c.from_part, (*teeth_a).max(1) as f64), (&c.to_part, (*teeth_b).max(1) as f64)],
                        0.0,
                        c.id.clone(),
                    );
                }
                CouplingKind::InternalGearMesh { teeth_a, teeth_b } => {
                    add_eq(
                        &[(&c.from_part, (*teeth_a).max(1) as f64), (&c.to_part, -((*teeth_b).max(1) as f64))],
                        0.0,
                        c.id.clone(),
                    );
                }
                _ => {}
            }
        }
        for ps in &model.planetary_sets {
            let zs = ps.z_sun as f64;
            let zr = ps.z_ring as f64;
            if zs > 0.0 && zr > 0.0 {
                add_eq(
                    &[(&ps.sun_id, zs), (&ps.ring_id, zr), (&ps.carrier_id, -(zs + zr))],
                    0.0,
                    format!("{}:willis", ps.id),
                );
            }
        }

        if !rows.is_empty() {
            // Augmented matrix RREF with partial pivoting
            let m = rows.len();
            let mut mat: Vec<Vec<f64>> = rows
                .iter()
                .map(|(r, rhs, _)| {
                    let mut v = r.clone();
                    v.push(*rhs);
                    v
                })
                .collect();
            let mut pivot_row = 0usize;
            for col in 0..n {
                if pivot_row >= m {
                    break;
                }
                let mut best = pivot_row;
                let mut best_val = mat[pivot_row][col].abs();
                for r in (pivot_row + 1)..m {
                    let val = mat[r][col].abs();
                    if val > best_val {
                        best_val = val;
                        best = r;
                    }
                }
                if best_val < 1e-10 {
                    continue;
                }
                mat.swap(pivot_row, best);
                let piv = mat[pivot_row][col];
                for c in col..=n {
                    mat[pivot_row][c] /= piv;
                }
                for r in 0..m {
                    if r == pivot_row {
                        continue;
                    }
                    let factor = mat[r][col];
                    if factor.abs() > 1e-12 {
                        for c in col..=n {
                            mat[r][c] -= factor * mat[pivot_row][c];
                        }
                    }
                }
                pivot_row += 1;
            }
            // Check for inconsistent rows (0 = non-zero) -> Overconstrained bind-up!
            for r in 0..m {
                let lhs_max = mat[r][..n].iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
                if lhs_max < 1e-8 && mat[r][n].abs() > OMEGA_TOL * 10.0 {
                    let msg = format!(
                        "BIND-UP (coupled linear solver): inconsistent constraint residual={:.3}",
                        mat[r][n]
                    );
                    if !conflicts.contains(&msg) {
                        conflicts.push(msg);
                    }
                }
            }
            // Extract uniquely determined variables (rows with exactly one non-zero coefficient)
            if conflicts.is_empty() {
                for r in 0..m {
                    let nz: Vec<usize> = (0..n).filter(|&c| mat[r][c].abs() > 1e-8).collect();
                    if nz.len() == 1 {
                        let col = nz[0];
                        let val = mat[r][n] / mat[r][col];
                        if val.is_finite() {
                            assign_omega(&mut omegas, &unknown_ids[col], val, "linear_solver", &mut conflicts);
                        }
                    }
                }
            }
        }
    }

    let output_omega = output_ids
        .first()
        .and_then(|id| omegas.get(id).copied());

    let overall_ratio = match (input_omega, output_omega) {
        (Some(win), Some(wout)) if wout.abs() > 1e-6 => Some(win / wout),
        _ => None,
    };

    // Determine DOF status.
    let mut missing_outputs: BTreeSet<String> = BTreeSet::new();
    if input_omega.is_some() {
        for oid in &output_ids {
            if !omegas.contains_key(oid) {
                missing_outputs.insert(oid.clone());
            }
        }
    }
    let dof_status = if !conflicts.is_empty() {
        DofStatus::OverconstrainedBindUp
    } else if !missing_outputs.is_empty() {
        DofStatus::UnderconstrainedFreewheel
    } else {
        DofStatus::Deterministic
    };

    // Compute steady-state torque & required housing reaction torque.
    let mut part_torque: BTreeMap<String, f64> = BTreeMap::new();
    let tau_in = input_torque.unwrap_or(100.0);
    let mut reaction_torque_nm = 0.0;
    if let Some(ratio) = overall_ratio {
        let tau_out = tau_in * ratio;
        reaction_torque_nm = tau_out - tau_in;
        for p in &model.parts {
            if p.driven_omega_rad_s.is_some() {
                part_torque.insert(p.id.clone(), tau_in);
            } else if p.is_output {
                part_torque.insert(p.id.clone(), tau_out);
            }
        }
    }

    // Compute slip heat for any slipping clutch element.
    let mut slip_heat_watts: BTreeMap<String, f64> = BTreeMap::new();
    let mut total_slip_heat_watts = 0.0;
    for c in &model.connections {
        if let CouplingKind::ClutchElement {
            state: ClutchState::Slipping,
            ..
        } = &c.kind
        {
            let tau_cap = c.kind.max_clutch_torque_nm().unwrap_or(0.0);
            let tau_slip = tau_cap.min(tau_in.abs().max(50.0));
            let delta_w = match (omegas.get(&c.from_part), omegas.get(&c.to_part)) {
                (Some(wa), Some(wb)) => {
                    let dw = (wa - wb).abs();
                    if dw > 1e-3 { dw } else { input_omega.unwrap_or(100.0).abs() * 0.25 }
                }
                _ => input_omega.unwrap_or(100.0).abs() * 0.35,
            };
            let watts = tau_slip * delta_w;
            slip_heat_watts.insert(c.id.clone(), watts);
            total_slip_heat_watts += watts;
        }
    }

    KinematicSolution {
        part_omega: omegas,
        part_torque,
        overall_ratio,
        input_omega_rad_s: input_omega,
        output_omega_rad_s: output_omega,
        reaction_torque_nm,
        slip_heat_watts,
        total_slip_heat_watts,
        dof_status,
        conflict_details: conflicts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PartDimensions, PartInstance, PlanetaryConstraint, PortConnection, Pose3D};
    use locira_v3_schema::PhysicalDomain;

    #[test]
    fn linear_solver_solves_coupled_simpson_planetary_gearset() {
        // Simpson-style coupled 2-stage planetary where NO single Willis equation has 2 known speeds initially:
        //   Set 1: Zs1=30, Zr1=60 -> 30*s1 + 60*r1 = 90*c1
        //   Set 2: Zs2=30, Zr2=60 -> 30*s2 + 60*r2 = 90*c2
        //   Knowns: c1 = 100 (input), s2 = 0 (grounded)
        //   Couplings: s1 = c2, r1 = r2
        //   Exact solution: r = 1.5*c2, 30*c2 + 90*c2 = 9000 -> c2 = 75.0, r1=r2=112.5!
        let m = PhysicalDomain::MechanicalRotation;
        let part = |id: &str, grounded: bool, w: Option<f64>, out: bool| PartInstance {
            id: id.into(),
            name: id.into(),
            archetype_id: "spur_gear".into(),
            domain: m,
            pose: Pose3D::coaxial_x(0.0),
            dims: PartDimensions::cylinder(20.0, 40.0),
            grounded,
            is_external_port: false,
            is_output: out,
            contains_fluid: false,
            driven_omega_rad_s: w,
            driven_torque_nm: None,
        };
        let conn = |id: &str, a: &str, b: &str| PortConnection::new(id, a, b, CouplingKind::RigidLock);
        let model = MentalModel {
            id: "coupled_simpson".into(),
            name: "Coupled 2-Stage Planetary".into(),
            description: "Simultaneous Willis linear system test.".into(),
            parts: vec![
                part("s1", false, None, false),
                part("c1", false, Some(100.0), false),
                part("r1", false, None, false),
                part("s2", true, None, false),
                part("c2", false, None, true),
                part("r2", false, None, false),
            ],
            connections: vec![
                conn("lock_s1_c2", "s1", "c2"),
                conn("lock_r1_r2", "r1", "r2"),
            ],
            planetary_sets: vec![
                PlanetaryConstraint { id: "p1".into(), sun_id: "s1".into(), carrier_id: "c1".into(), ring_id: "r1".into(), z_sun: 30, z_ring: 60 },
                PlanetaryConstraint { id: "p2".into(), sun_id: "s2".into(), carrier_id: "c2".into(), ring_id: "r2".into(), z_sun: 30, z_ring: 60 },
            ],
        };
        let sol = solve_kinematics(&model);
        assert_eq!(sol.dof_status, DofStatus::Deterministic, "conflicts={:?}", sol.conflict_details);
        let c2 = sol.part_omega["c2"];
        let r1 = sol.part_omega["r1"];
        assert!((c2 - 75.0).abs() < 1e-3, "expected c2=75.0 got {c2}");
        assert!((r1 - 112.5).abs() < 1e-3, "expected r1=112.5 got {r1}");
        assert!((sol.overall_ratio.unwrap() - (100.0 / 75.0)).abs() < 1e-3);
    }
}
