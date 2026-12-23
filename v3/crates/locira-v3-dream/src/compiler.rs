use crate::thalamus::contains_whole_term;
use anyhow::{Context, Result};
use locira_v3_physics::{
    build_cardio_windkessel_graph, build_cnc_tool_thermal_graph, build_dc_motor_graph,
    build_diode_rectifier_graph, build_ev_battery_graph, build_floating_dof_fault,
    build_heui_injector_graph, build_hvac_room_graph, build_hydraulic_tank_graph, build_lc_tank_graph,
    build_perpetual_motion_fault, build_rocket_nozzle_graph, build_shorted_sources_fault,
    build_steak_bond_graph, build_steel_quench_graph, build_suspension_graph,
    build_transmission_bond_graph, simulate_bond_graph, BondGraph, ElementKind,
    ExergyReport, ExergyViolationCode, ScapReport, ScapViolationCode, SimulationTrace, SteakMode,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledThought {
    pub input_text: String,
    pub matched_domain: String,
    pub matched_scenario: String,
    pub extracted_params: BTreeMap<String, f64>,
    pub graph: BondGraph,
    pub duration_s: f64,
    pub trace: SimulationTrace,
    pub fault_detected: bool,
    pub fault_codes: Vec<String>,
    pub intuition_block: String,
    pub compile_latency_us: u64,
}

fn num_unit_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?P<val>\d+(?:\.\d+)?)\s*(?P<unit>volts?|v\b|amps?|a\b|kw|watts?|w\b|°c|deg\s*c|c\b|bar|mmhg|rpm|rad/s|ohms?|ohm|kg|mm)")
            .expect("valid numeric unit regex")
    })
}

/// Negation-aware positive cue checker: matches `needle` at whole-word boundary and
/// rejects it if preceded closely (within ~22 bytes) by a negation/prevention phrase.
fn has_positive_cue(low: &str, positive_terms: &[&str]) -> bool {
    const NEG_PREFIXES: &[&str] = &[
        "not ", "no ", "without ", "avoid ", "avoids ", "prevent ", "prevents ",
        "preventing ", "never ", "instead of ", "rather than ", "non-", "un-",
    ];
    for &term in positive_terms {
        let hb = low.as_bytes();
        let nb = term.as_bytes();
        let mut start = 0usize;
        while let Some(rel) = low[start..].find(term) {
            let idx = start + rel;
            let end = idx + nb.len();
            let left_ok = idx == 0 || !hb[idx - 1].is_ascii_alphanumeric();
            let right_ok = end == hb.len() || !hb[end].is_ascii_alphanumeric();
            if left_ok && right_ok {
                let win_start = idx.saturating_sub(22);
                let before = &low[win_start..idx];
                // Trim trailing punctuation/opening parens/spaces so "(not dry)" is caught
                let before_norm = before.replace(['(', ',', ';', ':'], " ");
                let negated = NEG_PREFIXES.iter().any(|p| before_norm.ends_with(p) || before_norm.contains(p));
                if !negated {
                    return true;
                }
            }
            start = idx + 1;
            if start >= hb.len() {
                break;
            }
        }
    }
    false
}

/// Extract real engineering numeric parameters with units from free-text thoughts.
pub fn extract_numeric_params(text: &str) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for cap in num_unit_re().captures_iter(text) {
        let Ok(val) = cap["val"].parse::<f64>() else {
            continue;
        };
        let u = cap["unit"].to_ascii_lowercase();
        let key = match u.as_str() {
            "v" | "volt" | "volts" => "volts",
            "a" | "amp" | "amps" => "amps",
            "w" | "watt" | "watts" => "watts",
            "kw" => {
                out.entry("watts".into()).or_insert(val * 1000.0);
                "kw"
            }
            "c" | "°c" | "deg c" => "temp_c",
            "bar" => "bar",
            "mmhg" => "mmhg",
            "rpm" => "rpm",
            "rad/s" => "rad_s",
            "ohm" | "ohms" => "ohms",
            "kg" => "kg",
            "mm" => "mm",
            _ => continue,
        };
        out.entry(key.to_string()).or_insert(val);
    }
    out
}

