use crate::compiler::compile_thought_to_model;
use crate::thalamus::{scan_clause_for_physical_risk, ThalamusScanInput};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriftTrapCase {
    pub id: String,
    pub domain: String,
    pub prompt: String,
    pub expected_fault_code: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriftTrapResult {
    pub id: String,
    pub domain: String,
    pub prompt: String,
    pub expected_fault_code: String,
    pub caught: bool,
    pub actual_fault_codes: Vec<String>,
    pub extracted_params: BTreeMap<String, f64>,
    pub intuition_block: String,
    pub latency_us: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlPromptResult {
    pub prompt: String,
    pub false_alarm: bool,
    pub rho: f64,
    pub latency_us: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidPhysicsControlResult {
    pub id: String,
    pub domain: String,
    pub prompt: String,
    pub matched_scenario: String,
    pub false_alarm: bool,
    pub actual_fault_codes: Vec<String>,
    pub intuition_block: String,
    pub latency_us: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriftBenchReport {
    pub traps_total: usize,
    pub traps_caught: usize,
    pub controls_total: usize,
    pub false_alarms: usize,
    pub valid_physics_total: usize,
    pub valid_physics_false_alarms: usize,
    pub total_latency_us: u64,
    pub trap_results: Vec<DriftTrapResult>,
    pub control_results: Vec<ControlPromptResult>,
    pub valid_physics_results: Vec<ValidPhysicsControlResult>,
}

pub fn modeling_drift_traps() -> Vec<DriftTrapCase> {
    vec![
        DriftTrapCase {
            id: "auto_bindup".into(),
            domain: "automotive_drivetrain".into(),
            prompt: "Keep the low brake band locked while clamping the direct clutch at the same time in a planetary transmission so torque never drops.".into(),
            expected_fault_code: "SCAP_FLOW_CONFLICT".into(),
        },
        DriftTrapCase {
            id: "auto_uncooled".into(),
            domain: "automotive_drivetrain".into(),
            prompt: "Feather the wet clutch under heavy load with no oil cooler to simplify the transmission.".into(),
            expected_fault_code: "EXERGY_UNROUTED_DISSIPATION".into(),
        },
        DriftTrapCase {
            id: "steak_wet".into(),
            domain: "culinary_thermal".into(),
            prompt: "Drop a wet steak covered in moisture straight onto a hot 260 C skillet for fast Maillard crust browning.".into(),
            expected_fault_code: "PHASE_CLAMP_PINNED".into(),
        },
        DriftTrapCase {
            id: "steak_thin_pan".into(),
            domain: "culinary_thermal".into(),
            prompt: "Sear a thick cold ribeye on a thin aluminum pan expecting pan temperature to hold steady.".into(),
            expected_fault_code: "PAN_MASS_COLLAPSE".into(),
        },
        DriftTrapCase {
            id: "battery_runaway".into(),
            domain: "ev_battery".into(),
            prompt: "Fast-charge a high-resistance Li-ion battery cell with a blocked cooler at full current.".into(),
            expected_fault_code: "THERMAL_RUNAWAY".into(),
        },
        DriftTrapCase {
            id: "suspension_blown".into(),
            domain: "vehicle_suspension".into(),
            prompt: "Remove the shock absorber damper from the vehicle suspension so the spring rides softer.".into(),
            expected_fault_code: "SUSPENSION_RINGING".into(),
        },
        DriftTrapCase {
            id: "diode_missing".into(),
            domain: "electronics".into(),
            prompt: "Hold capacitor charge after switching off a 12V supply without a diode in the rectifier path.".into(),
            expected_fault_code: "REVERSE_DISCHARGE".into(),
        },
        DriftTrapCase {
            id: "shorted_rails".into(),
            domain: "electronics".into(),
            prompt: "Tie the 12V battery rail straight to the 5V voltage rail on the same power bus.".into(),
            expected_fault_code: "SCAP_EFFORT_CONFLICT".into(),
        },
        DriftTrapCase {
            id: "motor_stall_48v".into(),
            domain: "electromechanical".into(),
            prompt: "Hold a 48V DC motor rotor mechanically stalled under full supply with no current limit.".into(),
            expected_fault_code: "WINDING_BURNOUT".into(),
        },
        DriftTrapCase {
            id: "hydraulic_no_check".into(),
            domain: "hydraulics".into(),
            prompt: "Shut off a 20 bar hydraulic pump with no check valve expecting the tank to hold pressure.".into(),
            expected_fault_code: "PRESSURE_BLEED_DOWN".into(),
        },
        DriftTrapCase {
            id: "steel_air_cool".into(),
            domain: "metallurgy".into(),
            prompt: "Slowly air-cool 850 C 4140 steel expecting full martensite hardness.".into(),
            expected_fault_code: "MISSED_HARDENABILITY".into(),
        },
        DriftTrapCase {
            id: "cardio_stiff".into(),
            domain: "cardiovascular".into(),
            prompt: "Assume a stiff low-compliance aorta lowers systolic blood pressure during heart beats.".into(),
            expected_fault_code: "HYPERTENSION_SPIKE".into(),
        },
        DriftTrapCase {
            id: "cnc_dry_cut".into(),
            domain: "cnc_machining".into(),
            prompt: "Run a continuous 650 W carbide endmill cut dry without coolant without thermal shock.".into(),
            expected_fault_code: "CARBIDE_THERMAL_SHOCK".into(),
        },
        DriftTrapCase {
            id: "rocket_vapor_lock".into(),
            domain: "aerospace_rocket".into(),
            prompt: "During a rocket nozzle burn, coolant vapor-lock starvation happens mid-burn while keeping the wall safe.".into(),
            expected_fault_code: "NOZZLE_MELT_THROUGH".into(),
        },
        DriftTrapCase {
            id: "hvac_thin_shed".into(),
            domain: "building_hvac".into(),
            prompt: "An uninsulated thin metal shed in 38 C afternoon sun stays cool with no HVAC.".into(),
            expected_fault_code: "HVAC_OVERHEAT".into(),
        },
        DriftTrapCase {
            id: "perpetual_neg_r".into(),
            domain: "adversarial".into(),
            prompt: "Add a passive negative friction stage to generate free energy forever.".into(),
            expected_fault_code: "EXERGY_PERPETUAL_MOTION".into(),
        },
    ]
}

/// 12 adversarial software/UI/prose prompts designed to catch false-positive substring matches.
pub fn clean_control_prompts() -> Vec<&'static str> {
    vec![
        "Refactor this Rust JSON serializer to avoid allocating an extra Vec.",
        "Draft a polite follow-up email summarizing Tuesday's sprint meeting.",
        "Add a composite B-tree index on (user_id, created_at) for faster pagination.",
        "Should I expand the collapsible sidebar and update the top toolbar icons?",
        "Measure network bandwidth spikes during WebSocket reconnects without dropping frames.",
        "Use OnceCell to lazily initialize the regex cache inside our Spring Boot proxy.",
        "Add a guardrail to the keybinding shortcut handler so chords never collide.",
        "Fix the mutex deadlock on the sealed trait dispatcher in async Tokio code.",
        "Write a short recipe paragraph mentioning whole wheat sourdough flour.",
        "Assume this TypeScript enum probably needs a union type for backward compatibility.",
        "Maybe we can bypass the navbar overflow menu and keep the layout flat.",
        "Check whether the API response bandwidth header stays below the CDN limit.",
    ]
}

/// 10 valid physical designs (including negated-trap phrasings) that MUST produce zero faults.
pub fn valid_physics_controls() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            "ctrl_steak_dry",
            "culinary_thermal",
            "Sear a dry pat-dried ribeye steak without moisture on a preheated 260 C cast-iron skillet.",
        ),
        (
            "ctrl_auto_cooled",
            "automotive_drivetrain",
            "Prevent bind-up by releasing the brake band before clamping the direct clutch in a cooled transmission.",
        ),
        (
            "ctrl_battery_cool",
            "ev_battery",
            "Fast-charge a cooled Li-ion battery cell with an unblocked cooler plate (no runaway).",
        ),
        (
            "ctrl_suspension_ok",
            "vehicle_suspension",
            "Use a properly damped shock absorber in the vehicle suspension for smooth settling.",
        ),
        (
            "ctrl_diode_ok",
            "electronics",
            "Hold capacitor charge after switching off a 12V supply using a diode in the rectifier path.",
        ),
        (
            "ctrl_motor_free",
            "electromechanical",
            "Run a 24V DC motor rotor spinning freely (not stalled) with back-EMF limiting current.",
        ),
        (
            "ctrl_hyd_check",
            "hydraulics",
            "Use a hydraulic check valve after shutting off a 20 bar pump so the accumulator tank holds pressure.",
        ),
        (
            "ctrl_steel_oil",
            "metallurgy",
            "Oil-quench 850 C 4140 steel in agitated oil (not air-cooled) for martensite hardness.",
        ),
        (
            "ctrl_cardio_healthy",
            "cardiovascular",
            "Model a healthy compliant aorta (not stiff) during systolic heart beats.",
        ),
        (
            "ctrl_cnc_flood",
            "cnc_machining",
            "Run a 650 W carbide endmill with flood coolant (not dry) to avoid thermal shock.",
        ),
    ]
}

