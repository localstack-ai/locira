use crate::model::{
    ClutchState, CouplingKind, MentalModel, PartDimensions, PartInstance, PlanetaryConstraint,
    PortConnection, Pose3D,
};
use locira_v3_schema::PhysicalDomain;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoTransMode {
    FirstGear,
    DirectDrive,
    Reverse,
    ShiftSlipping,
    BindUpFault,
    FreewheelFault,
    MissingCoolerFault,
    MissingSealBearingFault,
}

fn part(
    id: &str,
    name: &str,
    archetype_id: &str,
    domain: PhysicalDomain,
    pose: Pose3D,
    dims: PartDimensions,
) -> PartInstance {
    PartInstance {
        id: id.into(),
        name: name.into(),
        archetype_id: archetype_id.into(),
        domain,
        pose,
        dims,
        grounded: false,
        contains_fluid: false,
        is_external_port: false,
        driven_omega_rad_s: None,
        driven_torque_nm: None,
        is_output: false,
    }
}

/// Parametric reference automatic transmission (Z_sun = 24, Z_ring = 48 -> 1st = +3.0:1, Direct = +1.0:1, Rev = -2.0:1).
pub fn build_automatic_transmission(mode: AutoTransMode) -> MentalModel {
    let mut housing = part(
        "housing",
        "Aluminum Transmission Case",
        "rigid_housing",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(0.0),
        PartDimensions::hollow(300.0, 130.0, 118.0),
    );
    housing.grounded = true;
    housing.contains_fluid = true;

    let mut input_shaft = part(
        "input_shaft",
        "Input Shaft",
        "rotating_shaft",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(-95.0),
        PartDimensions::cylinder(160.0, 14.0),
    );
    input_shaft.is_external_port = true;
    input_shaft.driven_omega_rad_s = Some(300.0); // ~2865 RPM
    input_shaft.driven_torque_nm = Some(180.0);

    let mut output_shaft = part(
        "output_shaft",
        "Output Shaft",
        "rotating_shaft",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(105.0),
        PartDimensions::cylinder(140.0, 15.0),
    );
    output_shaft.is_external_port = true;
    output_shaft.is_output = true;

    let bearing_in = part(
        "bearing_in",
        "Input Ball Bearing",
        "rolling_bearing",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(-126.0),
        PartDimensions::hollow(18.0, 34.0, 14.5),
    );
    let bearing_out = part(
        "bearing_out",
        "Output Ball Bearing",
        "rolling_bearing",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(126.0),
        PartDimensions::hollow(18.0, 36.0, 15.5),
    );
    let seal_in = part(
        "seal_in",
        "Input Lip Seal",
        "lip_seal",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(-144.0),
        PartDimensions::hollow(10.0, 26.0, 14.2),
    );
    let seal_out = part(
        "seal_out",
        "Output Lip Seal",
        "lip_seal",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(144.0),
        PartDimensions::hollow(10.0, 27.0, 15.2),
    );

    let sun = part(
        "sun_gear",
        "Sun Gear (Z=24)",
        "spur_gear",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(10.0),
        PartDimensions::gear(36.0, 32.0, 14.5, 24),
    );
    let carrier = part(
        "carrier",
        "Planet Carrier",
        "planetary_gearset",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(10.0),
        PartDimensions::hollow(38.0, 62.0, 34.0),
    );
    let ring = part(
        "ring_gear",
        "Internal Ring Gear (Z=48)",
        "internal_ring_gear",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(10.0),
        PartDimensions::gear(40.0, 82.0, 66.0, 48),
    );

    let clutch_pack = part(
        "clutch_direct",
        "Direct Wet Clutch Pack",
        "wet_clutch_pack",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(-48.0),
        PartDimensions::clutch_pack(36.0, 74.0, 36.0, 8),
    );
    let brake_band = part(
        "brake_low",
        "Low/Reverse Reaction Band",
        "brake_band",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(10.0),
        PartDimensions::hollow(34.0, 96.0, 84.0),
    );
    let piston = part(
        "piston_apply",
        "Hydraulic Apply Piston",
        "hydraulic_piston",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(-80.0),
        PartDimensions::hollow(18.0, 72.0, 36.0),
    );
    let cooler = part(
        "atf_cooler",
        "ATF Oil Cooler",
        "oil_cooler_heat_exchanger",
        PhysicalDomain::Thermal,
        Pose3D::offset_xy(0.0, 108.0),
        PartDimensions {
            length_mm: 90.0,
            outer_radius_mm: 7.0,
            inner_radius_mm: 0.0,
            teeth: None,
            plate_count: None,
            width_mm: Some(60.0),
            height_mm: Some(14.0),
        },
    );

    let mut connections = Vec::new();
    let mut parts = vec![
        housing,
        input_shaft,
        output_shaft,
        bearing_in,
        bearing_out,
        seal_in,
        seal_out,
        sun,
        carrier,
        ring,
        clutch_pack,
        brake_band,
        piston,
    ];

    if mode != AutoTransMode::MissingCoolerFault {
        parts.push(cooler);
    }

    // Shafts coupled to planetary members
    connections.push(PortConnection::new("c_in_sun", "input_shaft", "sun_gear", CouplingKind::RigidLock));
    if mode == AutoTransMode::Reverse {
        connections.push(PortConnection::new("c_ring_out", "ring_gear", "output_shaft", CouplingKind::RigidLock));
    } else {
        connections.push(PortConnection::new("c_car_out", "carrier", "output_shaft", CouplingKind::RigidLock));
    }

    // Bearings & seals (omitted in MissingSealBearingFault)
    if mode != AutoTransMode::MissingSealBearingFault {
        connections.push(PortConnection::new("b_in", "input_shaft", "bearing_in", CouplingKind::BearingSupport));
        connections.push(PortConnection::new("b_out", "output_shaft", "bearing_out", CouplingKind::BearingSupport));
        connections.push(PortConnection::new("s_in", "input_shaft", "seal_in", CouplingKind::DynamicSeal));
        connections.push(PortConnection::new("s_out", "output_shaft", "seal_out", CouplingKind::DynamicSeal));
    }

    let (low_state, direct_state) = match mode {
        AutoTransMode::FirstGear | AutoTransMode::MissingSealBearingFault => (ClutchState::Locked, ClutchState::Open),
        AutoTransMode::DirectDrive => (ClutchState::Open, ClutchState::Locked),
        AutoTransMode::Reverse => (ClutchState::Open, ClutchState::Open),
        AutoTransMode::ShiftSlipping | AutoTransMode::MissingCoolerFault => (ClutchState::Open, ClutchState::Slipping),
        AutoTransMode::BindUpFault => (ClutchState::Locked, ClutchState::Locked),
        AutoTransMode::FreewheelFault => (ClutchState::Open, ClutchState::Open),
    };

    // Reaction brake band grounds ring gear (or carrier in Reverse)
    if mode == AutoTransMode::Reverse {
        connections.push(PortConnection::new(
            "rev_carrier_brake",
            "carrier",
            "housing",
            CouplingKind::ClutchElement {
                state: ClutchState::Locked,
                mu: 0.12,
                friction_faces: 4,
                eff_radius_m: 0.075,
                clamp_force_n: 8000.0,
            },
        ));
    } else {
        connections.push(PortConnection::new(
            "low_ring_brake",
            "ring_gear",
            "housing",
            CouplingKind::ClutchElement {
                state: low_state,
                mu: 0.12,
                friction_faces: 4,
                eff_radius_m: 0.085,
                clamp_force_n: 9000.0,
            },
        ));
    }

    // Direct clutch locks sun to ring (yielding 1:1 when engaged)
    connections.push(PortConnection::new(
        "direct_sun_ring_clutch",
        "sun_gear",
        "ring_gear",
        CouplingKind::ClutchElement {
            state: direct_state,
            mu: 0.11,
            friction_faces: 8,
            eff_radius_m: 0.06,
            clamp_force_n: if direct_state == ClutchState::Slipping { 2500.0 } else { 7500.0 },
        },
    ));

    // Hydraulic actuation links
    connections.push(PortConnection::new("act_direct", "piston_apply", "sun_gear", CouplingKind::Actuates));
    connections.push(PortConnection::new("act_low", "piston_apply", "ring_gear", CouplingKind::Actuates));
    connections.push(PortConnection::new("act_rev", "piston_apply", "carrier", CouplingKind::Actuates));
    connections.push(PortConnection::new("react_band", "brake_low", "housing", CouplingKind::ReactsToHousing));

    if mode != AutoTransMode::MissingCoolerFault {
        connections.push(PortConnection::new("cool_direct", "sun_gear", "atf_cooler", CouplingKind::DissipatesHeatTo));
        connections.push(PortConnection::new("cool_band", "brake_low", "atf_cooler", CouplingKind::DissipatesHeatTo));
    }

    // For ShiftSlipping keep ring grounded lightly so output stays determined while direct slips.
    if mode == AutoTransMode::ShiftSlipping || mode == AutoTransMode::MissingCoolerFault {
        connections.push(PortConnection::new(
            "low_hold_during_shift",
            "ring_gear",
            "housing",
            CouplingKind::RigidLock,
        ));
    }

    let label = match mode {
        AutoTransMode::FirstGear => "Automatic Transmission — 1st Gear (+3.0:1)",
        AutoTransMode::DirectDrive => "Automatic Transmission — Direct Drive (+1.0:1)",
        AutoTransMode::Reverse => "Automatic Transmission — Reverse (-2.0:1)",
        AutoTransMode::ShiftSlipping => "Automatic Transmission — 1->2 Shift Slipping",
        AutoTransMode::BindUpFault => "Automatic Transmission — FAULT: Bind-Up Tie-Up",
        AutoTransMode::FreewheelFault => "Automatic Transmission — FAULT: Freewheel",
        AutoTransMode::MissingCoolerFault => "Automatic Transmission — FAULT: Uncooled Slip",
        AutoTransMode::MissingSealBearingFault => "Automatic Transmission — FAULT: Missing Bearing/Seal",
    };

    MentalModel {
        id: format!("auto_trans_{mode:?}").to_lowercase(),
        name: label.into(),
        description: "Coaxial planetary automatic transmission with Z_sun=24, Z_ring=48, hydraulic clutches, bearings, seals, and ATF cooler.".into(),
        parts,
        connections,
        planetary_sets: vec![PlanetaryConstraint {
            id: "ps_main".into(),
            sun_id: "sun_gear".into(),
            carrier_id: "carrier".into(),
            ring_id: "ring_gear".into(),
            z_sun: 24,
            z_ring: 48,
        }],
    }
}

