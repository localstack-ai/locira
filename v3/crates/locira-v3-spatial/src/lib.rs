pub mod collision;
pub mod geometry;
pub mod render;
pub mod scene;

pub use collision::{
    check_spatial_assembly, SpatialReport, SpatialViolation, SpatialViolationCode,
};
pub use geometry::{
    expand_mental_model_to_3d, Aabb, Primitive3D, SpatialAssembly, SpatialPart, Vec3,
};
pub use render::{render_bond_graph_png, render_cutaway_png, render_isometric_png};
pub use scene::{build_scene_snapshot, ScenePart, SceneSnapshot};
