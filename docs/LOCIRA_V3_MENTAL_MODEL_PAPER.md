# Locira v3: Generative Mental Modeling, Qualitative Physics, Coarse 3D Imagery & Cross-Domain Structure Mapping

**Status:** Draft Alpha Specification (`v3.0.0-alpha.1`)  
**Isolation Path:** `/home/ai/Projects/Context engine/v3/` (standalone Cargo workspace; zero disruption to live Locira v2 on port `8777`)  
**Date:** 2026-12-22

---

## 1. Abstract & Motivation

**Locira v2 + Callosa** give a local LLM persistent declarative memory, temporal truth tracking, procedural playbooks, and mid-thought error interception. Yet human mechanical and systems intuition operates differently from retrieving text cards.

Consider how an experienced mechanic or engineer thinks about an **automatic transmission** without ever memorizing a bill of materials:

1. **Exterior boundary perception:** A rigid outer case with an input shaft and an output shaft.
2. **Boundary-to-function deduction:** Shafts penetrating a rigid housing must *spin* with low friction (bearings) and retain pressurized fluid (lip seals).
3. **Energy & torque propagation:** Changing angular velocity ratio requires internal gear meshes or planetary stages, and whenever $\tau_{\text{out}} \neq \tau_{\text{in}}$ the case *must* absorb reaction torque ($\tau_{\text{reaction}} = \tau_{\text{out}} - \tau_{\text{in}}$).
4. **Under-load shifting & thermal closure:** Automatic shifting without interrupting torque requires controlled-slip friction elements (wet clutch packs or brake bands), which require a clamping actuator (hydraulic piston + pressurized pump + spool valve body) and heat rejection (ATF circulation + cooler) for the dissipated slip power $\dot{Q} = \tau_{\text{slip}}|\omega_a - \omega_b|$.
5. **Compositional 3D imagery:** Rather than recalling a flat screenshot, the mind assembles coarse parametric 3D primitives (*housing shell, coaxial shafts, toothed gear discs, alternating clutch plate stacks*) and mentally inspects spin direction, containment, and clearance.
6. **Mechanism-based analogy:** A wet clutch pack, a hydraulic spool valve, and a MOSFET share the same abstract energy-flow signature (*small control effort modulating large main power flow*).

Locira v3 closes this gap with a **neuro-symbolic, CPU-only** cognitive architecture built side-by-side inside `v3/` so it can be developed, verified, and merged into `main` without interrupting the live v2 stack.

---

## 2. Neuroanatomical Architecture Expansion

Locira v2 models **7 brain regions**: `pfc`, `hippocampus`, `neocortex`, `basal_ganglia`, `occipital`, `temporal`, and `amygdala`. Locira v3 adds two coupled faculties running strictly on CPU (`0` GPU VRAM):

| Region / Faculty | Role in Locira v3 | Crate |
| :--- | :--- | :--- |
| **Neocortex + FBS/Bond Graph** | Stores ~48+ reusable physical **Archetypes**, abstract **Functions**, and 14 typed mechanistic relations | `locira-v3-schema` |
| **Parietal Cortex (Sketchpad)** | Holds a live session-scoped 3D relational `MentalModel` (parts, axes, dimensions, port couplings) | `locira-v3-physics` |
| **Cerebellum (Forward Model)** | Fast (`< 5 ms` CPU) deterministic kinematics, Willis planetary solver, DOF/bind-up checker, and 8-rule Physical Conscience | `locira-v3-physics` |
| **Visuospatial Imagery Engine** | Expands `MentalModel` into coarse 3D primitives, verifies analytical interference/containment/pitch-circle meshing, renders cutaway & isometric PNGs (`image` crate), and exports Three.js `SceneSnapshot` JSON | `locira-v3-spatial` |
| **Sleep Structure-Mapping & Thalamus** | Discovers cross-domain `analogous_to` edges by stripping domain nouns from Bond Graph signatures; scores ungrounded physical guessing mid-`<think>`; bridges Callosa verbs `[deduce]`, `[check_model]`, `[picture]`, `[analogy]` | `locira-v3-dream` |
| **Mind's Eye Studio & `/v3/*` API** | Standalone Axum HTTP server (`127.0.0.1:8780` default) + interactive Three.js / Canvas2D Studio; exports `v3_router(state)` for 1-line merge into v2 | `locira-v3-server` |