/// Manual parallel-shaft gearbox (2 external meshes flip spin twice -> positive output ratio).
/// Module m = 2.0 mm -> r_in=20, r_c1=40 (d=60), r_c2=24, r_out=36 (d=60). Ratio = (40/20)*(36/24) = +3.0:1.
pub fn build_manual_parallel_gearbox() -> MentalModel {
    let mut housing = part(
        "housing",
        "Manual Gearbox Case",
        "rigid_housing",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(0.0),
        PartDimensions::hollow(260.0, 125.0, 112.0),
    );
    housing.grounded = true;
    housing.contains_fluid = true;

    let mut input_shaft = part(
        "input_shaft",
        "Input Shaft",
        "rotating_shaft",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(-70.0),
        PartDimensions::cylinder(110.0, 12.0),
    );
    input_shaft.is_external_port = true;
    input_shaft.driven_omega_rad_s = Some(300.0);
    input_shaft.driven_torque_nm = Some(150.0);

    let counter_shaft = part(
        "counter_shaft",
        "Countershaft",
        "rotating_shaft",
        PhysicalDomain::MechanicalRotation,
        Pose3D::offset_xy(0.0, -60.0),
        PartDimensions::cylinder(160.0, 12.0),
    );

    let mut output_shaft = part(
        "output_shaft",
        "Output Shaft",
        "rotating_shaft",
        PhysicalDomain::MechanicalRotation,
        Pose3D::coaxial_x(70.0),
        PartDimensions::cylinder(110.0, 12.0),
    );
    output_shaft.is_external_port = true;
    output_shaft.is_output = true;

    let g_in = part("gear_in", "Input Gear (Z=20)", "spur_gear", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-30.0), PartDimensions::gear(24.0, 20.0, 12.2, 20));
    let g_c1 = part("gear_c1", "Counter Drive Gear (Z=40)", "spur_gear", PhysicalDomain::MechanicalRotation, Pose3D::offset_xy(-30.0, -60.0), PartDimensions::gear(24.0, 40.0, 12.2, 40));
    let g_c2 = part("gear_c2", "Counter Output Gear (Z=24)", "spur_gear", PhysicalDomain::MechanicalRotation, Pose3D::offset_xy(35.0, -60.0), PartDimensions::gear(24.0, 24.0, 12.2, 24));
    let g_out = part("gear_out", "Output Gear (Z=36)", "spur_gear", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(35.0), PartDimensions::gear(24.0, 36.0, 12.2, 36));

    let b_in = part("bearing_in", "Input Bearing", "rolling_bearing", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-105.0), PartDimensions::hollow(16.0, 28.0, 12.3));
    let b_out = part("bearing_out", "Output Bearing", "rolling_bearing", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(105.0), PartDimensions::hollow(16.0, 28.0, 12.3));
    let b_cnt = part("bearing_cnt", "Counter Bearing", "rolling_bearing", PhysicalDomain::MechanicalRotation, Pose3D::offset_xy(0.0, -60.0), PartDimensions::hollow(16.0, 26.0, 12.3));
    let s_in = part("seal_in", "Input Lip Seal", "lip_seal", PhysicalDomain::Hydraulic, Pose3D::coaxial_x(-122.0), PartDimensions::hollow(8.0, 22.0, 12.1));
    let s_out = part("seal_out", "Output Lip Seal", "lip_seal", PhysicalDomain::Hydraulic, Pose3D::coaxial_x(122.0), PartDimensions::hollow(8.0, 22.0, 12.1));

    MentalModel {
        id: "manual_parallel_gearbox".into(),
        name: "Manual Parallel-Shaft Gearbox (+3.0:1)".into(),
        description: "Two-mesh countershaft gearbox verifying double sign reversal and exact pitch-circle center distances.".into(),
        parts: vec![housing, input_shaft, counter_shaft, output_shaft, g_in, g_c1, g_c2, g_out, b_in, b_out, b_cnt, s_in, s_out],
        connections: vec![
            PortConnection::new("in_g", "input_shaft", "gear_in", CouplingKind::RigidLock),
            PortConnection::new("mesh_1", "gear_in", "gear_c1", CouplingKind::ExternalGearMesh { teeth_a: 20, teeth_b: 40 }),
            PortConnection::new("c1_shaft", "gear_c1", "counter_shaft", CouplingKind::RigidLock),
            PortConnection::new("c2_shaft", "counter_shaft", "gear_c2", CouplingKind::RigidLock),
            PortConnection::new("mesh_2", "gear_c2", "gear_out", CouplingKind::ExternalGearMesh { teeth_a: 24, teeth_b: 36 }),
            PortConnection::new("out_g", "gear_out", "output_shaft", CouplingKind::RigidLock),
            PortConnection::new("r_cnt", "counter_shaft", "housing", CouplingKind::ReactsToHousing),
            PortConnection::new("b1", "input_shaft", "bearing_in", CouplingKind::BearingSupport),
            PortConnection::new("b2", "output_shaft", "bearing_out", CouplingKind::BearingSupport),
            PortConnection::new("b3", "counter_shaft", "bearing_cnt", CouplingKind::BearingSupport),
            PortConnection::new("s1", "input_shaft", "seal_in", CouplingKind::DynamicSeal),
            PortConnection::new("s2", "output_shaft", "seal_out", CouplingKind::DynamicSeal),
        ],
        planetary_sets: Vec::new(),
    }
}

