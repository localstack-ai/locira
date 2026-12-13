# Changelog

All notable changes to Locira are documented in this file. The workspace version in [Cargo.toml](./Cargo.toml) is indexed on every push/release.

## [1.1.1] - 2026-12-13

### Documentation
- Rewrote `README.md` into an approachable quick-start overview with a **Heads Up** testing disclaimer noting primary day-to-day testing with `Inkling-2-Mini-IQ4R` and `Hermes` (`Hermes Agent`).
- Added [`docs/TECHNICAL_PAPER.md`](./docs/TECHNICAL_PAPER.md) with the complete architecture, scoring equations, schema details, and benchmark tables.

## [1.1.0] - 2026-12-12

### Added
- **Multi-Brain Layer ON/OFF Toggles & Layer-Scoped Ops** (`crates/locira-server/src/lib.rs`, `ui/`, `crates/locira-store-sqlite/src/dual_brain/mod.rs`): added independent ON/OFF layer toggles for Permanent Brain and each registered Project Brain (`X-Locira-Layers`), scoping Sleep, Attention, Curiosity, and Recall to enabled layers, plus automatic overnight sleep across all registered project brains and clean startup-project reporting in `GET /v1/projects`.
- **Autonomous Discovery Self-Validation & Pending-Only Inbox** (`crates/locira-store-sqlite/src/dual_brain/curiosity_self.rs`, `mod.rs`, `crates/locira-mcp`, `crates/locira-cli`, `plugins/hermes/locira/__init__.py`): self-researched discoveries now auto-verify or auto-debunk via explicit empirical verdicts (`VERDICT: VERIFIED` / `VERDICT: REFUTED`), Mastery Gate lesson evidence, repeated helpful recall usage, and Sleep consolidation (`locira_discovery_verify`, `memory_discovery_verify`, `locira curiosity verify|auto-validate`). Resolved discoveries are removed from the default pending list while surfacing `pending · verified · debunked` counts in the UI.
- **Live Streaming Dispatch Logs, Pop-Out Window & Target-Brain Isolation** (`crates/locira-core/src/attention.rs`, `crates/locira-server/src/lib.rs`, `ui/js/hud.js`, `crates/locira-cli/src/main.rs`): added real-time dispatch streaming inside poke cards, `⤢ Expand` modal, and `↗ Pop Out Window`, persisted `logs/poke-<id>.log` history, tail-prioritized failure excerpts, orphan `in_flight` recovery, and `LOCIRA_HOME_OVERRIDE` / `LOCIRA_PROJECT_ROOT_OVERRIDE` target-brain isolation.
- **Explicit Hermes YOLO Mode Toggle (`--yolo`)** (`crates/locira-core/src/config.rs`, `attention.rs`, `ui/`): added `attention.hermes_yolo` (safe `false` default on host) with toggles in Settings → Agent Harnesses and the Attention Ops drawer.
- **Sandboxed Self-Improvement Arena (`lab/`)** (`lab/`): Dockerized side-by-side & Locira-only autonomous benchmark harness with persistent Control Center (`:8790`), live charts/tooltips, containerized 3D Brain Viewer (`:8791`), and Lean 4 + Zig tracks (`58/60` across 5 exams, `-19.6%` turns, `-22.5%` tool calls, `-12.8%` tokens vs. stock baseline, `8` graduated playbooks).

### Fixed
- Prevented `setup_hermes.py` from overwriting `[project]` identity (`name` / `uid`) inside `.locira/config.toml`, avoiding duplicate project rows when mounting workspaces into Docker.
- Removed `-Q` from dispatched `hermes chat` commands and set `NO_COLOR=1` so live attention/curiosity logs stream cleanly into the terminal UI.

## [1.0.0] - 2026-12-12

