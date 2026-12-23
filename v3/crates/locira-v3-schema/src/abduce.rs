use crate::archetype::{MechanismEdgeRel};
use crate::store::V3Store;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundarySpec {
    pub description: String,
    pub exterior_ports: Vec<String>,
    pub requirements: Vec<String>,
    pub operating_conditions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeductionStep {
    pub from_node: String,
    pub rel: String,
    pub to_node: String,
    pub rationale: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateMechanism {
    pub archetype_id: String,
    pub name: String,
    pub domain: String,
    pub weight: f64,
    pub summary: String,
    pub visual_cue: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionalSlot {
    pub function_id: String,
    pub function_name: String,
    pub description: String,
    pub candidates: Vec<CandidateMechanism>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeductionReport {
    pub spec: BoundarySpec,
    pub seed_functions: Vec<String>,
    pub functional_slots: Vec<FunctionalSlot>,
    pub deduced_archetype_ids: Vec<String>,
    pub proof_steps: Vec<DeductionStep>,
    pub amygdala_warnings: Vec<String>,
}

/// Extract exterior boundary ports and operating requirements from plain English.
pub fn parse_boundary_spec(natural_text: &str) -> BoundarySpec {
    let low = natural_text.to_ascii_lowercase();
    let mut exterior_ports = Vec::new();
    let mut requirements = Vec::new();
    let mut operating_conditions = Vec::new();

    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));

    if has(&["case", "housing", "box", "enclosure", "shell", "rigid"]) {
        exterior_ports.push("rigid_housing_ground".into());
        requirements.push("structural_grounding".into());
    }
    if has(&["shaft", "spindle", "axle", "input", "output", "rotating", "spin"]) {
        exterior_ports.push("rotating_input_shaft".into());
        exterior_ports.push("rotating_output_shaft".into());
        requirements.push("axial_rotation_transmission".into());
    }
    if has(&["fluid", "oil", "hydraulic", "atf", "liquid", "pump", "press"]) {
        exterior_ports.push("pressurized_fluid_cavity".into());
        requirements.push("fluid_containment".into());
    }
    if has(&["ratio", "gear", "transmission", "gearbox", "speed change", "torque"]) {
        requirements.push("variable_ratio".into());
    }
    if has(&["automatic", "under load", "self-shifting", "powershift"]) {
        operating_conditions.push("automatic_under_load".into());
        requirements.push("smooth_shift_under_load".into());
    }
    if has(&["manual", "stick", "shift fork", "parallel shaft", "synchro"]) {
        operating_conditions.push("manual_shift".into());
        requirements.push("manual_gear_selection".into());
    }
    if has(&["linear", "press", "cylinder", "ram", "push", "ram force"]) {
        exterior_ports.push("linear_actuator_port".into());
        requirements.push("linear_force_output".into());
    }
    if has(&["electric", "motor", "battery", "voltage", "current", "dc", "pwm"]) {
        exterior_ports.push("electrical_power_in".into());
        requirements.push("electric_drive".into());
    }
    if has(&["idle", "stop", "launch", "stall", "vehicle"]) {
        operating_conditions.push("launch_from_stop".into());
    }
    if has(&["smooth", "pulse", "ripple", "flywheel", "buffer"]) {
        requirements.push("inertia_smoothing".into());
    }

    BoundarySpec {
        description: natural_text.trim().to_string(),
        exterior_ports,
        requirements,
        operating_conditions,
    }
}

fn seed_functions_for_spec(spec: &BoundarySpec) -> Vec<String> {
    let mut seeds = Vec::new();
    let mut push_unique = |id: &str| {
        if !seeds.iter().any(|s| s == id) {
            seeds.push(id.to_string());
        }
    };

    let low = spec.description.to_ascii_lowercase();
    let req_has = |k: &str| spec.requirements.iter().any(|r| r == k);
    let port_has = |k: &str| spec.exterior_ports.iter().any(|p| p == k);
    let cond_has = |k: &str| spec.operating_conditions.iter().any(|c| c == k);

    let is_hydraulic_press = low.contains("hydraulic press")
        || (req_has("linear_force_output") && req_has("fluid_containment") && !req_has("variable_ratio"));
    let is_electric_drive =
        req_has("electric_drive") && !req_has("smooth_shift_under_load") && !low.contains("transmission");
    let is_manual = cond_has("manual_shift") || req_has("manual_gear_selection");
    let is_auto = cond_has("automatic_under_load") || req_has("smooth_shift_under_load");
    let is_fluid_pump = low.contains("centrifugal") || (low.contains("pump") && !req_has("variable_ratio") && !req_has("linear_force_output"));

    if port_has("rigid_housing_ground") || req_has("structural_grounding") {
        push_unique("fn_structural_ground");
    }
    if port_has("rotating_input_shaft") || req_has("axial_rotation_transmission") {
        push_unique("fn_torque_transmission");
        push_unique("fn_radial_shaft_support");
    }
    if req_has("fluid_containment") && port_has("rotating_input_shaft") {
        push_unique("fn_rotating_fluid_seal");
    }
    if is_fluid_pump {
        push_unique("fn_hydraulic_pressure_supply");
        push_unique("fn_fluid_inventory");
        push_unique("fn_pressure_protection");
        push_unique("fn_rotating_fluid_seal");
    } else if is_hydraulic_press {
        push_unique("fn_linear_force_output");
        push_unique("fn_hydraulic_pressure_supply");
        push_unique("fn_flow_direction_control");
        push_unique("fn_pressure_protection");
        push_unique("fn_fluid_inventory");
    } else if is_electric_drive {
        push_unique("fn_electric_prime_mover");
        push_unique("fn_current_modulation");
        push_unique("fn_electrical_heat_sink");
        if req_has("variable_ratio") {
            push_unique("fn_selectable_ratio_path");
        }
    } else {
        if req_has("variable_ratio") {
            push_unique("fn_selectable_ratio_path");
            push_unique("fn_reaction_torque_grounding");
        }
        if is_auto {
            push_unique("fn_controlled_slip_coupling");
            push_unique("fn_launch_slip_coupling");
            push_unique("fn_rotating_fluid_seal");
            push_unique("fn_reaction_torque_grounding");
        }
        if is_manual {
            push_unique("fn_manual_speed_sync");
        }
        if req_has("inertia_smoothing") {
            push_unique("fn_rotary_inertia_buffer");
        }
    }

    // Fallback: if prompt was ultra terse, seed torque transmission + grounding
    drop(push_unique);
    if seeds.is_empty() {
        seeds.push("fn_structural_ground".to_string());
        seeds.push("fn_torque_transmission".to_string());
    }
    seeds
}

fn should_follow_arch_to_fn(
    arch_id: &str,
    fn_id: &str,
    is_manual: bool,
    is_auto: bool,
    is_hydraulic_press: bool,
    is_electric_drive: bool,
) -> bool {
    // Prevent domain bleed into manual gearboxes (no auto hydraulic clutch loop unless asked)
    if is_manual && !is_auto {
        if matches!(
            fn_id,
            "fn_shift_actuation"
                | "fn_hydraulic_pressure_supply"
                | "fn_flow_direction_control"
                | "fn_electronic_shift_control"
                | "fn_slip_heat_rejection"
                | "fn_fluid_inventory"
        ) {
            return false;
        }
    }
    // Hydraulic press shouldn't pull automotive electronic shift solenoids unless asked
    if is_hydraulic_press && !is_auto && fn_id == "fn_electronic_shift_control" {
        return false;
    }
    // Pure electric motor drive stays focused on electrical/mechanical interface
    if is_electric_drive && arch_id == "dc_motor" && fn_id == "fn_radial_shaft_support" {
        return true;
    }
    true
}

/// Perform graph-driven abductive deduction from exterior boundaries to required functions,
/// candidate mechanistic archetypes, causal proof steps, and Amygdala failure warnings.
pub fn deduce_from_boundaries(store: &V3Store, spec: &BoundarySpec) -> Result<DeductionReport> {
    let low = spec.description.to_ascii_lowercase();
    let is_manual = spec.operating_conditions.iter().any(|c| c == "manual_shift")
        || spec.requirements.iter().any(|r| r == "manual_gear_selection");
    let is_auto = spec
        .operating_conditions
        .iter()
        .any(|c| c == "automatic_under_load")
        || spec
            .requirements
            .iter()
            .any(|r| r == "smooth_shift_under_load");
    let is_hydraulic_press = low.contains("hydraulic press")
        || (spec.requirements.iter().any(|r| r == "linear_force_output")
            && spec.requirements.iter().any(|r| r == "fluid_containment")
            && !spec.requirements.iter().any(|r| r == "variable_ratio"));
    let is_electric_drive = spec.requirements.iter().any(|r| r == "electric_drive")
        && !is_auto
        && !low.contains("transmission");

    let seed_functions = seed_functions_for_spec(spec);
    let mut visited_fns: BTreeSet<String> = BTreeSet::new();
    let mut visited_archs: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut proof_steps: Vec<DeductionStep> = Vec::new();
    let mut slot_candidates: BTreeMap<String, Vec<CandidateMechanism>> = BTreeMap::new();

    for f in &seed_functions {
        if visited_fns.insert(f.clone()) {
            queue.push_back(f.clone());
        }
    }

    // BFS across Function --realized_by--> Archetype --requires_function--> Function
    while let Some(node_id) = queue.pop_front() {
        let edges = store.outgoing_edges(&node_id)?;
        for e in edges {
            match e.rel {
                MechanismEdgeRel::RealizedBy => {
                    // Keep manual gearbox choices focused on parallel gears & synchro/dog clutch
                    if is_manual && !is_auto && node_id == "fn_selectable_ratio_path" && e.to_id == "planetary_gearset" {
                        continue;
                    }
                    // Keep automatic focused on coaxial planetary & wet clutch pack/band
                    if is_auto && !is_manual && node_id == "fn_selectable_ratio_path" && e.to_id == "belt_pulley_drive" {
                        continue;
                    }
                    // Keep hydraulic press focused on linear hydraulic piston (not lead screw)
                    if is_hydraulic_press && node_id == "fn_linear_force_output" && e.to_id == "lead_screw" {
                        continue;
                    }
                    if let Some(a) = store.get_archetype(&e.to_id)? {
                        let cand = CandidateMechanism {
                            archetype_id: a.id.clone(),
                            name: a.name.clone(),
                            domain: a.primary_domain.as_str().to_string(),
                            weight: e.weight,
                            summary: a.summary.clone(),
                            visual_cue: a.geometry.visual_cue.clone(),
                        };
                        let entry = slot_candidates.entry(node_id.clone()).or_default();
                        if !entry.iter().any(|c| c.archetype_id == cand.archetype_id) {
                            entry.push(cand);
                        }
                        proof_steps.push(DeductionStep {
                            from_node: node_id.clone(),
                            rel: e.rel.as_str().to_string(),
                            to_node: e.to_id.clone(),
                            rationale: e.rationale,
                        });
                        if visited_archs.insert(e.to_id.clone()) {
                            queue.push_back(e.to_id);
                        }
                    }
                }
                MechanismEdgeRel::RequiresFunction => {
                    if !should_follow_arch_to_fn(
                        &node_id,
                        &e.to_id,
                        is_manual,
                        is_auto,
                        is_hydraulic_press,
                        is_electric_drive,
                    ) {
                        continue;
                    }
                    if e.to_id == "fn_reaction_torque_grounding" && is_manual && !is_auto {
                        continue;
                    }
                    proof_steps.push(DeductionStep {
                        from_node: node_id.clone(),
                        rel: e.rel.as_str().to_string(),
                        to_node: e.to_id.clone(),
                        rationale: e.rationale,
                    });
                    if visited_fns.insert(e.to_id.clone()) {
                        queue.push_back(e.to_id);
                    }
                }
                MechanismEdgeRel::Actuates
                | MechanismEdgeRel::SuppliesFluidTo
                | MechanismEdgeRel::DissipatesHeatTo
                | MechanismEdgeRel::ReactsTorqueTo
                | MechanismEdgeRel::Seals => {
                    if is_manual
                        && !is_auto
                        && matches!(
                            e.to_id.as_str(),
                            "hydraulic_pump"
                                | "hydraulic_spool_valve"
                                | "hydraulic_piston"
                                | "oil_cooler_heat_exchanger"
                                | "solenoid_actuator"
                                | "wet_clutch_pack"
                                | "brake_band"
                        )
                    {
                        continue;
                    }
                    if is_hydraulic_press && !is_auto && e.to_id == "solenoid_actuator" {
                        continue;
                    }
                    if !is_auto
                        && matches!(
                            e.to_id.as_str(),
                            "wet_clutch_pack" | "brake_band" | "torque_converter" | "oil_cooler_heat_exchanger"
                        )
                    {
                        continue;
                    }
                    if is_electric_drive
                        && matches!(
                            e.to_id.as_str(),
                            "wet_clutch_pack" | "brake_band" | "torque_converter" | "oil_cooler_heat_exchanger" | "hydraulic_pump"
                        )
                    {
                        continue;
                    }
                    if visited_archs.contains(&node_id) && store.get_archetype(&e.to_id)?.is_some() {
                        proof_steps.push(DeductionStep {
                            from_node: node_id.clone(),
                            rel: e.rel.as_str().to_string(),
                            to_node: e.to_id.clone(),
                            rationale: e.rationale,
                        });
                        if visited_archs.insert(e.to_id.clone()) {
                            queue.push_back(e.to_id);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let mut functional_slots = Vec::new();
    for fn_id in &visited_fns {
        if let Some(fnode) = store.get_function(fn_id)? {
            let mut candidates = slot_candidates.remove(fn_id).unwrap_or_default();
            candidates.sort_by(|a, b| b.weight.partial_cmp(&a.weight).unwrap_or(std::cmp::Ordering::Equal));
            functional_slots.push(FunctionalSlot {
                function_id: fnode.id,
                function_name: fnode.name,
                description: fnode.description,
                candidates,
            });
        }
    }

    let mut amygdala_warnings = Vec::new();
    let deduced_archetype_ids: Vec<String> = visited_archs.into_iter().collect();
    for aid in &deduced_archetype_ids {
        if let Some(a) = store.get_archetype(aid)? {
            for fl in a.failure_loops {
                amygdala_warnings.push(format!("[{}] {}: {}", a.name, fl.trigger, fl.amygdala_warning));
            }
        }
    }

    Ok(DeductionReport {
        spec: spec.clone(),
        seed_functions,
        functional_slots,
        deduced_archetype_ids,
        proof_steps,
        amygdala_warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded_store() -> V3Store {
        let store = V3Store::open_in_memory().expect("open mem db");
        let (nf, na, ne) = store.seed_core_library().expect("seed");
        assert!(nf >= 20, "expected >=20 functions, got {nf}");
        assert!(na >= 40, "expected >=40 archetypes, got {na}");
        assert!(ne >= 70, "expected >=70 edges, got {ne}");
        store
    }

    #[test]
    fn seeds_and_round_trips_fts_search() {
        let store = seeded_store();
        let arch = store.get_archetype("wet_clutch_pack").unwrap().expect("clutch");
        assert_eq!(arch.ports.len(), 4);
        assert_eq!(arch.regimes.len(), 3);
        let hits = store.search_archetypes("planetary ratio", 5).unwrap();
        assert!(hits.iter().any(|a| a.id == "planetary_gearset"));
        let safe_hits = store.search_archetypes("NOT OR AND gear / 12V-5V?", 5).unwrap();
        assert!(safe_hits.iter().any(|a| a.id.contains("gear")));
    }

    #[test]
    fn embedded_catalog_has_2000_to_3000_unique_valid_components() {
        let archs = crate::library::core_archetypes();
        assert!(
            (2200..=3000).contains(&archs.len()),
            "expected 2200..=3000 components, got {}",
            archs.len()
        );
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for a in &archs {
            assert!(ids.insert(a.id.clone()), "duplicate id: {}", a.id);
            assert!(
                names.insert(a.name.to_ascii_lowercase()),
                "duplicate name: {}",
                a.name
            );
            assert!(a.geometry.default_outer_radius_mm >= 1.0, "bad r_out on {}", a.id);
            assert!(a.geometry.default_length_mm >= 1.0, "bad len on {}", a.id);
            assert!(
                a.geometry.default_inner_radius_mm >= 0.0
                    && a.geometry.default_inner_radius_mm < a.geometry.default_outer_radius_mm,
                "bad r_in on {}",
                a.id
            );
            assert!(!a.ports.is_empty(), "missing ports on {}", a.id);
            assert!(!a.regimes.is_empty(), "missing regimes on {}", a.id);
            assert!(!a.failure_loops.is_empty(), "missing failure_loops on {}", a.id);
        }

        let store = V3Store::open_in_memory().unwrap();
        let (_nf, na, _ne, changed1) = store.seed_core_library_with_status().unwrap();
        assert!(changed1);
        assert_eq!(na, archs.len());
        // Cached second seed skips re-inserting all rows
        let (_nf2, na2, _ne2, changed2) = store.seed_core_library_with_status().unwrap();
        assert!(!changed2);
        assert_eq!(na2, na);

        let stats = store.archetype_stats().unwrap();
        assert_eq!(stats.total, na);
        assert!(stats.by_category.len() >= 24, "only {} categories", stats.by_category.len());

        // Cross-domain FTS5 spot checks
        for q in ["p7100", "harmonic", "igbt", "aerospike", "stirling", "windkessel", "escapement"] {
            let hits = store.search_archetypes(q, 5).unwrap();
            assert!(!hits.is_empty(), "expected FTS5 hit for {q}");
        }

        // External pack dir roundtrip
        let tmp_dir = std::env::temp_dir().join(format!("locira_pack_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let pack_file = tmp_dir.join("custom.jsonl");
        std::fs::write(
            &pack_file,
            r##"{"id":"custom_test_valve","name":"Custom Test Valve","cat":"custom_pack","dom":"hydraulic","dom2":"control_signal","bc":"flow_modulator","gk":"cylinder","dims":[12.0,0.0,30.0],"col":"#38bdf8","cue":"Test spool valve","sum":"Custom runtime pack test valve.","reg":["open","cmd > 0","Passes flow."],"fail":["stuck","jammed spool","Check fluid cleanliness"],"tags":["custom","test","valve","spool"]}"##,
        )
        .unwrap();
        let loaded = store.load_pack_dir(&tmp_dir).unwrap();
        assert_eq!(loaded, 1);
        assert!(store.get_archetype("custom_test_valve").unwrap().is_some());
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn deduces_automatic_transmission_from_boundaries() {
        let store = seeded_store();
        let spec = parse_boundary_spec(
            "rigid case with input and output shafts, variable ratio, automatic shifting under load",
        );
        let report = deduce_from_boundaries(&store, &spec).unwrap();
        let has = |id: &str| report.deduced_archetype_ids.iter().any(|x| x == id);

        assert!(has("rigid_housing"));
        assert!(has("rotating_shaft"));
        assert!(has("rolling_bearing"));
        assert!(has("lip_seal"));
        assert!(has("planetary_gearset"));
        assert!(has("wet_clutch_pack"));
        assert!(has("brake_band"));
        assert!(has("hydraulic_piston"));
        assert!(has("hydraulic_pump"));
        assert!(has("hydraulic_spool_valve"));
        assert!(has("torque_converter"));
        assert!(has("oil_cooler_heat_exchanger"));
        assert!(!report.proof_steps.is_empty());
        assert!(!report.amygdala_warnings.is_empty());
    }

    #[test]
    fn non_transmission_cases_stay_domain_appropriate() {
        let store = seeded_store();

        // Hydraulic press
        let press_spec = parse_boundary_spec("rigid frame hydraulic press with oil fluid and linear ram force");
        let press = deduce_from_boundaries(&store, &press_spec).unwrap();
        assert!(press.deduced_archetype_ids.contains(&"hydraulic_piston".to_string()));
        assert!(press.deduced_archetype_ids.contains(&"hydraulic_pump".to_string()));
        assert!(press.deduced_archetype_ids.contains(&"relief_valve".to_string()));
        assert!(!press.deduced_archetype_ids.contains(&"torque_converter".to_string()));

        // Centrifugal fluid pump
        let pump_spec = parse_boundary_spec("centrifugal fluid pump with housing and rotating input shaft");
        let pump = deduce_from_boundaries(&store, &pump_spec).unwrap();
        assert!(pump.deduced_archetype_ids.contains(&"hydraulic_pump".to_string()));
        assert!(pump.deduced_archetype_ids.contains(&"lip_seal".to_string()));
        assert!(!pump.deduced_archetype_ids.contains(&"wet_clutch_pack".to_string()));

        // Manual parallel-shaft gearbox
        let man_spec = parse_boundary_spec("manual parallel shaft gearbox with rigid case and variable ratio");
        let man = deduce_from_boundaries(&store, &man_spec).unwrap();
        assert!(man.deduced_archetype_ids.contains(&"synchro_cone".to_string()));
        assert!(man.deduced_archetype_ids.contains(&"dog_clutch".to_string()));
        assert!(man.deduced_archetype_ids.contains(&"spur_gear".to_string()));
        assert!(!man.deduced_archetype_ids.contains(&"torque_converter".to_string()));
        assert!(!man.deduced_archetype_ids.contains(&"hydraulic_spool_valve".to_string()));

        // Electric motor drive
        let elec_spec = parse_boundary_spec("electric motor drive with dc voltage, battery current, and rotating shaft");
        let elec = deduce_from_boundaries(&store, &elec_spec).unwrap();
        assert!(elec.deduced_archetype_ids.contains(&"dc_motor".to_string()));
        assert!(elec.deduced_archetype_ids.contains(&"mosfet_transistor".to_string()));
        assert!(elec.deduced_archetype_ids.contains(&"heat_sink_fins".to_string()));
        assert!(!elec.deduced_archetype_ids.contains(&"wet_clutch_pack".to_string()));
    }
}