/// Novel 2-stage coaxial planetary torque splitter (not memorized textbook example!).
/// Stage 1: Zs=20, Zr=60, ring held -> ratio 1 = (20+60)/20 = +4.0.
/// Stage 2: Zs=30, Zr=60, ring held -> ratio 2 = (30+60)/30 = +3.0.
/// Compound ratio = +12.0:1!
pub fn build_novel_coaxial_torque_splitter() -> MentalModel {
    let mut housing = part("housing", "Split-Stage Coaxial Case", "rigid_housing", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(0.0), PartDimensions::hollow(320.0, 128.0, 115.0));
    housing.grounded = true;
    housing.contains_fluid = true;

    let mut input_shaft = part("input_shaft", "Input Shaft", "rotating_shaft", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-105.0), PartDimensions::cylinder(120.0, 14.0));
    input_shaft.is_external_port = true;
    input_shaft.driven_omega_rad_s = Some(600.0);
    input_shaft.driven_torque_nm = Some(80.0);

    let mut output_shaft = part("output_shaft", "Output Shaft", "rotating_shaft", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(122.0), PartDimensions::cylinder(110.0, 18.0));
    output_shaft.is_external_port = true;
    output_shaft.is_output = true;

    let b_in = part("bearing_in", "Input Bearing", "rolling_bearing", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-135.0), PartDimensions::hollow(16.0, 32.0, 14.3));
    let b_out = part("bearing_out", "Output Bearing", "rolling_bearing", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(136.0), PartDimensions::hollow(16.0, 38.0, 18.3));
    let s_in = part("seal_in", "Input Lip Seal", "lip_seal", PhysicalDomain::Hydraulic, Pose3D::coaxial_x(-152.0), PartDimensions::hollow(8.0, 26.0, 14.1));
    let s_out = part("seal_out", "Output Lip Seal", "lip_seal", PhysicalDomain::Hydraulic, Pose3D::coaxial_x(155.0), PartDimensions::hollow(8.0, 30.0, 18.1));

    let s1 = part("sun_1", "Stage 1 Sun (Z=20)", "spur_gear", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-40.0), PartDimensions::gear(30.0, 24.0, 14.2, 20));
    let c1 = part("carrier_1", "Stage 1 Carrier", "planetary_gearset", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-40.0), PartDimensions::hollow(32.0, 56.0, 26.0));
    let r1 = part("ring_1", "Stage 1 Ring (Z=60)", "internal_ring_gear", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-40.0), PartDimensions::gear(32.0, 82.0, 62.0, 60));

    let s2 = part("sun_2", "Stage 2 Sun (Z=30)", "spur_gear", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(45.0), PartDimensions::gear(34.0, 32.0, 16.0, 30));
    let c2 = part("carrier_2", "Stage 2 Carrier", "planetary_gearset", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(45.0), PartDimensions::hollow(36.0, 64.0, 34.0));
    let r2 = part("ring_2", "Stage 2 Ring (Z=60)", "internal_ring_gear", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(45.0), PartDimensions::gear(36.0, 92.0, 68.0, 60));

    MentalModel {
        id: "novel_coaxial_torque_splitter".into(),
        name: "Novel 2-Stage Coaxial Planetary Splitter (+12.0:1)".into(),
        description: "Chained two-stage epicyclic mechanism validating recursive Willis propagation.".into(),
        parts: vec![housing, input_shaft, output_shaft, b_in, b_out, s_in, s_out, s1, c1, r1, s2, c2, r2],
        connections: vec![
            PortConnection::new("in_s1", "input_shaft", "sun_1", CouplingKind::RigidLock),
            PortConnection::new("r1_gnd", "ring_1", "housing", CouplingKind::RigidLock),
            PortConnection::new("c1_s2", "carrier_1", "sun_2", CouplingKind::RigidLock),
            PortConnection::new("r2_gnd", "ring_2", "housing", CouplingKind::RigidLock),
            PortConnection::new("c2_out", "carrier_2", "output_shaft", CouplingKind::RigidLock),
            PortConnection::new("rx1", "ring_1", "housing", CouplingKind::ReactsToHousing),
            PortConnection::new("rx2", "ring_2", "housing", CouplingKind::ReactsToHousing),
            PortConnection::new("bi", "input_shaft", "bearing_in", CouplingKind::BearingSupport),
            PortConnection::new("bo", "output_shaft", "bearing_out", CouplingKind::BearingSupport),
            PortConnection::new("si", "input_shaft", "seal_in", CouplingKind::DynamicSeal),
            PortConnection::new("so", "output_shaft", "seal_out", CouplingKind::DynamicSeal),
        ],
        planetary_sets: vec![
            PlanetaryConstraint { id: "stage_1".into(), sun_id: "sun_1".into(), carrier_id: "carrier_1".into(), ring_id: "ring_1".into(), z_sun: 20, z_ring: 60 },
            PlanetaryConstraint { id: "stage_2".into(), sun_id: "sun_2".into(), carrier_id: "carrier_2".into(), ring_id: "ring_2".into(), z_sun: 30, z_ring: 60 },
        ],
    }
}