fn patch_params(graph: &mut BondGraph, scenario: &str, params: &BTreeMap<String, f64>) {
    if let Some(&volts) = params.get("volts") {
        if scenario.starts_with("dc_motor") || scenario.starts_with("motor_") {
            if let Some(n) = graph.find_node_mut("v_bus") {
                n.kind = ElementKind::EffortSource { effort: volts };
            }
        } else if scenario.starts_with("diode") {
            if let Some(n) = graph.find_node_mut("v_src") {
                n.kind = ElementKind::EffortSource { effort: volts };
            }
        } else if scenario == "shorted_rails" {
            if let Some(n) = graph.find_node_mut("v1") {
                n.kind = ElementKind::EffortSource { effort: volts };
            }
        }
    }
    if let Some(&ohms) = params.get("ohms") {
        if ohms > 0.0 {
            if scenario.starts_with("battery") {
                if let Some(n) = graph.find_node_mut("r_internal") {
                    n.kind = ElementKind::Resistor {
                        resistance: ohms,
                        thermal_target: Some("cell_temp".into()),
                    };
                }
            } else if scenario.starts_with("motor_") {
                if let Some(n) = graph.find_node_mut("motor_gy") {
                    if let ElementKind::Gyrator { modulus, thermal_target, .. } = &n.kind {
                        n.kind = ElementKind::Gyrator {
                            modulus: *modulus,
                            internal_resistance: ohms,
                            thermal_target: thermal_target.clone(),
                        };
                    }
                }
            }
        }
    }
    if let Some(&kg) = params.get("kg") {
        if kg > 0.0 && scenario.starts_with("suspension") {
            if let Some(n) = graph.find_node_mut("body_mass") {
                if let ElementKind::Compliance { initial_effort, .. } = &n.kind {
                    n.kind = ElementKind::Compliance {
                        capacitance: kg,
                        initial_effort: *initial_effort,
                    };
                }
            }
        }
    }
    if let Some(&mmhg) = params.get("mmhg") {
        if scenario.starts_with("cardio") {
            if let Some(n) = graph.find_node_mut("aorta") {
                if let ElementKind::Compliance { capacitance, .. } = &n.kind {
                    n.kind = ElementKind::Compliance {
                        capacitance: *capacitance,
                        initial_effort: mmhg,
                    };
                }
            }
        }
    }
    if let Some(&bar) = params.get("bar") {
        if scenario.starts_with("hydraulic") {
            if let Some(n) = graph.find_node_mut("pump") {
                n.kind = ElementKind::EffortSource { effort: bar };
            }
        }
    }
    if let Some(&temp_c) = params.get("temp_c") {
        if scenario.starts_with("steak") {
            if let Some(n) = graph.find_node_mut("burner") {
                n.kind = ElementKind::EffortSource { effort: temp_c.max(100.0) };
            }
        } else if scenario.starts_with("steel") {
            if let Some(n) = graph.find_node_mut("steel_core") {
                n.kind = ElementKind::Compliance { capacitance: 600.0, initial_effort: temp_c };
            }
        } else if scenario.starts_with("hvac") {
            if let Some(n) = graph.find_node_mut("outside") {
                n.kind = ElementKind::Ground { reference_effort: temp_c };
            }
        }
    }
    if let Some(&watts) = params.get("watts") {
        if scenario.starts_with("cnc") {
            if let Some(n) = graph.find_node_mut("cut_heat") {
                n.kind = ElementKind::FlowSource { flow: watts };
            }
        } else if scenario.starts_with("rocket") {
            if let Some(n) = graph.find_node_mut("comb_flux") {
                n.kind = ElementKind::FlowSource { flow: watts };
            }
        }
    }
}

