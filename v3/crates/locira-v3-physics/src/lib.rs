pub mod builder;
pub mod constraints;
pub mod kinematics;
pub mod model;
pub mod universal;

pub use builder::{
    build_automatic_transmission, build_heui_injector, build_hydraulic_press,
    build_manual_parallel_gearbox, build_novel_coaxial_torque_splitter, AutoTransMode, HeuiMode,
};
pub use constraints::{
    check_mental_model, PhysicsCheckReport, PhysicsViolation, ViolationCode, ViolationSeverity,
};
pub use kinematics::{solve_kinematics, DofStatus, KinematicSolution};
pub use model::{
    Axis3D, ClutchState, CouplingKind, MentalModel, PartDimensions, PartInstance,
    PlanetaryConstraint, PortConnection, Pose3D,
};
pub use universal::{
    analyze_scap, audit_exergy, build_cardio_windkessel_graph, build_cnc_tool_thermal_graph,
    build_dc_motor_graph, build_diode_rectifier_graph, build_ev_battery_graph,
    build_floating_dof_fault, build_heui_injector_graph, build_hvac_room_graph,
    build_hydraulic_tank_graph,
    build_lc_tank_graph, build_perpetual_motion_fault, build_rocket_nozzle_graph,
    build_shorted_sources_fault, build_snubber_bond_graph, build_steak_bond_graph,
    build_steel_quench_graph, build_suspension_graph, build_transmission_bond_graph,
    run_12_domain_certification, simulate_bond_graph, BondCausality, BondEdge, BondGraph,
    BondNode, ClampDirection, DomainCheckResult, DomainSuiteReport, ElementKind, EventAction,
    ExergyReport, ExergyViolation, ExergyViolationCode, ScapReport, ScapViolation,
    ScapViolationCode, ScheduledEvent, SimulationTrace, SpatialLayerHint, SteakMode,
    ThresholdHit, TimeSnapshot,
};
