# Evolving Locira In Place — Audit Summary

**Takeaway:** Keep `/home/ai/Projects/Context engine` (`Locira v2.0.0`). Do **not** rewrite it from scratch — the clean-room rebuild (`locira-next`) lost the 3D Living Brain, Quest 3 WebXR, full ONNX/trainer pipelines, ~118 tests, and native Hermes/Pi plugins. Fix 14 targeted items across 4 priority tiers instead.

## What to Keep
- 3D Living Brain & WebXR UI (`brain-atlas.js`, `retrace.js`, `vr-quest.js`)
- Cognitive core (`researcher.rs`, `sleep_llm.rs`, `attention.rs`, `rsi.rs`, `mastery.rs`, `contamination.rs`, `belief.rs`)
- Backup engine (`backup.rs`), Python Brain Trainer (`trainer/`), native Hermes/Pi plugins, `benchmarks/`, `lab/`, and inline tests

## 4-Phase Roadmap

| Phase | Items | Fix |
| :--- | :--- | :--- |
| **P0 Security** | `P0.1–P0.4` | Restrict CORS + validate `Host` + pair LAN/VR tokens; move API keys to `0600` `secrets.toml` (exclude from backups); harden `bwrap` sandbox & CSPRNG dream tokens; pin real ONNX SHA-256 checksums & commercial-safe licenses (replace `MobileCLIP` with `SigLIP 2`) |
| **P1 Speed & Bugs** | `P1.1–P1.5` | Stop rewriting full `memories.jsonl` on every write; add in-memory `VectorSlab`; version `vec_text`/`vec_visual` by `model_id`+`dims` & fix visual vector space; stream SHA-256 & batch doc embeddings in `locira-media`; add `locira forget [--hard]` & purge |
| **P2 Runtime** | `P2.1–P2.4` | Daemon-first proxy for `locira mcp`/CLI; numbered `PRAGMA user_version` migrations; hide disabled MCP tools; throttle idle 3D frame rate |
| **P3 Structure** | `P3.1–P3.2` | Move-only split of 4 huge files (`dual_brain/mod.rs`, `locira-server/src/lib.rs`, `hud.js`, `locira-cli/src/main.rs` = `34,227` LOC); unify installers into `locira setup` + checksum-verified `install.sh` |

## Verification Rule
Apply each phase in small, separate PRs. Run `cargo test --workspace` and the matching `benchmarks/` scripts after every step — never mix behavior changes with file splits.
