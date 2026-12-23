use crate::constraints::ViolationSeverity;
use crate::universal::bond_net::{
    BondEdge, BondGraph, BondNode, ClampDirection, ElementKind, EventAction, ScheduledEvent,
    SpatialLayerHint,
};
use locira_v3_schema::PhysicalDomain;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteakMode {
    DryCastIron,
    WetSurfaceFault,
    ThinPanCollapse,
    ThickGrayBandFault,
}

/// Proof 1: Cooking a Ribeye Steak (Thermal + Latent Phase-Change Clamp + Carryover).
/// Uses the EXACT same universal Bond-Graph kernel as transmissions and circuits!
pub fn build_steak_bond_graph(mode: SteakMode) -> (BondGraph, f64) {
    let t = PhysicalDomain::Thermal;
    let (pan_cap, pan_r, oil_r, water_j, band_r, name) = match mode {
        SteakMode::DryCastIron => (1400.0, 0.08, 0.42, 0.0, 1.4, "Ribeye Steak — Dry Cast Iron (Maillard + Carryover)"),
        SteakMode::WetSurfaceFault => (1400.0, 0.08, 0.42, 80_000.0, 1.4, "Ribeye Steak — FAULT: Wet Surface Steaming @ 100 C"),
        SteakMode::ThinPanCollapse => (75.0, 2.5, 0.12, 0.0, 1.4, "Ribeye Steak — FAULT: Thin Pan Thermal Collapse"),
        SteakMode::ThickGrayBandFault => (1400.0, 0.08, 0.42, 0.0, 0.35, "Ribeye Steak — FAULT: Excessive Gray Band Overcook"),
    };

    let nodes = vec![
        BondNode::new("burner", "Gas/Induction Burner (260 C)", t, ElementKind::EffortSource { effort: 260.0 }),
        BondNode::new("r_burner", "Burner Coupling R", t, ElementKind::Resistor { resistance: pan_r, thermal_target: None }),
        BondNode::new("skillet", "Skillet Thermal Mass C", t, ElementKind::Compliance { capacitance: pan_cap, initial_effort: 240.0 }),
        BondNode::new("r_oil", "Oil Contact Film R", t, ElementKind::Resistor { resistance: oil_r, thermal_target: None }),
        BondNode::new("crust", "Steak Crust Layer (0-2 mm)", t, ElementKind::Compliance { capacitance: 45.0, initial_effort: 12.0 }),
        BondNode::new(
            "water_boil",
            "Surface Water Latent Clamp",
            t,
            ElementKind::ThresholdClamp {
                threshold_effort: 100.0,
                latent_reservoir: water_j,
                direction: ClampDirection::UpperCeiling,
                triggered_label: "SURFACE_PINNED_EVAPORATION".into(),
            },
        ),
        BondNode::new("r_crust_band", "Crust->Outer Band Conduction R", t, ElementKind::Resistor { resistance: band_r, thermal_target: None }),
        BondNode::new("outer_band", "Steak Outer Band (2-10 mm)", t, ElementKind::Compliance { capacitance: 110.0, initial_effort: 12.0 }),
        BondNode::new("r_band_core", "Outer Band->Core Conduction R", t, ElementKind::Resistor { resistance: 1.5, thermal_target: None }),
        BondNode::new("core", "Steak Center Core", t, ElementKind::Compliance { capacitance: 125.0, initial_effort: 12.0 }),
        BondNode::new("r_ambient", "Ambient Air Loss R", t, ElementKind::Resistor { resistance: 6.0, thermal_target: None }),
        BondNode::new("ambient", "Kitchen Air Ground (22 C)", t, ElementKind::Ground { reference_effort: 22.0 }),
        BondNode::new(
            "sensor_maillard",
            "Maillard Browning Sensor (>=140 C)",
            t,
            ElementKind::ThresholdSensor {
                threshold_effort: 140.0,
                direction_above: true,
                label: "MAILLARD_BROWNING_ACTIVE".into(),
                severity_on_hit: ViolationSeverity::Info,
            },
        ),
        BondNode::new(
            "sensor_pan_drop",
            "Pan Collapse Sensor (<=135 C)",
            t,
            ElementKind::ThresholdSensor {
                threshold_effort: 135.0,
                direction_above: false,
                label: "PAN_MASS_COLLAPSE".into(),
                severity_on_hit: ViolationSeverity::Warning,
            },
        ),
        BondNode::new(
            "sensor_gray_band",
            "Gray Band Overcook Sensor (>=125 C)",
            t,
            ElementKind::ThresholdSensor {
                threshold_effort: 125.0,
                direction_above: true,
                label: "GRAY_BAND_EXCESS".into(),
                severity_on_hit: ViolationSeverity::Warning,
            },
        ),
    ];

    let bonds = vec![
        BondEdge::new("b1", "burner", "r_burner", t),
        BondEdge::new("b2", "r_burner", "skillet", t),
        BondEdge::new("b3", "skillet", "r_oil", t),
        BondEdge::new("b4", "r_oil", "crust", t),
        BondEdge::new("b5", "crust", "r_crust_band", t),
        BondEdge::new("b6", "r_crust_band", "outer_band", t),
        BondEdge::new("b7", "outer_band", "r_band_core", t),
        BondEdge::new("b8", "r_band_core", "core", t),
        BondEdge::new("b9", "crust", "r_ambient", t),
        BondEdge::new("b10", "r_ambient", "ambient", t),
        BondEdge::new("b_clamp", "water_boil", "crust", t),
        BondEdge::new("bs1", "sensor_maillard", "crust", t),
        BondEdge::new("bs2", "sensor_pan_drop", "skillet", t),
        BondEdge::new("bs3", "sensor_gray_band", "outer_band", t),
    ];

    // Lift steak off skillet onto resting board at t=180s; watch carryover equalize until t=300s!
    let events = vec![
        ScheduledEvent {
            at_s: 180.0,
            target_node: "burner".into(),
            action: EventAction::RemoveSource,
        },
        ScheduledEvent {
            at_s: 180.0,
            target_node: "r_oil".into(),
            action: EventAction::SetResistance { resistance: 1e6 },
        },
    ];

    let spatial_layers = vec![
        SpatialLayerHint { node_id: "core".into(), label: "Core".into(), thickness_mm: 18.0, width_mm: 160.0, base_color_hex: "#991b1b".into() },
        SpatialLayerHint { node_id: "outer_band".into(), label: "Outer Band".into(), thickness_mm: 12.0, width_mm: 160.0, base_color_hex: "#c2410c".into() },
        SpatialLayerHint { node_id: "crust".into(), label: "Crust".into(), thickness_mm: 5.0, width_mm: 160.0, base_color_hex: "#78350f".into() },
        SpatialLayerHint { node_id: "skillet".into(), label: "Skillet".into(), thickness_mm: 10.0, width_mm: 220.0, base_color_hex: "#334155".into() },
    ];

    let graph = BondGraph {
        id: format!("steak_{mode:?}").to_lowercase(),
        name: name.into(),
        description: "Multi-layer thermal diffusion with latent water-boil clamp, Maillard trigger, and resting carryover.".into(),
        nodes,
        bonds,
        events,
        spatial_layers,
    };
    (graph, 300.0)
}