fn collect_faults(scenario: &str, trace: &SimulationTrace) -> (Vec<String>, String) {
    let mut codes = Vec::new();
    let mut msgs = Vec::new();

    for v in &trace.scap.violations {
        if matches!(
            v.severity,
            locira_v3_physics::ViolationSeverity::Fatal
                | locira_v3_physics::ViolationSeverity::Warning
        ) {
            let c = match v.code {
                ScapViolationCode::ScapFlowConflict => "SCAP_FLOW_CONFLICT",
                ScapViolationCode::ScapEffortConflict => "SCAP_EFFORT_CONFLICT",
                ScapViolationCode::ScapFloatingDof => "SCAP_FLOATING_DOF",
                ScapViolationCode::ScapDerivativeCausality => "SCAP_DERIVATIVE_CAUSALITY",
            };
            codes.push(c.into());
            msgs.push(v.message.clone());
        }
    }
    for v in &trace.exergy.violations {
        if matches!(
            v.severity,
            locira_v3_physics::ViolationSeverity::Fatal
                | locira_v3_physics::ViolationSeverity::Warning
        ) {
            let c = match v.code {
                ExergyViolationCode::ExergyPerpetualMotion => "EXERGY_PERPETUAL_MOTION",
                ExergyViolationCode::ExergySecondLawViolation => "EXERGY_SECOND_LAW_VIOLATION",
                ExergyViolationCode::ExergyUnroutedDissipation => "EXERGY_UNROUTED_DISSIPATION",
                ExergyViolationCode::PhaseClampPinned => "PHASE_CLAMP_PINNED",
                ExergyViolationCode::ThresholdTriggered => {
                    let lbl = trace
                        .threshold_hits
                        .iter()
                        .find(|h| v.message.starts_with(&h.label))
                        .map(|h| h.label.as_str())
                        .unwrap_or("THRESHOLD_TRIGGERED");
                    codes.push(lbl.to_string());
                    msgs.push(v.message.clone());
                    continue;
                }
            };
            codes.push(c.into());
            msgs.push(v.message.clone());
        }
    }

    match scenario {
        "suspension_blown" => {
            if trace.min_efforts.get("body_mass").copied().unwrap_or(0.0).abs() > 0.8 {
                codes.push("SUSPENSION_RINGING".into());
                msgs.push("Low shock damping causes severe underdamped rebound ringing (>0.8 m/s).".into());
            }
        }
        "diode_missing" => {
            let v_final = trace.final_efforts.get("c_hold").copied().unwrap_or(0.0);
            if v_final < 2.0 {
                codes.push("REVERSE_DISCHARGE".into());
                msgs.push(format!("Hold capacitor discharged backward to {v_final:.1} V without a blocking diode."));
            }
        }
        "hydraulic_no_check" => {
            let p_final = trace.final_efforts.get("tank_c").copied().unwrap_or(0.0);
            if p_final < 3.0 {
                codes.push("PRESSURE_BLEED_DOWN".into());
                msgs.push(format!("Tank pressure bled back to {p_final:.1} bar after pump shutoff without a check valve."));
            }
        }
        "steel_air_cool" => {
            let t_end = trace.final_efforts.get("steel_core").copied().unwrap_or(0.0);
            if t_end > 500.0 {
                codes.push("MISSED_HARDENABILITY".into());
                msgs.push(format!("Slow air cooling left 4140 core at {t_end:.0} C (misses martensite nose)."));
            }
        }
        "hvac_thin_shed" => {
            let t_peak = trace.peak_efforts.get("room").copied().unwrap_or(0.0);
            if t_peak > 35.0 {
                codes.push("HVAC_OVERHEAT".into());
                msgs.push(format!("Uninsulated thin shed overheated to {t_peak:.1} C under solar load."));
            }
        }
        _ => {}
    }

    codes.dedup();
    let advice = if codes.is_empty() {
        "All SCAP, Exergy, and domain physics checks passed.".into()
    } else {
        msgs.join(" | ")
    };
    (codes, advice)
}

