# Locira v3: State-of-the-Art Universal Exergetic World-Model Kernel & Zero-Second-GPU Architecture

**Status:** SOTA Architecture Blueprint (`v3.1` Target Specification)  
**Companion Paper:** [LOCIRA_V3_MENTAL_MODEL_PAPER.md](./LOCIRA_V3_MENTAL_MODEL_PAPER.md)  
**Target Host Profile:** Single primary GPU (dedicated to main local LLM) + **AMD Ryzen 9 9950X (16C / 32T)**, **~64 GB system RAM** (`59 GiB` usable) — **no second GPU required**  
**Date:** 2026-12-22

---

## 1. Executive Vision & Core Thesis

The initial Locira v3 alpha (`v3/crates/*`) proved that a fast, zero-VRAM Rust physics/spatial loop can deduce internal parts from exterior boundaries (`~1.9 ms`), verify Willis planetary kinematics (`~21 µs`), catch 3D interferences (`~5 µs`), render cutaways (`~28 ms`), and discover 66 cross-domain analogies during sleep (`~4.2 ms`).

However, that alpha's solver is primarily **rotational drivetrain kinematics**. To think with true engineering and everyday intuition across *any* physical subject — an automatic transmission, cooking a steak, a hydraulic press, a MOSFET snubber, or heat-treating 4140 steel — **Locira v3 upgrades from domain-specific checkers to one unified, state-of-the-art architecture**:

1. **One Universal Exergetic Port-Hamiltonian / Bond-Graph Kernel (Tier 1, Pure Rust CPU, `< 2 ms`):** Enforces conservation of energy, the 2nd Law of Thermodynamics (exergy), graph-theoretic causality (`SCAP`), stiff multi-timescale dynamics, and phase/threshold clamps across *all* physical domains using the exact same equations.
2. **CPU-Native Heavy Multi-Physics Escalation & Distillation (Tier 2, `0` MB VRAM):** Escalates surviving designs to real open-source CPU solvers (`MuJoCo`, `Rapier3D`, `CadQuery / OpenCASCADE`, `CalculiX`, `FEniCSx`, `ngspice`, `SymPy / Z3 / Lean 4`) and **distills discovered failure modes back into Tier 1 Locira archetypes**.
3. **Zero-Second-GPU Compiler & Dream Discovery Engine (Tier 3):** Uses a tiny CPU-only *Thought → Mental-Model Compiler* (`INT8 ONNX` / `0.6B–1.5B GGUF`, `0` MB VRAM) plus an **AlphaEvolve-style overnight Dream Hypothesis Loop** that invents, filters, falsifies, and quarantines novel theories without poisoning permanent memory.
4. **Real-Time Live Mind's Eye Streaming:** Streams incremental Parietal session edits over SSE (`GET /v3/stream`) so both humans and multimodal VLMs can watch the 3D mental model assemble, spin, heat up, flag faults, and self-correct mid-`<think>`.

---

## 2. 2025–2026 State-of-the-Art Competitive Landscape

Parts of this vision are among the most active frontiers in AI research, **but nobody has unified them into a single local, model-agnostic, mid-thought cognitive engine**:

| Camp / Notable Systems | Core Strength | Gap vs. Locira v3 + Callosa |
| :--- | :--- | :--- |
| **Latent & 3D Pixel World Models** (`Meta V-JEPA 2`, `World Labs / Marble`) | Strong exterior visual persistence, motion prediction, and explorable 3D scenes learned from video/images. | Weak on **unseen internal mechanics** — cannot inspect a sealed transmission case and deduce Willis gear equations, clutch slip watts, or valve-body pressure logic. |
| **Physics-Engine LLM Agents** (`Genesis`, `PhyScensis`, `LLMPhy`, `PhysGym`) | High-fidelity simulation (rigid/soft body, fluids, FEM) coupled to LLM/VLM scene synthesis and parameter identification. | Heavy batch tool calls requiring full scene scripts; not a `< 2 ms` mid-`<think>` intuition loop tied to persistent cross-domain memory. |
| **Compositional Physics Languages** (`Exergetic Port-Hamiltonian Systems / EPHS`, `Hamiltonian World Models`) | Guarantees **1st & 2nd Laws of Thermodynamics by construction** through structured effort/flow wiring diagrams. | Pure mathematical/control frameworks — not connected to LLM `<think>` streams, 3D mental imagery, or associative memory graphs. |
| **Training-Time Drift Control** (`RLAWM`) | Penalizes **"modeling drift"** (silently warping given numbers or physical laws to match memorized prose) during RL training. | Baked inside specific model weights via expensive RL runs — Locira v3 + Callosa enforce it **outside the weights for any local LLM**. |
| **Automated Discovery Agents** (`AlphaEvolve`, `SR-Scientist`, `NSHE`) | Iterative LLM + evaluator/simulator loops that discover novel algorithms, symbolic laws, and auditable hypotheses. | Per-problem cloud search pipelines; no persistent personal brain transferring structure-mapped analogies across domains overnight. |

