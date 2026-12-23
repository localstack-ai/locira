# Locira v3 (Isolated Alpha Workspace)

Standalone workspace implementing Locira v3's **Generative Mental Modeling, Qualitative Physics, Coarse 3D Imagery, and Cross-Domain Structure Mapping** — built separately inside `v3/` so the live Locira v2 server (`127.0.0.1:8777`) is never interrupted.

See [docs/LOCIRA_V3_MENTAL_MODEL_PAPER.md](../docs/LOCIRA_V3_MENTAL_MODEL_PAPER.md) for the full design specification and merge plan.

## Crates

- `locira-v3-schema` (Phase 1): Bond Graph energy ontology, 4-facet mechanistic archetypes, 14 typed relations, SQLite + FTS5 store, and abductive boundary deduction.
- `locira-v3-physics` (Phase 2): Parietal `MentalModel`, external/internal gear & Willis planetary solver, clutch slip heat, and 8-rule Physical Conscience checker.
- `locira-v3-spatial` (Phase 3): Parametric 3D proxy primitives, analytical collision/housing/pitch-circle checker, pure-Rust cutaway & isometric PNG renderer (`0` GPU VRAM), and Three.js `SceneSnapshot`.
- `locira-v3-dream` (Phase 4A): Gentner Structure-Mapping cross-domain analogy discovery, CPU Thalamus physical-guessing detector, and Callosa verb bridge (`[deduce]`, `[check_model]`, `[picture]`, `[analogy]`).
- `locira-v3-server` (Phase 4B): Standalone Axum server (`127.0.0.1:8780` default), CLI (`serve`, `demo`, `bench`), and Mind's Eye 3D Studio UI.

## Quick Commands

```bash
cd v3
cargo test --offline --workspace
cargo run --offline --bin locira-v3 -- demo all
cargo run --offline --bin locira-v3 -- bench
cargo run --offline --bin locira-v3 -- serve --host 127.0.0.1 --port 8780
```
