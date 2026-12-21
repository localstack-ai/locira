# Changelog

Version tracked in [Cargo.toml](./Cargo.toml).

## Unreleased
- **Auto local model detection:** `ollama` provider, `GET/POST /v1/models/discover`, `/probe`, `/test`, and `⚡ Detect Local` buttons across Settings and Brain Trainer.
- **Undoable delete & permanent erase:** Multi-layer `DELETE /v1/memory/{id}` and `/restore` across Inspector, Recall, Retrace, Discoveries, and toasts.
- **Saved defaults:** `~/.locira/defaults/config.toml` (keys in `0600` `secrets.toml`) and `trainer.json` survive factory reset and seed new brains.
- **UI & Dream Lab polish:** 3-step Dream Lab pipeline, Active-Brains-only dreaming, 4-group bottom dock, hover tooltips, brain-tagged memory toasts, pop-out Curiosity terminal, and `docs/HELP_GUIDE.md`.
- **Multi-brain lifecycle & noise guard:** `locira link`, global `--home`, activate/deactivate, merge, delete, and Contamination Guard (`HTTP 422` + Clean Noise).
- **Fixed:** cross-brain poke targeting, `in_flight` default listing, and Curiosity log polling.

## 2.0.0 — 2026-12-15
- **Ephemeral Dream Lab & rollback:** `bwrap` + `overlayfs` sandbox (or `git clone --shared`), `dream_proposals` guardrails, and 1-transaction rollback (`locira dream`).
- **Revolving collision audit & L2 co-packing:** detects `contradicts`, `collides_at_limit`, `incompatible_parameterization`, and `caveat_for` edges plus `ModelSchema`.
- **3D UI overhaul:** top status pill, 12-icon dock, left Legend rail, slide-out drawer, `5s` auto-reset bolts.
- **Brain Trainer & Pi plugin:** `trainer/arxiv_reader.py`, multimodal staging, and `plugins/pi/locira.ts`.
- **Hardening:** loopback origin guard, safe snapshot restore, ONNX truncation/L2 fixes, bounded gzip decode.

## 1.1.1 — 2026-12-13
- Simplified README and added `docs/TECHNICAL_PAPER.md`.

## 1.1.0 — 2026-12-12
- Multi-brain layer toggles (`X-Locira-Layers`), autonomous discovery validation, live streaming poke logs, Hermes `--yolo` toggle, and Sandboxed Arena (`lab/`).

## 1.0.0 — 2026-12-12
- 3D Retrace flight playback, `.tar.gz` backup/restore, idle-parallel Attention queue, Hermes Desktop sessions, and interactive Curiosity runs.

## 0.1.0 — 2026-12-11
- Initial 7-crate Rust Dual-Brain engine, 7-intern recall, Mastery Gate, bi-temporal beliefs, CRSI, Curiosity, and 3D WebGL2/WebXR viewer.