**Locira v3's white space:**  
`Exergetic Port-Hamiltonian Universal Kernel` + `Callosa mid-thought interruption` + `Live 3D Mind's Eye` + `Persistent Sleep Structure-Mapping & Dream Evolution` — running locally, offline, and with **zero extra GPU VRAM**.

---

## 3. Tier 1 — The 1 Universal Exergetic World-Model Kernel

### 3.1 Universal Power Grammar: Effort ($e$) × Flow ($f$)

Every physical domain obeys conjugate power conservation $P(t) = e(t) \cdot f(t)$:

| Physical Domain | Effort ($e$) | Flow ($f$) | Momentum ($p = \int e\,dt$) | Displacement ($q = \int f\,dt$) |
| :--- | :--- | :--- | :--- | :--- |
| **Mechanical Rotation** | Torque $\tau$ (`N·m`) | Angular velocity $\omega$ (`rad/s`) | Angular momentum $L$ | Angle $\theta$ |
| **Mechanical Translation** | Force $F$ (`N`) | Velocity $v$ (`m/s`) | Linear momentum $p$ | Position $x$ |
| **Hydraulic / Pneumatic** | Pressure $P$ (`Pa`) | Volumetric flow $Q$ (`m³/s`) | Pressure momentum | Volume $V$ |
| **Electrical** | Voltage $V$ (`V`) | Current $I$ (`A`) | Flux linkage $\lambda$ | Charge $q$ |
| **Thermal (Exergy / Entropy)** | Temperature $T$ (`K`) | Entropy flow $\dot{S}$ (`W/K`) *(or heat flow $\dot{Q}$)* | — | Entropy $S$ *(or internal energy $U$)* |
| **Chemical / Phase** | Chemical potential $\mu$ | Molar/reaction rate $\dot{n}$ | — | Moles $n$ |

### 3.2 Five Universal Primitives + Two Conservation Junctions

A single Rust graph IR represents ~85% of qualitative engineering, culinary, fluid, thermal, and electronic systems using just **5 elements** and **2 junctions**:

1. **Transformer / Gyrator (`TF` / `GY`):** Power-conserving ratio/domain converters.
   - `TF` ($e_2 = m e_1,\; f_1 = m f_2$): gears, levers, transformers, lead screws, belt drives.
   - `GY` ($e_2 = r f_1,\; e_1 = r f_2$): DC motors, hydraulic pumps, apply pistons.
2. **Resistive / Controlled Dissipator (`R`):** Effort–flow drop converting work power into entropy/heat flow $\dot{Q} = e \cdot f \ge 0$.
   - Clutches, brake bands, resistors, hydraulic orifices, spool valves, MOSFETs, friction bearings, thermal resistance layers.
3. **Inertia Storage (`I`):** Stores kinetic energy $E_I = \int f\,dp$; resists sudden flow change ($e = I \frac{df}{dt}$).
   - Flywheels, moving masses, electrical inductors, fluid inertance.
4. **Compliance / Buffer Storage (`C`):** Stores potential/thermal energy $E_C = \int e\,dq$; resists sudden effort change ($f = C \frac{de}{dt}$).
   - Springs, capacitors, hydraulic accumulators, cast-iron skillet thermal mass, steak layers, reservoirs.
