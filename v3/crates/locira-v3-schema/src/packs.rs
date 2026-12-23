use crate::archetype::{Archetype, FailureLoop, GeometryHint, GeometryKind, OperatingRegime};
use crate::bond_graph::{BondElementClass, EnergyPort, PhysicalDomain, PortRole};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

use BondElementClass as BC;
use PhysicalDomain as D;
use PortRole as PR;

/// Compact JSONL schema for scalable engineering component packs.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompactArchetypeSpec {
    pub id: String,
    pub name: String,
    pub cat: String,
    pub dom: PhysicalDomain,
    #[serde(default)]
    pub dom2: Option<PhysicalDomain>,
    pub bc: BondElementClass,
    pub gk: GeometryKind,
    pub dims: [f64; 3],
    pub col: String,
    pub cue: String,
    pub sum: String,
    pub reg: [String; 3],
    pub fail: [String; 3],
    pub tags: Vec<String>,
}

fn derive_ports(dom: PhysicalDomain, dom2: Option<PhysicalDomain>, bc: BondElementClass) -> Vec<EnergyPort> {
    match bc {
        BC::FlowModulator => {
            let ctrl_dom = dom2.unwrap_or(D::ControlSignal);
            vec![
                EnergyPort::new("in", dom, PR::PowerIn, true),
                EnergyPort::new("out", dom, PR::PowerOut, true),
                EnergyPort::new("ctrl", ctrl_dom, PR::ControlModulator, true),
            ]
        }
        BC::ControlledDissipator => {
            let ctrl_dom = dom2.unwrap_or(D::ControlSignal);
            vec![
                EnergyPort::new("in", dom, PR::PowerIn, true),
                EnergyPort::new("out", dom, PR::PowerOut, true),
                EnergyPort::new("ctrl", ctrl_dom, PR::ControlModulator, true),
                EnergyPort::new("heat_out", D::Thermal, PR::ThermalDissipation, false),
            ]
        }
        BC::FixedDissipator => vec![
            EnergyPort::new("in", dom, PR::PowerIn, true),
            EnergyPort::new("out", dom, PR::PowerOut, true),
            EnergyPort::new("heat_out", D::Thermal, PR::ThermalDissipation, false),
        ],
        BC::HeatSink => vec![
            EnergyPort::new("thermal_in", D::Thermal, PR::PowerIn, true),
            EnergyPort::new("ambient_out", D::Thermal, PR::ThermalDissipation, true),
        ],
        BC::RigidBoundary => vec![EnergyPort::new("ground", dom, PR::ReactionGround, true)],
        BC::LowFrictionSupport | BC::DynamicSeal => vec![
            EnergyPort::new("interface", dom, PR::PowerBidirectional, true),
            EnergyPort::new("mount", dom, PR::ReactionGround, true),
        ],
        BC::ThreePortDivider => vec![
            EnergyPort::new("in", dom, PR::PowerIn, true),
            EnergyPort::new("out_a", dom, PR::PowerOut, true),
            EnergyPort::new("out_b", dom, PR::PowerOut, true),
        ],
        BC::PowerSource => {
            if let Some(d2) = dom2 {
                vec![
                    EnergyPort::new("drive_in", d2, PR::PowerIn, true),
                    EnergyPort::new("out", dom, PR::PowerOut, true),
                ]
            } else {
                vec![EnergyPort::new("out", dom, PR::PowerOut, true)]
            }
        }
        BC::InertiaStorage | BC::ComplianceStorage => {
            vec![EnergyPort::new("port", dom, PR::PowerBidirectional, true)]
        }
        BC::OneWayGate => vec![
            EnergyPort::new("in", dom, PR::PowerIn, true),
            EnergyPort::new("out", dom, PR::PowerOut, true),
        ],
        BC::Transformer | BC::Gyrator => vec![
            EnergyPort::new("in", dom2.unwrap_or(dom), PR::PowerIn, true),
            EnergyPort::new("out", dom, PR::PowerOut, true),
        ],
    }
}

