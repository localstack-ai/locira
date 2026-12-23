use anyhow::Result;
use clap::{Parser, Subcommand};
use locira_v3_dream::{
    detect_tier2_backends, escalate_thermal_pde, run_dream_discovery,
    scan_clause_for_physical_risk, sleep_discover_analogies, DreamDiscoveryRequest,
    ThalamusScanInput,
};
use locira_v3_physics::{
    build_automatic_transmission, build_hydraulic_press, build_manual_parallel_gearbox,
    build_novel_coaxial_torque_splitter, build_perpetual_motion_fault, build_snubber_bond_graph,
    build_steak_bond_graph, build_transmission_bond_graph, check_mental_model, simulate_bond_graph,
    AutoTransMode, SteakMode,
};
use locira_v3_schema::{deduce_from_boundaries, parse_boundary_spec, PhysicalDomain, V3Store};
use locira_v3_server::{v3_router, V3State};
use locira_v3_spatial::{
    check_spatial_assembly, expand_mental_model_to_3d, render_bond_graph_png, render_cutaway_png,
    render_isometric_png,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Parser)]
#[command(name = "locira-v3", version = "3.1.0-alpha.1", about = "Locira v3.1 Universal Exergetic Mental Modeling Engine")]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start the standalone Locira v3 Mind's Eye server (default 127.0.0.1:8780; never touches v2 port 8777)
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8780)]
        port: u16,
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Run end-to-end demonstrations and write cutaway / thermal heatmap PNGs
    Demo {
        #[arg(default_value = "all")]
        target: String,
        #[arg(long)]
        out_dir: Option<PathBuf>,
    },
    /// Run the full 12-domain universal physics certification suite
    Suite {
        #[arg(long)]
        out_dir: Option<PathBuf>,
    },
    /// Compile any plain-English physical thought into a simulated BondGraph
    Compile {
        text: String,
    },
    /// Run the 16-trap cross-domain modeling-drift benchmark + 3 clean controls
    DriftBench,
    /// Measure CPU p50/p95 latencies across all Locira v3.1 tiers (0 GPU VRAM)
    Bench,
}