5. **Nonlinear Threshold / Phase Clamp (`Clamp`):** Piecewise effort/flow gate switching topology at physical boundaries.
   - One-way sprag clutch, diode, check valve, pressure relief valve, Zener diode, clutch lockup ($F \ge F_{\text{lock}}$), water boiling at `100 °C` (latent heat clamp), Maillard reaction triggering at `140–165 °C`.

**Two Conservation Junctions (Kirchhoff / Newton / Willis generalized):**
- **`0`-Junction (Common Effort):** $e_1 = e_2 = \dots = e_n$, $\sum_k f_k = 0$ (hydraulic manifold, parallel electrical node, thermal equilibrium shell, differential/planetary force balance).
- **`1`-Junction (Common Flow):** $f_1 = f_2 = \dots = f_n$, $\sum_k e_k = 0$ (rigid rotating shaft, series circuit loop, locked clutch train).

### 3.3 Three Core Algorithms Inside Tier 1

1. **SCAP Causality Engine (Sequential Causality Assignment Procedure):**
   Assigns input/output direction (`effort-in / flow-out` vs. `flow-in / effort-out`) starting from ideal sources (`Se`, `Sf`), preferring integral causality on `I` and `C`, propagating through `TF`, `GY`, `0`, and `1` junctions.
   - **Algebraic causal conflict** → **universal bind-up / dead-short / jammed valve** across *any* domain.
   - **Unassigned floating bond** → **universal freewheel / open circuit / unconstrained DOF**.
   - **Dependent `I`/`C` derivative causality** → flags rigidly coupled masses or parallel capacitors needing snubbing/damping.

2. **Thermodynamic 1st & 2nd Law (Exergy) Auditor:**
   - **1st Law:** Tracks total stored + source + dissipated power; flags any residual $> \epsilon$ (`ENERGY_IMBALANCE`).
   - **2nd Law:** Verifies every passive `R` produces non-negative entropy ($\dot{S}_{\text{gen}} \ge 0$), forbids spontaneous heat flow from colder to hotter `C` nodes without work input, and flags any active dissipator lacking a `ThermalDissipation` sink or buffer (`UNCOOLED_SLIP_HEAT` / `THERMAL_RUNAWAY`).

3. **Stiff Multi-Timescale Integrator (Implicit BDF-2 / Rosenbrock):**
   Physical systems mix fast transients (1 ms clutch apply, 10 µs MOSFET switch) with slow states (60 s ATF warmup, 300 s steak core diffusion). An implicit A-stable Rosenbrock or BDF-2 solver with sparse Jacobian steps adaptively over `1 µs → 10 s` inside `< 2 ms` total CPU budget — guaranteeing numerical stability across stiff ratios $> 10^6$ without exploding.

### 3.4 Proof of Universality — Three Completely Different Problems, One Kernel

| Aspect | Automatic Transmission | Cooking a Ribeye Steak | Hydraulic / Electronic Snubber |
| :--- | :--- | :--- | :--- |
| **Energy Domain** | `MechanicalRotation` + `Hydraulic` + `Thermal` | `Thermal` + `Chemical/Phase` | `Hydraulic` *(or `Electrical`)* |
| **Sources (`Se`/`Sf`)** | Engine speed/torque | Burner heat flux | Pump pressure / DC bus |
| **Buffer (`C`)** | ATF thermal capacity, accumulator | Cast-iron skillet mass + concentric steak shells | Accumulator / capacitor |
| **Dissipator (`R`)** | Wet clutch pack, brake band | Oil contact film + air/crust thermal resistance | Metered orifice / resistor |
| **Threshold (`Clamp`)** | Clutch lockup + sprag one-way gate | Water boiling `100 °C` clamp + Maillard `140 °C` trigger | Relief valve / Zener diode |
| **SCAP / Exergy Catches** | Dual-clutch bind-up, freewheel, missing reaction torque, uncooled slip | Surface pinned at `100 °C` (steaming gray), pan mass collapse, carryover overshoot | Pressure/voltage spike, dead-head stall, uncooled linear loss |
| **Mind's Eye Visual** | Spinning 3D cutaway + red fault outline | Layered cross-section thermal heatmap over time | Pressure/voltage & flow waveform + valve state |