```mermaid
flowchart LR
  Prompt["Exterior Boundary Description"] --> Deduce["Phase 1: Abductive Graph Walk (locira-v3-schema)"]
  Deduce --> Draft["Draft Functional Slots + Archetypes + Warnings"]
  Draft --> Model["Phase 2: Parietal MentalModel (locira-v3-physics)"]
  Model --> Physics["Kinematics, Willis Solver & 8-Rule Physical Conscience"]
  Model --> Spatial["Phase 3: 3D Primitives, Collision & PNG Cutaway (locira-v3-spatial)"]
  Physics --> Verbs["Phase 4: Callosa Mid-Thought Verbs & Thalamus (locira-v3-dream)"]
  Spatial --> Verbs
  Dream["Sleep Structure-Mapping (analogous_to)"] --> Deduce
  Verbs --> Server["locira-v3-server (/v3/* & Mind's Eye UI)"]
```

---

## 3. Phase 1 — Mechanistic Archetypes & Typed Graph (`locira-v3-schema`)

### 3.1 Paynter Bond Graph Energy Domains
Every physical archetype communicates through typed `EnergyPort` interfaces carrying conjugate **effort ($e$) × flow ($f$)** variables:

| Domain | Effort ($e$) | Flow ($f$) | Units |
| :--- | :--- | :--- | :--- |
| `MechanicalRotation` | Torque ($\tau$) | Angular velocity ($\omega$) | `N·m`, `rad/s` |
| `MechanicalTranslation` | Force ($F$) | Velocity ($v$) | `N`, `m/s` |
| `Hydraulic` | Pressure ($P$) | Volumetric flow ($Q$) | `Pa`, `m³/s` |
| `Pneumatic` | Pressure ($P$) | Volumetric flow ($Q$) | `Pa`, `m³/s` |
| `Electrical` | Voltage ($V$) | Current ($I$) | `V`, `A` |
| `Thermal` | Temperature ($T$) | Heat flow ($\dot{Q}$) | `K`, `W` |
| `ControlSignal` | Command level ($u$) | Signal state ($s$) | `norm`, `bool` |

### 3.2 Four-Facet Archetype Representation
Each `Archetype` captures:
1. **Form:** Canonical `GeometryHint` (`Cylinder`, `HollowCylinder`, `GearDisc`, `PlanetarySet`, `ClutchPackStack`, `HousingShell`, `Box`, `Toroid`) with default proportions and visual description.
2. **Ports:** Required and optional `EnergyPort` interfaces (`PowerIn`, `PowerOut`, `PowerBidirectional`, `ControlModulator`, `ReactionGround`, `ThermalDissipation`, `FluidSupply`).
3. **Qualitative Operating Regimes:** Piecewise behaviors such as `open` ($F_{\text{clamp}} = 0$), `slipping` ($0 < F_{\text{clamp}} < F_{\text{lock}}$), and `locked` ($F_{\text{clamp}} \ge F_{\text{lock}}$).
4. **Failure Loops:** Causal chains (`trigger -> chain -> amygdala_warning`) that feed directly into Amygdala risk surfacing during deduction.

### 3.3 14 Typed Mechanistic Edge Relations (`MechanismEdgeRel`)
- **Abductive / Functional:** `requires_function`, `realized_by`, `analogous_to`
- **Physical / Energy:** `couples_rotation`, `couples_translation`, `reacts_torque_to`, `actuates`, `seals`, `dissipates_heat_to`, `supplies_fluid_to`
- **Spatial:** `coaxial_with`, `concentric_inside`, `meshes_with`, `mounted_in`