### Added
- **3D Retrace Call History & Unified Flight Bar** (`crates/locira-server/ui/js/retrace.js`, `index.html`, `/v1/viewer/traces`): inspect the 50 most recent recall and Curiosity calls in a clean two-view drawer (full-height call list + selected trace inspector) with a unified zero-duplication bottom flight dock, follow ranked Prefrontal Cortex finalists with speed-up/slow-down easing, view camera-facing preview cards with proximity-faded audio/video playback, adjust travel speed (`0.1×`–`2×`), zoom/scroll-to-cursor/middle-mouse-pan, toggle thin Brain Region signal lines, and see anatomical Brain Region labels across the UI.
- **Non-Truncating Status Pill, Rich Structured Tooltips, 7-Tab Settings & Global Defaults** (`crates/locira-server/ui/index.html`, `universe-hud.css`, `hud.js`, `/v1/settings/save-default`, `/v1/settings/reset`): separated Live Firing State into a dedicated center pill so status text is never clipped by the right toolbar, upgraded hover tooltips (`data-tip`) across all 108 setting rows and HUD controls to explain `↑ Higher`/`↓ Lower`, `✓ On`/`○ Off`, and `◆ Options` effects, kept factory release defaults cleanly offline and unopinionated (`cpu_builtin`, `cpu_default`, `notify`, opt-in features), and synced setting edits automatically to `~/.locira/config.toml`.
- **Full Brain & Settings Backup and Restore** (`crates/locira-store-sqlite/src/backup.rs`, `pool.rs`, `/v1/backup/export`, `/v1/backup/restore`, `locira backup` / `locira restore`): added 1-click **⬇ Backup Brain & Settings** and **⬆ Restore Brain & Settings** in Settings and CLI commands producing SHA-256 verified POSIX USTAR `.tar.gz` archives with clean `VACUUM INTO` SQLite snapshots, JSONL mirrors, `assets/` & `thumbs/`, `config.toml`, `brains.json`, and 3D viewer settings, plus automatic pre-restore safety backups and hot-swapped live reload.
- **Autonomous & Idle-Parallel Attention Queue + Hermes Desktop Streaming** (`crates/locira-core/src/attention.rs`, `crates/locira-server/src/lib.rs`, `/v1/attention/status`, `/v1/attention/process`, `/v1/attention/open-desktop`):
  - Wakeable background ticker with Quiet Hours override, configurable max messages per cycle, stale `in_flight` recovery on startup, and 30-minute default wait timeout with multi-bot snooze guidance.
  - Visible per-poke Hermes Desktop sessions by default (`attention.hermes_session_mode = "per_poke"`) so every run appears directly in Hermes Desktop's Recents sidebar, with optional `bot_chat` mode in Settings for Bot Mode's canonical `Bot Chat`.
  - Idle-aware parallel bursts (`attention.max_concurrent = 1` busy, `attention.idle_max_concurrent = 4` when Sleep, recent Recall/MCP traffic, Hermes gateway `active_work`, and CPU load are idle), running up to 4 concurrent Desktop sessions in parallel.
- **Interactive Curiosity Run, Live Link-Threshold Sync & Multi-Brain Profiles** (`crates/locira-core/src/brains.rs`, `/v1/curiosity/run`, `/v1/brains`, `/v1/harnesses`): one-click **Run Curiosity Cycle Now** with custom spur questions and 3D Curiosity Waves, dynamic similarity-edge rebuild/pruning on `media.link_threshold` / `media.near_dup`, multi-brain isolation with Hermes `profile.yaml` `display_name` & Bot Mode detection, and all-harness command/notify/live testing.

### Fixed
- Prevented self-feeding Attention poke loops by ignoring `[LOCIRA ATTENTION POKE` prompts in both `plugins/hermes/locira/__init__.py` (`sync_turn`) and `crates/locira-store-sqlite/src/dual_brain/attention_store.rs` (`scan_attention_pokes`).
- Made MCP `initialize` `serverInfo.version` track `CARGO_PKG_VERSION` dynamically instead of a hardcoded `"0.1.0"`.

## [0.1.0] - 2026-12-11

### Added
- Initial Dual-Brain Rust cognitive memory engine (`locira-core`, `locira-store-sqlite`, `locira-infer-onnx`, `locira-media`, `locira-server`, `locira-mcp`, `locira-cli`), 7-intern parallel recall + local quantized ONNX embeddings/reranking, Mastery Gate, Bi-Temporal `belief_triples`, Bounded CRSI, Proactive Curiosity & Sleep Dreaming, Emergent Self-Model, and 3D WebGL2/WebXR Brain Atlas.
