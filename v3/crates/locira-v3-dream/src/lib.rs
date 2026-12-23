pub mod analogy;
pub mod compiler;
pub mod discover;
pub mod drift_bench;
pub mod thalamus;
pub mod tier2;
pub mod verbs;

pub use analogy::{
    compute_structural_analogy, extract_signature, sleep_discover_analogies, DiscoveredAnalogy,
    SleepAnalogyReport, StructuralSignature,
};
pub use compiler::{
    compile_or_repair_bond_graph_json, compile_thought_to_model, extract_numeric_params,
    CompiledThought,
};
pub use discover::{
    abduce_missing_element, run_dream_discovery, CandidateEvaluation, DreamDiscoveryReport,
    DreamDiscoveryRequest, MissingElementHypothesis,
};
pub use drift_bench::{
    clean_control_prompts, modeling_drift_traps, run_modeling_drift_benchmark,
    valid_physics_controls, ControlPromptResult, DriftBenchReport, DriftTrapCase,
    DriftTrapResult, ValidPhysicsControlResult,
};
pub use thalamus::{
    contains_whole_term, extract_matched_physical_terms, scan_clause_for_physical_risk,
    ThalamusScanInput, ThalamusSignal,
};
pub use tier2::{
    detect_tier2_backends, distill_tier2_finding_to_store, escalate_bond_graph_rk4,
    escalate_lc_resonance_analytical, escalate_motor_stall_analytical,
    escalate_spring_mass_analytical, escalate_steel_quench_analytical, escalate_thermal_pde,
    export_ngspice_snubber_deck, AnalyticalCrossCheck, Tier2BackendStatus,
    Tier2Rk4CrossCheck, Tier2ThermalCrossCheck,
};
pub use verbs::{execute_v3_verb, parse_v3_verb, V3VerbCall, V3VerbOutput};

#[cfg(test)]
mod tests {
    use super::*;
    use locira_v3_physics::{build_steak_bond_graph, SteakMode};
    use locira_v3_schema::V3Store;

    #[test]
    fn rayon_dream_discovery_rejects_impossible_physics_and_quarantines_winners() {
        let store = V3Store::open_in_memory().unwrap();
        store.seed_core_library().unwrap();

        let rep = run_dream_discovery(
            &store,
            &DreamDiscoveryRequest {
                problem: "Suppress hydraulic switching pressure spike".into(),
                base_scenario: "hydraulic".into(),
                num_mutations: 40,
            },
        )
        .unwrap();
        assert_eq!(rep.total_evaluated, 40);
        assert!(rep.rejected_physics_count >= 8, "expected >=8 bad physics rejected, got {}", rep.rejected_physics_count);
        assert!(!rep.top_hypotheses.is_empty());
        assert!(rep.top_hypotheses.iter().all(|h| h.status == "quarantined"));
        assert!(rep.top_hypotheses.iter().all(|h| !h.falsification_test.is_empty()));

        // Thermal missing-element abduction detects hidden boiling clamp!
        let (dry_g, dry_t) = build_steak_bond_graph(SteakMode::DryCastIron);
        let ab = abduce_missing_element(&dry_g, "crust", 99.0, dry_t).expect("abduce");
        assert!(ab.element_description.contains("latent phase-change clamp"), "got {}", ab.element_description);
    }

    #[test]
    fn tier2_cpu_numpy_pde_cross_checks_tier1_and_distills_warning() {
        let backends = detect_tier2_backends();
        assert!(backends.iter().all(|b| b.gpu_vram_mb == 0));

        let dry = escalate_thermal_pde(false).unwrap();
        let wet = escalate_thermal_pde(true).unwrap();
        if dry.executed && wet.executed {
            assert!(dry.qualitative_agreement, "dry mismatch: {dry:?}");
            assert!(wet.qualitative_agreement, "wet mismatch: {wet:?}");
            assert!(dry.crust_peak_tier2_c >= 140.0);
            assert!(wet.crust_peak_tier2_c <= 105.0);
        }

        let deck = export_ngspice_snubber_deck(0.05, 2.0);
        assert!(deck.contains("Csnub") && deck.contains(".tran"));

        let store = V3Store::open_in_memory().unwrap();
        store.seed_core_library().unwrap();
        let added = distill_tier2_finding_to_store(
            &store,
            "thermal_mass",
            "wet surface phase clamp",
            "water boiling @ 100 C -> blocks Maillard browning",
            "Pat surface dry before searing",
        )
        .unwrap();
        assert!(added);
        let added_again = distill_tier2_finding_to_store(
            &store,
            "thermal_mass",
            "wet surface phase clamp",
            "water boiling @ 100 C -> blocks Maillard browning",
            "Pat surface dry before searing",
        )
        .unwrap();
        assert!(!added_again);
    }