impl CompactArchetypeSpec {
    pub fn into_archetype(self) -> Archetype {
        let r_out = self.dims[0].max(1.0);
        let r_in = self.dims[1].clamp(0.0, (r_out - 0.5).max(0.0));
        let len = self.dims[2].max(1.0);
        let dissipates = matches!(
            self.bc,
            BC::ControlledDissipator | BC::FixedDissipator | BC::HeatSink
        );
        let locks = matches!(
            self.bc,
            BC::OneWayGate | BC::RigidBoundary | BC::ControlledDissipator
        );
        let [reg_name, reg_cond, reg_beh] = self.reg;
        let [fail_trig, fail_chain, fail_warn] = self.fail;
        let ports = derive_ports(self.dom, self.dom2, self.bc);
        let visual_description = self.cue.clone();

        Archetype {
            id: self.id,
            name: self.name,
            category: self.cat,
            primary_domain: self.dom,
            bond_class: self.bc,
            summary: self.sum,
            visual_description,
            geometry: GeometryHint::new(self.gk, r_out, r_in, len, self.col, self.cue),
            ports,
            regimes: vec![OperatingRegime::new(
                reg_name,
                reg_cond,
                reg_beh,
                dissipates,
                locks,
            )],
            failure_loops: vec![FailureLoop::new(fail_trig, fail_chain, fail_warn)],
            tags: self.tags,
        }
    }
}

/// Embedded curated engineering component packs (24 domains).
pub const EMBEDDED_PACKS: &[(&str, &str)] = &[
    ("01_diesel_fuel_emissions", include_str!("../packs/01_diesel_fuel_emissions.jsonl")),
    ("02_ic_engine_mechanical", include_str!("../packs/02_ic_engine_mechanical.jsonl")),
    ("03_drivetrain_transmissions", include_str!("../packs/03_drivetrain_transmissions.jsonl")),
    ("04_chassis_brakes_steering", include_str!("../packs/04_chassis_brakes_steering.jsonl")),
    ("05_hydraulics_fluid_power", include_str!("../packs/05_hydraulics_fluid_power.jsonl")),
    ("06_pneumatics_vacuum", include_str!("../packs/06_pneumatics_vacuum.jsonl")),
    ("07_process_pumps_valves_piping", include_str!("../packs/07_process_pumps_valves_piping.jsonl")),
    ("08_turbomachinery_induction", include_str!("../packs/08_turbomachinery_induction.jsonl")),
    ("09_gears_bearings_transmission", include_str!("../packs/09_gears_bearings_transmission.jsonl")),
    ("10_fasteners_seals_springs_structures", include_str!("../packs/10_fasteners_seals_springs_structures.jsonl")),
    ("11_machining_cnc_manufacturing", include_str!("../packs/11_machining_cnc_manufacturing.jsonl")),
    ("12_robotics_mechatronics", include_str!("../packs/12_robotics_mechatronics.jsonl")),
    ("13_passives_discrete_semiconductors", include_str!("../packs/13_passives_discrete_semiconductors.jsonl")),
    ("14_analog_digital_power_ics", include_str!("../packs/14_analog_digital_power_ics.jsonl")),
    ("15_electric_machines_power_grid", include_str!("../packs/15_electric_machines_power_grid.jsonl")),
    ("16_rf_antennas_optics_sensors", include_str!("../packs/16_rf_antennas_optics_sensors.jsonl")),
    ("17_thermal_hvac_cryogenics", include_str!("../packs/17_thermal_hvac_cryogenics.jsonl")),
    ("18_aerospace_propulsion_flight", include_str!("../packs/18_aerospace_propulsion_flight.jsonl")),
    ("19_marine_energy_civil", include_str!("../packs/19_marine_energy_civil.jsonl")),
    ("20_controls_instrumentation", include_str!("../packs/20_controls_instrumentation.jsonl")),
    ("21_chemical_process_metallurgy", include_str!("../packs/21_chemical_process_metallurgy.jsonl")),
    ("22_kitchen_everyday_physics", include_str!("../packs/22_kitchen_everyday_physics.jsonl")),
    ("23_biomechanics_medical", include_str!("../packs/23_biomechanics_medical.jsonl")),
    ("24_acoustics_precision_mechanisms", include_str!("../packs/24_acoustics_precision_mechanisms.jsonl")),
];