---

## 4. 3-Tier Hybrid Architecture & CPU-Only Feasibility (No Second GPU Needed)

### 4.1 Verified Host Capacity
Measured on this workstation:
- **CPU:** `AMD Ryzen 9 9950X` — **16 physical cores / 32 threads** (AVX-512, huge L3 cache, top-tier single-thread IPC)
- **RAM:** **~64 GB total** (`59 GiB` usable; ~`13 GiB` free/available while live workloads run — plenty for Tier 1 + serialized Tier 2 + CPU Tier 3)
- **Primary GPU:** Remains **100% dedicated** to your local LLM server (`vLLM` / `Radiance` / `llama-server`) with zero VRAM contention.

### 4.2 Exact Compute & Hardware Map

```mermaid
flowchart TB
  LLM["Primary GPU (Existing Only): Main Local LLM"] <--> Callosa["Callosa Proxy + Mid-Thought Verbs"]
  Callosa <--> T1["Tier 1 (CPU, 0 VRAM, <2 ms): Universal Exergetic Bond-Graph + SCAP + Spatial Kernel"]
  T1 -- "95% ideas killed instantly" --> T3D["Dream Evolution & Hypothesis Queue"]
  T1 -- "Top 5% survivors" --> T2["Tier 2 (CPU-Only, 0 VRAM, serialized): MuJoCo / Rapier3D / CadQuery / CalculiX / ngspice / SymPy"]
  T2 -- "Distill failure loops & limits" --> Locira["Locira Memory (Archetypes + Amygdala Warnings)"]
  T3C["Tier 3 Compiler (CPU-Only ONNX / 0.6B-1.5B GGUF, 0 VRAM)"] --> T1
```

| Tier | Component | Hardware | Latency / Throughput | RAM Budget | GPU VRAM |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Tier 1** | Universal Exergetic Bond-Graph, SCAP, Stiff Integrator, 3D SDF/BVH Interference & Cutaway PNG | **9950X CPU** (Pure Rust) | `< 2 ms` / check · `50,000+` evals/sec parallel (Rayon across 16C) | `< 100 MB` | **`0 MB`** |
| **Tier 2** | **MuJoCo CPU** (contact/articulation), **Rapier3D** (Rust rigid body), **CadQuery / OpenCASCADE** (exact STEP), **CalculiX OpenMP** (FEA stress/thermal), **FEniCSx / Elmer** (PDE), **ngspice** (SPICE circuits), **SymPy / Z3 / Lean 4** (symbolic/proof), optional **OpenFOAM MPI** (CFD) | **9950X CPU** (1 job at a time, `nice -n 10`, pinned to 8–12 threads) | `0.1–30 s` (typical); `1–10 min` (heavy FEA/CFD) | `2–6 GB` | **`0 MB`** |
| **Tier 3A** | **Runtime *Thought → Mental-Model Compiler* & Thalamus** (`INT8 ONNX ~174 MB` + `0.6B–1.5B Q8_0 GGUF` via `llama-server -dev none -ngl 0`) | **9950X CPU** (AVX-512) | `~18 ms` ONNX · `~40–100 tok/s` CPU GGUF | `1–2.5 GB` | **`0 MB`** |
| **Tier 3B** | **Overnight Dream Hypothesis Engine** (Tier 1+2 CPU evaluators; generator reuses idle primary GPU overnight *or* small CPU GGUF) | **9950X CPU** (+ optional idle primary GPU) | `1,000s` of evaluated candidates per night | `2–6 GB` | **`0 MB`** *(active hours)* |
| **Tier 3C** | **One-Off LoRA / ONNX Training** (Compiler & upgraded Thalamus) | Pick 1 of 3 zero-purchase options below | `15–45 min` LoRA · `1–3 hrs` ONNX | Host / Cloud | **`0` extra GPUs** |