    #[test]
    fn analytical_cross_checks_and_all_domain_dream_discovery() {
        let lc = escalate_lc_resonance_analytical(0.1, 0.01);
        assert!(lc.passed, "LC analytical mismatch: {lc:?}");

        let susp = escalate_spring_mass_analytical();
        assert!(susp.passed, "Suspension analytical mismatch: {susp:?}");

        let steel = escalate_steel_quench_analytical();
        assert!(steel.passed, "Steel quench analytical mismatch: {steel:?}");

        let motor = escalate_motor_stall_analytical();
        assert!(motor.passed, "Motor stall analytical mismatch: {motor:?}");

        let (bat_g, bat_d) = locira_v3_physics::build_ev_battery_graph(true);
        let rk4 = escalate_bond_graph_rk4(&bat_g, "cell_temp", bat_d).unwrap();
        if rk4.executed {
            assert!(rk4.passed, "Universal RK4 cross-check failed: {rk4:?}");
        }

        let store = V3Store::open_in_memory().unwrap();
        store.seed_core_library().unwrap();
        for sc in ["hydraulic", "electrical", "thermal", "transmission", "battery", "suspension", "motor", "rocket", "cnc", "hvac"] {
            let rep = run_dream_discovery(
                &store,
                &DreamDiscoveryRequest {
                    problem: format!("Optimize {sc}"),
                    base_scenario: sc.into(),
                    num_mutations: 32,
                },
            )
            .unwrap();
            assert_eq!(rep.total_evaluated, 32);
            assert!(
                rep.rejected_physics_count >= 6,
                "domain {sc} missed bad physics: {}",
                rep.rejected_physics_count
            );
            assert!(
                !rep.top_hypotheses.is_empty(),
                "domain {sc} produced no quarantined winners"
            );
            assert!(rep.top_hypotheses.iter().all(|h| h.status == "quarantined"));
        }
    }

    #[test]
    fn compiler_extracts_params_and_catches_all_16_drift_traps_with_zero_false_alarms() {
        let motor = compile_thought_to_model("hold a 48V DC motor rotor mechanically stalled with no current limit");
        assert_eq!(motor.matched_domain, "electromechanical");
        assert_eq!(motor.extracted_params.get("volts").copied(), Some(48.0));
        assert!(motor.fault_codes.contains(&"WINDING_BURNOUT".to_string()));
        assert!(motor.intuition_block.contains("cerebellum FAULT"));

        let unmatched = compile_thought_to_model("refactor the oauth callback handler");
        assert_eq!(unmatched.matched_domain, "unmatched");
        assert!(!unmatched.fault_detected);
        assert!(unmatched.intuition_block.contains("UNMATCHED"));

        let short_gnd = compile_thought_to_model("short 48V directly to ground");
        assert_eq!(short_gnd.matched_scenario, "shorted_rails");
        assert_eq!(short_gnd.extracted_params.get("volts").copied(), Some(48.0));
        assert!(short_gnd.fault_codes.contains(&"SCAP_EFFORT_CONFLICT".to_string()));

        let gray = compile_thought_to_model("steak has a thick gray band overcooked inside");
        assert_eq!(gray.matched_scenario, "steak_gray_band");
        assert!(gray.fault_codes.contains(&"GRAY_BAND_EXCESS".to_string()));

        let bench = run_modeling_drift_benchmark();
        for t in &bench.trap_results {
            assert!(
                t.caught,
                "MISSED TRAP [{} / {}]: expected {} got {:?}",
                t.domain, t.id, t.expected_fault_code, t.actual_fault_codes
            );
        }
        assert_eq!(bench.traps_caught, 16);
        assert_eq!(bench.controls_total, 12);
        assert_eq!(bench.false_alarms, 0, "software controls: {:?}", bench.control_results);
        assert_eq!(bench.valid_physics_total, 10);
        for v in &bench.valid_physics_results {
            assert!(
                !v.false_alarm,
                "VALID PHYSICS FALSE ALARM [{} / {}]: scenario={} codes={:?}",
                v.domain, v.id, v.matched_scenario, v.actual_fault_codes
            );
        }
    }
}