fn empty_trace() -> SimulationTrace {
    SimulationTrace {
        graph_id: "unmatched".into(),
        graph_name: "Unmatched Prompt".into(),
        duration_s: 0.0,
        steps_executed: 0,
        valid: true,
        scap: ScapReport {
            valid: true,
            bond_causality: BTreeMap::new(),
            violations: Vec::new(),
        },
        exergy: ExergyReport {
            valid: true,
            total_energy_dissipated_j: 0.0,
            violations: Vec::new(),
        },
        snapshots: Vec::new(),
        peak_efforts: BTreeMap::new(),
        min_efforts: BTreeMap::new(),
        final_efforts: BTreeMap::new(),
        peak_flows: BTreeMap::new(),
        final_flows: BTreeMap::new(),
        carryover_deltas: BTreeMap::new(),
        threshold_hits: Vec::new(),
        latency_us: 0,
    }
}

/// Compile any natural-language engineering/physical prompt into an executable Universal BondGraph,
/// run the <5 ms CPU simulation, extract numeric parameters, and produce a Callosa `<intuition>` block.
pub fn compile_thought_to_model(text: &str) -> CompiledThought {
    let t0 = Instant::now();
    let low = text.to_ascii_lowercase();
    let params = extract_numeric_params(text);

    let matched: Option<(&str, &str, (BondGraph, f64), usize)> =
        if contains_whole_term(&low, "negative friction")
            || contains_whole_term(&low, "negative resistance")
            || contains_whole_term(&low, "perpetual")
            || contains_whole_term(&low, "free energy")
        {
            Some(("adversarial", "perpetual_neg_r", build_perpetual_motion_fault(), 100))
        } else if contains_whole_term(&low, "floating") || contains_whole_term(&low, "ungrounded") {
            Some(("adversarial", "floating_dof", build_floating_dof_fault(), 100))
        } else if contains_whole_term(&low, "heui")
            || contains_whole_term(&low, "diesel injector")
            || contains_whole_term(&low, "unit injector")
            || contains_whole_term(&low, "fuel injector")
            || contains_whole_term(&low, "intensifier piston")
        {
            let fault = has_positive_cue(&low, &["low oil", "low icp", "stiction", "no injection", "won't fire", "misfire", "no start"]);
            Some(("diesel_injection", if fault { "heui_low_icp" } else { "heui_normal" }, build_heui_injector_graph(fault), 500))
        } else if (contains_whole_term(&low, "shorted")
            || contains_whole_term(&low, "short circuit")
            || contains_whole_term(&low, "short-circuit")
            || contains_whole_term(&low, "short to ground")
            || contains_whole_term(&low, "tie"))
            && (contains_whole_term(&low, "rail")
                || contains_whole_term(&low, "ground")
                || contains_whole_term(&low, "12v")
                || contains_whole_term(&low, "5v")
                || contains_whole_term(&low, "voltage")
                || params.contains_key("volts"))
            || (contains_whole_term(&low, "short")
                && (contains_whole_term(&low, "12v")
                    || contains_whole_term(&low, "5v")
                    || contains_whole_term(&low, "voltage")
                    || params.contains_key("volts")))
        {
            Some(("electronics", "shorted_rails", build_shorted_sources_fault(), 80))
        } else if (contains_whole_term(&low, "clutch")
            || contains_whole_term(&low, "brake band")
            || contains_whole_term(&low, "transmission")
            || contains_whole_term(&low, "planetary"))
            && has_positive_cue(&low, &["both", "same time", "locked while", "bind-up", "bind up"])
            && !low.contains("releasing")
        {
            Some(("automotive_drivetrain", "auto_bindup", build_transmission_bond_graph(true, true), 200))
        } else if (contains_whole_term(&low, "clutch") || contains_whole_term(&low, "transmission"))
            && (contains_whole_term(&low, "no cooler")
                || contains_whole_term(&low, "no oil cooler")
                || contains_whole_term(&low, "without cooler")
                || contains_whole_term(&low, "without an oil cooler")
                || has_positive_cue(&low, &["uncooled"]))
        {
            Some(("automotive_drivetrain", "auto_uncooled", build_transmission_bond_graph(false, false), 200))
        } else if contains_whole_term(&low, "clutch")
            || contains_whole_term(&low, "transmission")
            || contains_whole_term(&low, "gearbox")
        {
            Some(("automotive_drivetrain", "auto_cooled", build_transmission_bond_graph(false, true), 300))
        } else if (contains_whole_term(&low, "steak")
            || contains_whole_term(&low, "ribeye")
            || contains_whole_term(&low, "sear")
            || contains_whole_term(&low, "skillet"))
            && has_positive_cue(&low, &["wet", "moisture", "boil", "steam", "steaming"])
        {
            Some(("culinary_thermal", "steak_wet", build_steak_bond_graph(SteakMode::WetSurfaceFault), 500))
        } else if (contains_whole_term(&low, "steak")
            || contains_whole_term(&low, "ribeye")
            || contains_whole_term(&low, "sear"))
            && has_positive_cue(&low, &["thin", "aluminum"])
            && !contains_whole_term(&low, "cast iron")
            && !contains_whole_term(&low, "cast-iron")
        {
            Some(("culinary_thermal", "steak_thin_pan", build_steak_bond_graph(SteakMode::ThinPanCollapse), 500))
        } else if (contains_whole_term(&low, "steak")
            || contains_whole_term(&low, "ribeye")
            || contains_whole_term(&low, "sear"))
            && has_positive_cue(&low, &["gray band", "grey band", "overcook", "overcooked", "burnt outside"])
        {
            Some(("culinary_thermal", "steak_gray_band", build_steak_bond_graph(SteakMode::ThickGrayBandFault), 500))
        } else if contains_whole_term(&low, "steak")
            || contains_whole_term(&low, "ribeye")
            || contains_whole_term(&low, "sear")
            || contains_whole_term(&low, "maillard")
        {
            Some(("culinary_thermal", "steak_dry", build_steak_bond_graph(SteakMode::DryCastIron), 500))
        } else if contains_whole_term(&low, "battery")
            || contains_whole_term(&low, "li-ion")
            || contains_whole_term(&low, "lithium")
            || contains_whole_term(&low, "esr")
        {
            let hot = has_positive_cue(&low, &["high-resistance", "high resistance", "blocked", "runaway", "overheat"])
                || contains_whole_term(&low, "no cooler")
                || contains_whole_term(&low, "without cooler");
            Some(("ev_battery", if hot { "battery_runaway" } else { "battery_cool" }, build_ev_battery_graph(hot), 400))
        } else if contains_whole_term(&low, "endmill")
            || contains_whole_term(&low, "carbide")
            || contains_whole_term(&low, "cnc")
        {
            let dry = has_positive_cue(&low, &["dry"])
                || contains_whole_term(&low, "without coolant")
                || contains_whole_term(&low, "no coolant");
            Some(("cnc_machining", if dry { "cnc_dry_cut" } else { "cnc_flood" }, build_cnc_tool_thermal_graph(dry), 400))
        } else if contains_whole_term(&low, "shock absorber")
            || contains_whole_term(&low, "suspension")
            || contains_whole_term(&low, "damper")
        {
            let blown = has_positive_cue(&low, &["remove", "blown"])
                || contains_whole_term(&low, "no shock")
                || contains_whole_term(&low, "no damper")
                || contains_whole_term(&low, "without damper");
            Some(("vehicle_suspension", if blown { "suspension_blown" } else { "suspension_ok" }, build_suspension_graph(blown), 800))
        } else if contains_whole_term(&low, "diode")
            || (contains_whole_term(&low, "capacitor") && contains_whole_term(&low, "hold"))
        {
            let missing = contains_whole_term(&low, "without diode")
                || contains_whole_term(&low, "without a diode")
                || contains_whole_term(&low, "no diode")
                || contains_whole_term(&low, "missing diode");
            Some(("electronics", if missing { "diode_missing" } else { "diode_ok" }, build_diode_rectifier_graph(!missing), 400))
        } else if contains_whole_term(&low, "lc tank") || contains_whole_term(&low, "resonance") || contains_whole_term(&low, "resonant") {
            Some(("electronics", "lc_tank", build_lc_tank_graph(0.1, 0.01), 1200))
        } else if contains_whole_term(&low, "dipole")
            || contains_whole_term(&low, "antenna")
            || contains_whole_term(&low, "balun")
            || contains_whole_term(&low, "swr")
            || contains_whole_term(&low, "vswr")
            || contains_whole_term(&low, "feedline")
            || contains_whole_term(&low, "waveguide")
            || contains_whole_term(&low, "yagi")
        {
            Some(("rf_antenna", "rf_lc_resonance", build_lc_tank_graph(0.1, 0.01), 1200))
        } else if contains_whole_term(&low, "motor")
            || contains_whole_term(&low, "rotor")
            || contains_whole_term(&low, "winding")
        {
            let stall = has_positive_cue(&low, &["stall", "stalled", "jam", "jammed", "locked"]);
            Some(("electromechanical", if stall { "motor_stall" } else { "motor_free" }, build_dc_motor_graph(stall), 600))
        } else if contains_whole_term(&low, "hydraulic")
            || (contains_whole_term(&low, "pump") && contains_whole_term(&low, "tank"))
            || contains_whole_term(&low, "check valve")
        {
            let no_chk = contains_whole_term(&low, "no check")
                || contains_whole_term(&low, "without check")
                || contains_whole_term(&low, "without a check")
                || contains_whole_term(&low, "missing check");
            Some(("hydraulics", if no_chk { "hydraulic_no_check" } else { "hydraulic_ok" }, build_hydraulic_tank_graph(!no_chk), 400))
        } else if contains_whole_term(&low, "4140")
            || contains_whole_term(&low, "quench")
            || contains_whole_term(&low, "martensite")
            || contains_whole_term(&low, "steel")
        {
            let air = has_positive_cue(&low, &["air-cool", "air cool", "air-cooled", "air cooled", "slowly air", "slow air"]);
            Some(("metallurgy", if air { "steel_air_cool" } else { "steel_oil_quench" }, build_steel_quench_graph(air), 400))
        } else if contains_whole_term(&low, "aorta")
            || contains_whole_term(&low, "systolic")
            || contains_whole_term(&low, "blood pressure")
            || contains_whole_term(&low, "windkessel")
        {
            let stiff = has_positive_cue(&low, &["stiff", "hypertension", "hypertensive", "low-compliance", "low compliance"]);
            Some(("cardiovascular", if stiff { "cardio_stiff" } else { "cardio_healthy" }, build_cardio_windkessel_graph(stiff), 600))
        } else if (contains_whole_term(&low, "rocket")
            || contains_whole_term(&low, "regen")
            || (contains_whole_term(&low, "nozzle")
                && (contains_whole_term(&low, "thrust")
                    || contains_whole_term(&low, "chamber")
                    || contains_whole_term(&low, "vapor")
                    || contains_whole_term(&low, "cryo")
                    || contains_whole_term(&low, "burn"))))
            && !contains_whole_term(&low, "injector")
            && !contains_whole_term(&low, "diesel")
            && !contains_whole_term(&low, "fuel injector")
            && !contains_whole_term(&low, "heui")
            && !contains_whole_term(&low, "spray")
        {
            let lock = has_positive_cue(&low, &["vapor", "vapor-lock", "starvation", "starved", "lock"]);
            Some(("aerospace_rocket", if lock { "rocket_vapor_lock" } else { "rocket_ok" }, build_rocket_nozzle_graph(lock), 500))
        } else if contains_whole_term(&low, "hvac")
            || contains_whole_term(&low, "shed")
            || contains_whole_term(&low, "solar")
            || contains_whole_term(&low, "concrete")
        {
            let thin = has_positive_cue(&low, &["shed", "thin", "uninsulated"]);
            Some(("building_hvac", if thin { "hvac_thin_shed" } else { "hvac_mass" }, build_hvac_room_graph(thin), 400))
        } else {
            None
        };

    let Some((domain, scenario, (mut graph, dur), steps)) = matched else {
        return CompiledThought {
            input_text: text.trim().to_string(),
            matched_domain: "unmatched".into(),
            matched_scenario: "unmatched".into(),
            extracted_params: params,
            graph: BondGraph {
                id: "unmatched".into(),
                name: "Unmatched Prompt".into(),
                description: "No physical template matched the prompt.".into(),
                nodes: Vec::new(),
                bonds: Vec::new(),
                events: Vec::new(),
                spatial_layers: Vec::new(),
            },
            duration_s: 0.0,
            trace: empty_trace(),
            fault_detected: false,
            fault_codes: Vec::new(),
            intuition_block: "<intuition badge=\"[cerebellum UNMATCHED]\">No physical template matched; provide explicit BondGraph JSON or physical parameters.</intuition>".into(),
            compile_latency_us: t0.elapsed().as_micros() as u64,
        };
    };

    patch_params(&mut graph, scenario, &params);
    let trace = simulate_bond_graph(&graph, dur, steps);
    let (fault_codes, advice) = collect_faults(scenario, &trace);
    let fault_detected = !fault_codes.is_empty();

    let intuition_block = if fault_detected {
        format!(
            "<intuition badge=\"[cerebellum FAULT {}]\">{advice}</intuition>",
            fault_codes.join(",")
        )
    } else {
        format!("<intuition badge=\"[cerebellum OK {domain}]\">{advice}</intuition>")
    };

    CompiledThought {
        input_text: text.trim().to_string(),
        matched_domain: domain.into(),
        matched_scenario: scenario.into(),
        extracted_params: params,
        graph,
        duration_s: dur,
        trace,
        fault_detected,
        fault_codes,
        intuition_block,
        compile_latency_us: t0.elapsed().as_micros() as u64,
    }
}

