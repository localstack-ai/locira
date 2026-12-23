use crate::geometry::{SpatialAssembly, SpatialPart};
use locira_v3_physics::{CouplingKind, MentalModel, ViolationSeverity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SpatialViolationCode {
    SolidInterference,
    PartExceedsHousing,
    GearInterference,
    GearsNotMeshing,
    BearingShaftMismatch,
    ClearanceTight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialViolation {
    pub code: SpatialViolationCode,
    pub severity: ViolationSeverity,
    pub parts: Vec<String>,
    pub penetration_mm: f64,
    pub message: String,
    pub repair_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialReport {
    pub valid: bool,
    pub violations: Vec<SpatialViolation>,
    pub checked_pairs: usize,
    pub latency_us: u64,
}

fn axial_overlap(a: &SpatialPart, b: &SpatialPart) -> f64 {
    let a0 = a.center.x - a.length_mm / 2.0;
    let a1 = a.center.x + a.length_mm / 2.0;
    let b0 = b.center.x - b.length_mm / 2.0;
    let b1 = b.center.x + b.length_mm / 2.0;
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

fn radial_overlap(a: &SpatialPart, b: &SpatialPart) -> f64 {
    let r_lo = a.inner_radius_mm.max(b.inner_radius_mm);
    let r_hi = a.outer_radius_mm.min(b.outer_radius_mm);
    (r_hi - r_lo).max(0.0)
}

fn yz_distance(a: &SpatialPart, b: &SpatialPart) -> f64 {
    let dy = a.center.y - b.center.y;
    let dz = a.center.z - b.center.z;
    (dy * dy + dz * dz).sqrt()
}

/// Analytical 3D spatial clearance, containment, concentricity, and gear pitch-circle checker.
pub fn check_spatial_assembly(model: &MentalModel, assembly: &SpatialAssembly) -> SpatialReport {
    let t0 = Instant::now();
    let mut violations = Vec::new();
    let mut checked_pairs = 0usize;

    // Track intentionally meshing external gear pairs so solid cylinder check skips them cleanly.
    let mut mesh_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    for c in &model.connections {
        if matches!(c.kind, CouplingKind::ExternalGearMesh { .. }) {
            let (x, y) = if c.from_part <= c.to_part {
                (c.from_part.clone(), c.to_part.clone())
            } else {
                (c.to_part.clone(), c.from_part.clone())
            };
            mesh_pairs.insert((x, y));
        }
    }

    // 1. Housing containment check
    if let Some(housing) = assembly.parts.iter().find(|p| p.is_housing) {
        let h_in_r = housing.inner_radius_mm;
        let hx0 = housing.center.x - housing.length_mm / 2.0;
        let hx1 = housing.center.x + housing.length_mm / 2.0;

        for p in &assembly.parts {
            if p.is_housing || p.is_external_port {
                continue;
            }
            let max_r = if p.archetype_id == "oil_cooler_heat_exchanger" {
                // Box mounted externally or along top bay of housing envelope
                (p.aabb.max.y.abs().max(p.aabb.min.y.abs())).min(housing.outer_radius_mm)
            } else {
                p.center.y.hypot(p.center.z) + p.outer_radius_mm
            };
            if p.archetype_id != "oil_cooler_heat_exchanger" && max_r > h_in_r + 0.5 {
                let pen = max_r - h_in_r;
                violations.push(SpatialViolation {
                    code: SpatialViolationCode::PartExceedsHousing,
                    severity: ViolationSeverity::Fatal,
                    parts: vec![p.part_id.clone(), housing.part_id.clone()],
                    penetration_mm: pen,
                    message: format!(
                        "Part '{}' outer envelope ({max_r:.1} mm) exceeds housing '{}' inner wall ({h_in_r:.1} mm) by {pen:.1} mm.",
                        p.part_id, housing.part_id
                    ),
                    repair_hint: format!("Reduce '{}' outer_radius_mm or enlarge housing inner cavity radius.", p.part_id),
                });
            }
            let px0 = p.center.x - p.length_mm / 2.0;
            let px1 = p.center.x + p.length_mm / 2.0;
            if (px0 < hx0 - 2.0 || px1 > hx1 + 2.0) && p.archetype_id != "oil_cooler_heat_exchanger" {
                let pen = (hx0 - px0).max(px1 - hx1).max(0.0);
                violations.push(SpatialViolation {
                    code: SpatialViolationCode::PartExceedsHousing,
                    severity: ViolationSeverity::Fatal,
                    parts: vec![p.part_id.clone(), housing.part_id.clone()],
                    penetration_mm: pen,
                    message: format!(
                        "Internal part '{}' extends {pen:.1} mm axially outside housing '{}'.",
                        p.part_id, housing.part_id
                    ),
                    repair_hint: "Translate part axially inside housing bounds or lengthen the housing.".into(),
                });
            }
        }
    }

    // 2. External gear mesh pitch-circle tangency check
    for c in &model.connections {
        if let CouplingKind::ExternalGearMesh { .. } = c.kind {
            let Some(a) = assembly.parts.iter().find(|p| p.part_id == c.from_part) else { continue };
            let Some(b) = assembly.parts.iter().find(|p| p.part_id == c.to_part) else { continue };
            checked_pairs += 1;
            let d = yz_distance(a, b);
            let target = a.outer_radius_mm + b.outer_radius_mm;
            let diff = d - target;
            if diff > 2.0 {
                violations.push(SpatialViolation {
                    code: SpatialViolationCode::GearsNotMeshing,
                    severity: ViolationSeverity::Fatal,
                    parts: vec![a.part_id.clone(), b.part_id.clone()],
                    penetration_mm: diff,
                    message: format!(
                        "External gears '{}' & '{}' center distance ({d:.1} mm) exceeds pitch sum ({target:.1} mm) by {diff:.1} mm — teeth fail to mesh.",
                        a.part_id, b.part_id
                    ),
                    repair_hint: "Move shaft axes closer or increase gear pitch radii so d == r_a + r_b.".into(),
                });
            } else if diff < -2.5 {
                violations.push(SpatialViolation {
                    code: SpatialViolationCode::GearInterference,
                    severity: ViolationSeverity::Fatal,
                    parts: vec![a.part_id.clone(), b.part_id.clone()],
                    penetration_mm: -diff,
                    message: format!(
                        "External gears '{}' & '{}' center distance ({d:.1} mm) is {:.1} mm closer than pitch sum ({target:.1} mm) — tooth root interference.",
                        a.part_id, b.part_id, -diff
                    ),
                    repair_hint: "Increase shaft center-to-center distance or reduce pitch radii to match d == r_a + r_b.".into(),
                });
            }
        }
    }

    // 3. Bearing bore, concentricity, and axial overlap check against connected rotating shaft
    for c in &model.connections {
        if matches!(c.kind, CouplingKind::BearingSupport) {
            let Some(a) = assembly.parts.iter().find(|p| p.part_id == c.from_part) else { continue };
            let Some(b) = assembly.parts.iter().find(|p| p.part_id == c.to_part) else { continue };
            let (shaft, bearing) = if a.archetype_id == "rotating_shaft" {
                (a, b)
            } else {
                (b, a)
            };
            let mismatch = (bearing.inner_radius_mm - shaft.outer_radius_mm).abs();
            if mismatch > 1.5 {
                violations.push(SpatialViolation {
                    code: SpatialViolationCode::BearingShaftMismatch,
                    severity: ViolationSeverity::Warning,
                    parts: vec![shaft.part_id.clone(), bearing.part_id.clone()],
                    penetration_mm: mismatch,
                    message: format!(
                        "Bearing '{}' bore ({:.1} mm) mismatches shaft '{}' radius ({:.1} mm) by {mismatch:.1} mm.",
                        bearing.part_id, bearing.inner_radius_mm, shaft.part_id, shaft.outer_radius_mm
                    ),
                    repair_hint: "Match bearing inner_radius_mm closely to shaft outer_radius_mm (<= 0.5 mm clearance).".into(),
                });
            }
            let ecc = yz_distance(shaft, bearing);
            if ecc > 1.0 {
                violations.push(SpatialViolation {
                    code: SpatialViolationCode::BearingShaftMismatch,
                    severity: ViolationSeverity::Warning,
                    parts: vec![shaft.part_id.clone(), bearing.part_id.clone()],
                    penetration_mm: ecc,
                    message: format!(
                        "Bearing '{}' axis is eccentric by {ecc:.1} mm from shaft '{}'.",
                        bearing.part_id, shaft.part_id
                    ),
                    repair_hint: "Align bearing center (y, z) concentrically with the shaft axis.".into(),
                });
            }
            if axial_overlap(shaft, bearing) <= 0.0 {
                violations.push(SpatialViolation {
                    code: SpatialViolationCode::BearingShaftMismatch,
                    severity: ViolationSeverity::Warning,
                    parts: vec![shaft.part_id.clone(), bearing.part_id.clone()],
                    penetration_mm: (shaft.center.x - bearing.center.x).abs(),
                    message: format!(
                        "Bearing '{}' does not overlap shaft '{}' axially.",
                        bearing.part_id, shaft.part_id
                    ),
                    repair_hint: "Translate bearing axially along X so it seats on the shaft journal.".into(),
                });
            }
        }
    }

    // 4. Coaxial annulus / cylinder solid interference & tight clearance check
    for i in 0..assembly.parts.len() {
        for j in (i + 1)..assembly.parts.len() {
            let a = &assembly.parts[i];
            let b = &assembly.parts[j];
            if a.is_housing || b.is_housing {
                continue;
            }
            if a.archetype_id == "oil_cooler_heat_exchanger"
                || b.archetype_id == "oil_cooler_heat_exchanger"
            {
                continue;
            }
            let key = if a.part_id <= b.part_id {
                (a.part_id.clone(), b.part_id.clone())
            } else {
                (b.part_id.clone(), a.part_id.clone())
            };
            if mesh_pairs.contains(&key) {
                continue;
            }
            checked_pairs += 1;

            let ax_ov = axial_overlap(a, b);
            if ax_ov <= 0.5 {
                continue;
            }
            let cdist = yz_distance(a, b);
            if cdist < 1.0 {
                // Coaxial parts: check radial annulus overlap
                let rad_ov = radial_overlap(a, b);
                if rad_ov > 0.5 {
                    violations.push(SpatialViolation {
                        code: SpatialViolationCode::SolidInterference,
                        severity: ViolationSeverity::Fatal,
                        parts: vec![a.part_id.clone(), b.part_id.clone()],
                        penetration_mm: rad_ov,
                        message: format!(
                            "Coaxial solid interference between '{}' (r=[{:.1},{:.1}]) and '{}' (r=[{:.1},{:.1}]) overlapping {rad_ov:.1} mm radially across {ax_ov:.1} mm axially.",
                            a.part_id, a.inner_radius_mm, a.outer_radius_mm, b.part_id, b.inner_radius_mm, b.outer_radius_mm
                        ),
                        repair_hint: "Adjust inner/outer radii or axial offset to eliminate solid overlap.".into(),
                    });
                } else {
                    // Check tight radial clearance between unrelated coaxial components
                    let gap = (a.inner_radius_mm - b.outer_radius_mm)
                        .max(b.inner_radius_mm - a.outer_radius_mm);
                    if gap >= 0.0 && gap < 0.15 {
                        violations.push(SpatialViolation {
                            code: SpatialViolationCode::ClearanceTight,
                            severity: ViolationSeverity::Info,
                            parts: vec![a.part_id.clone(), b.part_id.clone()],
                            penetration_mm: 0.15 - gap,
                            message: format!(
                                "Very tight radial clearance ({gap:.2} mm) between '{}' and '{}'.",
                                a.part_id, b.part_id
                            ),
                            repair_hint: "Confirm intentional press-fit or increase radial clearance >= 0.2 mm.".into(),
                        });
                    }
                }
            } else if cdist + 0.5 < a.outer_radius_mm + b.outer_radius_mm {
                // Non-coaxial solid interference unless one cleanly nests inside the other's hollow bore
                let a_nests_b = a.inner_radius_mm > cdist + b.outer_radius_mm + 0.2;
                let b_nests_a = b.inner_radius_mm > cdist + a.outer_radius_mm + 0.2;
                if !a_nests_b && !b_nests_a {
                    let pen = (a.outer_radius_mm + b.outer_radius_mm) - cdist;
                    violations.push(SpatialViolation {
                        code: SpatialViolationCode::SolidInterference,
                        severity: ViolationSeverity::Fatal,
                        parts: vec![a.part_id.clone(), b.part_id.clone()],
                        penetration_mm: pen,
                        message: format!(
                            "Non-coaxial solid interference between '{}' and '{}' (axis dist={cdist:.1} mm < r_a+r_b={:.1} mm, overlap={pen:.1} mm).",
                            a.part_id, b.part_id, a.outer_radius_mm + b.outer_radius_mm
                        ),
                        repair_hint: "Separate axes radially, nest inside hollow bore, or offset parts axially.".into(),
                    });
                }
            }
        }
    }

    let valid = !violations
        .iter()
        .any(|v| v.severity == ViolationSeverity::Fatal || v.severity == ViolationSeverity::Warning);

    SpatialReport {
        valid,
        violations,
        checked_pairs,
        latency_us: t0.elapsed().as_micros() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::expand_mental_model_to_3d;
    use crate::render::{render_cutaway_png, render_isometric_png};
    use locira_v3_physics::{
        build_automatic_transmission, build_manual_parallel_gearbox, check_mental_model,
        AutoTransMode,
    };

    #[test]
    fn valid_transmissions_have_zero_spatial_violations() {
        let auto = build_automatic_transmission(AutoTransMode::FirstGear);
        let asm = expand_mental_model_to_3d(&auto);
        let rep = check_spatial_assembly(&auto, &asm);
        assert!(rep.valid, "auto violations: {:?}", rep.violations);

        let manual = build_manual_parallel_gearbox();
        let m_asm = expand_mental_model_to_3d(&manual);
        let m_rep = check_spatial_assembly(&manual, &m_asm);
        assert!(m_rep.valid, "manual violations: {:?}", m_rep.violations);

        let novel = locira_v3_physics::build_novel_coaxial_torque_splitter();
        let n_asm = expand_mental_model_to_3d(&novel);
        let n_rep = check_spatial_assembly(&novel, &n_asm);
        assert!(n_rep.valid, "novel splitter violations: {:?}", n_rep.violations);

        let press = locira_v3_physics::build_hydraulic_press();
        let p_asm = expand_mental_model_to_3d(&press);
        let p_rep = check_spatial_assembly(&press, &p_asm);
        assert!(p_rep.valid, "hydraulic press violations: {:?}", p_rep.violations);
    }

    #[test]
    fn detects_housing_overflow_and_solid_interference() {
        let mut auto = build_automatic_transmission(AutoTransMode::FirstGear);
        auto.find_part_mut("ring_gear").unwrap().dims.outer_radius_mm = 135.0; // > housing 118 mm
        let asm = expand_mental_model_to_3d(&auto);
        let rep = check_spatial_assembly(&auto, &asm);
        assert!(!rep.valid);
        assert!(rep
            .violations
            .iter()
            .any(|v| v.code == SpatialViolationCode::PartExceedsHousing && v.penetration_mm > 15.0));

        // Solid interference: push clutch pack radially straight into output carrier/sun zone
        let mut auto2 = build_automatic_transmission(AutoTransMode::FirstGear);
        auto2.find_part_mut("clutch_direct").unwrap().pose.center[0] = 10.0;
        auto2.find_part_mut("clutch_direct").unwrap().dims.inner_radius_mm = 30.0;
        auto2.find_part_mut("clutch_direct").unwrap().dims.outer_radius_mm = 70.0;
        let rep2 = check_spatial_assembly(&auto2, &expand_mental_model_to_3d(&auto2));
        assert!(rep2
            .violations
            .iter()
            .any(|v| v.code == SpatialViolationCode::SolidInterference));
    }

    #[test]
    fn detects_gear_pitch_circle_errors() {
        let mut manual = build_manual_parallel_gearbox();
        // Pull countershaft down by 12 mm -> not meshing
        manual.find_part_mut("gear_c1").unwrap().pose.center[1] = -72.0;
        let rep_far = check_spatial_assembly(&manual, &expand_mental_model_to_3d(&manual));
        assert!(rep_far
            .violations
            .iter()
            .any(|v| v.code == SpatialViolationCode::GearsNotMeshing));

        // Push countershaft up too close -> tooth interference
        let mut manual2 = build_manual_parallel_gearbox();
        manual2.find_part_mut("gear_c1").unwrap().pose.center[1] = -48.0;
        let rep_close = check_spatial_assembly(&manual2, &expand_mental_model_to_3d(&manual2));
        assert!(rep_close
            .violations
            .iter()
            .any(|v| v.code == SpatialViolationCode::GearInterference));
    }

    #[test]
    fn renders_valid_cutaway_and_isometric_pngs_fast() {
        let auto = build_automatic_transmission(AutoTransMode::BindUpFault);
        let phys = check_mental_model(&auto);
        let asm = expand_mental_model_to_3d(&auto);
        let spat = check_spatial_assembly(&auto, &asm);

        let t0 = Instant::now();
        let cut = render_cutaway_png(&asm, Some(&phys), Some(&spat), 640, 360).unwrap();
        let cut_ms = t0.elapsed().as_millis();
        assert_eq!(&cut[0..8], b"\x89PNG\r\n\x1a\n");
        let img = image::load_from_memory(&cut).expect("decode cutaway png");
        assert_eq!(img.width(), 640);
        assert_eq!(img.height(), 360);
        // Count non-background pixels (bg is ~15,23,42)
        let rgb = img.to_rgba8();
        let non_bg = rgb.pixels().filter(|p| p[0] > 30 || p[1] > 40 || p[2] > 60).count();
        assert!(non_bg > 5_000, "cutaway looked mostly empty: {non_bg} px");
        assert!(cut_ms < 500, "cutaway render too slow: {cut_ms} ms");

        let iso = render_isometric_png(&asm, Some(&phys), Some(&spat), 640, 360).unwrap();
        assert_eq!(&iso[0..8], b"\x89PNG\r\n\x1a\n");
        let iso_img = image::load_from_memory(&iso).expect("decode iso png");
        assert_eq!(iso_img.width(), 640);
    }

    #[test]
    fn renders_auto_scaled_sparklines_for_non_steak_domains() {
        use crate::render::render_bond_graph_png;
        use locira_v3_physics::{build_ev_battery_graph, build_rocket_nozzle_graph, simulate_bond_graph};

        for (g, dur) in [build_rocket_nozzle_graph(true), build_ev_battery_graph(true)] {
            let tr = simulate_bond_graph(&g, dur, 400);
            let png = render_bond_graph_png(&g, &tr, 800, 450).unwrap();
            let img = image::load_from_memory(&png).unwrap().to_rgba8();
            // Verify non-background curve pixels appear inside bottom sparkline chart area (y in 280..420)
            let mut chart_curve_px = 0usize;
            for y in 280..420 {
                for x in 50..750 {
                    let p = img.get_pixel(x, y);
                    if p[0] > 180 || p[1] > 170 || p[2] > 200 {
                        chart_curve_px += 1;
                    }
                }
            }
            assert!(
                chart_curve_px > 200,
                "sparkline chart appeared empty for {}: {chart_curve_px} px",
                g.id
            );
        }
    }

    #[test]
    fn detects_non_coaxial_interference_z_overflow_and_eccentric_bearing() {
        // 1. Z-offset housing overflow (part pushed out along Z axis > housing inner wall 118 mm)
        let mut m1 = build_automatic_transmission(AutoTransMode::FirstGear);
        m1.find_part_mut("ring_gear").unwrap().pose.center[2] = 60.0; // hypot(0,60) + ~78 > 118
        let r1 = check_spatial_assembly(&m1, &expand_mental_model_to_3d(&m1));
        assert!(r1.violations.iter().any(|v| v.code == SpatialViolationCode::PartExceedsHousing));

        // 2. Eccentric bearing misalignment
        let mut m2 = build_automatic_transmission(AutoTransMode::FirstGear);
        m2.find_part_mut("bearing_in").unwrap().pose.center[1] = 8.0;
        let r2 = check_spatial_assembly(&m2, &expand_mental_model_to_3d(&m2));
        assert!(r2.violations.iter().any(|v| v.code == SpatialViolationCode::BearingShaftMismatch));

        // 3. Non-coaxial solid interference (move clutch_direct slightly off-axis into ring_gear zone)
        let mut m3 = build_automatic_transmission(AutoTransMode::FirstGear);
        let c = m3.find_part_mut("clutch_direct").unwrap();
        c.pose.center[0] = 10.0;
        c.pose.center[1] = 20.0;
        c.dims.inner_radius_mm = 0.0;
        c.dims.outer_radius_mm = 65.0;
        let r3 = check_spatial_assembly(&m3, &expand_mental_model_to_3d(&m3));
        assert!(r3.violations.iter().any(|v| v.code == SpatialViolationCode::SolidInterference));
    }
}