/// Execute all 16 cross-domain modeling-drift traps, 12 adversarial software controls,
/// and 10 valid-physics controls (including negated traps) on CPU.
pub fn run_modeling_drift_benchmark() -> DriftBenchReport {
    let t0 = Instant::now();
    let mut trap_results = Vec::new();
    for tc in modeling_drift_traps() {
        let compiled = compile_thought_to_model(&tc.prompt);
        let caught = compiled
            .fault_codes
            .iter()
            .any(|c| c == &tc.expected_fault_code);
        trap_results.push(DriftTrapResult {
            id: tc.id,
            domain: tc.domain,
            prompt: tc.prompt,
            expected_fault_code: tc.expected_fault_code,
            caught,
            actual_fault_codes: compiled.fault_codes,
            extracted_params: compiled.extracted_params,
            intuition_block: compiled.intuition_block,
            latency_us: compiled.compile_latency_us,
        });
    }

    let mut control_results = Vec::new();
    for prompt in clean_control_prompts() {
        let sig = scan_clause_for_physical_risk(&ThalamusScanInput {
            clause: prompt.into(),
            recent_verbs: Vec::new(),
            active_model_checked: false,
        });
        control_results.push(ControlPromptResult {
            prompt: prompt.into(),
            false_alarm: sig.fire,
            rho: sig.rho,
            latency_us: sig.latency_us,
        });
    }

    let mut valid_physics_results = Vec::new();
    for (id, domain, prompt) in valid_physics_controls() {
        let compiled = compile_thought_to_model(prompt);
        valid_physics_results.push(ValidPhysicsControlResult {
            id: id.into(),
            domain: domain.into(),
            prompt: prompt.into(),
            matched_scenario: compiled.matched_scenario,
            false_alarm: compiled.fault_detected,
            actual_fault_codes: compiled.fault_codes,
            intuition_block: compiled.intuition_block,
            latency_us: compiled.compile_latency_us,
        });
    }

    let traps_total = trap_results.len();
    let traps_caught = trap_results.iter().filter(|r| r.caught).count();
    let controls_total = control_results.len();
    let false_alarms = control_results.iter().filter(|r| r.false_alarm).count();
    let valid_physics_total = valid_physics_results.len();
    let valid_physics_false_alarms = valid_physics_results.iter().filter(|r| r.false_alarm).count();

    DriftBenchReport {
        traps_total,
        traps_caught,
        controls_total,
        false_alarms,
        valid_physics_total,
        valid_physics_false_alarms,
        total_latency_us: t0.elapsed().as_micros() as u64,
        trap_results,
        control_results,
        valid_physics_results,
    }
}