#[derive(Deserialize)]
struct WrappedBondGraphJson {
    graph: BondGraph,
    duration_s: Option<f64>,
    steps: Option<usize>,
}

/// Validate and simulate raw `BondGraph` JSON (or `{"graph": ..., "duration_s": ...}` wrapper)
/// produced by a local LLM.
pub fn compile_or_repair_bond_graph_json(raw_json: &str) -> Result<CompiledThought> {
    let t0 = Instant::now();
    let (graph, dur, steps) = if let Ok(w) = serde_json::from_str::<WrappedBondGraphJson>(raw_json) {
        (w.graph, w.duration_s.unwrap_or(10.0), w.steps.unwrap_or(300))
    } else {
        let g: BondGraph = serde_json::from_str(raw_json).context("invalid BondGraph JSON")?;
        (g, 10.0, 300)
    };
    let trace = simulate_bond_graph(&graph, dur, steps);
    let (fault_codes, advice) = collect_faults(&graph.id, &trace);
    let fault_detected = !fault_codes.is_empty();
    let intuition_block = if fault_detected {
        format!("<intuition badge=\"[cerebellum FAULT {}]\">{advice}</intuition>", fault_codes.join(","))
    } else {
        format!("<intuition badge=\"[cerebellum OK]\">{advice}</intuition>")
    };
    Ok(CompiledThought {
        input_text: "raw_bond_graph_json".into(),
        matched_domain: "custom_bond_graph".into(),
        matched_scenario: graph.id.clone(),
        extracted_params: BTreeMap::new(),
        graph,
        duration_s: dur,
        trace,
        fault_detected,
        fault_codes,
        intuition_block,
        compile_latency_us: t0.elapsed().as_micros() as u64,
    })
}
