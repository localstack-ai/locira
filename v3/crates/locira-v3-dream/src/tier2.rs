use anyhow::Result;
use locira_v3_physics::{build_steak_bond_graph, simulate_bond_graph, SteakMode};
use locira_v3_schema::{FailureLoop, V3Store};
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// Strict single-job CPU guard so Tier 2 solvers never contend with OS, Callosa, or Locira v2.
fn tier2_mutex() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tier2BackendStatus {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub gpu_vram_mb: u32,
    pub path_or_note: String,
    pub install_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier2ThermalCrossCheck {
    pub mode: String,
    pub backend: String,
    pub executed: bool,
    pub crust_peak_tier1_c: f64,
    pub crust_peak_tier2_c: f64,
    pub core_final_tier1_c: f64,
    pub core_final_tier2_c: f64,
    pub qualitative_agreement: bool,
    pub distilled_warning: Option<String>,
    pub tier2_latency_ms: u64,
    pub deck_preview: Option<String>,
}

fn check_bin(bin: &str) -> Option<String> {
    let out = Command::new("which").arg(bin).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

fn check_py_module(module: &str) -> bool {
    Command::new("python3")
        .args(["-c", &format!("import {module}")])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Detect available CPU-only Tier 2 multi-physics escalation solvers (0 MB GPU VRAM).
pub fn detect_tier2_backends() -> Vec<Tier2BackendStatus> {
    let has_numpy = check_py_module("numpy");
    vec![
        Tier2BackendStatus {
            id: "python3_numpy_pde".into(),
            name: "1D/2D Finite-Difference PDE (Python + NumPy CPU)".into(),
            available: has_numpy,
            gpu_vram_mb: 0,
            path_or_note: if has_numpy { "ready via /usr/bin/python3".into() } else { "numpy missing".into() },
            install_hint: "pip install numpy".into(),
        },
        Tier2BackendStatus {
            id: "ngspice".into(),
            name: "ngspice Circuit Simulator (CPU)".into(),
            available: check_bin("ngspice").is_some(),
            gpu_vram_mb: 0,
            path_or_note: check_bin("ngspice").unwrap_or_else(|| "not installed (deck export ready)".into()),
            install_hint: "sudo apt install ngspice".into(),
        },
        Tier2BackendStatus {
            id: "calculix_ccx".into(),
            name: "CalculiX OpenMP FEA / Thermal Solver (CPU)".into(),
            available: check_bin("ccx").is_some(),
            gpu_vram_mb: 0,
            path_or_note: check_bin("ccx").unwrap_or_else(|| "not installed".into()),
            install_hint: "sudo apt install calculix-ccx".into(),
        },
        Tier2BackendStatus {
            id: "cadquery".into(),
            name: "CadQuery / OpenCASCADE STEP Geometry (CPU)".into(),
            available: check_py_module("cadquery"),
            gpu_vram_mb: 0,
            path_or_note: if check_py_module("cadquery") { "ready".into() } else { "not installed (script export ready)".into() },
            install_hint: "pip install cadquery".into(),
        },
        Tier2BackendStatus {
            id: "mujoco_cpu".into(),
            name: "MuJoCo Rigid/Contact Physics (CPU)".into(),
            available: check_py_module("mujoco"),
            gpu_vram_mb: 0,
            path_or_note: if check_py_module("mujoco") { "ready".into() } else { "not installed".into() },
            install_hint: "pip install mujoco".into(),
        },
        Tier2BackendStatus {
            id: "sympy_z3".into(),
            name: "SymPy / Z3 Symbolic & Constraint Solver (CPU)".into(),
            available: check_py_module("sympy") || check_bin("z3").is_some(),
            gpu_vram_mb: 0,
            path_or_note: if check_py_module("sympy") { "sympy ready".into() } else { "not installed".into() },
            install_hint: "pip install sympy z3-solver".into(),
        },
    ]
}

/// Real CPU-only Tier 2 escalation: runs a 100-node NumPy 1D finite-difference PDE heat +
/// latent-water boiling simulation and cross-checks it against Tier 1's 3-shell Bond Graph!
pub fn escalate_thermal_pde(wet_surface: bool) -> Result<Tier2ThermalCrossCheck> {
    let _guard = tier2_mutex().lock().unwrap();
    let mode = if wet_surface {
        SteakMode::WetSurfaceFault
    } else {
        SteakMode::DryCastIron
    };
    let (g, dur) = build_steak_bond_graph(mode);
    let t1 = simulate_bond_graph(&g, dur, 600);
    let t1_crust = t1.peak_efforts.get("crust").copied().unwrap_or(0.0);
    let t1_core = t1.final_efforts.get("core").copied().unwrap_or(0.0);

    let latent_j = if wet_surface { 80000.0 } else { 0.0 };
    let script = format!(
        r#"import json, numpy as np
N = 100
T = np.full(N, 12.0, dtype=np.float64)
T_pan = 240.0
C_pan = 1400.0
alpha = 0.015
dt = 0.1
steps = 3000
water = {latent_j:.1}
crust_peak = 12.0
for s in range(steps):
    t = s * dt
    T_new = T.copy()
    if t < 180.0:
        q_pan = (T_pan - T[0]) / 0.42
        T_new[0] += q_pan * dt / 8.0
        T_pan += ((260.0 - T_pan) / 0.08 - q_pan) * dt / C_pan
    if water > 0.0 and T_new[0] > 100.0:
        excess = (T_new[0] - 100.0) * 8.0
        drain = min(excess, water)
        water -= drain
        T_new[0] -= drain / 8.0
    lap = T[2:] - 2.0 * T[1:-1] + T[:-2]
    T_new[1:-1] += alpha * lap
    T_new[-1] += alpha * (T[-2] - T[-1])
    T = T_new
    if T[0] > crust_peak:
        crust_peak = float(T[0])
print(json.dumps({{"crust_peak": crust_peak, "core_final": float(T[N//2])}}))
"#
    );

    let t0 = Instant::now();
    let out = Command::new("python3")
        .env("OMP_NUM_THREADS", "4")
        .env("OPENBLAS_NUM_THREADS", "4")
        .args(["-c", &script])
        .output();

    let latency_ms = t0.elapsed().as_millis() as u64;
    match out {
        Ok(o) if o.status.success() => {
            let txt = String::from_utf8_lossy(&o.stdout);
            let parsed: serde_json::Value = serde_json::from_str(txt.trim())?;
            let t2_crust = parsed["crust_peak"].as_f64().unwrap_or(0.0);
            let t2_core = parsed["core_final"].as_f64().unwrap_or(0.0);
            let agree = if wet_surface {
                t1_crust <= 102.0 && t2_crust <= 105.0
            } else {
                t1_crust >= 140.0 && t2_crust >= 140.0
            };
            let distilled = if wet_surface && agree {
                Some("Tier 2 100-node PDE confirmed: surface water pins crust near 100 C and blocks Maillard browning (>=140 C).".into())
            } else {
                None
            };
            Ok(Tier2ThermalCrossCheck {
                mode: if wet_surface { "steak_wet" } else { "steak_dry" }.into(),
                backend: "python3_numpy_pde (100 nodes, 0 MB VRAM)".into(),
                executed: true,
                crust_peak_tier1_c: t1_crust,
                crust_peak_tier2_c: t2_crust,
                core_final_tier1_c: t1_core,
                core_final_tier2_c: t2_core,
                qualitative_agreement: agree,
                distilled_warning: distilled,
                tier2_latency_ms: latency_ms,
                deck_preview: None,
            })
        }
        _ => Ok(Tier2ThermalCrossCheck {
            mode: if wet_surface { "steak_wet" } else { "steak_dry" }.into(),
            backend: "python3_numpy_pde (unavailable)".into(),
            executed: false,
            crust_peak_tier1_c: t1_crust,
            crust_peak_tier2_c: 0.0,
            core_final_tier1_c: t1_core,
            core_final_tier2_c: 0.0,
            qualitative_agreement: false,
            distilled_warning: None,
            tier2_latency_ms: latency_ms,
            deck_preview: Some(script),
        }),
    }
}

/// Generate a ready-to-run CPU ngspice RC snubber netlist deck.
pub fn export_ngspice_snubber_deck(c_farads: f64, r_ohms: f64) -> String {
    format!(
        "* Locira v3 Tier 2 ngspice CPU deck — RC Snubber\nV1 in 0 PULSE(0 100 0 1u 1u 250m 1)\nRsw in n1 0.8\nL1 n1 load 0.4\nRload load 0 4.5\nRsnub load s1 {r_ohms:.3}\nCsnub s1 0 {c_farads:.4}\n.tran 1m 800m\n.end\n"
    )
}

/// Distill a verified Tier 2 discovery directly into a Tier 1 Locira Archetype FailureLoop (idempotent).
pub fn distill_tier2_finding_to_store(
    store: &V3Store,
    archetype_id: &str,
    trigger: &str,
    chain: &str,
    warning: &str,
) -> Result<bool> {
    let Some(mut arch) = store.get_archetype(archetype_id)? else {
        return Ok(false);
    };
    if arch.failure_loops.iter().any(|f| f.trigger == trigger) {
        return Ok(false);
    }
    arch.failure_loops.push(FailureLoop::new(trigger, chain, warning));
    store.upsert_archetype(&arch)?;
    Ok(true)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticalCrossCheck {
    pub system: String,
    pub tier1_value: f64,
    pub analytical_value: f64,
    pub error_pct: f64,
    pub passed: bool,
}

/// Cross-check Tier 1 symplectic LC resonance against closed-form f0 = 1 / (2*pi*sqrt(LC)).
pub fn escalate_lc_resonance_analytical(l_h: f64, c_f: f64) -> AnalyticalCrossCheck {
    let f0 = 1.0 / (std::f64::consts::TAU * (l_h * c_f).sqrt());
    let (g, dur) = locira_v3_physics::build_lc_tank_graph(l_h, c_f);
    let tr = simulate_bond_graph(&g, dur, 1600);
    let mut crossings = Vec::new();
    for w in tr.snapshots.windows(2) {
        let v0 = w[0].efforts.get("cap").copied().unwrap_or(0.0);
        let v1 = w[1].efforts.get("cap").copied().unwrap_or(0.0);
        if v0 <= 0.0 && v1 > 0.0 {
            let frac = (-v0) / (v1 - v0).max(1e-9);
            crossings.push(w[0].t_s + frac * (w[1].t_s - w[0].t_s));
        }
    }
    let f_meas = if crossings.len() >= 2 {
        let avg_t = (crossings.last().unwrap() - crossings.first().unwrap()) / ((crossings.len() - 1) as f64);
        1.0 / avg_t.max(1e-9)
    } else {
        0.0
    };
    let err_pct = ((f_meas - f0).abs() / f0) * 100.0;
    AnalyticalCrossCheck {
        system: format!("LC Resonant Tank (L={l_h}H, C={c_f}F)"),
        tier1_value: f_meas,
        analytical_value: f0,
        error_pct: err_pct,
        passed: err_pct < 5.0,
    }
}

/// Cross-check Tier 1 2nd-order suspension decay against analytical critical damping vs blown shock.
pub fn escalate_spring_mass_analytical() -> AnalyticalCrossCheck {
    // Exact underdamped envelope decay ratio over 4s for m=400, k=16000, c=120:
    // zeta = c / (2*sqrt(k*m)) = 120 / 5059.6 = 0.0237, w0 = 6.325 rad/s -> exp(-zeta*w0*t) = exp(-0.6) ~ 0.549
    let (g, dur) = locira_v3_physics::build_suspension_graph(true);
    let tr = simulate_bond_graph(&g, dur, 1200);
    let v_peak = tr.peak_efforts.get("body_mass").copied().unwrap_or(1.5);
    let v_rebound = tr.min_efforts.get("body_mass").copied().unwrap_or(0.0).abs();
    // Exact half-cycle peak ratio exp(-zeta * pi) for zeta=0.0237 -> 0.928
    let zeta = 120.0 / (2.0 * (16000.0_f64 * 400.0_f64).sqrt());
    let expected_ratio = (-zeta * std::f64::consts::PI).exp();
    let meas_ratio = v_rebound / v_peak.max(1e-6);
    let err_pct = ((meas_ratio - expected_ratio).abs() / expected_ratio) * 100.0;
    AnalyticalCrossCheck {
        system: "Quarter-Car Suspension Half-Cycle Ratio".into(),
        tier1_value: meas_ratio,
        analytical_value: expected_ratio,
        error_pct: err_pct,
        passed: err_pct < 8.0,
    }
}

/// Cross-check Tier 1 4140 steel air-cool against exact closed-form exponential cooling.
/// T(t) = T_bath + (T0 - T_bath) * exp(-t / (R * C)).
pub fn escalate_steel_quench_analytical() -> AnalyticalCrossCheck {
    let (g, dur) = locira_v3_physics::build_steel_quench_graph(true);
    let tr = simulate_bond_graph(&g, dur, 400);
    let t_meas = tr.final_efforts.get("steel_core").copied().unwrap_or(0.0);
    let r = 1.4_f64;
    let c = 600.0_f64;
    let t_exact = 40.0 + (850.0 - 40.0) * (-dur / (r * c)).exp();
    let err_pct = ((t_meas - t_exact).abs() / t_exact.max(1e-6)) * 100.0;
    AnalyticalCrossCheck {
        system: "4140 Steel Air-Cool Exponential".into(),
        tier1_value: t_meas,
        analytical_value: t_exact,
        error_pct: err_pct,
        passed: err_pct < 0.5,
    }
}

/// Cross-check Tier 1 stalled 24V DC motor copper heating against exact closed-form ODE:
/// T(t) = T_amb + (V^2 / R_w) * R_th * (1 - exp(-t / (R_th * C_th))).
pub fn escalate_motor_stall_analytical() -> AnalyticalCrossCheck {
    let (g, dur) = locira_v3_physics::build_dc_motor_graph(true);
    let tr = simulate_bond_graph(&g, dur, 600);
    let t_meas = tr.final_efforts.get("winding_t").copied().unwrap_or(0.0);
    let p_cu = 24.0_f64 * 24.0_f64 / 0.5_f64; // 1152 W
    let r_th = 0.45_f64;
    let c_th = 150.0_f64;
    let t_exact = 25.0 + p_cu * r_th * (1.0 - (-dur / (r_th * c_th)).exp());
    let err_pct = ((t_meas - t_exact).abs() / t_exact.max(1e-6)) * 100.0;
    AnalyticalCrossCheck {
        system: "Stalled 24V DC Motor Winding ODE".into(),
        tier1_value: t_meas,
        analytical_value: t_exact,
        error_pct: err_pct,
        passed: err_pct < 1.0,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier2Rk4CrossCheck {
    pub graph_id: String,
    pub target_node: String,
    pub executed: bool,
    pub tier1_final: f64,
    pub tier2_rk4_final: f64,
    pub error_pct: f64,
    pub passed: bool,
    pub tier2_latency_ms: u64,
}

/// Universal CPU-only Tier 2 RK4 cross-checker (Python + NumPy, 0 MB GPU VRAM)
/// for arbitrary RC/thermal/hydraulic BondGraphs (no hardcoded domain equations).
pub fn escalate_bond_graph_rk4(
    graph: &locira_v3_physics::BondGraph,
    target_node: &str,
    duration_s: f64,
) -> Result<Tier2Rk4CrossCheck> {
    let _guard = tier2_mutex().lock().unwrap();
    let t1 = simulate_bond_graph(graph, duration_s, 600);
    let t1_val = t1.final_efforts.get(target_node).copied().unwrap_or(0.0);
    let payload = serde_json::json!({
        "graph": graph,
        "target_node": target_node,
        "duration_s": duration_s,
    })
    .to_string();

    let script = r#"import json, sys, numpy as np
data = json.loads(sys.stdin.read())
g = data["graph"]
target = data["target_node"]
dur = float(data["duration_s"])
nodes = {n["id"]: n for n in g["nodes"]}
adj_in, adj_out, adj = {}, {}, {}
for b in g["bonds"]:
    fn, tn = b["from_node"], b["to_node"]
    fk = nodes[fn]["kind"]["kind"]
    tk = nodes[tn]["kind"]["kind"]
    if fk in ("threshold_clamp", "threshold_sensor") or tk in ("threshold_clamp", "threshold_sensor"):
        continue
    adj_out.setdefault(fn, []).append(tn)
    adj_in.setdefault(tn, []).append(fn)
    adj.setdefault(fn, []).append(tn)
    adj.setdefault(tn, []).append(fn)

def two_port(nid):
    ins = adj_in.get(nid, [])
    outs = adj_out.get(nid, [])
    if ins and outs:
        return ins[0], outs[0]
    a = adj.get(nid, [])
    return (a[0], a[1]) if len(a) >= 2 else None

c_ids = [nid for nid, n in nodes.items() if n["kind"]["kind"] == "compliance"]
c_idx = {nid: i for i, nid in enumerate(c_ids)}
C_arr = np.array([float(nodes[nid]["kind"]["capacitance"]) for nid in c_ids], dtype=np.float64)
y = np.array([float(nodes[nid]["kind"]["initial_effort"]) for nid in c_ids], dtype=np.float64)
fixed = {}
for nid, n in nodes.items():
    k = n["kind"]
    if k["kind"] == "effort_source": fixed[nid] = float(k["effort"])
    elif k["kind"] == "ground": fixed[nid] = float(k["reference_effort"])
res_links = []
for nid, n in nodes.items():
    if n["kind"]["kind"] == "resistor":
        p = two_port(nid)
        if p:
            res_links.append((p[0], p[1], float(n["kind"]["resistance"]), n["kind"].get("thermal_target")))
sf_links = []
for nid, n in nodes.items():
    if n["kind"]["kind"] == "flow_source":
        for nb in adj.get(nid, []):
            if nb in c_idx:
                sf_links.append((float(n["kind"]["flow"]), c_idx[nb]))

def rhs(yv):
    dy = np.zeros_like(yv)
    for f, idx in sf_links:
        dy[idx] += f / C_arr[idx]
    for a, b, r, tgt in res_links:
        ea = yv[c_idx[a]] if a in c_idx else fixed.get(a, 0.0)
        eb = yv[c_idx[b]] if b in c_idx else fixed.get(b, 0.0)
        f = (ea - eb) / r
        if a in c_idx: dy[c_idx[a]] -= f / C_arr[c_idx[a]]
        if b in c_idx: dy[c_idx[b]] += f / C_arr[c_idx[b]]
        if tgt in c_idx:
            dy[c_idx[tgt]] += ((ea - eb) * f) / C_arr[c_idx[tgt]]
    return dy

steps = 2000
dt = dur / steps
for _ in range(steps):
    k1 = rhs(y)
    k2 = rhs(y + 0.5 * dt * k1)
    k3 = rhs(y + 0.5 * dt * k2)
    k4 = rhs(y + dt * k3)
    y = y + (dt / 6.0) * (k1 + 2.0 * k2 + 2.0 * k3 + k4)
print(json.dumps({"val": float(y[c_idx[target]])}))
"#;

    let t0 = Instant::now();
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new("python3")
        .env("OMP_NUM_THREADS", "2")
        .env("OPENBLAS_NUM_THREADS", "2")
        .args(["-c", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();

    if let Ok(ref mut ch) = child {
        if let Some(mut stdin) = ch.stdin.take() {
            let _ = stdin.write_all(payload.as_bytes());
        }
        let out = child.unwrap().wait_with_output();
        let lat = t0.elapsed().as_millis() as u64;
        if let Ok(o) = out {
            if o.status.success() {
                let parsed: serde_json::Value = serde_json::from_str(String::from_utf8_lossy(&o.stdout).trim())?;
                let rk4_val = parsed["val"].as_f64().unwrap_or(0.0);
                let err_pct = ((t1_val - rk4_val).abs() / rk4_val.abs().max(1e-6)) * 100.0;
                return Ok(Tier2Rk4CrossCheck {
                    graph_id: graph.id.clone(),
                    target_node: target_node.into(),
                    executed: true,
                    tier1_final: t1_val,
                    tier2_rk4_final: rk4_val,
                    error_pct: err_pct,
                    passed: err_pct < 1.5,
                    tier2_latency_ms: lat,
                });
            }
        }
    }
    Ok(Tier2Rk4CrossCheck {
        graph_id: graph.id.clone(),
        target_node: target_node.into(),
        executed: false,
        tier1_final: t1_val,
        tier2_rk4_final: 0.0,
        error_pct: 0.0,
        passed: false,
        tier2_latency_ms: t0.elapsed().as_millis() as u64,
    })
}