/// Proof 2: Automatic Transmission Clutch-Slip Thermal + SCAP Bind-Up in the Universal Kernel.
pub fn build_transmission_bond_graph(bindup: bool, cooled: bool) -> (BondGraph, f64) {
    let m = PhysicalDomain::MechanicalRotation;
    let t = PhysicalDomain::Thermal;

    let mut nodes = vec![
        BondNode::new("engine_in", "Engine Input Shaft (300 rad/s)", m, ElementKind::FlowSource { flow: 300.0 }),
        BondNode::new("shaft_j1", "Coaxial Train 1-Junction", m, ElementKind::Junction1),
        BondNode::new("clutch_drive", "Slipping Wet Clutch Drive", m, ElementKind::EffortSource { effort: 180.0 }),
        BondNode::new(
            "r_clutch_slip",
            "Clutch Friction Slip R",
            m,
            ElementKind::Resistor {
                resistance: 8.0,
                thermal_target: if cooled { Some("atf_mass".into()) } else { None },
            },
        ),
        BondNode::new("case_ground", "Transmission Case Ground", m, ElementKind::Ground { reference_effort: 0.0 }),
        BondNode::new("atf_mass", "ATF Thermal Mass C", t, ElementKind::Compliance { capacitance: 1500.0, initial_effort: 65.0 }),
        BondNode::new("r_cooler", "ATF Cooler R", t, ElementKind::Resistor { resistance: if cooled { 0.03 } else { 10.0 }, thermal_target: None }),
        BondNode::new("air_ground", "Ambient Air (25 C)", t, ElementKind::Ground { reference_effort: 25.0 }),
        BondNode::new(
            "atf_overheat",
            "ATF Overheat Sensor (>=150 C)",
            t,
            ElementKind::ThresholdSensor {
                threshold_effort: 150.0,
                direction_above: true,
                label: "ATF_OVERHEAT".into(),
                severity_on_hit: ViolationSeverity::Fatal,
            },
        ),
    ];

    let mut bonds = vec![
        BondEdge::new("b_e_j", "engine_in", "shaft_j1", m),
        BondEdge::new("b_c_r", "clutch_drive", "r_clutch_slip", m),
        BondEdge::new("b_r_g", "r_clutch_slip", "case_ground", m),
        BondEdge::new("b_atf_cool", "atf_mass", "r_cooler", t),
        BondEdge::new("b_cool_air", "r_cooler", "air_ground", t),
        BondEdge::new("b_s_atf", "atf_overheat", "atf_mass", t),
    ];

    if bindup {
        nodes.push(BondNode::new("conflicting_brake", "Conflicting Grounded Brake (0 rad/s)", m, ElementKind::FlowSource { flow: 0.0 }));
        bonds.push(BondEdge::new("b_bind", "conflicting_brake", "shaft_j1", m));
    }

    let name = if bindup {
        "Universal Trans — FAULT: SCAP Dual-Clutch Bind-Up"
    } else if !cooled {
        "Universal Trans — FAULT: Uncooled Slip Heat"
    } else {
        "Universal Trans — Cooled Wet Clutch Shift"
    };

    let graph = BondGraph {
        id: format!("universal_trans_b{bindup}_c{cooled}"),
        name: name.into(),
        description: "Coupled mechanical-thermal Bond Graph verifying SCAP bind-up conflicts and exergy heat routing.".into(),
        nodes,
        bonds,
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, 60.0)
}