### 3.4 Additive SQLite Schema
Isolated in `V3Store` using `v3_`-prefixed tables (safe to merge directly into Locira v2's `memory.db` with zero collisions):
- `v3_functions` — abstract functional slots
- `v3_archetypes` — serialized 4-facet archetypes
- `v3_archetypes_fts` — FTS5 virtual table for instant lexical search
- `v3_archetype_edges` — typed directed edges with rationale & weight
- `v3_mental_models` — persisted Parietal `MentalModel` JSON graphs
- `v3_analogies` — cross-domain structure-mapped analogy records

### 3.5 Graph-Driven Abductive Deduction
`parse_boundary_spec(text)` extracts exterior ports, housing/fluid context, and performance requirements without hardcoding machine bills of materials. `deduce_from_boundaries(store, spec)` seeds initial functional nodes, then performs breadth-first graph traversal over `requires_function` → `realized_by` → transitive physical support edges (`actuates`, `supplies_fluid_to`, `dissipates_heat_to`, `reacts_torque_to`, `seals`), emitting explicit `DeductionStep` proof chains, ranked `FunctionalSlot`s, and `amygdala_warnings`.

---

## 4. Phase 2 — Parietal Mental Model & Qualitative Physics Kernel (`locira-v3-physics`)

### 4.1 Core Governing Equations
1. **External Gear Mesh:**
   $$\omega_b = -\omega_a \frac{N_a}{N_b}$$
2. **Internal Gear Mesh (ring–planet):**
   $$\omega_b = +\omega_a \frac{N_a}{N_b}$$
3. **Willis Planetary Gearset Equation:**
   $$Z_s \omega_s + Z_r \omega_r = (Z_s + Z_r)\omega_c$$
   Whenever any two member speeds are known, the third is solved analytically; whenever any two members are rigidly locked together ($\omega_i = \omega_j$), the entire set locks at 1:1 ($\omega_s = \omega_c = \omega_r$).
4. **Friction Clutch Torque Capacity & Slip Power:**
   $$\tau_{\max} = \mu N_{\text{faces}} r_{\text{eff}} F_{\text{clamp}}$$
   $$\dot{Q}_{\text{slip}} = \tau_{\text{slip}} \cdot |\omega_a - \omega_b|$$
5. **Housing Torque Reaction Balance:**
   $$\tau_{\text{reaction}} = \tau_{\text{out}} - \tau_{\text{in}}$$

### 4.2 Eight-Rule Physical Conscience Checker
`check_mental_model(model)` executes deterministically on CPU in `< 5 ms` and reports structured `PhysicsViolation` items with severity (`Fatal`, `Warning`, `Info`) and actionable repair hints:

| Code | Rule |
| :--- | :--- |
| `BIND_UP_OVERCONSTRAINED` | Contradictory speed constraints on the same rotating member (`|Δω| > 1e-4 rad/s`) |
| `FREEWHEEL_UNDERCONSTRAINED` | Active input present, yet output member angular velocity remains unconstrained |
| `MISSING_TORQUE_REACTION` | Ratio $\neq 1.0$ without a grounded reaction path into the housing |
| `UNACTUATED_CLUTCH` | Engaged/slipping friction clutch lacks an `Actuates` control link |
| `UNCOOLED_SLIP_HEAT` | Slipping clutch generates measurable heat ($\dot{Q} > 0$) without a `DissipatesHeatTo` path |
| `UNSUPPORTED_ROTATING_SHAFT` | Rotating shaft lacks a `BearingSupport` connection to a grounded housing |
| `UNSEALED_FLUID_BOUNDARY` | External rotating shaft exits a fluid-containing housing without a `DynamicSeal` |
| `ENERGY_IMBALANCE` | Mechanical power output exceeds input + tolerance without an auxiliary power source |

---

## 5. Phase 3 — Coarse 3D Mental Imagery & Spatial Interference (`locira-v3-spatial`)

- **Parametric Proxy Expansion (`geometry.rs`):** Maps every `PartInstance` into concrete mm-scale 3D primitives (`SolidCylinder`, `HollowCylinder`, `GearDisc`, `DiscStack`, `Box3D`) with world AABBs and semantic coloring.
- **Analytical Spatial Verification (`collision.rs`):**
  - Coaxial cylinder/annulus overlap (`SolidInterference`) respecting intentional mating interfaces (shaft↔bearing, clutch hubs, seals, housings).
  - Parallel-axis external gear pitch-circle distance check: flags `GearsNotMeshing` when separated beyond backlash tolerance, `GearInterference` when crushed past root circles.
  - Housing containment check (`PartExceedsHousing`) verifying non-external internal components stay inside the housing cavity.
  - Bearing concentricity check (`BearingShaftMismatch`) comparing bearing bore against shaft outer radius (`> 1.5 mm` tolerance).
  - Radial gap check (`ClearanceTight`) warning when unrelated non-mating coaxial parts sit within `< 1.0 mm`.
- **Zero-VRAM CPU Software Rendering (`render.rs`):** Produces longitudinal cutaway PNGs (housing cross-section, gear tooth profiles, alternating clutch plate stacks, axis line, spin direction chevrons, red violation outlines) and depth-sorted isometric 3D PNGs directly via the `image` crate for multimodal VLM inspection.
- **Three.js Mind's Eye Snapshot (`scene.rs`):** Emits JSON primitive descriptors with live `omega_rad_s` and violation severity for smooth interactive 3D viewing.

---

## 6. Phase 4 — Structure-Mapping Dream Analogies, Thalamus Trigger & Callosa Verbs (`locira-v3-dream`, `locira-v3-server`)

### 6.1 Gentner Structure-Mapping During Sleep
`compute_structural_analogy(a, b)` strips physical domain labels and compares two archetypes solely by:
- `BondElementClass` match (`ControlledDissipator`, `OneWayGate`, `InertiaStorage`, `ComplianceStorage`, `Transformer`, `ThreePortDivider`, `FlowModulator`, etc.)
- Normalized `PortRole` multiset Jaccard similarity
- Operating-regime behavior vector (`dissipates_energy`, `locks_ports`, unidirectional/modulating cues)

`sleep_discover_analogies(store, min_score)` idempotently populates `v3_analogies` and inserts cross-domain `analogous_to` edges into `v3_archetype_edges`.

### 6.2 CPU Thalamus Physical-Guessing Detector
A deterministic sub-millisecond gate (`ρ >= 1.0`) watches `<think>` clauses for ungrounded physical/spatial claims (gears, clutches, torque, ratios, hydraulic pressure, clearances, hand-wave hedging like *"probably"*, *"somehow"*, *"both clutches"*, *"fits inside"*). It stays silent on software/general prose and suppresses duplicate interrupts once `[check_model]` or `[picture]` has already run.

### 6.3 Callosa Mid-Thought Verbs
Both bracket syntax and self-closing XML syntax are supported:
- `[deduce "..."]` / `<brain op="deduce" query="..." />`
- `[check_model <model>]` / `<brain op="check_model" model="..." />`
- `[picture cutaway|isometric]` / `<brain op="picture" view="cutaway" />`
- `[analogy "<archetype>"]` / `<brain op="analogy" target="..." />`

### 6.4 HTTP API (`locira-v3-server`)
Defaults to `127.0.0.1:8780` (never conflicts with live Locira v2 on `8777`):
- `GET /` — Mind's Eye 3D Studio (Three.js + automatic Canvas2D cutaway fallback)
- `GET /v3/health`
- `GET /v3/archetypes`, `POST /v3/archetypes`
- `POST /v3/deduce`
- `POST /v3/model/check`
- `POST /v3/model/picture?view=cutaway|isometric`
- `GET /v3/analogies`, `POST /v3/sleep/analogies`
- `POST /v3/thalamus/scan`
- `POST /v3/verb`
- `GET /v3/demos/{name}`

---

## 7. Zero-Downtime Merge Plan into `main`

When ready to promote Locira v3 into the main Locira v2 binary:

1. **Workspace integration:** Add `v3/crates/*` (or move into `crates/`) to root `Cargo.toml` members.
2. **Additive SQLite migration:** Execute `V3_SCHEMA_SQL` (`CREATE TABLE IF NOT EXISTS v3_*`) during Locira v2's `PRAGMA user_version` migration step — zero edits to existing v2 tables (`items`, `edges`, `lessons`, `belief_triples`).
3. **Router merge:** Inside `crates/locira-server/src/lib.rs`, mount `locira_v3_server::v3_router(v3_state)` with `.merge(...)` on the existing Axum `Router`.
4. **Sleep hook:** Call `locira_v3_dream::sleep_discover_analogies(&v3_store, 0.55)` at the tail of `locira sleep`.
5. **Callosa verb bridge:** Register `deduce`, `check_model`, `picture`, and `analogy` in Callosa's `src/cognitive/verbs.rs` forwarding to `/v3/verb`, and feed the physical-risk score into Callosa's `ThalamusManager`.
