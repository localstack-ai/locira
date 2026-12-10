# Locira

**Local-first, CPU-native Rust cognitive multimodal memory system** built around a **Two-Tier Brain Topology** (always-on Permanent Brain + per-project `.locira/` Brain), **Lead Researcher + 7 Parallel Specialist Interns**, a **Mastery Gate** for proven-repeated-success procedural learning, and a **60/90 FPS 3D Living Brain Visualizer & Live Tuning GUI** (WebGL2 + WebXR).

See [SPEC.md](./SPEC.md) for the complete `v3.0-detailed` architecture and API specification.

## Core Concepts

- **Two-Tier Brain:**
  - **Permanent Brain (`~/.locira/permanent/`):** Always active across projects; holds graduated universal skills/playbooks, rules, preferences, and a cross-project registry.
  - **Per-Project Brain (`<project>/.locira/`):** Travels inside each project folder (`memories.jsonl`, `config.toml`, `memory.db`, `thumbs/`).
- **Mastery Gate:** AI-discovered lessons start as `candidate` (1 win) -> `probationary` (2 wins) -> `graduated` into Permanent Memory only after passing `>= 3` successes across `>= 2` distinct sessions.
- **7 Parallel Specialist Interns:** `permanent`, `visual`, `archivist` (FTS5 BM25), `associator` (`vec_text` INT8 / 1-bit shortlist), `connector` (associative graph), `historian`, and `auditor`.
- **3D Living Brain Atlas:** Anatomical visualization across `pfc`, `hippocampus`, `neocortex`, `basal_ganglia`, `occipital`, `temporal`, and `amygdala`, with live synaptic firing over `WS /v1/recall/stream` and cross-process telemetry.

## Quick Start

```bash
cargo build --release --bin locira
./target/release/locira init --name my-project --summary "My workspace"
./target/release/locira remember --kind decision --title "API format" --content "Use snake_case JSON"
./target/release/locira recall "API JSON format" --json
./target/release/locira ui --open
```

## Workspace Crates

- `locira-core` — Domain types, deterministic brain region mapping, Mastery Gate math, Intent Router, Lead Researcher, 7-Intern coordinator, secret scrubber, vector quantization, traits.
- `locira-store-sqlite` — WAL SQLite + 1-Writer/N-RO pool + FTS5 + INT8/1-bit vectors + bidirectional JSONL sync + Sleep Consolidation + `.ctxpack`.
- `locira-infer-onnx` — Local CPU inference provider & model manifest manager.
- `locira-media` — Two-phase non-blocking all-media ingest (images/thumbnails/pHash, documents, audio/video metadata).
- `locira-server` — `axum` HTTP/WS API, embedded 3D Living Brain UI, telemetry bridge, Streamable HTTP MCP.
- `locira-mcp` — Stdio MCP server exposing 10 universal memory & Mastery Gate tools.
- `locira-cli` — Unified `locira` CLI binary & benchmark suite (`locira bench`).
