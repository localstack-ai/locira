use crate::bond_graph::{BondElementClass, EnergyPort, PhysicalDomain};
use serde::{Deserialize, Serialize};

/// 14 typed functional, causal, physical, and spatial relations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanismEdgeRel {
    // Abductive / Functional
    RequiresFunction,
    RealizedBy,
    AnalogousTo,
    // Physical / Energy
    CouplesRotation,
    CouplesTranslation,
    ReactsTorqueTo,
    Actuates,
    Seals,
    DissipatesHeatTo,
    SuppliesFluidTo,
    // Spatial
    CoaxialWith,
    ConcentricInside,
    MeshesWith,
    MountedIn,
}

impl MechanismEdgeRel {
    pub const ALL: [Self; 14] = [
        Self::RequiresFunction,
        Self::RealizedBy,
        Self::AnalogousTo,
        Self::CouplesRotation,
        Self::CouplesTranslation,
        Self::ReactsTorqueTo,
        Self::Actuates,
        Self::Seals,
        Self::DissipatesHeatTo,
        Self::SuppliesFluidTo,
        Self::CoaxialWith,
        Self::ConcentricInside,
        Self::MeshesWith,
        Self::MountedIn,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RequiresFunction => "requires_function",
            Self::RealizedBy => "realized_by",
            Self::AnalogousTo => "analogous_to",
            Self::CouplesRotation => "couples_rotation",
            Self::CouplesTranslation => "couples_translation",
            Self::ReactsTorqueTo => "reacts_torque_to",
            Self::Actuates => "actuates",
            Self::Seals => "seals",
            Self::DissipatesHeatTo => "dissipates_heat_to",
            Self::SuppliesFluidTo => "supplies_fluid_to",
            Self::CoaxialWith => "coaxial_with",
            Self::ConcentricInside => "concentric_inside",
            Self::MeshesWith => "meshes_with",
            Self::MountedIn => "mounted_in",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "requires_function" => Some(Self::RequiresFunction),
            "realized_by" => Some(Self::RealizedBy),
            "analogous_to" => Some(Self::AnalogousTo),
            "couples_rotation" => Some(Self::CouplesRotation),
            "couples_translation" => Some(Self::CouplesTranslation),
            "reacts_torque_to" => Some(Self::ReactsTorqueTo),
            "actuates" => Some(Self::Actuates),
            "seals" => Some(Self::Seals),
            "dissipates_heat_to" => Some(Self::DissipatesHeatTo),
            "supplies_fluid_to" => Some(Self::SuppliesFluidTo),
            "coaxial_with" => Some(Self::CoaxialWith),
            "concentric_inside" => Some(Self::ConcentricInside),
            "meshes_with" => Some(Self::MeshesWith),
            "mounted_in" => Some(Self::MountedIn),
            _ => None,
        }
    }
}

/// Coarse parametric 3D proxy family for visuospatial imagery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeometryKind {
    Cylinder,
    HollowCylinder,
    GearDisc,
    PlanetarySet,
    ClutchPackStack,
    HousingShell,
    Box,
    Toroid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeometryHint {
    pub kind: GeometryKind,
    pub default_outer_radius_mm: f64,
    pub default_inner_radius_mm: f64,
    pub default_length_mm: f64,
    pub default_color_hex: String,
    pub visual_cue: String,
}

impl GeometryHint {
    pub fn new(
        kind: GeometryKind,
        default_outer_radius_mm: f64,
        default_inner_radius_mm: f64,
        default_length_mm: f64,
        default_color_hex: impl Into<String>,
        visual_cue: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            default_outer_radius_mm,
            default_inner_radius_mm,
            default_length_mm,
            default_color_hex: default_color_hex.into(),
            visual_cue: visual_cue.into(),
        }
    }
}

/// Qualitative operating regime of a physical component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperatingRegime {
    pub name: String,
    pub condition: String,
    pub behavior_summary: String,
    pub dissipates_energy: bool,
    pub locks_ports: bool,
}

impl OperatingRegime {
    pub fn new(
        name: impl Into<String>,
        condition: impl Into<String>,
        behavior_summary: impl Into<String>,
        dissipates_energy: bool,
        locks_ports: bool,
    ) -> Self {
        Self {
            name: name.into(),
            condition: condition.into(),
            behavior_summary: behavior_summary.into(),
            dissipates_energy,
            locks_ports,
        }
    }
}

/// Known physical failure feedback loop mapped to Amygdala warnings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureLoop {
    pub trigger: String,
    pub chain: String,
    pub amygdala_warning: String,
}

impl FailureLoop {
    pub fn new(
        trigger: impl Into<String>,
        chain: impl Into<String>,
        amygdala_warning: impl Into<String>,
    ) -> Self {
        Self {
            trigger: trigger.into(),
            chain: chain.into(),
            amygdala_warning: amygdala_warning.into(),
        }
    }
}

/// Four-facet mechanistic archetype (Form, Ports, Operating Regimes, Failure Loops).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Archetype {
    pub id: String,
    pub name: String,
    pub category: String,
    pub primary_domain: PhysicalDomain,
    pub bond_class: BondElementClass,
    pub summary: String,
    pub visual_description: String,
    pub geometry: GeometryHint,
    pub ports: Vec<EnergyPort>,
    pub regimes: Vec<OperatingRegime>,
    pub failure_loops: Vec<FailureLoop>,
    pub tags: Vec<String>,
}

/// Abstract functional slot connecting exterior boundary constraints to candidate mechanisms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionNode {
    pub id: String,
    pub name: String,
    pub description: String,
    pub domain: PhysicalDomain,
}

impl FunctionNode {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
        domain: PhysicalDomain,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            domain,
        }
    }
}

/// Directed typed edge connecting functions and archetypes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MechanismEdge {
    pub from_id: String,
    pub to_id: String,
    pub rel: MechanismEdgeRel,
    pub weight: f64,
    pub rationale: String,
}

impl MechanismEdge {
    pub fn new(
        from_id: impl Into<String>,
        to_id: impl Into<String>,
        rel: MechanismEdgeRel,
        weight: f64,
        rationale: impl Into<String>,
    ) -> Self {
        Self {
            from_id: from_id.into(),
            to_id: to_id.into(),
            rel,
            weight,
            rationale: rationale.into(),
        }
    }
}
