use locira_v3_schema::PhysicalDomain;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis3D {
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pose3D {
    /// Center position in mm.
    pub center: [f64; 3],
    pub axis: Axis3D,
}

impl Pose3D {
    pub fn coaxial_x(x_mm: f64) -> Self {
        Self {
            center: [x_mm, 0.0, 0.0],
            axis: Axis3D::X,
        }
    }

    pub fn offset_xy(x_mm: f64, y_mm: f64) -> Self {
        Self {
            center: [x_mm, y_mm, 0.0],
            axis: Axis3D::X,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartDimensions {
    pub length_mm: f64,
    pub outer_radius_mm: f64,
    pub inner_radius_mm: f64,
    pub teeth: Option<u32>,
    pub plate_count: Option<u32>,
    pub width_mm: Option<f64>,
    pub height_mm: Option<f64>,
}

impl PartDimensions {
    pub fn cylinder(length_mm: f64, outer_radius_mm: f64) -> Self {
        Self {
            length_mm,
            outer_radius_mm,
            inner_radius_mm: 0.0,
            teeth: None,
            plate_count: None,
            width_mm: None,
            height_mm: None,
        }
    }

    pub fn hollow(length_mm: f64, outer_radius_mm: f64, inner_radius_mm: f64) -> Self {
        Self {
            length_mm,
            outer_radius_mm,
            inner_radius_mm,
            teeth: None,
            plate_count: None,
            width_mm: None,
            height_mm: None,
        }
    }

    pub fn gear(length_mm: f64, outer_radius_mm: f64, inner_radius_mm: f64, teeth: u32) -> Self {
        Self {
            length_mm,
            outer_radius_mm,
            inner_radius_mm,
            teeth: Some(teeth),
            plate_count: None,
            width_mm: None,
            height_mm: None,
        }
    }

    pub fn clutch_pack(
        length_mm: f64,
        outer_radius_mm: f64,
        inner_radius_mm: f64,
        plate_count: u32,
    ) -> Self {
        Self {
            length_mm,
            outer_radius_mm,
            inner_radius_mm,
            teeth: None,
            plate_count: Some(plate_count),
            width_mm: None,
            height_mm: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartInstance {
    pub id: String,
    pub name: String,
    pub archetype_id: String,
    pub domain: PhysicalDomain,
    pub pose: Pose3D,
    pub dims: PartDimensions,
    pub grounded: bool,
    pub contains_fluid: bool,
    pub is_external_port: bool,
    pub driven_omega_rad_s: Option<f64>,
    pub driven_torque_nm: Option<f64>,
    pub is_output: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClutchState {
    Open,
    Slipping,
    Locked,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CouplingKind {
    RigidLock,
    ExternalGearMesh { teeth_a: u32, teeth_b: u32 },
    InternalGearMesh { teeth_a: u32, teeth_b: u32 },
    ClutchElement {
        state: ClutchState,
        mu: f64,
        friction_faces: u32,
        eff_radius_m: f64,
        clamp_force_n: f64,
    },
    BearingSupport,
    DynamicSeal,
    Actuates,
    DissipatesHeatTo,
    SuppliesFluidTo,
    ReactsToHousing,
}

impl CouplingKind {
    pub fn max_clutch_torque_nm(&self) -> Option<f64> {
        match self {
            Self::ClutchElement {
                mu,
                friction_faces,
                eff_radius_m,
                clamp_force_n,
                ..
            } => Some(mu * (*friction_faces as f64) * eff_radius_m * clamp_force_n),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortConnection {
    pub id: String,
    pub from_part: String,
    pub to_part: String,
    pub kind: CouplingKind,
}

impl PortConnection {
    pub fn new(
        id: impl Into<String>,
        from_part: impl Into<String>,
        to_part: impl Into<String>,
        kind: CouplingKind,
    ) -> Self {
        Self {
            id: id.into(),
            from_part: from_part.into(),
            to_part: to_part.into(),
            kind,
        }
    }
}

/// Epicyclic Willis constraint: Zs * ws + Zr * wr = (Zs + Zr) * wc.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetaryConstraint {
    pub id: String,
    pub sun_id: String,
    pub carrier_id: String,
    pub ring_id: String,
    pub z_sun: u32,
    pub z_ring: u32,
}

/// Live Parietal Cortex Mental Model Graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MentalModel {
    pub id: String,
    pub name: String,
    pub description: String,
    pub parts: Vec<PartInstance>,
    pub connections: Vec<PortConnection>,
    pub planetary_sets: Vec<PlanetaryConstraint>,
}

impl MentalModel {
    pub fn find_part(&self, id: &str) -> Option<&PartInstance> {
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn find_part_mut(&mut self, id: &str) -> Option<&mut PartInstance> {
        self.parts.iter_mut().find(|p| p.id == id)
    }
}