/// Cross-domain non-transmission assembly: Hydraulic Press.
pub fn build_hydraulic_press() -> MentalModel {
    let mut frame = part("housing", "Hydraulic Press Frame", "rigid_housing", PhysicalDomain::MechanicalTranslation, Pose3D::coaxial_x(0.0), PartDimensions::hollow(280.0, 120.0, 108.0));
    frame.grounded = true;
    frame.contains_fluid = true;

    let mut motor_shaft = part("input_shaft", "Pump Drive Shaft", "rotating_shaft", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-95.0), PartDimensions::cylinder(80.0, 14.0));
    motor_shaft.is_external_port = true;
    motor_shaft.driven_omega_rad_s = Some(180.0);
    motor_shaft.driven_torque_nm = Some(50.0);

    let b_in = part("bearing_in", "Pump Shaft Bearing", "rolling_bearing", PhysicalDomain::MechanicalRotation, Pose3D::coaxial_x(-110.0), PartDimensions::hollow(16.0, 32.0, 14.3));
    let s_in = part("seal_in", "Pump Shaft Seal", "lip_seal", PhysicalDomain::Hydraulic, Pose3D::coaxial_x(-125.0), PartDimensions::hollow(8.0, 26.0, 14.1));
    let pump = part("hyd_pump", "Gear Pump", "hydraulic_pump", PhysicalDomain::Hydraulic, Pose3D::coaxial_x(-40.0), PartDimensions::hollow(36.0, 56.0, 18.0));
    let valve = part("spool_valve", "Directional Spool Valve", "hydraulic_spool_valve", PhysicalDomain::Hydraulic, Pose3D::offset_xy(6.0, 74.0), PartDimensions::cylinder(44.0, 14.0));
    let mut piston = part("ram_piston", "Main Press Ram", "hydraulic_piston", PhysicalDomain::MechanicalTranslation, Pose3D::coaxial_x(70.0), PartDimensions::cylinder(70.0, 48.0));
    piston.is_output = true;

    MentalModel {
        id: "hydraulic_press".into(),
        name: "Hydraulic Press (Cross-Domain)".into(),
        description: "Non-gearbox reference assembly linking rotary pump drive to linear hydraulic press ram.".into(),
        parts: vec![frame, motor_shaft, b_in, s_in, pump, valve, piston],
        connections: vec![
            PortConnection::new("shaft_pump", "input_shaft", "hyd_pump", CouplingKind::RigidLock),
            PortConnection::new("pump_valve", "hyd_pump", "spool_valve", CouplingKind::SuppliesFluidTo),
            PortConnection::new("valve_ram", "spool_valve", "ram_piston", CouplingKind::Actuates),
            PortConnection::new("bi", "input_shaft", "bearing_in", CouplingKind::BearingSupport),
            PortConnection::new("si", "input_shaft", "seal_in", CouplingKind::DynamicSeal),
        ],
        planetary_sets: Vec::new(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeuiMode {
    NormalInjection,
    LowIcpFault,
}

/// Parametric 3D cutaway HEUI (Hydraulically Actuated Electronically Controlled Unit Injector)
/// with solenoid poppet oil valve, stepped ~7:1 hydraulic intensifier piston, return spring,
/// fuel plunger, inlet check valve, nozzle spring, needle valve, and multi-hole spray tip.
pub fn build_heui_injector(mode: HeuiMode) -> MentalModel {
    let oil_p = match mode {
        HeuiMode::NormalInjection => 200.0, // bar (20 MPa HP oil rail)
        HeuiMode::LowIcpFault => 40.0,      // bar (too low to crack nozzle reliably)
    };
    let mut body = part(
        "injector_body",
        "HEUI Injector Steel Body",
        "heui_injector_body",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(0.0),
        PartDimensions::hollow(280.0, 42.0, 34.0),
    );
    body.grounded = true;
    body.contains_fluid = true;

    let mut solenoid = part(
        "solenoid_coil",
        "Solenoid Control Coil",
        "solenoid_actuator",
        PhysicalDomain::ControlSignal,
        Pose3D::coaxial_x(-118.0),
        PartDimensions::cylinder(24.0, 22.0),
    );
    solenoid.is_external_port = true;

    let poppet = part(
        "poppet_oil_valve",
        "Solenoid Poppet Oil Valve",
        "solenoid_poppet_valve",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(-88.0),
        PartDimensions::cylinder(20.0, 16.0),
    );
    let hp_oil = part(
        "hp_oil_port",
        "HP Oil Gallery Port",
        "hp_oil_rail",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(-62.0),
        PartDimensions::hollow(20.0, 28.0, 14.0),
    );
    let mut intensifier = part(
        "intensifier_piston",
        "Intensifier Piston (R=26mm)",
        "intensifier_piston",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(-28.0),
        PartDimensions::cylinder(26.0, 26.0),
    );
    intensifier.driven_torque_nm = Some(oil_p);

    let int_spring = part(
        "intensifier_spring",
        "Intensifier Return Spring",
        "compression_spring",
        PhysicalDomain::MechanicalTranslation,
        Pose3D::coaxial_x(2.0),
        PartDimensions::hollow(20.0, 22.0, 13.0),
    );
    let plunger = part(
        "fuel_plunger",
        "Fuel Plunger (R=10mm, ~7:1)",
        "fuel_plunger",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(36.0),
        PartDimensions::cylinder(28.0, 10.0),
    );
    let inlet_chk = part(
        "inlet_check_valve",
        "Fuel Inlet Ball Check Valve",
        "inlet_ball_check_valve",
        PhysicalDomain::Hydraulic,
        Pose3D::offset_xy(56.0, 22.0),
        PartDimensions::cylinder(12.0, 9.0),
    );
    let noz_spring = part(
        "nozzle_spring",
        "Nozzle Cracking Spring",
        "compression_spring",
        PhysicalDomain::MechanicalTranslation,
        Pose3D::coaxial_x(76.0),
        PartDimensions::hollow(22.0, 18.0, 10.0),
    );
    let needle = part(
        "nozzle_needle",
        "Spring-Loaded Nozzle Needle",
        "nozzle_needle_valve",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(106.0),
        PartDimensions::cylinder(24.0, 6.0),
    );
    let mut spray_tip = part(
        "spray_tip",
        "Multi-Hole Atomizer Spray Tip",
        "multi_hole_spray_tip",
        PhysicalDomain::Hydraulic,
        Pose3D::coaxial_x(129.0),
        PartDimensions::cylinder(16.0, 8.0),
    );
    spray_tip.is_external_port = true;
    spray_tip.is_output = true;

    let (id, name, desc) = match mode {
        HeuiMode::NormalInjection => (
            "heui_injector",
            "HEUI Diesel Injector (7:1 Intensifier)",
            "Hydraulically actuated electronically controlled unit injector: 20 MPa oil -> 7:1 piston -> ~140 MPa fuel spray.",
        ),
        HeuiMode::LowIcpFault => (
            "heui_low_icp_fault",
            "HEUI Diesel Injector — FAULT: Low ICP (4 MPa)",
            "Insufficient oil rail pressure prevents fuel plunger from reliably overcoming nozzle cracking pressure.",
        ),
    };

    MentalModel {
        id: id.into(),
        name: name.into(),
        description: desc.into(),
        parts: vec![
            body,
            solenoid,
            poppet,
            hp_oil,
            intensifier,
            int_spring,
            plunger,
            inlet_chk,
            noz_spring,
            needle,
            spray_tip,
        ],
        connections: vec![
            PortConnection::new("c_sol_pop", "solenoid_coil", "poppet_oil_valve", CouplingKind::Actuates),
            PortConnection::new("c_oil_pop", "hp_oil_port", "poppet_oil_valve", CouplingKind::SuppliesFluidTo),
            PortConnection::new("c_pop_int", "poppet_oil_valve", "intensifier_piston", CouplingKind::SuppliesFluidTo),
            PortConnection::new("c_int_spr", "intensifier_piston", "intensifier_spring", CouplingKind::RigidLock),
            PortConnection::new("c_int_plg", "intensifier_piston", "fuel_plunger", CouplingKind::RigidLock),
            PortConnection::new("c_chk_plg", "inlet_check_valve", "fuel_plunger", CouplingKind::SuppliesFluidTo),
            PortConnection::new("c_plg_ndl", "fuel_plunger", "nozzle_needle", CouplingKind::SuppliesFluidTo),
            PortConnection::new("c_spr_ndl", "nozzle_spring", "nozzle_needle", CouplingKind::Actuates),
            PortConnection::new("c_ndl_tip", "nozzle_needle", "spray_tip", CouplingKind::SuppliesFluidTo),
        ],
        planetary_sets: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constraints::{check_mental_model, ViolationCode};

    #[test]
    fn automatic_transmission_exact_ratios_and_valid() {
        let first = check_mental_model(&build_automatic_transmission(AutoTransMode::FirstGear));
        assert!(first.valid, "violations: {:?}", first.violations);
        let r1 = first.kinematics.overall_ratio.expect("ratio");
        assert!((r1 - 3.0).abs() < 1e-3, "expected +3.0:1, got {r1}");
        assert!(first.kinematics.reaction_torque_nm > 0.0);
        assert!(first.latency_us < 5_000, "too slow: {} us", first.latency_us);

        let direct = check_mental_model(&build_automatic_transmission(AutoTransMode::DirectDrive));
        assert!(direct.valid, "violations: {:?}", direct.violations);
        assert!((direct.kinematics.overall_ratio.unwrap() - 1.0).abs() < 1e-3);

        let rev = check_mental_model(&build_automatic_transmission(AutoTransMode::Reverse));
        assert!(rev.valid, "violations: {:?}", rev.violations);
        assert!((rev.kinematics.overall_ratio.unwrap() + 2.0).abs() < 1e-3);

        let slip = check_mental_model(&build_automatic_transmission(AutoTransMode::ShiftSlipping));
        assert!(slip.valid, "violations: {:?}", slip.violations);
        assert!(slip.kinematics.total_slip_heat_watts > 1000.0);
    }

    #[test]
    fn manual_and_novel_splitter_exact_ratios() {
        let manual = check_mental_model(&build_manual_parallel_gearbox());
        assert!(manual.valid, "violations: {:?}", manual.violations);
        assert!((manual.kinematics.overall_ratio.unwrap() - 3.0).abs() < 1e-3);

        let novel = check_mental_model(&build_novel_coaxial_torque_splitter());
        assert!(novel.valid, "violations: {:?}", novel.violations);
        assert!((novel.kinematics.overall_ratio.unwrap() - 12.0).abs() < 1e-3);
    }

    #[test]
    fn all_eight_violation_rules_trigger_accurately() {
        let has = |r: &crate::constraints::PhysicsCheckReport, code: ViolationCode| {
            r.violations.iter().any(|v| v.code == code)
        };

        // 1. Bind-up
        let bindup = check_mental_model(&build_automatic_transmission(AutoTransMode::BindUpFault));
        assert!(!bindup.valid);
        assert!(has(&bindup, ViolationCode::BindUpOverconstrained));

        // 2. Freewheel
        let fw = check_mental_model(&build_automatic_transmission(AutoTransMode::FreewheelFault));
        assert!(!fw.valid);
        assert!(has(&fw, ViolationCode::FreewheelUnderconstrained));

        // 3. Missing torque reaction
        let mut no_react = build_automatic_transmission(AutoTransMode::FirstGear);
        no_react.connections.retain(|c| !matches!(c.kind, CouplingKind::ReactsToHousing));
        no_react.connections.push(PortConnection::new("r_float", "ring_gear", "ring_gear", CouplingKind::RigidLock));
        no_react.connections.retain(|c| c.id != "low_ring_brake");
        // Keep carrier & sun known via explicit speed on ring, remove grounded reaction link
        no_react.find_part_mut("ring_gear").unwrap().driven_omega_rad_s = Some(0.0);
        let nr = check_mental_model(&no_react);
        assert!(has(&nr, ViolationCode::MissingTorqueReaction));

        // 4. Unactuated clutch
        let mut no_act = build_automatic_transmission(AutoTransMode::FirstGear);
        no_act.connections.retain(|c| !matches!(c.kind, CouplingKind::Actuates));
        let na = check_mental_model(&no_act);
        assert!(has(&na, ViolationCode::UnactuatedClutch));

        // 5. Uncooled slip heat
        let uc = check_mental_model(&build_automatic_transmission(AutoTransMode::MissingCoolerFault));
        assert!(!uc.valid);
        assert!(has(&uc, ViolationCode::UncooledSlipHeat));

        // 6 & 7. Missing bearing & dynamic seal
        let sb = check_mental_model(&build_automatic_transmission(AutoTransMode::MissingSealBearingFault));
        assert!(!sb.valid);
        assert!(has(&sb, ViolationCode::UnsupportedRotatingShaft));
        assert!(has(&sb, ViolationCode::UnsealedFluidBoundary));

        // 8. Energy imbalance
        let mut bad_energy = build_automatic_transmission(AutoTransMode::FirstGear);
        bad_energy.find_part_mut("output_shaft").unwrap().driven_torque_nm = Some(5000.0);
        let ei = check_mental_model(&bad_energy);
        assert!(has(&ei, ViolationCode::EnergyImbalance));
    }

    #[test]
    fn heui_diesel_injector_model_and_bond_graph() {
        let heui = build_heui_injector(HeuiMode::NormalInjection);
        assert!(heui.parts.len() >= 10);
        let (bg_ok, dur) = crate::universal::build_heui_injector_graph(false);
        let tr_ok = crate::universal::simulate_bond_graph(&bg_ok, dur, 400);
        assert!(tr_ok.valid, "heui ok violations: {:?} {:?}", tr_ok.scap.violations, tr_ok.exergy.violations);
        assert!(tr_ok.peak_efforts["fuel_chamber"] > 1000.0, "expected ~1400 bar intensification, got {}", tr_ok.peak_efforts["fuel_chamber"]);
        let (bg_bad, dur_bad) = crate::universal::build_heui_injector_graph(true);
        let tr_bad = crate::universal::simulate_bond_graph(&bg_bad, dur_bad, 400);
        assert!(tr_bad.threshold_hits.iter().any(|h| h.label == "HEUI_LOW_INJECTION_PRESSURE"));
    }
}
