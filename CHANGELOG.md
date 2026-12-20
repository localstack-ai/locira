# Changelog

All notable changes to Locira are documented in this file. The workspace version in [Cargo.toml](./Cargo.toml) is indexed on every push/release.

## [Unreleased]

### Added
- **`locira link` CLI & Global `--home` Override (`crates/locira-cli/src/main.rs`, `crates/locira-store-sqlite/src/dual_brain/mod.rs`, `plugins/hermes/locira/__init__.py`):** Added `locira link <SRC_ID> <DST_ID> [--rel <rel>] [--weight <w>] [--permanent] [--home <dir>]`, global `--home` override, `LOCIRA_HOME_OVERRIDE` -> `LOCIRA_HOME` -> `~/.locira` home precedence, and Hermes plugin `memory_link` + `memory_poke_resolve` tools.
- **Multi-Brain Lifecycle: Activate/Deactivate, Merge & Delete (`crates/locira-core/src/brains.rs`, `crates/locira-server/src/lib.rs`, `ui/`):** Added `active_brains` and `ignored_brains` registry fields, `PUT /v1/brains/active`, `POST /v1/brains/{id}/active`, `POST /v1/brains/merge` (combine multiple brains into an existing or new brain), and `DELETE /v1/brains/{id}?delete_files=true|false` (unregister keeping files or permanently delete the brain directory).
- **System/Harness Contamination Guard & Noise Cleaner (`crates/locira-core/src/contamination.rs`, `ambient.rs`, `dual_brain/mod.rs`, `locira-server/src/lib.rs`, `plugins/hermes/locira/__init__.py`):** Added `detect_system_contamination` gating remember writes (HTTP `422` unless `force: true`), `POST /v1/brains/{id}/guard`, `POST /v1/brains/{id}/scan-noise` (dry-run & soft-delete cleanup), ambient boilerplate filtering, and Hermes `_is_isolated_domain_brain()` skipping `[kanban]` sync and session distillation on isolated domain brains.
- **Active-Brains-Only Dreaming & Explainer (`crates/locira-server/src/lib.rs`, `ui/`):** Scoped Auto-Sleep, Live DB Sync Watcher, `POST /v1/dream/run-active`, and `POST /v1/dream/audit-collisions?scope=active_brains` strictly to **Active Brains**, and added a plain-English Dream Explainer card + active targets bar in the Dream Lab UI.
- **HUD Reorganization, Universal Tooltips, Brain-Tagged Memory Toasts & Curiosity Pop-Out Terminal (`crates/locira-core/src/types.rs`, `locira-cli`, `locira-mcp`, `locira-server`, `ui/`):** Reorganized the 12-icon `#quickDock` into 4 workflow groups (`Brains & Data`, `Explore & View`, `Sleep, Dream & Learning`, `System`), added `data-tip` tooltips across static and dynamic controls (with `title` fallback promotion), populated `brain_id`/`brain_name` on `TelemetryEvent::MemoryCreated` to display target brain names on incoming memory toasts & status pills, and added `↗ Pop Out` and `⤢ Bigger Terminal` controls on floating Curiosity worker cards.

### Fixed
- Fixed cross-brain poke targeting by passing `LOCIRA_HOME_OVERRIDE` / `LOCIRA_HOME` and target brain home in `build_poke_prompt_for_home` plus `--home` in Hermes `_run_cli`, showing `in_flight` pokes by default in `locira poke list` when `--status` is omitted, reporting `locira_home` in `poke resolve` errors, and reading `lr.log || lr.output` when polling expanded Curiosity worker card logs.

## [2.0.0] - 2026-12-15

### Added
- **Ephemeral Dream Lab Sandbox (`crates/locira-core/src/dream_sandbox.rs`):** OS-isolated execution wrapper (`bwrap` + unprivileged `overlayfs` on Linux with `git clone --shared` fallback, read-only `$HOME` / `~/.locira/` / `.locira/`, masked credentials, disabled `remote.origin.pushurl`, and scoped per-run `X-Locira-Dream-Token`) plus MCP/HTTP Dream tools (`memory_consolidate`, `memory_supersede`, `memory_link`, `memory_propose_patch`).
- **Bi-Temporal Tidying, Guardrails & Single-Transaction Rollback (`crates/locira-store-sqlite/src/dual_brain/dream.rs`, `schema.rs`, `jsonl.rs`):** Added `dream_runs`, `dream_proposals`, `edges.reason`, `edges.dream_run_id`, `items.dream_run_id`, and `metadata_json` JSONL round-tripping. Rust-enforced guardrails route `pinned`, `rule`/`preference`/`decision`, `file_anchors`, and `Graduated` playbooks into `dream_proposals` while supporting atomic `rollback_dream_run` and `locira dream` CLI commands (`status`, `proposals`, `approve`, `reject`, `apply-patch`, `rollback`).
- **Offline Revolving Cross-Chunk Collision Engine & L2 Caveat Co-Packing (`sleep_llm.rs`, `researcher.rs`, `dream.rs`):** Added Pass-2 topic-cluster collision audits driven by a revolving cursor (`meta.collision_audit_cursor`) and cross-topic singleton pooling, populating `COLLISION_RELS` (`contradicts`, `collides_at_limit`, `incompatible_parameterization`, `caveat_for`) and structured `ModelSchema` fields. `LeadResearcher` co-packs `[Schema Constraints]` and `[Active Cross-Memory Collisions]` under top-ranked L2 items within `dream.max_inline_collision_tokens` while stripping raw `#ID`s.
- **Apple/DJI-Inspired 3D UI Remodel & 5-Second Auto-Reset (`crates/locira-server/ui/`):** Replaced overlapping panels with a floating glass top pill, a single collapsible right-hand drawer (`Simple` and `Advanced` modes), a non-overlapping left Node Inspector (`Model Schema` + clickable `Cross-Memory Collisions`), color-coded 3D collision synapses, and Dream Lab proposal/rollback/audit controls. Memory recalls and clicks fire non-freezing 2s electric synapse bolts that fade over 2s and cleanly auto-reset back to `Brain Idle` after 5s with no click required.
- **Overnight Multimodal Brain Trainer & Primary-Source arXiv Reader (`trainer/`, `/v1/trainer/*`):** Host-native multi-cycle curriculum trainer with Phase-0 web surveys, `.ctxpack` sub-brain export, `.locira/media_staging/` multimodal media ingestion, and full-equation arXiv Atom + HTML/ar5iv equation & conclusion verification (`trainer/arxiv_reader.py`).
- **Pi Coding Agent Extension & `pcb-spice` Arena Track (`plugins/pi/locira.ts`, `lab/tracks/pcb-spice/`):** Cross-harness TypeScript extension with host/container path auto-discovery and `--delta` recall.
- **Contradiction-Driven Playbook Supersession, Anti-Scalar-Flattening & Domain Isolation:** Sleep and study loops demote/supersede contradicted Basal Ganglia playbooks, preserve evolving equations + derivative tuples, and isolate scientific sub-brains from global formatting preferences.

### Fixed
- Full hardening & reliability pass across all 7 Rust crates, 3D WebGL2/WebXR UI, plugins, and Arena Lab: loopback CORS/Origin mutation lockdown, safe SQLite snapshot replacement, ONNX query truncation & vector L2 normalization, `FeedbackSignal` CPU weight tuning, `LessonScope::Project` promotion guard, UID/JSONL safety, bounded gzip pack/backup decoding, `memory_remember` / `sync_turn` / `--delta` plugin fixes, and multi-layer 3D UI routing.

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
