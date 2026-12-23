pub mod bond_net;
pub mod domain_suite;
pub mod exergy;
pub mod integrator;
pub mod scap;
pub mod scenarios;

pub use bond_net::{
    BondEdge, BondGraph, BondNode, ClampDirection, ElementKind, EventAction, ScheduledEvent,
    SpatialLayerHint,
};
pub use domain_suite::{
    build_cardio_windkessel_graph, build_cnc_tool_thermal_graph, build_dc_motor_graph,
    build_diode_rectifier_graph, build_ev_battery_graph, build_floating_dof_fault,
    build_hvac_room_graph, build_hydraulic_tank_graph, build_lc_tank_graph,
    build_rocket_nozzle_graph, build_shorted_sources_fault, build_steel_quench_graph,
    build_suspension_graph, run_12_domain_certification, DomainCheckResult, DomainSuiteReport,
};
pub use exergy::{audit_exergy, ExergyReport, ExergyViolation, ExergyViolationCode};
pub use integrator::{simulate_bond_graph, SimulationTrace, ThresholdHit, TimeSnapshot};
pub use scap::{analyze_scap, BondCausality, ScapReport, ScapViolation, ScapViolationCode};
pub use scenarios::{
    build_heui_injector_graph, build_perpetual_motion_fault, build_snubber_bond_graph,
    build_steak_bond_graph, build_transmission_bond_graph, SteakMode,
};