### 4.3 Three Zero-Extra-Hardware Options for One-Off Tier 3 Training
You **never** need to buy a second GPU to train Tier 3 models:
1. **Time-Share Your Existing Primary GPU:** Pause the LLM server briefly during an overnight window (15–45 min) to fine-tune a `0.6B–3B` LoRA compiler on synthetic Tier 1+2 traces.
2. **Ephemeral Cloud Burst (`~$1–$3` per run):** Reuse the exact Colab/cloud workflow already in `Callosa/thalamus_training/` to train the INT8 ONNX classifier or GGUF compiler LoRA, then download and run it **100% locally on CPU forever**.
3. **Direct 9950X CPU Training:** For compact cross-encoder / risk-scoring ONNX models (`< 100M` params) and symbolic/tree surrogates distilled from Tier 2, direct training on 16 AVX-512 cores is already practical.

### 4.4 Practical Workstation Guardrails for CPU Tier 2
Because ~`13 GiB` RAM is typically available during active sessions (when the main LLM server and desktop are up):
- Run Tier 2 solvers strictly **serialized (`Semaphore(1)`)**, never parallelized simultaneously.
- Cap solver threads at `OMP_NUM_THREADS=10` (leaving 6 physical cores / 12 threads free for OS, Callosa, Locira v2, and UI responsiveness).
- Run subprocesses at `nice -n 10` with hard memory (`RLIMIT_AS` or cgroup) and wall-clock timeouts.
- **Tier 2 → Tier 1 Distillation Rule:** Every time Tier 2 finds a new limit (e.g., gear root bending failure, oil boil-over threshold, MOSFET thermal runaway), auto-emit a compact Tier 1 `FailureLoop` / `Clamp` archetype into Locira so the `< 2 ms` engine catches it instantly on future turns.

---

## 5. Real-Time Live Mind's Eye Streaming Architecture

To **watch Locira v3 build and test its mental image live** as an LLM thinks:

1. **Incremental Parietal Session State (`/v3/session/{id}/patch`):**
   Accepts atomic deltas (`AddNode`, `AddBond`, `SetClamp`, `SetSource`, `RemoveElement`, `UpdatePose`) instead of resending whole models.
2. **Live SSE Event Bus (`GET /v3/stream`):**
   `tokio::sync::broadcast` channel pushes structured events to the browser with zero polling:
   - `NodeSpawned` / `BondConnected` (animates parts fading/scaling in)
   - `StateUpdated` (live $\omega$, $T$, $P$, $V$, heat flux updates — spins gears AND updates thermal heatmaps!)
   - `ScapFault` / `ExergyFault` / `SpatialFault` (flashes violating parts bright red mid-thought)
   - `FaultResolved` (smoothly clears highlight and resumes motion once Callosa reconciles)
   - `ThalamusNudge` (shows exact `<intuition>` interrupt synchronized with the `<think>` transcript)
3. **Two Callosa Integration Modes:**
   - **Explicit Verb Mode:** `[deduce]`, `[patch_model]`, `[check_model]`, `[picture]`, `[analogy]` intercepted mid-`<think>`.
   - **Passive "Mind-Reader" Mode:** Callosa's existing clause monitor streams plain-English `<think>` sentences directly into the Tier 3A CPU compiler → Tier 1 patcher → live 3D viewport, even for unprompted stock models.

When merged into Locira `main`, this viewport docks beside Locira's existing **3D Living Brain Viewer** (including Quest 3 WebXR) so you simultaneously see *memories firing* in the brain graph and the *physical mental model forming* in 3D.

---

## 6. Dream Theory & Invention Engine (Generating New Ideas Safely)

Human creativity is structured hypothesis generation ruthlessly filtered by physical reality. Locira v3 turns its microsecond Universal Kernel into an overnight **AlphaEvolve-style Discovery Loop**:

1. **Anomaly & Contradiction Hunting:**
   Whenever real experimental data, a paper, or Locira v2's `contradicts` / `collides_at_limit` audit disagrees with the current model, open a **Hypothesis Ticket** quantifying the residual error.
