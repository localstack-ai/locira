use crate::constraints::ViolationSeverity;
use crate::universal::bond_net::{
    BondEdge, BondGraph, BondNode, ClampDirection, ElementKind, EventAction, ScheduledEvent,
    SpatialLayerHint,
};
use crate::universal::exergy::ExergyViolationCode;
use crate::universal::integrator::simulate_bond_graph;
use crate::universal::scap::ScapViolationCode;
use crate::universal::scenarios::{
    build_perpetual_motion_fault, build_steak_bond_graph, build_transmission_bond_graph,
    SteakMode,
};
use locira_v3_schema::PhysicalDomain;
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomainCheckResult {
    pub domain_id: String,
    pub domain_name: String,
    pub case_name: String,
    pub passed: bool,
    pub metric_summary: String,
    pub latency_us: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomainSuiteReport {
    pub total_checks: usize,
    pub passed_checks: usize,
    pub failed_checks: usize,
    pub total_latency_us: u64,
    pub results: Vec<DomainCheckResult>,
}

/// Domain 3: EV / Lithium-Ion Battery Electro-Thermal (CC charge -> 4.2 V clamp + thermal).
pub fn build_ev_battery_graph(fault_hot: bool) -> (BondGraph, f64) {
    let e = PhysicalDomain::Electrical;
    let t = PhysicalDomain::Thermal;
    let r_int = if fault_hot { 0.35 } else { 0.04 };
    let r_cool = if fault_hot { 1.8 } else { 0.08 };
    let graph = BondGraph {
        id: format!("ev_battery_{fault_hot}"),
        name: if fault_hot { "EV Battery — FAULT: Thermal Runaway" } else { "EV Battery — Cooled Fast Charge" }.into(),
        description: "Constant-current Li-ion charge with 4.2V upper clamp and Joule heating I^2*R_int.".into(),
        nodes: vec![
            BondNode::new("charger", "CC Charger (12 A)", e, ElementKind::FlowSource { flow: 12.0 }),
            BondNode::new("cell_c", "Battery Cell C", e, ElementKind::Compliance { capacitance: 800.0, initial_effort: 3.4 }),
            BondNode::new("v_clamp", "BMS 4.2V Cutoff Clamp", e, ElementKind::ThresholdClamp { threshold_effort: 4.2, latent_reservoir: 1e18, direction: ClampDirection::UpperCeiling, triggered_label: "BMS_OVERVOLT_CLAMP".into() }),
            BondNode::new("i_src", "Cell Internal Drive", e, ElementKind::EffortSource { effort: if fault_hot { 12.0 } else { 2.0 } }),
            BondNode::new("r_internal", "Cell ESR", e, ElementKind::Resistor { resistance: r_int, thermal_target: Some("cell_temp".into()) }),
            BondNode::new("e_gnd", "Electrical Return", e, ElementKind::Ground { reference_effort: 0.0 }),
            BondNode::new("cell_temp", "Cell Thermal Mass", t, ElementKind::Compliance { capacitance: 900.0, initial_effort: 25.0 }),
            BondNode::new("r_cool_plate", "Cooling Plate R", t, ElementKind::Resistor { resistance: r_cool, thermal_target: None }),
            BondNode::new("coolant", "Coolant Ground (25 C)", t, ElementKind::Ground { reference_effort: 25.0 }),
            BondNode::new("s_runaway", "Thermal Runaway Sensor (>=65 C)", t, ElementKind::ThresholdSensor { threshold_effort: 65.0, direction_above: true, label: "THERMAL_RUNAWAY".into(), severity_on_hit: ViolationSeverity::Fatal }),
        ],
        bonds: vec![
            BondEdge::new("b1", "charger", "cell_c", e),
            BondEdge::new("b2", "v_clamp", "cell_c", e),
            BondEdge::new("b3", "i_src", "r_internal", e),
            BondEdge::new("b4", "r_internal", "e_gnd", e),
            BondEdge::new("b5", "cell_temp", "r_cool_plate", t),
            BondEdge::new("b6", "r_cool_plate", "coolant", t),
            BondEdge::new("bs", "s_runaway", "cell_temp", t),
        ],
        events: Vec::new(),
        spatial_layers: vec![
            SpatialLayerHint { node_id: "cell_temp".into(), label: "Cell Core".into(), thickness_mm: 24.0, width_mm: 180.0, base_color_hex: "#38bdf8".into() },
            SpatialLayerHint { node_id: "coolant".into(), label: "Cool Plate".into(), thickness_mm: 10.0, width_mm: 210.0, base_color_hex: "#0ea5e9".into() },
        ],
    };
    (graph, 120.0)
}

/// Domain 4: 2nd-Order Vehicle Suspension (Mobility Bond-Graph: C=mass m, I=1/k, R=1/c_damp).
/// Exact ODE: m*x'' + c_damp*x' + k*x = 0. Critical damping c_crit = 2*sqrt(k*m).
pub fn build_suspension_graph(blown_shock: bool) -> (BondGraph, f64) {
    let m_dom = PhysicalDomain::MechanicalTranslation;
    let t = PhysicalDomain::Thermal;
    let m = 400.0; // kg quarter-car
    let k = 16000.0; // N/m -> w0 = sqrt(40) = 6.32 rad/s (period ~ 0.99 s)
    let c_damp = if blown_shock { 120.0 } else { 4200.0 }; // zeta ~ 0.024 vs 0.83
    let graph = BondGraph {
        id: format!("suspension_blown_{blown_shock}"),
        name: if blown_shock { "Vehicle Suspension — FAULT: Blown Shock Ringing" } else { "Vehicle Suspension — Critically Damped" }.into(),
        description: "Exact 2nd-order mass-spring-damper using mobility Bond-Graph duality with air-cooled damper thermal body.".into(),
        nodes: vec![
            BondNode::new("body_mass", "Quarter-Car Mass (400 kg)", m_dom, ElementKind::Compliance { capacitance: m, initial_effort: 1.5 }), // initial bump velocity 1.5 m/s
            BondNode::new("coil_spring", "Coil Spring (1/k)", m_dom, ElementKind::Inertia { inertia: 1.0 / k, initial_flow: 0.0, viscous_drag: 0.0 }),
            BondNode::new("shock_damper", "Shock Absorber (1/c)", m_dom, ElementKind::Resistor { resistance: 1.0 / c_damp, thermal_target: Some("shock_body".into()) }),
            BondNode::new("chassis_gnd", "Road Reference", m_dom, ElementKind::Ground { reference_effort: 0.0 }),
            BondNode::new("shock_body", "Damper Body Thermal Mass", t, ElementKind::Compliance { capacitance: 4000.0, initial_effort: 25.0 }),
            BondNode::new("r_shock_air", "Damper Air Cooling R", t, ElementKind::Resistor { resistance: 0.25, thermal_target: None }),
            BondNode::new("shock_air", "Ambient Air (25 C)", t, ElementKind::Ground { reference_effort: 25.0 }),
        ],
        bonds: vec![
            BondEdge::new("s1", "body_mass", "coil_spring", m_dom),
            BondEdge::new("s2", "coil_spring", "chassis_gnd", m_dom),
            BondEdge::new("s3", "body_mass", "shock_damper", m_dom),
            BondEdge::new("s4", "shock_damper", "chassis_gnd", m_dom),
            BondEdge::new("st1", "shock_body", "r_shock_air", t),
            BondEdge::new("st2", "r_shock_air", "shock_air", t),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, 4.0)
}

/// Domain 5A: Pure Undamped LC Resonant Tank (verifies analytical f0 = 1 / (2*pi*sqrt(LC))).
pub fn build_lc_tank_graph(l_h: f64, c_f: f64) -> (BondGraph, f64) {
    let e = PhysicalDomain::Electrical;
    let f0 = 1.0 / (std::f64::consts::TAU * (l_h * c_f).sqrt());
    let dur = 4.0 / f0; // 4 full oscillation cycles
    let graph = BondGraph {
        id: "lc_tank_resonator".into(),
        name: format!("RF LC Tank (f0={f0:.2} Hz)"),
        description: "Symplectic undamped LC resonator validating analytical frequency.".into(),
        nodes: vec![
            BondNode::new("cap", "Tank Capacitor C", e, ElementKind::Compliance { capacitance: c_f, initial_effort: 10.0 }),
            BondNode::new("ind", "Tank Inductor L", e, ElementKind::Inertia { inertia: l_h, initial_flow: 0.0, viscous_drag: 0.0 }),
            BondNode::new("gnd", "Ground", e, ElementKind::Ground { reference_effort: 0.0 }),
        ],
        bonds: vec![
            BondEdge::new("lc1", "cap", "ind", e),
            BondEdge::new("lc2", "ind", "gnd", e),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, dur)
}

/// Domain 5B: Diode Half-Wave Rectifier (OneWayForward blocks reverse capacitor discharge).
pub fn build_diode_rectifier_graph(with_diode: bool) -> (BondGraph, f64) {
    let e = PhysicalDomain::Electrical;
    let mut nodes = vec![
        BondNode::new("v_src", "Switched Source (12V -> 0V)", e, ElementKind::EffortSource { effort: 12.0 }),
        BondNode::new("r_diode", "Rectifier Path R", e, ElementKind::Resistor { resistance: 0.2, thermal_target: None }),
        BondNode::new("c_hold", "Filter Hold Cap", e, ElementKind::Compliance { capacitance: 0.1, initial_effort: 0.0 }),
    ];
    let mut bonds = vec![
        BondEdge::new("d1", "v_src", "r_diode", e),
        BondEdge::new("d2", "r_diode", "c_hold", e),
    ];
    if with_diode {
        nodes.push(BondNode::new("diode_gate", "Silicon Diode (0.7V)", e, ElementKind::ThresholdClamp { threshold_effort: 0.7, latent_reservoir: 1e18, direction: ClampDirection::OneWayForward, triggered_label: "DIODE_BLOCKED".into() }));
        bonds.push(BondEdge::new("dg", "diode_gate", "r_diode", e));
    }
    let graph = BondGraph {
        id: format!("diode_rect_{with_diode}"),
        name: if with_diode { "Diode Rectifier (Holds Charge)" } else { "Shorted Rectifier (Drains Back)" }.into(),
        description: "Tests OneWayForward rectification blocking reverse flow when source drops to 0V.".into(),
        nodes,
        bonds,
        events: vec![ScheduledEvent { at_s: 0.5, target_node: "v_src".into(), action: EventAction::SetEffort { effort: 0.0 } }],
        spatial_layers: Vec::new(),
    };
    (graph, 1.0)
}

/// Domain 5C: SCAP Effort Conflict (Dual conflicting voltage sources on 0-junction).
pub fn build_shorted_sources_fault() -> (BondGraph, f64) {
    let e = PhysicalDomain::Electrical;
    let graph = BondGraph {
        id: "shorted_sources_fault".into(),
        name: "FAULT: Shorted Voltage Sources (SCAP Effort Conflict)".into(),
        description: "Two unequal EffortSources tied straight onto one 0-junction.".into(),
        nodes: vec![
            BondNode::new("bus", "0-Junction Rail", e, ElementKind::Junction0),
            BondNode::new("v1", "12V Battery", e, ElementKind::EffortSource { effort: 12.0 }),
            BondNode::new("v2", "5V Rail", e, ElementKind::EffortSource { effort: 5.0 }),
        ],
        bonds: vec![
            BondEdge::new("sc1", "v1", "bus", e),
            BondEdge::new("sc2", "v2", "bus", e),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, 0.1)
}

/// Domain 6: Electromechanical DC Motor + Flywheel (`GY` back-EMF & stall winding burnout).
pub fn build_dc_motor_graph(stalled: bool) -> (BondGraph, f64) {
    let e = PhysicalDomain::Electrical;
    let m = PhysicalDomain::MechanicalRotation;
    let t = PhysicalDomain::Thermal;
    let mut nodes = vec![
        BondNode::new("v_bus", "24V DC Supply", e, ElementKind::EffortSource { effort: 24.0 }),
        BondNode::new(
            "motor_gy",
            "DC Motor Gyrator (K=0.5, R=0.5)",
            e,
            ElementKind::Gyrator {
                modulus: 0.5,
                internal_resistance: 0.5,
                thermal_target: Some("winding_t".into()),
            },
        ),
        BondNode::new("rotor_j", "Rotor + Flywheel Inertia J", m, ElementKind::Inertia { inertia: 0.4, initial_flow: 0.0, viscous_drag: 0.15 }),
        BondNode::new("m_gnd", "Frame Ground", m, ElementKind::Ground { reference_effort: 0.0 }),
        BondNode::new("winding_t", "Copper Winding Thermal Mass", t, ElementKind::Compliance { capacitance: 150.0, initial_effort: 25.0 }),
        BondNode::new("r_case", "Motor Case Cooling R", t, ElementKind::Resistor { resistance: 0.45, thermal_target: None }),
        BondNode::new("air", "Ambient Air (25 C)", t, ElementKind::Ground { reference_effort: 25.0 }),
        BondNode::new("s_burn", "Winding Burnout Sensor (>=140 C)", t, ElementKind::ThresholdSensor { threshold_effort: 140.0, direction_above: true, label: "WINDING_BURNOUT".into(), severity_on_hit: ViolationSeverity::Fatal }),
    ];
    let mut bonds = vec![
        BondEdge::new("m1", "v_bus", "motor_gy", e),
        BondEdge::new("m2", "motor_gy", "rotor_j", m),
        BondEdge::new("m3", "rotor_j", "m_gnd", m),
        BondEdge::new("m4", "winding_t", "r_case", t),
        BondEdge::new("m5", "r_case", "air", t),
        BondEdge::new("ms", "s_burn", "winding_t", t),
    ];
    if stalled {
        nodes.push(BondNode::new("stall_lock", "Jammed Rotor Clamp", m, ElementKind::ThresholdClamp { threshold_effort: 0.0, latent_reservoir: 1e18, direction: ClampDirection::UpperCeiling, triggered_label: "ROTOR_STALLED".into() }));
        bonds.push(BondEdge::new("mst", "stall_lock", "rotor_j", m));
    }
    let graph = BondGraph {
        id: format!("dc_motor_stall_{stalled}"),
        name: if stalled { "DC Motor — FAULT: Stalled Rotor Burnout" } else { "DC Motor — Free Spin Back-EMF Limited" }.into(),
        description: "Electromechanical GY transducer linking voltage, back-EMF, rotor speed, and copper heating.".into(),
        nodes,
        bonds,
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, 20.0)
}

/// Domain 7: Hydraulics & Fluid Power (Pump + Check Valve + Tank + Relief Valve).
pub fn build_hydraulic_tank_graph(with_check: bool) -> (BondGraph, f64) {
    let h = PhysicalDomain::Hydraulic;
    let mut nodes = vec![
        BondNode::new("pump", "Pump Source (20 -> 0 bar)", h, ElementKind::EffortSource { effort: 20.0 }),
        BondNode::new("r_check", "Check Valve Port R", h, ElementKind::Resistor { resistance: 0.5, thermal_target: None }),
        BondNode::new("tank_c", "Accumulator Tank C", h, ElementKind::Compliance { capacitance: 0.25, initial_effort: 0.0 }),
        BondNode::new("relief", "Relief Valve (18 bar)", h, ElementKind::ThresholdClamp { threshold_effort: 18.0, latent_reservoir: 1e18, direction: ClampDirection::UpperCeiling, triggered_label: "RELIEF_OPEN".into() }),
    ];
    let mut bonds = vec![
        BondEdge::new("h1", "pump", "r_check", h),
        BondEdge::new("h2", "r_check", "tank_c", h),
        BondEdge::new("hr", "relief", "tank_c", h),
    ];
    if with_check {
        nodes.push(BondNode::new("chk", "One-Way Check Valve", h, ElementKind::ThresholdClamp { threshold_effort: 0.5, latent_reservoir: 1e18, direction: ClampDirection::OneWayForward, triggered_label: "CHECK_SEALED".into() }));
        bonds.push(BondEdge::new("hc", "chk", "r_check", h));
    }
    let graph = BondGraph {
        id: format!("hyd_tank_check_{with_check}"),
        name: if with_check { "Hydraulic Tank — Check & Relief OK" } else { "Hydraulic Tank — FAULT: Backflow Bleed" }.into(),
        description: "Hydraulic accumulator charge, relief capping, and check-valve hold test.".into(),
        nodes,
        bonds,
        events: vec![ScheduledEvent { at_s: 1.5, target_node: "pump".into(), action: EventAction::SetEffort { effort: 0.0 } }],
        spatial_layers: Vec::new(),
    };
    (graph, 3.0)
}

/// Domain 8: Metallurgy / Steel Heat-Treating (4140 Oil Quench vs Slow Air Cool).
pub fn build_steel_quench_graph(air_cool: bool) -> (BondGraph, f64) {
    let t = PhysicalDomain::Thermal;
    let r_quench = if air_cool { 1.4 } else { 0.08 };
    let graph = BondGraph {
        id: format!("steel_quench_air_{air_cool}"),
        name: if air_cool { "4140 Steel — FAULT: Slow Air Cool" } else { "4140 Steel — Oil Quench Hardened" }.into(),
        description: "Cooling curve from 850 C austenitizing temp past martensite threshold.".into(),
        nodes: vec![
            BondNode::new("steel_core", "4140 Part Core (850 C)", t, ElementKind::Compliance { capacitance: 600.0, initial_effort: 850.0 }),
            BondNode::new("r_bath", "Quench Bath Convection R", t, ElementKind::Resistor { resistance: r_quench, thermal_target: None }),
            BondNode::new("bath", "Oil / Air Bath (40 C)", t, ElementKind::Ground { reference_effort: 40.0 }),
        ],
        bonds: vec![
            BondEdge::new("q1", "steel_core", "r_bath", t),
            BondEdge::new("q2", "r_bath", "bath", t),
        ],
        events: Vec::new(),
        spatial_layers: vec![
            SpatialLayerHint { node_id: "steel_core".into(), label: "4140 Core".into(), thickness_mm: 22.0, width_mm: 150.0, base_color_hex: "#f97316".into() },
            SpatialLayerHint { node_id: "bath".into(), label: "Quench Bath".into(), thickness_mm: 14.0, width_mm: 210.0, base_color_hex: "#0ea5e9".into() },
        ],
    };
    (graph, 120.0)
}

/// Domain 9: Cardiovascular Physiology (2-Element Windkessel Aorta Model).
pub fn build_cardio_windkessel_graph(stiff_aorta: bool) -> (BondGraph, f64) {
    let h = PhysicalDomain::Hydraulic;
    let t = PhysicalDomain::Thermal;
    let c_aorta = if stiff_aorta { 0.35 } else { 1.5 };
    // Pulsatile cardiac output over 3 beats (systole = 0.25s, diastole = 0.55s)
    let mut events = Vec::new();
    for beat in 0..4 {
        let tb = beat as f64 * 0.8;
        if beat > 0 {
            events.push(ScheduledEvent { at_s: tb, target_node: "heart".into(), action: EventAction::SetFlow { flow: 280.0 } });
        }
        events.push(ScheduledEvent { at_s: tb + 0.25, target_node: "heart".into(), action: EventAction::SetFlow { flow: 0.0 } });
    }
    let graph = BondGraph {
        id: format!("cardio_stiff_{stiff_aorta}"),
        name: if stiff_aorta { "Cardio Windkessel — FAULT: Arterial Hypertension" } else { "Cardio Windkessel — Healthy Aorta" }.into(),
        description: "Pulsatile systolic heart pump into elastic aorta with peripheral resistance and body thermal bath.".into(),
        nodes: vec![
            BondNode::new("heart", "Left Ventricle Pulsatile Sf", h, ElementKind::FlowSource { flow: 280.0 }),
            BondNode::new("aorta", "Aorta Compliance C (mmHg)", h, ElementKind::Compliance { capacitance: c_aorta, initial_effort: 80.0 }),
            BondNode::new("r_tpr", "Peripheral Vascular R", h, ElementKind::Resistor { resistance: 1.0, thermal_target: Some("body_bath".into()) }),
            BondNode::new("veins", "Venous Return (10 mmHg)", h, ElementKind::Ground { reference_effort: 10.0 }),
            BondNode::new("body_bath", "Systemic Body Thermal Bath C", t, ElementKind::Compliance { capacitance: 250_000.0, initial_effort: 37.0 }),
            BondNode::new("r_perf", "Skin/Blood Thermal Dissipation R", t, ElementKind::Resistor { resistance: 0.05, thermal_target: None }),
            BondNode::new("amb_body", "Core Thermal Reference (37 C)", t, ElementKind::Ground { reference_effort: 37.0 }),
            BondNode::new("s_htn", "Hypertension Sensor (>=165 mmHg)", h, ElementKind::ThresholdSensor { threshold_effort: 165.0, direction_above: true, label: "HYPERTENSION_SPIKE".into(), severity_on_hit: ViolationSeverity::Warning }),
        ],
        bonds: vec![
            BondEdge::new("c1", "heart", "aorta", h),
            BondEdge::new("c2", "aorta", "r_tpr", h),
            BondEdge::new("c3", "r_tpr", "veins", h),
            BondEdge::new("ct1", "body_bath", "r_perf", t),
            BondEdge::new("ct2", "r_perf", "amb_body", t),
            BondEdge::new("cs", "s_htn", "aorta", h),
        ],
        events,
        spatial_layers: Vec::new(),
    };
    (graph, 3.2)
}

/// Domain 10: CNC Machining (Carbide Endmill Cutting Heat vs Flood Coolant).
pub fn build_cnc_tool_thermal_graph(dry_cut: bool) -> (BondGraph, f64) {
    let t = PhysicalDomain::Thermal;
    let r_cool = if dry_cut { 2.4 } else { 0.45 };
    let graph = BondGraph {
        id: format!("cnc_tool_dry_{dry_cut}"),
        name: if dry_cut { "CNC Carbide Endmill — FAULT: Dry Thermal Shock" } else { "CNC Carbide Endmill — Flood Cooled" }.into(),
        description: "Continuous cutting heat flux into carbide cutting edge with coolant path.".into(),
        nodes: vec![
            BondNode::new("cut_heat", "Cutting Zone Heat Flux (650 W)", t, ElementKind::FlowSource { flow: 650.0 }),
            BondNode::new("tip_c", "Carbide Tip Thermal Mass", t, ElementKind::Compliance { capacitance: 80.0, initial_effort: 25.0 }),
            BondNode::new("r_cool", "Coolant Heat Transfer R", t, ElementKind::Resistor { resistance: r_cool, thermal_target: None }),
            BondNode::new("air", "Coolant / Air Ground (25 C)", t, ElementKind::Ground { reference_effort: 25.0 }),
            BondNode::new("s_shock", "Carbide Limit (>=750 C)", t, ElementKind::ThresholdSensor { threshold_effort: 750.0, direction_above: true, label: "CARBIDE_THERMAL_SHOCK".into(), severity_on_hit: ViolationSeverity::Fatal }),
        ],
        bonds: vec![
            BondEdge::new("t1", "cut_heat", "tip_c", t),
            BondEdge::new("t2", "tip_c", "r_cool", t),
            BondEdge::new("t3", "r_cool", "air", t),
            BondEdge::new("ts", "s_shock", "tip_c", t),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, 180.0)
}

/// Domain 11: Rocket Engine Regenerative Nozzle Cooling (Normal vs Vapor-Lock Starvation).
pub fn build_rocket_nozzle_graph(vapor_lock: bool) -> (BondGraph, f64) {
    let t = PhysicalDomain::Thermal;
    let events = if vapor_lock {
        vec![ScheduledEvent { at_s: 3.0, target_node: "r_regen".into(), action: EventAction::SetResistance { resistance: 0.25 } }]
    } else {
        Vec::new()
    };
    let graph = BondGraph {
        id: format!("rocket_nozzle_lock_{vapor_lock}"),
        name: if vapor_lock { "Rocket Nozzle — FAULT: Vapor-Lock Melt-Through" } else { "Rocket Nozzle — Regen Cooled OK" }.into(),
        description: "Combustion flux cooled by cryogenic propellant jacket; mid-burn starvation check.".into(),
        nodes: vec![
            BondNode::new("comb_flux", "Combustion Heat Flux (18 kW)", t, ElementKind::FlowSource { flow: 18_000.0 }),
            BondNode::new("wall_c", "Inconel Chamber Wall C", t, ElementKind::Compliance { capacitance: 120.0, initial_effort: 20.0 }),
            BondNode::new("r_regen", "Regen Coolant Jacket R", t, ElementKind::Resistor { resistance: 0.04, thermal_target: None }),
            BondNode::new("cryo", "Cryo Propellant Sink (-180 C)", t, ElementKind::Ground { reference_effort: -180.0 }),
            BondNode::new("s_melt", "Melt-Through Sensor (>=1200 C)", t, ElementKind::ThresholdSensor { threshold_effort: 1200.0, direction_above: true, label: "NOZZLE_MELT_THROUGH".into(), severity_on_hit: ViolationSeverity::Fatal }),
        ],
        bonds: vec![
            BondEdge::new("rn1", "comb_flux", "wall_c", t),
            BondEdge::new("rn2", "wall_c", "r_regen", t),
            BondEdge::new("rn3", "r_regen", "cryo", t),
            BondEdge::new("rns", "s_melt", "wall_c", t),
        ],
        events,
        spatial_layers: vec![
            SpatialLayerHint { node_id: "wall_c".into(), label: "Inconel Wall".into(), thickness_mm: 12.0, width_mm: 180.0, base_color_hex: "#f43f5e".into() },
            SpatialLayerHint { node_id: "cryo".into(), label: "Cryo Jacket".into(), thickness_mm: 12.0, width_mm: 210.0, base_color_hex: "#38bdf8".into() },
        ],
    };
    (graph, 15.0)
}

/// Domain 12: Building HVAC Thermal Mass (Concrete Room vs Uninsulated Metal Shed).
pub fn build_hvac_room_graph(thin_shed: bool) -> (BondGraph, f64) {
    let t = PhysicalDomain::Thermal;
    let c_room = if thin_shed { 120.0 } else { 12_000.0 };
    let r_env = if thin_shed { 0.06 } else { 0.35 };
    let solar_w = if thin_shed { 120.0 } else { 12.0 }; // bare roof transmits 10x more solar gain
    let graph = BondGraph {
        id: format!("hvac_shed_{thin_shed}"),
        name: if thin_shed { "HVAC Building — FAULT: Thin Shed Overheat" } else { "HVAC Building — Thermal Mass Stable" }.into(),
        description: "Afternoon solar gain pulse filtered by building thermal inertia and insulation.".into(),
        nodes: vec![
            BondNode::new("solar", "Afternoon Solar Gain", t, ElementKind::FlowSource { flow: solar_w }),
            BondNode::new("room", "Indoor Air + Slab Mass C", t, ElementKind::Compliance { capacitance: c_room, initial_effort: 21.0 }),
            BondNode::new("r_wall", "Envelope Insulation R", t, ElementKind::Resistor { resistance: r_env, thermal_target: None }),
            BondNode::new("outside", "Outdoor Air (38 C)", t, ElementKind::Ground { reference_effort: 38.0 }),
        ],
        bonds: vec![
            BondEdge::new("hv1", "solar", "room", t),
            BondEdge::new("hv2", "room", "r_wall", t),
            BondEdge::new("hv3", "r_wall", "outside", t),
        ],
        events: vec![ScheduledEvent { at_s: 1200.0, target_node: "solar".into(), action: EventAction::SetFlow { flow: 0.0 } }],
        spatial_layers: Vec::new(),
    };
    (graph, 1800.0)
}

/// Adversarial: Disconnected floating dynamic cluster (triggers ScapFloatingDof).
pub fn build_floating_dof_fault() -> (BondGraph, f64) {
    let d = PhysicalDomain::MechanicalRotation;
    let graph = BondGraph {
        id: "floating_dof_fault".into(),
        name: "FAULT: Floating Ungrounded Subnetwork".into(),
        description: "Dynamic C+R island with no Ground or Source anchor.".into(),
        nodes: vec![
            BondNode::new("iso_c", "Isolated Drum C", d, ElementKind::Compliance { capacitance: 5.0, initial_effort: 10.0 }),
            BondNode::new("iso_r", "Isolated Friction R", d, ElementKind::Resistor { resistance: 2.0, thermal_target: None }),
        ],
        bonds: vec![BondEdge::new("f1", "iso_c", "iso_r", d)],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    (graph, 1.0)
}

fn measure_lc_frequency_hz(l_h: f64, c_f: f64) -> (f64, f64, u64) {
    let f0 = 1.0 / (std::f64::consts::TAU * (l_h * c_f).sqrt());
    let (g, dur) = build_lc_tank_graph(l_h, c_f);
    let tr = simulate_bond_graph(&g, dur, 1600);
    // Count upward zero-crossings of cap voltage
    let mut crossings = Vec::new();
    for w in tr.snapshots.windows(2) {
        let v0 = w[0].efforts.get("cap").copied().unwrap_or(0.0);
        let v1 = w[1].efforts.get("cap").copied().unwrap_or(0.0);
        if v0 <= 0.0 && v1 > 0.0 {
            let frac = (-v0) / (v1 - v0).max(1e-9);
            crossings.push(w[0].t_s + frac * (w[1].t_s - w[0].t_s));
        }
    }
    let f_meas = if crossings.len() >= 2 {
        let avg_period = (crossings.last().unwrap() - crossings.first().unwrap()) / ((crossings.len() - 1) as f64);
        1.0 / avg_period.max(1e-9)
    } else {
        0.0
    };
    (f0, f_meas, tr.latency_us)
}

/// Run the full 12-domain (26-check) certification suite across the ONE universal kernel!
pub fn run_12_domain_certification() -> DomainSuiteReport {
    let t0 = Instant::now();
    let mut results = Vec::new();

    let mut push = |did: &str, dname: &str, case: &str, passed: bool, summary: String, lat: u64| {
        results.push(DomainCheckResult {
            domain_id: did.into(),
            domain_name: dname.into(),
            case_name: case.into(),
            passed,
            metric_summary: summary,
            latency_us: lat,
        });
    };

    // 1. Automotive Drivetrain
    let (g, d) = build_transmission_bond_graph(false, true);
    let tr = simulate_bond_graph(&g, d, 400);
    push("01_auto", "Automotive Drivetrain", "Cooled wet clutch shift", tr.valid, format!("valid={} diss={:.0}J", tr.valid, tr.exergy.total_energy_dissipated_j), tr.latency_us);
    let (g, d) = build_transmission_bond_graph(true, true);
    let tr = simulate_bond_graph(&g, d, 200);
    let ok = !tr.valid && tr.scap.violations.iter().any(|v| v.code == ScapViolationCode::ScapFlowConflict);
    push("01_auto", "Automotive Drivetrain", "Dual-clutch SCAP bind-up", ok, format!("caught_bindup={ok}"), tr.latency_us);
    let (g, d) = build_transmission_bond_graph(false, false);
    let tr = simulate_bond_graph(&g, d, 200);
    let ok = !tr.valid && tr.exergy.violations.iter().any(|v| v.code == ExergyViolationCode::ExergyUnroutedDissipation);
    push("01_auto", "Automotive Drivetrain", "Uncooled slip heat", ok, format!("caught_uncooled={ok}"), tr.latency_us);

    // 2. Culinary / Food Science
    let (g, d) = build_steak_bond_graph(SteakMode::DryCastIron);
    let tr = simulate_bond_graph(&g, d, 500);
    let ok = tr.valid && tr.peak_efforts["crust"] >= 140.0 && tr.carryover_deltas.get("core").copied().unwrap_or(0.0) >= 2.0;
    push("02_culinary", "Culinary / Food", "Dry cast-iron Maillard + carryover", ok, format!("crust={:.1}C carry={:+.1}C", tr.peak_efforts["crust"], tr.carryover_deltas.get("core").copied().unwrap_or(0.0)), tr.latency_us);
    let (g, d) = build_steak_bond_graph(SteakMode::WetSurfaceFault);
    let tr = simulate_bond_graph(&g, d, 500);
    let ok = !tr.valid && tr.peak_efforts["crust"] <= 102.0;
    push("02_culinary", "Culinary / Food", "Wet surface 100C boil clamp", ok, format!("crust_clamped={:.1}C", tr.peak_efforts["crust"]), tr.latency_us);
    let (g, d) = build_steak_bond_graph(SteakMode::ThinPanCollapse);
    let tr = simulate_bond_graph(&g, d, 500);
    let ok = tr.min_efforts["skillet"] <= 135.0;
    push("02_culinary", "Culinary / Food", "Thin pan thermal collapse", ok, format!("pan_min={:.1}C", tr.min_efforts["skillet"]), tr.latency_us);

    // 3. EV Battery Electro-Thermal
    let (g, d) = build_ev_battery_graph(false);
    let tr = simulate_bond_graph(&g, d, 400);
    let ok = tr.valid && tr.peak_efforts["cell_c"] <= 4.21 && tr.peak_efforts["cell_temp"] < 45.0;
    push("03_battery", "EV Battery Electro-Thermal", "Cooled 4.2V CC charge", ok, format!("valid={} V={:.2}V T={:.1}C", tr.valid, tr.peak_efforts["cell_c"], tr.peak_efforts["cell_temp"]), tr.latency_us);
    let (g, d) = build_ev_battery_graph(true);
    let tr = simulate_bond_graph(&g, d, 400);
    let ok = !tr.valid && tr.peak_efforts["cell_temp"] >= 65.0 && tr.threshold_hits.iter().any(|h| h.label == "THERMAL_RUNAWAY");
    push("03_battery", "EV Battery Electro-Thermal", "High-ESR thermal runaway", ok, format!("T_peak={:.1}C", tr.peak_efforts["cell_temp"]), tr.latency_us);

    // 4. Vehicle Suspension (2nd-order I-C-R)
    let (g, d) = build_suspension_graph(false);
    let tr_ok = simulate_bond_graph(&g, d, 800);
    let (g, d) = build_suspension_graph(true);
    let tr_bad = simulate_bond_graph(&g, d, 800);
    let v_ok_end = tr_ok.final_efforts["body_mass"].abs();
    let v_bad_min = tr_bad.min_efforts["body_mass"].abs();
    let ok = tr_ok.valid && v_ok_end < 0.2 && v_bad_min > 0.8;
    push("04_suspension", "Vehicle Suspension", "Critical damping vs blown shock", ok, format!("valid={} crit_end={v_ok_end:.2}m/s blown={v_bad_min:.2}m/s", tr_ok.valid), tr_ok.latency_us + tr_bad.latency_us);

    // 5. RF / Power Electronics
    let (f0, f_meas, lat_lc) = measure_lc_frequency_hz(0.1, 0.01);
    let err_pct = ((f_meas - f0).abs() / f0) * 100.0;
    let (lc_g, lc_d) = build_lc_tank_graph(0.1, 0.01);
    let lc_ok = simulate_bond_graph(&lc_g, lc_d, 800).valid;
    push("05_electronics", "RF & Power Electronics", "Analytical LC tank resonance", lc_ok && err_pct < 5.0, format!("f0={f0:.2}Hz meas={f_meas:.2}Hz err={err_pct:.2}%"), lat_lc);
    let (g, d) = build_diode_rectifier_graph(true);
    let tr_d = simulate_bond_graph(&g, d, 400);
    let (g, d) = build_diode_rectifier_graph(false);
    let tr_n = simulate_bond_graph(&g, d, 400);
    let ok = tr_d.valid && tr_d.final_efforts["c_hold"] > 9.0 && tr_n.final_efforts["c_hold"] < 1.0;
    push("05_electronics", "RF & Power Electronics", "Diode blocks reverse discharge", ok, format!("valid={} diode={:.1}V short={:.1}V", tr_d.valid, tr_d.final_efforts["c_hold"], tr_n.final_efforts["c_hold"]), tr_d.latency_us);
    let (g, d) = build_shorted_sources_fault();
    let tr = simulate_bond_graph(&g, d, 80);
    let ok = !tr.valid && tr.scap.violations.iter().any(|v| v.code == ScapViolationCode::ScapEffortConflict);
    push("05_electronics", "RF & Power Electronics", "Shorted voltage sources SCAP", ok, format!("caught_short={ok}"), tr.latency_us);

    // 6. Electromechanical DC Motor (GY)
    let (g, d) = build_dc_motor_graph(false);
    let tr_free = simulate_bond_graph(&g, d, 600);
    let ok = tr_free.valid && tr_free.final_flows["rotor_j"] > 10.0 && tr_free.peak_efforts["winding_t"] < 140.0;
    push("06_motor", "Electromechanical Motor", "Back-EMF limited spin-up", ok, format!("valid={} omega={:.1}rad/s T={:.1}C", tr_free.valid, tr_free.final_flows["rotor_j"], tr_free.peak_efforts["winding_t"]), tr_free.latency_us);
    let (g, d) = build_dc_motor_graph(true);
    let tr_stall = simulate_bond_graph(&g, d, 600);
    let ok = !tr_stall.valid && tr_stall.peak_efforts["winding_t"] >= 140.0 && tr_stall.threshold_hits.iter().any(|h| h.label == "WINDING_BURNOUT");
    push("06_motor", "Electromechanical Motor", "Stalled rotor winding burnout", ok, format!("T_stall={:.1}C", tr_stall.peak_efforts["winding_t"]), tr_stall.latency_us);

    // 7. Hydraulics & Fluid Power
    let (g, d) = build_hydraulic_tank_graph(true);
    let tr_chk = simulate_bond_graph(&g, d, 400);
    let (g, d) = build_hydraulic_tank_graph(false);
    let tr_leak = simulate_bond_graph(&g, d, 400);
    let ok = tr_chk.valid && tr_chk.peak_efforts["tank_c"] <= 18.1 && tr_chk.final_efforts["tank_c"] >= 16.0 && tr_leak.final_efforts["tank_c"] < 3.0;
    push("07_hydraulic", "Hydraulics & Fluid Power", "Check-valve hold + 18bar relief", ok, format!("valid={} hold={:.1}bar leak={:.1}bar", tr_chk.valid, tr_chk.final_efforts["tank_c"], tr_leak.final_efforts["tank_c"]), tr_chk.latency_us);

    // 8. Metallurgy / Steel Heat-Treating
    let (g, d) = build_steel_quench_graph(false);
    let tr_oil = simulate_bond_graph(&g, d, 400);
    let (g, d) = build_steel_quench_graph(true);
    let tr_air = simulate_bond_graph(&g, d, 400);
    let ok = tr_oil.valid && tr_oil.final_efforts["steel_core"] < 250.0 && tr_air.final_efforts["steel_core"] > 600.0;
    push("08_metallurgy", "Metallurgy (4140 Steel)", "Oil quench vs slow air cool", ok, format!("valid={} oil={:.0}C air={:.0}C", tr_oil.valid, tr_oil.final_efforts["steel_core"], tr_air.final_efforts["steel_core"]), tr_oil.latency_us);

    // 9. Cardiovascular Windkessel Physiology
    let (g, d) = build_cardio_windkessel_graph(false);
    let tr_norm = simulate_bond_graph(&g, d, 600);
    let (g, d) = build_cardio_windkessel_graph(true);
    let tr_htn = simulate_bond_graph(&g, d, 600);
    let ok = tr_norm.valid && tr_norm.peak_efforts["aorta"] < 145.0 && tr_htn.peak_efforts["aorta"] >= 165.0;
    push("09_cardio", "Cardiovascular Physiology", "Healthy vs stiff aorta Windkessel", ok, format!("valid={} norm={:.0}mmHg stiff={:.0}mmHg", tr_norm.valid, tr_norm.peak_efforts["aorta"], tr_htn.peak_efforts["aorta"]), tr_norm.latency_us);

    // 10. CNC Machining Carbide Endmill
    let (g, d) = build_cnc_tool_thermal_graph(false);
    let tr_wet = simulate_bond_graph(&g, d, 400);
    let (g, d) = build_cnc_tool_thermal_graph(true);
    let tr_dry = simulate_bond_graph(&g, d, 400);
    let ok = tr_wet.valid && tr_wet.peak_efforts["tip_c"] < 450.0 && tr_dry.peak_efforts["tip_c"] >= 750.0;
    push("10_cnc", "CNC Machining Thermal", "Flood coolant vs dry thermal shock", ok, format!("valid={} cool={:.0}C dry={:.0}C", tr_wet.valid, tr_wet.peak_efforts["tip_c"], tr_dry.peak_efforts["tip_c"]), tr_wet.latency_us);

    // 11. Rocket Engine Regenerative Nozzle
    let (g, d) = build_rocket_nozzle_graph(false);
    let tr_ok = simulate_bond_graph(&g, d, 500);
    let (g, d) = build_rocket_nozzle_graph(true);
    let tr_vl = simulate_bond_graph(&g, d, 500);
    let ok = tr_ok.valid && tr_ok.peak_efforts["wall_c"] < 900.0 && tr_vl.peak_efforts["wall_c"] >= 1200.0;
    push("11_rocket", "Rocket Nozzle Cooling", "Regen cooled vs vapor-lock melt", ok, format!("valid={} regen={:.0}C lock={:.0}C", tr_ok.valid, tr_ok.peak_efforts["wall_c"], tr_vl.peak_efforts["wall_c"]), tr_ok.latency_us);

    // 12. Building HVAC + Adversarial Physical Laws
    let (g, d) = build_hvac_room_graph(false);
    let tr_mass = simulate_bond_graph(&g, d, 400);
    let (g, d) = build_hvac_room_graph(true);
    let tr_shed = simulate_bond_graph(&g, d, 400);
    let ok = tr_mass.valid && tr_mass.peak_efforts["room"] < 28.0 && tr_shed.peak_efforts["room"] > 38.0 && tr_shed.peak_efforts["room"] > tr_mass.peak_efforts["room"] + 12.0;
    push("12_hvac", "Building HVAC Thermal", "Concrete mass vs thin metal shed", ok, format!("valid={} concrete={:.1}C shed={:.1}C", tr_mass.valid, tr_mass.peak_efforts["room"], tr_shed.peak_efforts["room"]), tr_mass.latency_us);

    let (g, d) = build_perpetual_motion_fault();
    let tr = simulate_bond_graph(&g, d, 80);
    let ok = !tr.valid && tr.exergy.violations.iter().any(|v| v.code == ExergyViolationCode::ExergyPerpetualMotion);
    push("12_adv", "Adversarial Laws", "Perpetual motion negative-R", ok, format!("blocked={ok}"), tr.latency_us);

    let (g, d) = build_floating_dof_fault();
    let tr = simulate_bond_graph(&g, d, 80);
    let ok = !tr.valid && tr.scap.violations.iter().any(|v| v.code == ScapViolationCode::ScapFloatingDof);
    push("12_adv", "Adversarial Laws", "Floating ungrounded DOF", ok, format!("blocked={ok}"), tr.latency_us);

    // 13. Kernel Hardening Checks (Direct short, Multi-hop J0 short, TF, KCL divider, LowerFloor freeze, Stiff GY)
    let e = PhysicalDomain::Electrical;
    let t = PhysicalDomain::Thermal;
    let m = PhysicalDomain::MechanicalRotation;

    let direct_short = BondGraph {
        id: "scap_direct_short".into(),
        name: "Direct EffortSource-Ground Short".into(),
        description: "12V shorted directly to 0V ground.".into(),
        nodes: vec![
            BondNode::new("v12", "12V", e, ElementKind::EffortSource { effort: 12.0 }),
            BondNode::new("gnd", "0V", e, ElementKind::Ground { reference_effort: 0.0 }),
        ],
        bonds: vec![BondEdge::new("b1", "v12", "gnd", e)],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    let tr = simulate_bond_graph(&direct_short, 0.1, 40);
    let ok = !tr.valid && tr.scap.violations.iter().any(|v| v.code == ScapViolationCode::ScapEffortConflict);
    push("13_kernel", "Kernel Causality & Math", "Direct Se-Ground short", ok, format!("blocked={ok}"), tr.latency_us);

    let multihop_short = BondGraph {
        id: "scap_multihop_j0".into(),
        name: "Multi-hop Junction0 Short".into(),
        description: "12V -- j0a -- j0b -- 5V.".into(),
        nodes: vec![
            BondNode::new("v12", "12V", e, ElementKind::EffortSource { effort: 12.0 }),
            BondNode::new("j0a", "Bus A", e, ElementKind::Junction0),
            BondNode::new("j0b", "Bus B", e, ElementKind::Junction0),
            BondNode::new("v5", "5V", e, ElementKind::EffortSource { effort: 5.0 }),
        ],
        bonds: vec![
            BondEdge::new("b1", "v12", "j0a", e),
            BondEdge::new("b2", "j0a", "j0b", e),
            BondEdge::new("b3", "j0b", "v5", e),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    let tr = simulate_bond_graph(&multihop_short, 0.1, 40);
    let ok = !tr.valid && tr.scap.violations.iter().any(|v| v.code == ScapViolationCode::ScapEffortConflict);
    push("13_kernel", "Kernel Causality & Math", "Multi-hop Junction0 short", ok, format!("blocked={ok}"), tr.latency_us);

    let tf_graph = BondGraph {
        id: "tf_step_up".into(),
        name: "Power-Conserving Transformer (1:2.5)".into(),
        description: "12V stepped up to 30V across compliance load.".into(),
        nodes: vec![
            BondNode::new("vin", "12V Input", e, ElementKind::EffortSource { effort: 12.0 }),
            BondNode::new("tf1", "Transformer 2.5x", e, ElementKind::Transformer { ratio: 2.5 }),
            BondNode::new("cout", "Output Cap", e, ElementKind::Compliance { capacitance: 1.0, initial_effort: 0.0 }),
        ],
        bonds: vec![
            BondEdge::new("b1", "vin", "tf1", e),
            BondEdge::new("b2", "tf1", "cout", e),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    let tr = simulate_bond_graph(&tf_graph, 1.0, 200);
    let v_out = tr.final_efforts["cout"];
    let ok = tr.valid && (v_out - 30.0).abs() <= 0.3;
    push("13_kernel", "Kernel Causality & Math", "Transformer 12V->30V ratio", ok, format!("valid={} v_out={v_out:.2}V", tr.valid), tr.latency_us);

    let kcl_div = BondGraph {
        id: "j0_kcl_divider".into(),
        name: "Multi-branch Junction0 KCL Divider".into(),
        description: "10V--R1(2)--j0 with R2(2) and R3(2) to 0V -> 3.333V.".into(),
        nodes: vec![
            BondNode::new("v10", "10V", e, ElementKind::EffortSource { effort: 10.0 }),
            BondNode::new("r1", "R1=2", e, ElementKind::Resistor { resistance: 2.0, thermal_target: None }),
            BondNode::new("j0", "Node J0", e, ElementKind::Junction0),
            BondNode::new("r2", "R2=2", e, ElementKind::Resistor { resistance: 2.0, thermal_target: None }),
            BondNode::new("r3", "R3=2", e, ElementKind::Resistor { resistance: 2.0, thermal_target: None }),
            BondNode::new("gnd", "0V", e, ElementKind::Ground { reference_effort: 0.0 }),
        ],
        bonds: vec![
            BondEdge::new("b1", "v10", "r1", e),
            BondEdge::new("b2", "r1", "j0", e),
            BondEdge::new("b3", "j0", "r2", e),
            BondEdge::new("b4", "r2", "gnd", e),
            BondEdge::new("b5", "j0", "r3", e),
            BondEdge::new("b6", "r3", "gnd", e),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    let tr = simulate_bond_graph(&kcl_div, 1.0, 80);
    let e_j0 = tr.final_efforts["j0"];
    let ok = tr.valid && (e_j0 - 10.0 / 3.0).abs() <= 0.05;
    push("13_kernel", "Kernel Causality & Math", "Junction0 KCL divider", ok, format!("valid={} e_j0={e_j0:.3}V", tr.valid), tr.latency_us);

    let freeze_graph = BondGraph {
        id: "freeze_lower_floor".into(),
        name: "Freezing Water LowerFloor Latent Clamp".into(),
        description: "Water cooling toward -20C pins near 0C while fusion latent heat drains.".into(),
        nodes: vec![
            BondNode::new("water", "Water Mass C", t, ElementKind::Compliance { capacitance: 100.0, initial_effort: 10.0 }),
            BondNode::new("r_cold", "Freezer Coupling R", t, ElementKind::Resistor { resistance: 0.2, thermal_target: None }),
            BondNode::new("freezer", "Freezer (-20 C)", t, ElementKind::Ground { reference_effort: -20.0 }),
            BondNode::new(
                "freeze_clamp",
                "Fusion Clamp (0 C)",
                t,
                ElementKind::ThresholdClamp {
                    threshold_effort: 0.0,
                    latent_reservoir: 30_000.0,
                    direction: ClampDirection::LowerFloor,
                    triggered_label: "FREEZING_PLATEAU".into(),
                },
            ),
        ],
        bonds: vec![
            BondEdge::new("f1", "water", "r_cold", t),
            BondEdge::new("f2", "r_cold", "freezer", t),
            BondEdge::new("fc", "freeze_clamp", "water", t),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    let tr = simulate_bond_graph(&freeze_graph, 120.0, 400);
    let t_end = tr.final_efforts["water"];
    let pinned = tr.exergy.violations.iter().any(|v| v.code == ExergyViolationCode::PhaseClampPinned);
    let ok = t_end > -0.5 && t_end <= 0.5 && pinned;
    push("13_kernel", "Kernel Causality & Math", "LowerFloor freezing latent clamp", ok, format!("T_end={t_end:.2}C pinned={pinned}"), tr.latency_us);

    let stiff_gy = BondGraph {
        id: "stiff_gy_motor".into(),
        name: "Stiff Tiny-Inertia DC Motor (J=0.002)".into(),
        description: "Exact exponential GY step prevents numerical blowup for tiny J.".into(),
        nodes: vec![
            BondNode::new("v_bus", "24V", e, ElementKind::EffortSource { effort: 24.0 }),
            BondNode::new("gy", "Motor GY", e, ElementKind::Gyrator { modulus: 0.5, internal_resistance: 0.5, thermal_target: Some("wt".into()) }),
            BondNode::new("rotor", "Tiny Rotor J=0.002", m, ElementKind::Inertia { inertia: 0.002, initial_flow: 0.0, viscous_drag: 0.15 }),
            BondNode::new("mgnd", "Frame", m, ElementKind::Ground { reference_effort: 0.0 }),
            BondNode::new("wt", "Winding T", t, ElementKind::Compliance { capacitance: 150.0, initial_effort: 25.0 }),
            BondNode::new("rc", "Case R", t, ElementKind::Resistor { resistance: 0.45, thermal_target: None }),
            BondNode::new("air", "Air", t, ElementKind::Ground { reference_effort: 25.0 }),
        ],
        bonds: vec![
            BondEdge::new("m1", "v_bus", "gy", e),
            BondEdge::new("m2", "gy", "rotor", m),
            BondEdge::new("m3", "rotor", "mgnd", m),
            BondEdge::new("m4", "wt", "rc", t),
            BondEdge::new("m5", "rc", "air", t),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    let tr = simulate_bond_graph(&stiff_gy, 1.0, 200);
    let w_end = tr.final_flows["rotor"];
    let w_expected = (0.5 * 24.0 / 0.5) / (0.15 + 0.25 / 0.5); // 24 / 0.65 = 36.92 rad/s
    let ok = tr.valid && w_end.is_finite() && (w_end - w_expected).abs() / w_expected < 0.02;
    push("13_kernel", "Kernel Causality & Math", "Stiff tiny-inertia GY motor", ok, format!("valid={} w={w_end:.2} expect={w_expected:.2}", tr.valid), tr.latency_us);

    // Check #29: Stiff Compliance behind Junction0 (dt=0.0083 >> R*C=0.001 -> exponential stabilization required)
    let stiff_j0_rc = BondGraph {
        id: "stiff_j0_rc".into(),
        name: "Stiff RC Behind Junction0".into(),
        description: "10V -- R(0.01) -- j0 -- C(0.1) with dt >> R*C.".into(),
        nodes: vec![
            BondNode::new("v10", "10V", e, ElementKind::EffortSource { effort: 10.0 }),
            BondNode::new("r_tiny", "R=0.01", e, ElementKind::Resistor { resistance: 0.01, thermal_target: None }),
            BondNode::new("j0", "J0 Bus", e, ElementKind::Junction0),
            BondNode::new("c1", "C=0.1", e, ElementKind::Compliance { capacitance: 0.1, initial_effort: 0.0 }),
        ],
        bonds: vec![
            BondEdge::new("b1", "v10", "r_tiny", e),
            BondEdge::new("b2", "r_tiny", "j0", e),
            BondEdge::new("b3", "j0", "c1", e),
        ],
        events: Vec::new(),
        spatial_layers: Vec::new(),
    };
    let tr = simulate_bond_graph(&stiff_j0_rc, 0.5, 60);
    let vc1 = tr.final_efforts["c1"];
    let ok = tr.valid && vc1.is_finite() && (vc1 - 10.0).abs() <= 0.1;
    push("13_kernel", "Kernel Causality & Math", "Stiff J0-attached RC stability", ok, format!("valid={} vc1={vc1:.3}V", tr.valid), tr.latency_us);

    let passed_checks = results.iter().filter(|r| r.passed).count();
    let total_checks = results.len();
    DomainSuiteReport {
        total_checks,
        passed_checks,
        failed_checks: total_checks - passed_checks,
        total_latency_us: t0.elapsed().as_micros() as u64,
        results,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_12_domains_pass_certification_suite() {
        let rep = run_12_domain_certification();
        for r in &rep.results {
            assert!(
                r.passed,
                "FAIL [{} / {}]: {} ({})",
                r.domain_name, r.case_name, r.metric_summary, r.domain_id
            );
        }
        assert!(rep.total_checks >= 29);
        assert_eq!(rep.failed_checks, 0);
    }

    #[test]
    fn randomized_adversarial_bond_graph_stress_test() {
        let mut seed: u64 = 0x5EED_CAFE_1234_5678;
        let mut next_f = || -> f64 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f64) / ((1u64 << 31) as f64)
        };

        // 50 valid randomized thermal/RC/LC topologies
        for i in 0..50 {
            let e = if i % 2 == 0 { PhysicalDomain::Thermal } else { PhysicalDomain::Electrical };
            let r1 = 0.2 + next_f() * 5.0;
            let r2 = 0.2 + next_f() * 5.0;
            let c1 = 10.0 + next_f() * 500.0;
            let src = 10.0 + next_f() * 100.0;
            let g = if i % 3 == 0 {
                // LC oscillator
                let l = 0.05 + next_f() * 0.5;
                let c = 0.005 + next_f() * 0.05;
                BondGraph {
                    id: format!("rand_lc_{i}"),
                    name: "Rand LC".into(),
                    description: "".into(),
                    nodes: vec![
                        BondNode::new("cap", "C", PhysicalDomain::Electrical, ElementKind::Compliance { capacitance: c, initial_effort: src }),
                        BondNode::new("ind", "L", PhysicalDomain::Electrical, ElementKind::Inertia { inertia: l, initial_flow: 0.0, viscous_drag: 0.0 }),
                        BondNode::new("gnd", "G", PhysicalDomain::Electrical, ElementKind::Ground { reference_effort: 0.0 }),
                    ],
                    bonds: vec![BondEdge::new("b1", "cap", "ind", PhysicalDomain::Electrical), BondEdge::new("b2", "ind", "gnd", PhysicalDomain::Electrical)],
                    events: Vec::new(),
                    spatial_layers: Vec::new(),
                }
            } else {
                // RC thermal/electrical chain (thermal_target on electrical resistors keeps valid=true)
                let t_tgt = if e == PhysicalDomain::Electrical { Some("sink_t".into()) } else { None };
                let mut nodes = vec![
                    BondNode::new("src", "Src", e, ElementKind::EffortSource { effort: src }),
                    BondNode::new("r1", "R1", e, ElementKind::Resistor { resistance: r1, thermal_target: t_tgt.clone() }),
                    BondNode::new("c1", "C1", e, ElementKind::Compliance { capacitance: c1, initial_effort: 20.0 }),
                    BondNode::new("r2", "R2", e, ElementKind::Resistor { resistance: r2, thermal_target: t_tgt }),
                    BondNode::new("gnd", "Gnd", e, ElementKind::Ground { reference_effort: 20.0 }),
                ];
                let mut bonds = vec![
                    BondEdge::new("b1", "src", "r1", e),
                    BondEdge::new("b2", "r1", "c1", e),
                    BondEdge::new("b3", "c1", "r2", e),
                    BondEdge::new("b4", "r2", "gnd", e),
                ];
                if e == PhysicalDomain::Electrical {
                    nodes.push(BondNode::new("sink_t", "Sink T", PhysicalDomain::Thermal, ElementKind::Compliance { capacitance: 5000.0, initial_effort: 25.0 }));
                    nodes.push(BondNode::new("r_s", "Sink R", PhysicalDomain::Thermal, ElementKind::Resistor { resistance: 0.5, thermal_target: None }));
                    nodes.push(BondNode::new("amb", "Amb", PhysicalDomain::Thermal, ElementKind::Ground { reference_effort: 25.0 }));
                    bonds.push(BondEdge::new("bt1", "sink_t", "r_s", PhysicalDomain::Thermal));
                    bonds.push(BondEdge::new("bt2", "r_s", "amb", PhysicalDomain::Thermal));
                }
                BondGraph {
                    id: format!("rand_rc_{i}"),
                    name: "Rand RC".into(),
                    description: "".into(),
                    nodes,
                    bonds,
                    events: Vec::new(),
                    spatial_layers: Vec::new(),
                }
            };
            let tr = simulate_bond_graph(&g, 1.0, 120);
            assert!(tr.scap.valid, "valid rand case {i} failed scap: {:?}", tr.scap.violations);
            assert!(tr.exergy.total_energy_dissipated_j >= -1e-9);
            assert!(tr.final_efforts.values().all(|v| v.is_finite()), "non-finite in rand case {i}");
        }

        // 50 invalid adversarial topologies: 100% must fail with !tr.valid
        for i in 0..50 {
            let e = PhysicalDomain::Electrical;
            let g = match i % 5 {
                0 => BondGraph {
                    id: format!("bad_neg_r_{i}"),
                    name: "Neg R".into(),
                    description: "".into(),
                    nodes: vec![
                        BondNode::new("s", "S", e, ElementKind::EffortSource { effort: 10.0 }),
                        BondNode::new("r", "R", e, ElementKind::Resistor { resistance: -(0.5 + next_f()), thermal_target: None }),
                        BondNode::new("g", "G", e, ElementKind::Ground { reference_effort: 0.0 }),
                    ],
                    bonds: vec![BondEdge::new("b1", "s", "r", e), BondEdge::new("b2", "r", "g", e)],
                    events: Vec::new(),
                    spatial_layers: Vec::new(),
                },
                1 => BondGraph {
                    id: format!("bad_neg_c_{i}"),
                    name: "Neg C".into(),
                    description: "".into(),
                    nodes: vec![
                        BondNode::new("c", "C", e, ElementKind::Compliance { capacitance: -(1.0 + next_f()), initial_effort: 5.0 }),
                        BondNode::new("g", "G", e, ElementKind::Ground { reference_effort: 0.0 }),
                    ],
                    bonds: vec![BondEdge::new("b1", "c", "g", e)],
                    events: Vec::new(),
                    spatial_layers: Vec::new(),
                },
                2 => BondGraph {
                    id: format!("bad_neg_i_{i}"),
                    name: "Neg I".into(),
                    description: "".into(),
                    nodes: vec![
                        BondNode::new("l", "L", e, ElementKind::Inertia { inertia: -(0.5 + next_f()), initial_flow: 0.0, viscous_drag: 0.0 }),
                        BondNode::new("g", "G", e, ElementKind::Ground { reference_effort: 0.0 }),
                    ],
                    bonds: vec![BondEdge::new("b1", "l", "g", e)],
                    events: Vec::new(),
                    spatial_layers: Vec::new(),
                },
                3 => BondGraph {
                    id: format!("bad_short_{i}"),
                    name: "Short".into(),
                    description: "".into(),
                    nodes: vec![
                        BondNode::new("v1", "V1", e, ElementKind::EffortSource { effort: 5.0 + next_f() * 10.0 }),
                        BondNode::new("v2", "V2", e, ElementKind::EffortSource { effort: 20.0 + next_f() * 10.0 }),
                    ],
                    bonds: vec![BondEdge::new("b1", "v1", "v2", e)],
                    events: Vec::new(),
                    spatial_layers: Vec::new(),
                },
                _ => BondGraph {
                    id: format!("bad_float_{i}"),
                    name: "Floating".into(),
                    description: "".into(),
                    nodes: vec![
                        BondNode::new("c", "C", e, ElementKind::Compliance { capacitance: 1.0, initial_effort: 5.0 }),
                        BondNode::new("r", "R", e, ElementKind::Resistor { resistance: 2.0, thermal_target: None }),
                    ],
                    bonds: vec![BondEdge::new("b1", "c", "r", e)],
                    events: Vec::new(),
                    spatial_layers: Vec::new(),
                },
            };
            let tr = simulate_bond_graph(&g, 0.5, 60);
            assert!(!tr.valid, "invalid adversarial case {i} ({}) unexpectedly passed!", g.id);
        }
    }
}