/// Proof 3: Unified Hydraulic / Electrical Snubber showing identical Bond-Graph topology across domains.
pub fn build_snubber_bond_graph(domain: PhysicalDomain, with_snubber: bool) -> (BondGraph, f64) {
    let therm_tgt = if with_snubber { Some("snub_sink".into()) } else { None };
    let mut nodes = vec![
        BondNode::new("src", "Step Power Source", domain, ElementKind::EffortSource { effort: 100.0 }),
        BondNode::new("r_sw", "Switching Valve / MOSFET R", domain, ElementKind::Resistor { resistance: 0.8, thermal_target: therm_tgt.clone() }),
        BondNode::new("load_i", "Load Fluid/Inductive Inertia I", domain, ElementKind::Inertia { inertia: 0.4, initial_flow: 0.0, viscous_drag: 0.0 }),
        BondNode::new("node_c", "Transient Node Buffer C", domain, ElementKind::Compliance { capacitance: if with_snubber { 0.8 } else { 0.04 }, initial_effort: 0.0 }),
        BondNode::new("r_bleed", "Drain/Load R", domain, ElementKind::Resistor { resistance: if with_snubber { 1.2 } else { 4.5 }, thermal_target: therm_tgt }),
        BondNode::new("gnd", "Return Ground", domain, ElementKind::Ground { reference_effort: 0.0 }),
    ];
    let mut bonds = vec![
        BondEdge::new("s1", "src", "r_sw", domain),
        BondEdge::new("s2", "r_sw", "node_c", domain),
        BondEdge::new("s3", "load_i", "node_c", domain),
        BondEdge::new("s4", "load_i", "src", domain),
        BondEdge::new("s5", "node_c", "r_bleed", domain),
        BondEdge::new("s6", "r_bleed", "gnd", domain),
    ];
    if with_snubber {
        let t = PhysicalDomain::Thermal;
        nodes.push(BondNode::new(
            "relief_clamp",
            "Relief Valve / Zener Clamp",
            domain,
            ElementKind::ThresholdClamp {
                threshold_effort: 110.0,
                latent_reservoir: 1e18,
                direction: ClampDirection::UpperCeiling,
                triggered_label: "TRANSIENT_CLAMPED".into(),
            },
        ));
        nodes.push(BondNode::new("snub_sink", "Snubber Thermal Sink", t, ElementKind::Compliance { capacitance: 8000.0, initial_effort: 25.0 }));
        nodes.push(BondNode::new("r_snub_air", "Sink Cooling R", t, ElementKind::Resistor { resistance: 0.2, thermal_target: None }));
        nodes.push(BondNode::new("snub_air", "Ambient Air (25 C)", t, ElementKind::Ground { reference_effort: 25.0 }));
        bonds.push(BondEdge::new("s_cl", "relief_clamp", "node_c", domain));
        bonds.push(BondEdge::new("s_ts1", "snub_sink", "r_snub_air", t));
        bonds.push(BondEdge::new("s_ts2", "r_snub_air", "snub_air", t));
    }

    let label = format!(
        "{} Snubber ({})",
        domain.as_str(),
        if with_snubber { "SNUBBED" } else { "RAW SPIKE" }
    );
    let graph = BondGraph {
        id: format!("snubber_{}_{}", domain.as_str(), with_snubber),
        name: label,
        description: "Cross-domain transient spike suppression using identical C + R + Clamp Bond-Graph topology.".into(),
        nodes,
        bonds,
        events: vec![ScheduledEvent {
            at_s: 0.25,
            target_node: "r_sw".into(),
            action: EventAction::SetResistance { resistance: 500.0 },
        }],
        spatial_layers: Vec::new(),
    };
    (graph, 0.8)
}

