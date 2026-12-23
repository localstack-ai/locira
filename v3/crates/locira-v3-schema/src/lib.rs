pub mod abduce;
pub mod archetype;
pub mod bond_graph;
pub mod library;
pub mod library_ext;
pub mod packs;
pub mod store;

pub use abduce::{
    deduce_from_boundaries, parse_boundary_spec, BoundarySpec, DeductionReport, DeductionStep,
    FunctionalSlot,
};
pub use archetype::{
    Archetype, FailureLoop, FunctionNode, GeometryHint, GeometryKind, MechanismEdge,
    MechanismEdgeRel, OperatingRegime,
};
pub use bond_graph::{BondElementClass, EnergyPort, PhysicalDomain, PortRole};
pub use library::{
    core_archetypes, core_archetypes_base, core_base_ids, core_edges, core_functions,
};
pub use packs::{
    catalog_fingerprint, embedded_pack_archetypes, load_external_packs_from_dir, parse_pack_str,
    CompactArchetypeSpec, EMBEDDED_PACKS,
};
pub use store::{ArchetypeStats, StoredAnalogy, StoredHypothesis, V3Store, V3_SCHEMA_SQL};