2. **Cross-Domain Structural Transfer (Bisociation):**
   Walk `analogous_to` edges discovered by `sleep_discover_analogies` to import proven solutions across domains:
   - *Harsh hydraulic shift shock* → analogize to *electrical switching spike* → import *RC snubber* → propose *metered orifice + accumulator shift snubber*.
   - *Transient electronics thermal spike* → analogize to *cooking boiling-water clamp* → propose *phase-change wax/vapor heat clamp*.
3. **Evolutionary Topology Mutation + Fast Filtering:**
   - **Propose:** LLM (or structural mutator) inserts/removes/swaps `TF`, `GY`, `R`, `I`, `C`, or `Clamp` elements, inverts paths, or adds feedback loops.
   - **Tier 1 Filter (`50k+/sec` on 9950X):** Immediately kills ~95% of physically impossible proposals (energy leaks, SCAP bind-ups, 2nd-law violations, 3D collisions).
   - **Tier 2 Stress-Test:** Runs surviving top ~1–5% through CPU-native MuJoCo / CalculiX / ngspice / SymPy.
4. **Abductive Missing-Element Search (Occam's Razor):**
   Ranks surviving theories explaining an open anomaly by **Fit Accuracy × Simplicity (minimum added elements) × Novelty (Pareto frontier)**.
5. **Mandatory Falsification & Quarantined Theory Lab:**
   Every surviving proposal **must** include an explicit test: *"If this theory holds, changing X produces Y; if Z occurs, discard."* All generated theories land in a quarantined **`dream_hypotheses`** table — **never** promoted into Permanent Memory (`Neocortex`) until validated through Locira's **3-Win Mastery Gate**.

---

## 7. SOTA Benchmark & Incremental Build Plan (Inside `v3/`)

### 7.1 Target Benchmarks
1. **Novel Unseen Mechanisms:** Multi-stage coaxial/coupled electromechanical-thermal rigs absent from LLM training data.
2. **Modeling-Drift Traps (`RLAWM`-style):** Subtly flawed premises and "what breaks if I lock X and Y?" prompts comparing *Bare LLM* vs. *Locira v2* vs. *Locira v3 + Callosa*.
3. **Cross-Domain Transfer Ablation:** Solve an unseen problem in Domain B using a principle learned *only* in Domain A.
4. **Interactive Physics (`PhysGym` / `LLMPhy`-style):** Infer hidden friction/thermal mass/damping parameters via closed-loop Tier 1/2 rollouts.

### 7.2 Build Milestones (Zero Disruption to Live Locira v2 on `:8777`)

| Milestone | Scope | Verification Gate |
| :--- | :--- | :--- |
| **M1: Universal Bond-Graph Core** | Add `bond_net.rs`, `scap.rs`, `exergy.rs`, and stiff `integrator.rs` in `v3/crates/locira-v3-physics/` | Same single kernel solves (a) automatic transmission, (b) steak thermal/Maillard/carryover, and (c) RC/hydraulic snubber in `< 2 ms` |
| **M2: Real-Time SSE Mind's Eye** | `/v3/session/{id}/patch`, `GET /v3/stream` SSE bus, diff-animated Three.js + thermal heatmap view | Watch transmission and steak models build, spin/heat, flash red on fault, and recover live |
| **M3: Dream Hypothesis Loop** | `v3/crates/locira-v3-dream/src/discover.rs` (anomaly tickets, bisociation, mutation, Tier 1 filtering, falsification + `v3_hypotheses` table) | Overnight CPU sweep finds valid snubber/thermal-clamp inventions and rejects 100% of perpetual-motion / bind-up mutations |
| **M4: CPU Tier 2 Escalation Bridges** | Serialized `Semaphore(1)` adapters (`nice -n 10`, timeout/RAM guard) for `CadQuery`, `ngspice`, `CalculiX`, `SymPy`, and `MuJoCo CPU` + Tier 2→1 distillation | Validated end-to-end escalation + auto-created Locira `FailureLoop` warning |
| **M5: CPU Tier 3A Thought → Model Compiler** | Synthetic dataset from Tier 1/2 → train compact local compiler (`0.6B–1.5B` GGUF or ONNX via time-shared GPU / Colab) → deploy `0` VRAM on 9950X | End-to-end modeling-drift benchmark beat vs. bare local LLM |