/// Proof 4: Perpetual Motion Fault (negative resistance injects free energy).
pub fn build_perpetual_motion_fault() -> (BondGraph, f64) {
    let d = PhysicalDomain::MechanicalRotation;
    let graph = BondGraph {
        id: "perpetual_motion_fault".into(),
        name: "FAULT: Perpetual Motion Negative-R".into(),
        description: "Invalid negative resistor attempting to generate free power without a source.".into(),
        nodes: vec![
            BondNode::new("r_bad", "Impossible Negative Friction", d, ElementKind::Resistor { resistance: -5.0, thermal_target: None }),
            BondNode::new("wheel", "Flywheel C", d, ElementKind::Compliance { capacitance: 10.0, initial_effort: 50.0 }),
            BondNode::new("gnd", "Ground", d, ElementKind::Ground { reference_effort: 0.0 }),
        ],
        bonds: vec![
            BondEdge::new("p1", "wheel", "r_bad", d),
            BondEdge::new("p2", "r_bad", "gnd", d),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, 5.0)
}

/// Proof 4: HEUI Diesel Fuel Injector on the Universal Bond-Graph Kernel.
/// Models HP oil rail -> solenoid poppet valve -> 7:1 stepped intensifier Transformer (TF) ->
/// fuel plunger chamber (C) -> nozzle orifice (R) -> cylinder back-pressure ground.
pub fn build_heui_injector_graph(low_icp_fault: bool) -> (BondGraph, f64) {
    let h = PhysicalDomain::Hydraulic;
    let oil_bar = if low_icp_fault { 40.0 } else { 200.0 };
    let name = if low_icp_fault {
        "HEUI Diesel Injector — FAULT: Low ICP (40 bar oil -> ~280 bar fuel)"
    } else {
        "HEUI Diesel Injector — Normal 7:1 Intensification (200 bar oil -> 1400 bar fuel)"
    };
    let nodes = vec![
        BondNode::new("hp_oil_rail", "HP Oil Rail (ICP)", h, ElementKind::EffortSource { effort: oil_bar }),
        BondNode::new("poppet_r", "Solenoid Poppet Valve R", h, ElementKind::Resistor { resistance: 0.02, thermal_target: Some("injector_body_th".into()) }),
        BondNode::new("oil_chamber", "Intensifier Oil Crown C", h, ElementKind::Compliance { capacitance: 0.008, initial_effort: 40.0 }),
        BondNode::new("intensifier_tf", "Intensifier Piston TF (A_oil/A_fuel = 7:1)", h, ElementKind::Transformer { ratio: 7.0 }),
        BondNode::new("fuel_chamber", "Fuel Plunger Chamber C", h, ElementKind::Compliance { capacitance: 0.0004, initial_effort: 40.0 }),
        BondNode::new("nozzle_r", "Nozzle Spray Orifice R", h, ElementKind::Resistor { resistance: 4.5, thermal_target: Some("injector_body_th".into()) }),
        BondNode::new("cyl_gnd", "Cylinder Back-Pressure Ground (40 bar)", h, ElementKind::Ground { reference_effort: 40.0 }),
        BondNode::new("injector_body_th", "Injector Body / Fuel Cooling Mass", PhysicalDomain::Thermal, ElementKind::Compliance { capacitance: 600.0, initial_effort: 85.0 }),
        BondNode::new("r_body_cool", "Cylinder Head Oil/Fuel Jacket R", PhysicalDomain::Thermal, ElementKind::Resistor { resistance: 0.15, thermal_target: None }),
        BondNode::new("head_cool_gnd", "Engine Coolant Ground (85 C)", PhysicalDomain::Thermal, ElementKind::Ground { reference_effort: 85.0 }),
        BondNode::new(
            "crack_sensor",
            "Nozzle Cracking Pressure (>=300 bar)",
            h,
            ElementKind::ThresholdSensor {
                threshold_effort: 300.0,
                direction_above: true,
                label: "NOZZLE_CRACKING_OPEN".into(),
                severity_on_hit: ViolationSeverity::Info,
            },
        ),
        BondNode::new(
            "low_icp_sensor",
            "Low Fuel Pressure Warning (<=350 bar)",
            h,
            ElementKind::ThresholdSensor {
                threshold_effort: 350.0,
                direction_above: false,
                label: "HEUI_LOW_INJECTION_PRESSURE".into(),
                severity_on_hit: if low_icp_fault {
                    ViolationSeverity::Warning
                } else {
                    ViolationSeverity::Info
                },
            },
        ),
    ];
    let bonds = vec![
        BondEdge::new("b1", "hp_oil_rail", "poppet_r", h),
        BondEdge::new("b1b", "poppet_r", "oil_chamber", h),
        BondEdge::new("b2", "oil_chamber", "intensifier_tf", h),
        BondEdge::new("b3", "intensifier_tf", "fuel_chamber", h),
        BondEdge::new("b4", "fuel_chamber", "nozzle_r", h),
        BondEdge::new("b5", "nozzle_r", "cyl_gnd", h),
        BondEdge::new("bt1", "injector_body_th", "r_body_cool", PhysicalDomain::Thermal),
        BondEdge::new("bt2", "r_body_cool", "head_cool_gnd", PhysicalDomain::Thermal),
        BondEdge::new("bs1", "crack_sensor", "fuel_chamber", h),
        BondEdge::new("bs2", "low_icp_sensor", "fuel_chamber", h),
    ];
    // De-energize solenoid poppet after 2.2 ms (simulated on 0.005s window)
    let events = vec![ScheduledEvent {
        at_s: 0.0022,
        target_node: "hp_oil_rail".into(),
        action: EventAction::RemoveSource,
    }];
    let spatial_layers = vec![
        SpatialLayerHint { node_id: "fuel_chamber".into(), label: "Fuel Chamber".into(), thickness_mm: 18.0, width_mm: 160.0, base_color_hex: "#f97316".into() },
        SpatialLayerHint { node_id: "oil_chamber".into(), label: "Oil Crown".into(), thickness_mm: 12.0, width_mm: 210.0, base_color_hex: "#0284c7".into() },
    ];
    (
        BondGraph {
            id: if low_icp_fault { "heui_low_icp_fault" } else { "heui_normal" }.into(),
            name: name.into(),
            description: "HEUI diesel fuel injector: HP oil rail -> solenoid poppet valve -> 7:1 intensifier -> fuel plunger -> nozzle orifice.".into(),
            nodes,
            bonds,
            events,
            spatial_layers,
        },
        0.005,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::universal::exergy::ExergyViolationCode;
    use crate::universal::integrator::simulate_bond_graph;
    use crate::universal::scap::ScapViolationCode;

    #[test]
    fn steak_dry_vs_wet_vs_thin_pan_on_universal_kernel() {
        // 1. Dry Cast Iron: Maillard >= 140 C + positive carryover on core after burner removal
        let (dry_g, dry_t) = build_steak_bond_graph(SteakMode::DryCastIron);
        let dry = simulate_bond_graph(&dry_g, dry_t, 600);
        assert!(dry.valid, "dry violations: {:?} {:?}", dry.scap.violations, dry.exergy.violations);
        let dry_crust_peak = dry.peak_efforts["crust"];
        let dry_core_carry = dry.carryover_deltas.get("core").copied().unwrap_or(0.0);
        assert!(dry_crust_peak >= 140.0, "expected Maillard >=140C, got {dry_crust_peak:.1}");
        assert!(dry_core_carry >= 2.0, "expected carryover >= +2C, got {dry_core_carry:.2}");
        assert!(dry.latency_us < 10_000, "too slow: {} us", dry.latency_us);

        // 2. Wet Surface: pinned <= 102 C by latent water clamp!
        let (wet_g, wet_t) = build_steak_bond_graph(SteakMode::WetSurfaceFault);
        let wet = simulate_bond_graph(&wet_g, wet_t, 600);
        assert!(!wet.valid);
        assert!(wet.peak_efforts["crust"] <= 102.0, "wet crust broke 100C clamp: {:.1}", wet.peak_efforts["crust"]);
        assert!(wet.exergy.violations.iter().any(|v| v.code == ExergyViolationCode::PhaseClampPinned));

        // 3. Thin Pan Collapse: skillet plunges < 135 C on cold meat contact
        let (thin_g, thin_t) = build_steak_bond_graph(SteakMode::ThinPanCollapse);
        let thin = simulate_bond_graph(&thin_g, thin_t, 600);
        assert!(thin.min_efforts["skillet"] <= 135.0, "thin pan stayed too hot: {:.1}", thin.min_efforts["skillet"]);
        assert!(thin.threshold_hits.iter().any(|h| h.label == "PAN_MASS_COLLAPSE"));

        // 4. Gray Band Overcook
        let (gray_g, gray_t) = build_steak_bond_graph(SteakMode::ThickGrayBandFault);
        let gray = simulate_bond_graph(&gray_g, gray_t, 600);
        assert!(gray.threshold_hits.iter().any(|h| h.label == "GRAY_BAND_EXCESS"));
    }

    #[test]
    fn transmission_snubber_and_perpetual_motion_on_same_kernel() {
        // Transmission clean vs bind-up vs uncooled
        let (ok_g, ok_t) = build_transmission_bond_graph(false, true);
        let ok = simulate_bond_graph(&ok_g, ok_t, 400);
        assert!(ok.valid, "ok trans violations: {:?} {:?}", ok.scap.violations, ok.exergy.violations);

        let (b_g, b_t) = build_transmission_bond_graph(true, true);
        let bu = simulate_bond_graph(&b_g, b_t, 200);
        assert!(!bu.valid);
        assert!(bu.scap.violations.iter().any(|v| v.code == ScapViolationCode::ScapFlowConflict));

        let (uc_g, uc_t) = build_transmission_bond_graph(false, false);
        let uc = simulate_bond_graph(&uc_g, uc_t, 200);
        assert!(!uc.valid);
        assert!(uc.exergy.violations.iter().any(|v| v.code == ExergyViolationCode::ExergyUnroutedDissipation));

        // Hydraulic & Electrical snubber both suppress peak effort spikes
        for dom in [PhysicalDomain::Hydraulic, PhysicalDomain::Electrical] {
            let (raw_g, raw_t) = build_snubber_bond_graph(dom, false);
            let raw = simulate_bond_graph(&raw_g, raw_t, 400);
            let (snb_g, snb_t) = build_snubber_bond_graph(dom, true);
            let snb = simulate_bond_graph(&snb_g, snb_t, 400);
            assert!(
                snb.valid,
                "snubber {dom:?} unexpectedly invalid: scap={:?} exergy={:?}",
                snb.scap.violations,
                snb.exergy.violations
            );
            assert!(
                snb.peak_efforts["node_c"] <= raw.peak_efforts["node_c"],
                "snubber failed to reduce peak for {dom:?}: snb={} raw={}",
                snb.peak_efforts["node_c"],
                raw.peak_efforts["node_c"]
            );
        }

        // Perpetual motion rejected by 1st & 2nd Law auditor
        let (pm_g, pm_t) = build_perpetual_motion_fault();
        let pm = simulate_bond_graph(&pm_g, pm_t, 100);
        assert!(!pm.valid);
        assert!(pm.exergy.violations.iter().any(|v| v.code == ExergyViolationCode::ExergyPerpetualMotion));
    }
}