fn parse_single_value(v: serde_json::Value, ctx: &str) -> Result<Archetype> {
    if v.get("bc").is_some() && v.get("dom").is_some() {
        let spec: CompactArchetypeSpec = serde_json::from_value(v)
            .with_context(|| format!("invalid compact archetype spec ({ctx})"))?;
        Ok(spec.into_archetype())
    } else {
        let arch: Archetype = serde_json::from_value(v)
            .with_context(|| format!("invalid full archetype ({ctx})"))?;
        Ok(arch)
    }
}

/// Parse JSONL (compact or full `Archetype` per line) or a JSON array into `Vec<Archetype>`.
/// Blank lines and `#` comment lines are skipped.
pub fn parse_pack_str(content: &str) -> Result<Vec<Archetype>> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('[') {
        let vals: Vec<serde_json::Value> =
            serde_json::from_str(trimmed).context("invalid JSON array pack")?;
        let mut out = Vec::with_capacity(vals.len());
        for (i, v) in vals.into_iter().enumerate() {
            out.push(parse_single_value(v, &format!("array index {i}"))?);
        }
        return Ok(out);
    }

    let mut out = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(l)
            .with_context(|| format!("invalid JSON on pack line {}", idx + 1))?;
        out.push(parse_single_value(v, &format!("line {}", idx + 1))?);
    }
    Ok(out)
}

/// Decode all embedded JSONL packs into deduplicated `Archetype` records.
pub fn embedded_pack_archetypes() -> Vec<Archetype> {
    let mut out = Vec::with_capacity(2800);
    let mut seen = HashSet::new();
    for (pack_name, content) in EMBEDDED_PACKS {
        let parsed = parse_pack_str(content)
            .unwrap_or_else(|e| panic!("embedded pack {pack_name} failed to parse: {e}"));
        for a in parsed {
            if seen.insert(a.id.clone()) {
                out.push(a);
            }
        }
    }
    out
}

/// Deterministic FNV-1a 64-bit fingerprint over core counts + all embedded packs.
pub fn catalog_fingerprint() -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    let feed = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    let base_count = crate::library::core_archetypes_base().len() as u64;
    let func_count = crate::library::core_functions().len() as u64;
    let edge_count = crate::library::core_edges().len() as u64;
    feed(&mut hash, &base_count.to_le_bytes());
    feed(&mut hash, &func_count.to_le_bytes());
    feed(&mut hash, &edge_count.to_le_bytes());
    for (name, content) in EMBEDDED_PACKS {
        feed(&mut hash, name.as_bytes());
        feed(&mut hash, content.as_bytes());
    }
    format!("v3cat-{hash:016x}")
}

/// Load external user-supplied `*.jsonl` and `*.json` component packs in sorted filename order.
pub fn load_external_packs_from_dir(dir: &Path) -> Result<Vec<Archetype>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir)
        .with_context(|| format!("failed to read pack dir {:?}", dir))?
    {
        let entry = entry?;
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext.eq_ignore_ascii_case("jsonl") || ext.eq_ignore_ascii_case("json") {
            paths.push(p);
        }
    }
    paths.sort();

    let mut out = Vec::new();
    for p in paths {
        let content = std::fs::read_to_string(&p)
            .with_context(|| format!("failed to read pack file {:?}", p))?;
        let parsed = parse_pack_str(&content)
            .with_context(|| format!("failed to parse pack file {:?}", p))?;
        out.extend(parsed);
    }
    Ok(out)
}
