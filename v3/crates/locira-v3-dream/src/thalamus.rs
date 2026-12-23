use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThalamusScanInput {
    pub clause: String,
    #[serde(default)]
    pub recent_verbs: Vec<String>,
    #[serde(default)]
    pub active_model_checked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThalamusSignal {
    pub fire: bool,
    pub rho: f64,
    pub reason: String,
    pub recommended_verb: Option<String>,
    pub intuition_block: Option<String>,
    pub latency_us: u64,
}

/// Whole-word / phrase ASCII token-boundary matcher so software terms like
/// "expand", "sidebar", "toolbar", "bandwidth", "OnceCell", "Spring Boot",
/// "guardrail", "shortcut", "keybinding", "mutex deadlock", "sealed trait",
/// and "wheat" never trigger false physical-risk matches.
pub fn contains_whole_term(haystack_low: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let hb = haystack_low.as_bytes();
    let nb = needle.as_bytes();
    let mut start = 0usize;
    while let Some(rel) = haystack_low[start..].find(needle) {
        let idx = start + rel;
        let end = idx + nb.len();
        let left_ok = idx == 0 || !hb[idx - 1].is_ascii_alphanumeric();
        let right_ok = end == hb.len() || !hb[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = idx + 1;
        if start >= hb.len() {
            break;
        }
    }
    false
}

const PHYSICAL_TERMS: &[&str] = &[
    // Drivetrain & mechanics
    "gear", "gears", "gearbox", "planetary", "transmission", "clutch", "clutches",
    "brake band", "shaft", "shafts", "bearing", "bearings", "lip seal", "oil seal",
    "torque", "gear ratio", "rpm", "omega", "carrier", "ring gear", "sun gear",
    "mesh", "meshing", "clearance", "housing", "bind-up", "bind up", "slip", "slipping",
    // Diesel / HEUI / IC Engine
    "heui", "injector", "diesel", "intensifier", "plunger", "poppet", "solenoid",
    "needle valve", "common rail", "icp", "hpop", "turbocharger", "crankshaft", "camshaft",
    // Culinary & thermal / metallurgy / machining / aerospace
    "steak", "ribeye", "sear", "skillet", "cast iron", "thin pan", "maillard", "boil",
    "boiling", "steam", "steaming", "carryover", "quench", "steel", "4140", "martensite",
    "coolant", "heatsink", "overheat", "melt", "vapor lock", "vapor-lock", "endmill",
    "carbide", "nozzle", "rocket", "hvac", "insulation", "shed", "thermal", "heat",
    "temperature",
    // EV battery & electronics
    "battery", "li-ion", "battery cell", "voltage", "volt", "power rail", "voltage rail",
    "current", "esr", "mosfet", "diode", "inductor", "capacitor", "lc tank", "resonance",
    "motor", "rotor", "stall", "stalled", "winding", "short circuit", "shorted", "snubber",
    // Hydraulics & physiology
    "hydraulic", "piston", "valve", "check valve", "relief valve", "accumulator", "pump",
    "backflow", "pressure", "bar", "tank", "aorta", "blood pressure", "mmhg",
    // Suspension & adversarial laws
    "shock absorber", "damper", "coil spring", "suspension", "rebound",
    "perpetual", "free energy", "negative resistance", "negative friction",
    // RF, Antennas & Broad Electronics
    "antenna", "dipole", "inverted-v", "balun", "swr", "vswr", "feedline",
    "feedpoint", "coax", "coaxial", "waveguide", "yagi", "transceiver",
    "reactance", "impedance", "mhz", "khz", "ghz", "rf", "inductance",
    "capacitance", "transformer", "igbt", "transistor", "op-amp", "resistor",
    // Broad Mechanical, Aero & Thermal
    "turbine", "compressor", "impeller", "cryocooler", "stirling",
    "heat exchanger", "spindle", "ball screw", "harmonic drive", "escapement",
    "propeller", "thruster", "aerospike", "turbopump", "caliper", "differential",
    "flywheel", "sprag", "synchronizer", "manifold", "wastegate", "intercooler",
];

const GUESS_MARKERS: &[&str] = &[
    "probably", "maybe", "somehow", "i think", "i guess", "should fit", "fits inside",
    "both clutches", "same time", "simultaneous", "simultaneously", "roughly", "assume", "assuming", "must be around",
    "spins the same", "free to spin", "still work", "without", "no cooler", "no diode",
    "no check valve", "no coolant", "remove shock", "dry cut", "slowly air", "stiff",
    "stalled", "blocked", "vapor-lock", "vapor lock", "wet", "thin pan", "thin metal",
    "free energy", "negative friction", "stays cool", "holds pressure", "lowers systolic",
];

const DEDUCE_MARKERS: &[&str] = &[
    "inside the case", "just a case", "what's inside", "what is inside",
    "parts needed", "components needed", "input and output shaft",
];

/// Return unique unambiguous physical terms matched in `text` (whole-word boundaries).
pub fn extract_matched_physical_terms(text: &str) -> Vec<&'static str> {
    let low = text.to_ascii_lowercase();
    let mut out = Vec::new();
    for &t in PHYSICAL_TERMS {
        if contains_whole_term(&low, t) && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Pure-Rust zero-VRAM CPU Thalamus gate across all 12 physical domains.
/// Uses strict token-boundary matching to stay completely silent on software/UI/writing prose.
pub fn scan_clause_for_physical_risk(input: &ThalamusScanInput) -> ThalamusSignal {
    let t0 = Instant::now();
    let low = input.clause.to_ascii_lowercase();

    if input.active_model_checked {
        return ThalamusSignal {
            fire: false,
            rho: 0.25,
            reason: "Active mental model already checked; suppressing duplicate nudge.".into(),
            recommended_verb: None,
            intuition_block: None,
            latency_us: t0.elapsed().as_micros() as u64,
        };
    }

    let phys_hits = PHYSICAL_TERMS.iter().filter(|t| contains_whole_term(&low, t)).count();
    let guess_hits = GUESS_MARKERS.iter().filter(|t| contains_whole_term(&low, t)).count();
    let deduce_hits = DEDUCE_MARKERS.iter().filter(|t| contains_whole_term(&low, t)).count();

    let already_checked = input
        .recent_verbs
        .iter()
        .any(|v| v.contains("check_model") || v.contains("picture") || v.contains("compile"));

    if phys_hits == 0 {
        return ThalamusSignal {
            fire: false,
            rho: 0.0,
            reason: "No physical/mechanical/thermal reasoning cues detected.".into(),
            recommended_verb: None,
            intuition_block: None,
            latency_us: t0.elapsed().as_micros() as u64,
        };
    }

    let mut raw_score = (phys_hits as f64) * 0.28 + (guess_hits as f64) * 0.52 + (deduce_hits as f64) * 0.45;
    if already_checked {
        raw_score *= 0.4;
    }

    let rho = raw_score;
    let fire = rho >= 1.0;

    let recommended_verb = if !fire {
        None
    } else if deduce_hits > 0 {
        Some(format!("[deduce \"{}\"]", input.clause.trim()))
    } else if (contains_whole_term(&low, "fit") || contains_whole_term(&low, "clearance") || contains_whole_term(&low, "housing"))
        && !contains_whole_term(&low, "clutch")
        && !contains_whole_term(&low, "clutches")
    {
        Some("[picture cutaway]".into())
    } else {
        Some(format!("[compile \"{}\"]", input.clause.trim()))
    };

    let intuition_block = recommended_verb.as_ref().map(|verb| {
        format!(
            "<intuition badge=\"[cerebellum rho={rho:.2}]\">Ungrounded physical assumption detected ({phys_hits} physics terms, {guess_hits} risk cues). Verify constraints before committing: emit {verb}.</intuition>"
        )
    });

    ThalamusSignal {
        fire,
        rho,
        reason: if fire {
            format!("Detected physical reasoning with risk score rho={rho:.2} >= 1.0 (phys={phys_hits}, guess={guess_hits}, deduce={deduce_hits}).")
        } else {
            format!("Below interrupt threshold (rho={rho:.2} < 1.0).")
        },
        recommended_verb,
        intuition_block,
        latency_us: t0.elapsed().as_micros() as u64,
    }
}
