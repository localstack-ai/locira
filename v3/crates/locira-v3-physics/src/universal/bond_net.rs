use crate::constraints::ViolationSeverity;
use locira_v3_schema::PhysicalDomain;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClampDirection {
    /// Pins effort <= threshold_effort (e.g. water boiling at 100 C, relief valve, Zener).
    UpperCeiling,
    /// Pins effort >= threshold_effort.
    LowerFloor,
    /// Blocks reverse flow across connected bond (diode, sprag clutch, check valve).
    OneWayForward,
}

fn default_gy_r() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ElementKind {
    EffortSource { effort: f64 },
    FlowSource { flow: f64 },
    Inertia {
        inertia: f64,
        initial_flow: f64,
        #[serde(default)]
        viscous_drag: f64,
    },
    Compliance { capacitance: f64, initial_effort: f64 },
    Resistor {
        resistance: f64,
        /// Optional thermal Compliance node ID receiving dissipated power Q = dE^2 / R.
        thermal_target: Option<String>,
    },
    Transformer { ratio: f64 },
    Gyrator {
        modulus: f64,
        #[serde(default = "default_gy_r")]
        internal_resistance: f64,
        #[serde(default)]
        thermal_target: Option<String>,
    },
    ThresholdClamp {
        threshold_effort: f64,
        /// Finite latent reservoir (e.g., Joules for water vaporization). >= 1e15 acts as permanent relief clamp.
        latent_reservoir: f64,
        direction: ClampDirection,
        triggered_label: String,
    },
    ThresholdSensor {
        threshold_effort: f64,
        direction_above: bool,
        label: String,
        severity_on_hit: ViolationSeverity,
    },
    Junction0,
    Junction1,
    Ground { reference_effort: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BondNode {
    pub id: String,
    pub name: String,
    pub domain: PhysicalDomain,
    pub kind: ElementKind,
}

impl BondNode {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        domain: PhysicalDomain,
        kind: ElementKind,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            domain,
            kind,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BondEdge {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    pub domain: PhysicalDomain,
}

impl BondEdge {
    pub fn new(
        id: impl Into<String>,
        from_node: impl Into<String>,
        to_node: impl Into<String>,
        domain: PhysicalDomain,
    ) -> Self {
        Self {
            id: id.into(),
            from_node: from_node.into(),
            to_node: to_node.into(),
            domain,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum EventAction {
    RemoveSource,
    SetEffort { effort: f64 },
    SetFlow { flow: f64 },
    SetResistance { resistance: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledEvent {
    pub at_s: f64,
    pub target_node: String,
    pub action: EventAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialLayerHint {
    pub node_id: String,
    pub label: String,
    pub thickness_mm: f64,
    pub width_mm: f64,
    pub base_color_hex: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BondGraph {
    pub id: String,
    pub name: String,
    pub description: String,
    pub nodes: Vec<BondNode>,
    pub bonds: Vec<BondEdge>,
    #[serde(default)]
    pub events: Vec<ScheduledEvent>,
    #[serde(default)]
    pub spatial_layers: Vec<SpatialLayerHint>,
}

impl BondGraph {
    pub fn find_node(&self, id: &str) -> Option<&BondNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn find_node_mut(&mut self, id: &str) -> Option<&mut BondNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }
}
