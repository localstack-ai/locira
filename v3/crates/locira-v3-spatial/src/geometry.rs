use locira_v3_physics::{Axis3D, MentalModel, PartInstance};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Primitive3D {
    SolidCylinder {
        center: Vec3,
        axis: Axis3D,
        radius_mm: f64,
        length_mm: f64,
    },
    HollowCylinder {
        center: Vec3,
        axis: Axis3D,
        outer_radius_mm: f64,
        inner_radius_mm: f64,
        length_mm: f64,
    },
    GearDisc {
        center: Vec3,
        axis: Axis3D,
        pitch_radius_mm: f64,
        inner_radius_mm: f64,
        length_mm: f64,
        teeth: u32,
        internal: bool,
    },
    DiscStack {
        center: Vec3,
        axis: Axis3D,
        outer_radius_mm: f64,
        inner_radius_mm: f64,
        length_mm: f64,
        plate_count: u32,
    },
    Box3D {
        center: Vec3,
        size_x: f64,
        size_y: f64,
        size_z: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialPart {
    pub part_id: String,
    pub name: String,
    pub archetype_id: String,
    pub color_hex: String,
    pub primitives: Vec<Primitive3D>,
    pub aabb: Aabb,
    pub is_housing: bool,
    pub is_external_port: bool,
    pub center: Vec3,
    pub axis: Axis3D,
    pub outer_radius_mm: f64,
    pub inner_radius_mm: f64,
    pub length_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialAssembly {
    pub model_id: String,
    pub model_name: String,
    pub parts: Vec<SpatialPart>,
    pub bounds: Aabb,
}

fn color_for_archetype(archetype_id: &str) -> &'static str {
    match archetype_id {
        "rigid_housing" => "#475569",
        "rotating_shaft" => "#cbd5e1",
        "rolling_bearing" | "journal_bearing" => "#3b82f6",
        "lip_seal" => "#10b981",
        "spur_gear" | "helical_gear" => "#60a5fa",
        "internal_ring_gear" => "#64748b",
        "planetary_gearset" => "#38bdf8",
        "wet_clutch_pack" => "#f97316",
        "brake_band" => "#fb7185",
        "hydraulic_piston" => "#22d3ee",
        "hydraulic_pump" => "#0284c7",
        "hydraulic_spool_valve" => "#06b6d4",
        "oil_cooler_heat_exchanger" | "intercooler_charge_air" | "shell_tube_heat_exchanger" | "plate_heat_exchanger" => "#14b8a6",
        "torque_converter" => "#2dd4bf",
        "heui_injector_body" => "#475569",
        "solenoid_poppet_valve" | "solenoid_actuator" => "#38bdf8",
        "intensifier_piston" => "#06b6d4",
        "fuel_plunger" => "#cbd5e1",
        "nozzle_needle_valve" => "#fb7185",
        "multi_hole_spray_tip" => "#f59e0b",
        "inlet_ball_check_valve" | "hydraulic_check_valve" | "pilot_operated_check_valve" => "#10b981",
        "compression_spring" | "leaf_spring" => "#facc15",
        "hp_oil_rail" | "hp_oil_pump" | "crankcase_oil_pump" => "#0284c7",
        "ipr_regulator_valve" | "egr_valve" => "#a855f7",
        "turbo_compressor_wheel" | "refrigeration_evaporator" => "#38bdf8",
        "turbo_turbine_wheel" | "refrigeration_condenser" => "#f97316",
        _ => "#94a3b8",
    }
}

fn part_to_primitive(p: &PartInstance) -> Primitive3D {
    let c = Vec3::new(p.pose.center[0], p.pose.center[1], p.pose.center[2]);
    let d = &p.dims;
    if d.width_mm.is_some() || d.height_mm.is_some() {
        return Primitive3D::Box3D {
            center: c,
            size_x: d.length_mm,
            size_y: d.height_mm.unwrap_or(d.outer_radius_mm * 2.0),
            size_z: d.width_mm.unwrap_or(d.outer_radius_mm * 2.0),
        };
    }
    if let Some(plates) = d.plate_count {
        return Primitive3D::DiscStack {
            center: c,
            axis: p.pose.axis,
            outer_radius_mm: d.outer_radius_mm,
            inner_radius_mm: d.inner_radius_mm,
            length_mm: d.length_mm,
            plate_count: plates.max(2),
        };
    }
    if let Some(teeth) = d.teeth {
        return Primitive3D::GearDisc {
            center: c,
            axis: p.pose.axis,
            pitch_radius_mm: d.outer_radius_mm,
            inner_radius_mm: d.inner_radius_mm,
            length_mm: d.length_mm,
            teeth: teeth.max(6),
            internal: p.archetype_id == "internal_ring_gear",
        };
    }
    if d.inner_radius_mm > 0.1 {
        Primitive3D::HollowCylinder {
            center: c,
            axis: p.pose.axis,
            outer_radius_mm: d.outer_radius_mm,
            inner_radius_mm: d.inner_radius_mm,
            length_mm: d.length_mm,
        }
    } else {
        Primitive3D::SolidCylinder {
            center: c,
            axis: p.pose.axis,
            radius_mm: d.outer_radius_mm,
            length_mm: d.length_mm,
        }
    }
}

fn compute_aabb(p: &PartInstance) -> Aabb {
    let cx = p.pose.center[0];
    let cy = p.pose.center[1];
    let cz = p.pose.center[2];
    if let (Some(h), Some(w)) = (p.dims.height_mm, p.dims.width_mm) {
        return Aabb {
            min: Vec3::new(cx - p.dims.length_mm / 2.0, cy - h / 2.0, cz - w / 2.0),
            max: Vec3::new(cx + p.dims.length_mm / 2.0, cy + h / 2.0, cz + w / 2.0),
        };
    }
    let hl = p.dims.length_mm / 2.0;
    let r = p.dims.outer_radius_mm;
    match p.pose.axis {
        Axis3D::X => Aabb {
            min: Vec3::new(cx - hl, cy - r, cz - r),
            max: Vec3::new(cx + hl, cy + r, cz + r),
        },
        Axis3D::Y => Aabb {
            min: Vec3::new(cx - r, cy - hl, cz - r),
            max: Vec3::new(cx + r, cy + hl, cz + r),
        },
        Axis3D::Z => Aabb {
            min: Vec3::new(cx - r, cy - r, cz - hl),
            max: Vec3::new(cx + r, cy + r, cz + hl),
        },
    }
}

/// Deterministically expand a Parietal MentalModel into coarse parametric 3D proxies.
pub fn expand_mental_model_to_3d(model: &MentalModel) -> SpatialAssembly {
    let mut parts = Vec::with_capacity(model.parts.len());
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut min_z = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut max_z = f64::NEG_INFINITY;

    for p in &model.parts {
        let aabb = compute_aabb(p);
        min_x = min_x.min(aabb.min.x);
        min_y = min_y.min(aabb.min.y);
        min_z = min_z.min(aabb.min.z);
        max_x = max_x.max(aabb.max.x);
        max_y = max_y.max(aabb.max.y);
        max_z = max_z.max(aabb.max.z);

        parts.push(SpatialPart {
            part_id: p.id.clone(),
            name: p.name.clone(),
            archetype_id: p.archetype_id.clone(),
            color_hex: color_for_archetype(&p.archetype_id).to_string(),
            primitives: vec![part_to_primitive(p)],
            aabb,
            is_housing: matches!(
                p.archetype_id.as_str(),
                "rigid_housing" | "heui_injector_body" | "ic_cylinder_liner"
            ),
            is_external_port: p.is_external_port,
            center: Vec3::new(p.pose.center[0], p.pose.center[1], p.pose.center[2]),
            axis: p.pose.axis,
            outer_radius_mm: p.dims.outer_radius_mm,
            inner_radius_mm: p.dims.inner_radius_mm,
            length_mm: p.dims.length_mm,
        });
    }

    if !min_x.is_finite() {
        min_x = -100.0;
        min_y = -100.0;
        min_z = -100.0;
        max_x = 100.0;
        max_y = 100.0;
        max_z = 100.0;
    }

    SpatialAssembly {
        model_id: model.id.clone(),
        model_name: model.name.clone(),
        parts,
        bounds: Aabb {
            min: Vec3::new(min_x, min_y, min_z),
            max: Vec3::new(max_x, max_y, max_z),
        },
    }
}
