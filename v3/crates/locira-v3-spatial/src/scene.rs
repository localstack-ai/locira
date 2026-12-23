use crate::collision::SpatialReport;
use crate::geometry::{Primitive3D, SpatialAssembly};
use locira_v3_physics::{PhysicsCheckReport, ViolationSeverity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenePart {
    pub part_id: String,
    pub name: String,
    pub archetype_id: String,
    pub color_hex: String,
    pub is_housing: bool,
    pub primitive: Primitive3D,
    pub omega_rad_s: f64,
    pub violation_severity: Option<ViolationSeverity>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneSnapshot {
    pub model_id: String,
    pub model_name: String,
    pub camera_distance: f64,
    pub cutaway_default: bool,
    pub parts: Vec<ScenePart>,
}

/// Export a compact Three.js-ready scene snapshot with live spin speeds and fault highlights.
pub fn build_scene_snapshot(
    assembly: &SpatialAssembly,
    physics: Option<&PhysicsCheckReport>,
    spatial: Option<&SpatialReport>,
) -> SceneSnapshot {
    let mut sev_map: BTreeMap<String, ViolationSeverity> = BTreeMap::new();
    let bump = |map: &mut BTreeMap<String, ViolationSeverity>, id: &str, sev: ViolationSeverity| {
        let cur = map.get(id).copied();
        let replace = match (cur, sev) {
            (None, _) => true,
            (Some(ViolationSeverity::Info), ViolationSeverity::Warning | ViolationSeverity::Fatal) => true,
            (Some(ViolationSeverity::Warning), ViolationSeverity::Fatal) => true,
            _ => false,
        };
        if replace {
            map.insert(id.to_string(), sev);
        }
    };

    if let Some(p) = physics {
        for v in &p.violations {
            for pid in &v.parts {
                bump(&mut sev_map, pid, v.severity);
            }
        }
    }
    if let Some(s) = spatial {
        for v in &s.violations {
            for pid in &v.parts {
                bump(&mut sev_map, pid, v.severity);
            }
        }
    }

    let span = (assembly.bounds.max.x - assembly.bounds.min.x)
        .max(assembly.bounds.max.y - assembly.bounds.min.y)
        .max(120.0);

    let parts = assembly
        .parts
        .iter()
        .map(|sp| {
            let omega = physics
                .and_then(|p| p.kinematics.part_omega.get(&sp.part_id).copied())
                .unwrap_or(0.0);
            ScenePart {
                part_id: sp.part_id.clone(),
                name: sp.name.clone(),
                archetype_id: sp.archetype_id.clone(),
                color_hex: sp.color_hex.clone(),
                is_housing: sp.is_housing,
                primitive: sp.primitives[0].clone(),
                omega_rad_s: omega,
                violation_severity: sev_map.get(&sp.part_id).copied(),
            }
        })
        .collect();

    SceneSnapshot {
        model_id: assembly.model_id.clone(),
        model_name: assembly.model_name.clone(),
        camera_distance: span * 1.45,
        cutaway_default: true,
        parts,
    }
}
