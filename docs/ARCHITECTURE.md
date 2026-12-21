# Locira Architecture

Short overview of how **Locira** stores, searches, and maintains local memory on CPU.

## Core Ideas

1. **Two-tier local brains:**
   - **Permanent Brain (`~/.locira/permanent/`):** universal rules, preferences, and graduated skills.
   - **Project Brains (`<project>/.locira/`):** project-scoped notes (`memories.jsonl` + local SQLite `memory.db`).
   - Optional isolated domain brains block unrelated system noise (`contamination.rs`).
2. **7 brain regions:** `pfc` (rules/goals), `hippocampus` (episodes & `1/3`–`2/3` lessons), `neocortex` (long-term facts), `basal_ganglia` (proven `3/3+` playbooks), `occipital` (images/video + `dHash`), `temporal` (audio/docs/chunks), `amygdala` (warnings/quarantined habits).
3. **3-Win Mastery Gate:** Lessons stay project-local (`1/3` candidate → `2/3` probationary) until **`>= 3` wins across `>= 2` sessions** (`trust >= 0.75`). Repeated failures drop trust and quarantine into `amygdala`.

## 7-Intern CPU Recall Pipeline

1. **Parallel CPU interns:** `permanent`, `visual`, `archivist` (FTS5 BM25), `associator` (`int8`/1-bit vectors + optional `bge-small`), `connector` (graph hops), `historian` (timelines/deadlines), `auditor` (warnings & stale `file_anchors`).
2. **Fusion & compression:** RRF fusion + optional CPU ONNX reranker (`ms-marco-MiniLM-L-6-v2-int8`) + `--delta` session deduplication (`−75%+` tokens).
3. **No-download fallback:** Pure `FTS5` + `int8` runs in `~1.2–3.1 ms` CPU `p50`.

## Maintenance & Safety

- **Bi-temporal truth:** `supersedes` chains keep current recall fresh while `--as-of` reads past dates.
- **Sleep & Dream Lab:** Deduplicates, links memories, runs revolving conflict audits (`contradicts`, `collides_at_limit`, `incompatible_parameterization`, `caveat_for`), and stages protected edits (`pinned`, `rule`, `file_anchors`, graduated playbooks) into `dream_proposals`. Runs inside isolated sandboxes (`bwrap` + `overlayfs` or `git clone --shared`) with 1-click rollback.
- **Proactive Curiosity & SIM:** Opt-in gap research (`Origin::SelfResearched`) and self-improvement tracking (`locira rsi`) with rollback.
- **Secrets & Interfaces:** Redacts keys before writing to disk; single binary with CLI, stdio/HTTP MCP, `.ctxpack` packs, and Three.js WebGL2/WebXR **3D Living Brain Viewer** (`./scripts/open-viewer.sh` / `./scripts/start-vr-https.sh`).