fn percentile_us(samples: &mut [u64], pct: f64) -> u64 {
    if samples.is_empty() {
        return 0;
    }
    samples.sort_unstable();
    let idx = ((samples.len() - 1) as f64 * pct).round() as usize;
    samples[idx.min(samples.len() - 1)]
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();

    match cli.cmd {
        Command::Serve { host, port, db } => {
            if port == 8777 {
                anyhow::bail!("Refusing to bind port 8777 (reserved for live Locira v2 server). Use --port 8780.");
            }
            let store = match db {
                Some(p) => V3Store::open(p)?,
                None => V3Store::open_in_memory()?,
            };
            let state = Arc::new(V3State::new(store)?);
            let app = v3_router(state);
            let addr = format!("{host}:{port}");
            println!("Locira v3.1 Mind's Eye Studio listening at http://{addr}");
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            axum::serve(listener, app).await?;
        }
        Command::Demo { target, out_dir } => {
            let store = V3Store::open_in_memory()?;
            let (nf, na, ne) = store.seed_core_library()?;
            println!("=== Locira v3.1 Demo ({target}) ===");
            println!("Seeded library: {nf} functions | {na} archetypes | {ne} typed edges");

            let out_base = out_dir.unwrap_or_else(|| std::env::temp_dir().join("locira_v3_demo"));
            std::fs::create_dir_all(&out_base)?;

            if target == "all" || target == "transmission" {
                let spec = parse_boundary_spec(
                    "rigid case with input and output shafts, variable ratio, automatic shifting under load",
                );
                let ded = deduce_from_boundaries(&store, &spec)?;
                println!(
                    "\n[Phase 1 Abduction] {} slots | {} archetypes | {} proof steps | {} warnings",
                    ded.functional_slots.len(),
                    ded.deduced_archetype_ids.len(),
                    ded.proof_steps.len(),
                    ded.amygdala_warnings.len()
                );

                let models = vec![
                    build_automatic_transmission(AutoTransMode::FirstGear),
                    build_automatic_transmission(AutoTransMode::DirectDrive),
                    build_automatic_transmission(AutoTransMode::Reverse),
                    build_automatic_transmission(AutoTransMode::BindUpFault),
                    build_manual_parallel_gearbox(),
                    build_novel_coaxial_torque_splitter(),
                    build_hydraulic_press(),
                ];
                println!("\n[Phase 2+3 Kinematics & 3D Spatial]");
                for m in &models {
                    let phys = check_mental_model(m);
                    let asm = expand_mental_model_to_3d(m);
                    let spat = check_spatial_assembly(m, &asm);
                    let ratio = phys
                        .kinematics
                        .overall_ratio
                        .map(|r| format!("{r:+.2}:1"))
                        .unwrap_or_else(|| "NONE".into());
                    println!(
                        "  - {:<50} ratio={:<8} phys={} spat={}",
                        m.name,
                        ratio,
                        if phys.valid { "OK" } else { "FAULT" },
                        if spat.valid { "OK" } else { "FAULT" }
                    );
                    let cut = render_cutaway_png(&asm, Some(&phys), Some(&spat), 800, 450)?;
                    std::fs::write(out_base.join(format!("{}_cutaway.png", m.id)), cut)?;
                    if m.id.contains("first") || m.id.contains("novel") {
                        let iso = render_isometric_png(&asm, Some(&phys), Some(&spat), 800, 450)?;
                        std::fs::write(out_base.join(format!("{}_iso.png", m.id)), iso)?;
                    }
                }
            }

            if target == "all" || target == "universal" {
                println!("\n[M1 Universal Exergetic Bond-Graph Kernel — 1 Solver, 4 Domains]");
                let scenarios = vec![
                    build_steak_bond_graph(SteakMode::DryCastIron),
                    build_steak_bond_graph(SteakMode::WetSurfaceFault),
                    build_steak_bond_graph(SteakMode::ThinPanCollapse),
                    build_transmission_bond_graph(false, true),
                    build_transmission_bond_graph(true, true),
                    build_snubber_bond_graph(PhysicalDomain::Hydraulic, true),
                    build_snubber_bond_graph(PhysicalDomain::Electrical, true),
                    build_perpetual_motion_fault(),
                ];
                for (g, dur) in &scenarios {
                    let tr = simulate_bond_graph(g, *dur, 500);
                    let extra = if g.id.starts_with("steak") {
                        format!(
                            "crust_peak={:.1}C core_carry={:+.2}C pan_min={:.1}C",
                            tr.peak_efforts["crust"],
                            tr.carryover_deltas.get("core").copied().unwrap_or(0.0),
                            tr.min_efforts["skillet"]
                        )
                    } else if g.id.starts_with("snubber") {
                        format!("peak={:.1}", tr.peak_efforts.get("node_c").copied().unwrap_or(0.0))
                    } else {
                        format!("diss={:.0}J", tr.exergy.total_energy_dissipated_j)
                    };
                    println!(
                        "  - {:<52} valid={:<5} {} ({} us)",
                        g.name, tr.valid, extra, tr.latency_us
                    );
                    let png = render_bond_graph_png(g, &tr, 800, 450)?;
                    std::fs::write(out_base.join(format!("{}_heatmap.png", g.id)), png)?;
                }

                println!("\n[M3 Parallel Rayon Dream Hypothesis Discovery]");
                let dr = run_dream_discovery(
                    &store,
                    &DreamDiscoveryRequest {
                        problem: "Suppress hydraulic switching pressure spike".into(),
                        base_scenario: "hydraulic".into(),
                        num_mutations: 64,
                    },
                )?;
                println!(
                    "  Evaluated {} candidates in {} us ({:.0} evals/sec) | rejected_physics={} | survivors={}",
                    dr.total_evaluated,
                    dr.eval_latency_us,
                    dr.evals_per_sec,
                    dr.rejected_physics_count,
                    dr.accepted_count
                );
                for h in dr.top_hypotheses.iter().take(3) {
                    println!("    * [{}] {} (score={:.2})", h.status, h.title, h.combined_score);
                }

                println!("\n[M4 CPU Tier 2 Escalation (0 MB GPU VRAM)]");
                for b in detect_tier2_backends() {
                    println!("  - {:<22} avail={:<5} {}", b.id, b.available, b.path_or_note);
                }
                let dry_x = escalate_thermal_pde(false)?;
                let wet_x = escalate_thermal_pde(true)?;
                println!(
                    "  Cross-check dry: T1={:.1}C T2={:.1}C agree={} ({} ms)",
                    dry_x.crust_peak_tier1_c, dry_x.crust_peak_tier2_c, dry_x.qualitative_agreement, dry_x.tier2_latency_ms
                );
                println!(
                    "  Cross-check wet: T1={:.1}C T2={:.1}C agree={} ({} ms)",
                    wet_x.crust_peak_tier1_c, wet_x.crust_peak_tier2_c, wet_x.qualitative_agreement, wet_x.tier2_latency_ms
                );
            }

            let slp = sleep_discover_analogies(&store, 0.55)?;
            println!(
                "\n[Phase 4 Sleep Structure-Mapping] {} cross-domain analogies ({} us)",
                slp.analogies_found, slp.latency_us
            );
            println!("PNG outputs written to {}", out_base.display());
        }
        Command::Suite { out_dir } => {
            let rep = locira_v3_physics::run_12_domain_certification();
            println!(
                "=== Locira v3.2 — 12-Domain Universal Physics Certification ({}/{}, {:.2} ms CPU, 0 MB VRAM) ===",
                rep.passed_checks,
                rep.total_checks,
                rep.total_latency_us as f64 / 1000.0
            );
            for r in &rep.results {
                println!(
                    "  [{}] {:<26} | {:<32} | {:<32} | {:>5} us",
                    if r.passed { "PASS" } else { "FAIL" },
                    r.domain_name,
                    r.case_name,
                    r.metric_summary,
                    r.latency_us
                );
            }
            let lc = locira_v3_dream::escalate_lc_resonance_analytical(0.1, 0.01);
            let sp = locira_v3_dream::escalate_spring_mass_analytical();
            let st = locira_v3_dream::escalate_steel_quench_analytical();
            let mt = locira_v3_dream::escalate_motor_stall_analytical();
            let (bat_g, bat_d) = locira_v3_physics::build_ev_battery_graph(true);
            let rk4 = locira_v3_dream::escalate_bond_graph_rk4(&bat_g, "cell_temp", bat_d)?;
            println!("\n[Analytical & Independent RK4 Cross-Checks]");
            println!("  [{}] {} | tier1={:.3} exact={:.3} err={:.2}%", if lc.passed { "PASS" } else { "FAIL" }, lc.system, lc.tier1_value, lc.analytical_value, lc.error_pct);
            println!("  [{}] {} | tier1={:.3} exact={:.3} err={:.2}%", if sp.passed { "PASS" } else { "FAIL" }, sp.system, sp.tier1_value, sp.analytical_value, sp.error_pct);
            println!("  [{}] {} | tier1={:.2} exact={:.2} err={:.2}%", if st.passed { "PASS" } else { "FAIL" }, st.system, st.tier1_value, st.analytical_value, st.error_pct);
            println!("  [{}] {} | tier1={:.2} exact={:.2} err={:.2}%", if mt.passed { "PASS" } else { "FAIL" }, mt.system, mt.tier1_value, mt.analytical_value, mt.error_pct);
            println!("  [{}] Universal NumPy RK4 ({}/{}) | tier1={:.2} rk4={:.2} err={:.2}% ({} ms)", if rk4.passed { "PASS" } else { "FAIL" }, rk4.graph_id, rk4.target_node, rk4.tier1_final, rk4.tier2_rk4_final, rk4.error_pct, rk4.tier2_latency_ms);

            if let Some(dir) = out_dir {
                std::fs::create_dir_all(&dir)?;
                let extras = vec![
                    locira_v3_physics::build_ev_battery_graph(true),
                    locira_v3_physics::build_rocket_nozzle_graph(true),
                    locira_v3_physics::build_steel_quench_graph(false),
                    locira_v3_physics::build_cardio_windkessel_graph(true),
                ];
                for (g, dur) in extras {
                    let tr = simulate_bond_graph(&g, dur, 500);
                    let png = render_bond_graph_png(&g, &tr, 800, 450)?;
                    std::fs::write(dir.join(format!("{}.png", g.id)), png)?;
                }
                println!("Suite PNG renders written to {}", dir.display());
            }
            if rep.failed_checks > 0 || !lc.passed || !sp.passed || !st.passed || !mt.passed || (rk4.executed && !rk4.passed) {
                anyhow::bail!("Certification suite failed");
            }
        }
        Command::Compile { text } => {
            let c = locira_v3_dream::compile_thought_to_model(&text);
            println!("=== Locira v3.3 Thought -> BondGraph Compiler ({} us, 0 MB VRAM) ===", c.compile_latency_us);
            println!("Domain:   {} | Scenario: {}", c.matched_domain, c.matched_scenario);
            println!("Params:   {:?}", c.extracted_params);
            println!("Faults:   {:?}", c.fault_codes);
            println!("Output:   {}", c.intuition_block);
        }
        Command::DriftBench => {
            let rep = locira_v3_dream::run_modeling_drift_benchmark();
            println!(
                "=== Locira v3.3 Modeling-Drift Benchmark (Traps: {}/{}, SW False Alarms: {}/{}, Physics False Alarms: {}/{}, {:.2} ms CPU) ===",
                rep.traps_caught,
                rep.traps_total,
                rep.false_alarms,
                rep.controls_total,
                rep.valid_physics_false_alarms,
                rep.valid_physics_total,
                rep.total_latency_us as f64 / 1000.0
            );
            for t in &rep.trap_results {
                println!(
                    "  [{}] {:<22} | {:<20} | {:>5} us | {:?}",
                    if t.caught { "CAUGHT" } else { "MISS  " },
                    t.domain,
                    t.id,
                    t.latency_us,
                    t.actual_fault_codes
                );
            }
            for c in &rep.control_results {
                println!(
                    "  [{}] sw_ctrl  | rho={:.2} | {}",
                    if c.false_alarm { "ALARM " } else { "QUIET " },
                    c.rho,
                    c.prompt
                );
            }
            for v in &rep.valid_physics_results {
                println!(
                    "  [{}] phys_ok  | {:<20} | {:>5} us | {:?}",
                    if v.false_alarm { "ALARM " } else { "OK    " },
                    v.matched_scenario,
                    v.latency_us,
                    v.actual_fault_codes
                );
            }
            if rep.traps_caught < rep.traps_total || rep.false_alarms > 0 || rep.valid_physics_false_alarms > 0 {
                anyhow::bail!("Drift benchmark did not pass 100%");
            }
        }
        Command::Bench => {
            let store = V3Store::open_in_memory()?;
            store.seed_core_library()?;
            let spec = parse_boundary_spec(
                "rigid case with input and output shafts, variable ratio, automatic shifting under load",
            );
            let model = build_automatic_transmission(AutoTransMode::FirstGear);
            let asm = expand_mental_model_to_3d(&model);
            let (steak_g, steak_d) = build_steak_bond_graph(SteakMode::DryCastIron);

            let mut ded_us = Vec::new();
            let mut phys_us = Vec::new();
            let mut spat_us = Vec::new();
            let mut univ_us = Vec::new();
            let mut th_us = Vec::new();

            for _ in 0..50 {
                let t = Instant::now();
                let _ = deduce_from_boundaries(&store, &spec)?;
                ded_us.push(t.elapsed().as_micros() as u64);

                let t = Instant::now();
                let _ = check_mental_model(&model);
                phys_us.push(t.elapsed().as_micros() as u64);

                let t = Instant::now();
                let _ = check_spatial_assembly(&model, &asm);
                spat_us.push(t.elapsed().as_micros() as u64);

                let t = Instant::now();
                let _ = simulate_bond_graph(&steak_g, steak_d, 400);
                univ_us.push(t.elapsed().as_micros() as u64);

                let t = Instant::now();
                let _ = scan_clause_for_physical_risk(&ThalamusScanInput {
                    clause: "I think both clutches lock inside the planetary housing".into(),
                    recent_verbs: Vec::new(),
                    active_model_checked: false,
                });
                th_us.push(t.elapsed().as_micros() as u64);
            }

            let dr = run_dream_discovery(
                &store,
                &DreamDiscoveryRequest {
                    problem: "Bench".into(),
                    base_scenario: "hydraulic".into(),
                    num_mutations: 256,
                },
            )?;
            let t2_wet = escalate_thermal_pde(true)?;

            println!("=== Locira v3.1 CPU-Only Benchmarks (0 MB GPU VRAM) ===");
            println!("Phase 1 Deduction (N=50):       p50 = {:>6} us | p95 = {:>6} us", percentile_us(&mut ded_us, 0.5), percentile_us(&mut ded_us, 0.95));
            println!("Phase 2 Kinematics (N=50):      p50 = {:>6} us | p95 = {:>6} us", percentile_us(&mut phys_us, 0.5), percentile_us(&mut phys_us, 0.95));
            println!("Phase 3 Spatial Check (N=50):   p50 = {:>6} us | p95 = {:>6} us", percentile_us(&mut spat_us, 0.5), percentile_us(&mut spat_us, 0.95));
            println!("M1 Universal Kernel (N=50):     p50 = {:>6} us | p95 = {:>6} us", percentile_us(&mut univ_us, 0.5), percentile_us(&mut univ_us, 0.95));
            println!("M3 Rayon Dream (256 muts):      {:>6} us ({:.0} evals/sec)", dr.eval_latency_us, dr.evals_per_sec);
            println!("M4 Tier 2 NumPy PDE (100x3000): {:>6} ms (executed={})", t2_wet.tier2_latency_ms, t2_wet.executed);
            println!("Phase 4 Thalamus Scan (N=50):   p50 = {:>6} us | p95 = {:>6} us", percentile_us(&mut th_us, 0.5), percentile_us(&mut th_us, 0.95));
        }
    }

    Ok(())
}
