use serde::{Deserialize, Serialize};

/// Unified Paynter Bond Graph energy domains.
/// Every domain shares the conjugate `effort * flow = power` grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhysicalDomain {
    MechanicalRotation,
    MechanicalTranslation,
    Hydraulic,
    Pneumatic,
    Electrical,
    Thermal,
    ControlSignal,
}

impl PhysicalDomain {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MechanicalRotation => "mechanical_rotation",
            Self::MechanicalTranslation => "mechanical_translation",
            Self::Hydraulic => "hydraulic",
            Self::Pneumatic => "pneumatic",
            Self::Electrical => "electrical",
            Self::Thermal => "thermal",
            Self::ControlSignal => "control_signal",
        }
    }

    pub fn effort_name(self) -> &'static str {
        match self {
            Self::MechanicalRotation => "torque",
            Self::MechanicalTranslation => "force",
            Self::Hydraulic | Self::Pneumatic => "pressure",
            Self::Electrical => "voltage",
            Self::Thermal => "temperature",
            Self::ControlSignal => "command",
        }
    }

    pub fn effort_unit(self) -> &'static str {
        match self {
            Self::MechanicalRotation => "N*m",
            Self::MechanicalTranslation => "N",
            Self::Hydraulic | Self::Pneumatic => "Pa",
            Self::Electrical => "V",
            Self::Thermal => "K",
            Self::ControlSignal => "norm",
        }
    }

    pub fn flow_name(self) -> &'static str {
        match self {
            Self::MechanicalRotation => "angular_velocity",
            Self::MechanicalTranslation => "velocity",
            Self::Hydraulic | Self::Pneumatic => "flow_rate",
            Self::Electrical => "current",
            Self::Thermal => "heat_flow",
            Self::ControlSignal => "signal_state",
        }
    }

    pub fn flow_unit(self) -> &'static str {
        match self {
            Self::MechanicalRotation => "rad/s",
            Self::MechanicalTranslation => "m/s",
            Self::Hydraulic | Self::Pneumatic => "m^3/s",
            Self::Electrical => "A",
            Self::Thermal => "W",
            Self::ControlSignal => "bool",
        }
    }
}

/// Role played by a physical energy port, independent of domain nouns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortRole {
    PowerIn,
    PowerOut,
    PowerBidirectional,
    ControlModulator,
    ReactionGround,
    ThermalDissipation,
    FluidSupply,
}

impl PortRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PowerIn => "power_in",
            Self::PowerOut => "power_out",
            Self::PowerBidirectional => "power_bidirectional",
            Self::ControlModulator => "control_modulator",
            Self::ReactionGround => "reaction_ground",
            Self::ThermalDissipation => "thermal_dissipation",
            Self::FluidSupply => "fluid_supply",
        }
    }
}

/// Domain-typed conjugate effort/flow interface declared on an Archetype.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnergyPort {
    pub name: String,
    pub domain: PhysicalDomain,
    pub role: PortRole,
    pub effort_var: String,
    pub flow_var: String,
    pub required: bool,
}

impl EnergyPort {
    pub fn new(name: impl Into<String>, domain: PhysicalDomain, role: PortRole, required: bool) -> Self {
        Self {
            name: name.into(),
            domain,
            role,
            effort_var: domain.effort_name().to_string(),
            flow_var: domain.flow_name().to_string(),
            required,
        }
    }
}

/// Domain-agnostic Bond Graph element taxonomy used for analogy & deduction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BondElementClass {
    Transformer,
    Gyrator,
    ControlledDissipator,
    FixedDissipator,
    InertiaStorage,
    ComplianceStorage,
    OneWayGate,
    ThreePortDivider,
    FlowModulator,
    RigidBoundary,
    LowFrictionSupport,
    DynamicSeal,
    PowerSource,
    HeatSink,
}

impl BondElementClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transformer => "transformer",
            Self::Gyrator => "gyrator",
            Self::ControlledDissipator => "controlled_dissipator",
            Self::FixedDissipator => "fixed_dissipator",
            Self::InertiaStorage => "inertia_storage",
            Self::ComplianceStorage => "compliance_storage",
            Self::OneWayGate => "one_way_gate",
            Self::ThreePortDivider => "three_port_divider",
            Self::FlowModulator => "flow_modulator",
            Self::RigidBoundary => "rigid_boundary",
            Self::LowFrictionSupport => "low_friction_support",
            Self::DynamicSeal => "dynamic_seal",
            Self::PowerSource => "power_source",
            Self::HeatSink => "heat_sink",
        }
    }
}
