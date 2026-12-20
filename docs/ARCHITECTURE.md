# Locira Architecture & Design Philosophy

> **Status — Active Work in Progress:** Locira is an actively evolving research and engineering project. Internal schemas, retrieval heuristics, CLI flags, and UI surfaces may change as new capabilities are developed and benchmarked.

---

## Cognitive Design Philosophy

Most agent memory systems rely on a single flat vector or keyword lookup, retrieving stale drafts alongside current decisions or mutating system prompts after isolated runs. Locira takes a different approach modeled directly on how the author's own mind recalls and organizes experience:

1. **Parallel Associative Recall Across Distinct Mental Faculties:** When a task arrives, recall does not rely on one generic search. Locira routes the query and dispatches **7 parallel CPU specialist interns** simultaneously — scanning exact lexical terms, semantic associations, visual imagery, audio and document context, relational graph links, chronological timelines, and failure warnings — while a **Lead Researcher** synthesizes the strongest findings into a focused working brief.
2. **Repeated Cross-Session Validation Before Permanent Retention:** New workflows remain provisional inside the active project brain (`candidate 1/3` -> `probationary 2/3`) rather than polluting global context on a single lucky attempt. Only after proving effective across **`>=3` verified successes in `>=2` distinct sessions** (`trust_score >= 0.75`) does a procedure graduate into permanent procedural memory (**Basal Ganglia**). Repeated failures decay trust and auto-quarantine into the **Amygdala** as explicit risk warnings.
3. **Compartmentalized Project Memory + Always-On Long-Term Knowledge:** Each codebase maintains an isolated `<project>/.locira/` brain (`memories.jsonl` + local SQLite index), while `~/.locira/permanent/` stores universal principles, cross-project references, and graduated skills with zero cloud dependencies.

---

## Two-Tier Dual-Brain & Neuroanatomical Map

- **Permanent Brain (`~/.locira/permanent/`):** Loaded on every recall across workspaces for universal playbooks, preferences, warnings, and registered project portals (`permanent.jsonl` + `brain.db`). Supports multiple isolated profiles via `--home <path>`, `LOCIRA_HOME_OVERRIDE`, or `LOCIRA_HOME`.
- **Per-Project Brain (`<project>/.locira/`):** Discovered automatically by walking up from the working directory to the repository root (`.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`). Stored as git-syncable `memories.jsonl` backed by a local WAL SQLite index (`memory.db`).
- **Active Scope & System Contamination Guard (`brains.json`, `contamination.rs`):** Multi-brain registry tracks `active_brains` (scoping automated Dreaming and Auto-Sleep) and `ignored_brains` (clean unregister vs. file deletion), supports merging multiple brains, and enforces a per-brain Contamination Guard (`block_system_noise`, `domain_keywords`, HTTP `422` gate, plus `scan_system_noise` cleanup) so unrelated harness/probe chatter stays out of isolated domain brains.

| Brain Region | Anatomical Location | Stored Memory Role |
| :--- | :--- | :--- |
| `pfc` | Prefrontal Cortex (front) | Pinned rules, preferences, active goals, upcoming deadlines (**Comets**) |
| `hippocampus` | Hippocampus (deep core) | Active project episodes, candidate (`1/3`) & probationary (`2/3`) lessons |
| `neocortex` | Neocortex (outer dome) | Permanent semantic facts & cross-project references |
| `basal_ganglia` | Basal Ganglia & Cerebellum | Graduated (`3/3+`) reusable playbooks and workflows |
| `occipital` | Occipital Lobe (back) | Visual memories, thumbnails, `64-bit dHash` & visual embeddings |
| `temporal` | Temporal Lobe (sides) | Audio recordings, transcripts, and chunked documents |
| `amygdala` | Amygdala (inner core) | Failure alerts, quarantined habits, and risk warnings |

---

## Multimodal Sensory Memory (Images, Audio, Video & Documents)

Human recall links pictures, sounds, and written notes alongside abstract facts. Locira indexes each sensory modality locally on host CPU (`locira-media`) without shipping media bytes to external APIs:

- **Pictures & Screenshots (`Occipital Lobe`):** Images (`png`, `jpg`, `jpeg`, `webp`, `gif`) are `SHA-256` content-hashed, decoded locally on CPU, fingerprinted with a `64-bit dHash` perceptual difference hash, and rendered into `256×256` thumbnails under `thumbs/`. Locira generates both a `64×64` RGB visual embedding (`vec_vis`) and a descriptive text embedding, stores source metadata in `media_assets` with `file_anchors`, and surfaces matching visual items via the `Visual` intern during recall.
- **Audio, Voice Memos & Documents (`Temporal Lobe`):** Audio recordings (`wav`, `mp3`, `m4a`, `ogg`, `flac`) are `SHA-256` content-hashed, registered in `media_assets` with MIME metadata and `file_anchors`, and text-embedded into the **Temporal Lobe**. Prose documents and transcripts (`md`, `txt`, `html`, `json`, `toml`) are scrubbed for secrets prior to storage, split using heading-aware overlapping chunking (`1,800`-character windows with `200`-character overlap), embedded, and anchored back to their source file paths so sections remain searchable and linkable via associative graph edges.
- **Video Assets (`Occipital Lobe`):** Video recordings (`mp4`, `mov`, `webm`, `mkv`) are `SHA-256` hashed, registered in `media_assets` with MIME metadata and `file_anchors`, and indexed via descriptive text embeddings so agents can locate and reference media assets cleanly without bloating context windows.

---

## Proactive Attention Layer & Autonomous Dispatch

Useful memory cannot remain strictly passive while deadlines approach or recurring engineering issues drift unresolved. Locira includes a first-class **Attention Layer** designed to keep both users and connected agents ahead of time-sensitive state:

- **Deterministic Urgency Scoring:** Evaluates memory items locally on CPU using `urgency × importance × recency`, parsing explicit ISO dates, relative date phrases, reminders, and birthdays (`attention_items`), paired with configurable quiet hours and autonomy thresholds.
- **What It Watches:** Tracks upcoming deadlines and scheduled commitments, stalled project threads, `2/3` probationary lessons ready for a final verification pass, stale `file_anchors` after files change, and open Self-Improvement Memory (SIM) root-cause problems.
- **Multi-Channel Agent Delivery:** Surfacing happens cleanly without spam — piggybacked directly onto `locira_recall` responses, exposed via MCP resource `locira://attention/pending`, injected at agent `SessionStart` hooks, pulsed visually on the 3D Prefrontal Cortex, and optionally dispatched via desktop notifications, webhooks, or headless CLI executors.

---

## Two-Stage 7-Intern Hybrid CPU Recall Pipeline

### Stage 1: Parallel CPU Specialist Fan-Out
1. **`permanent`** — Universal graduated playbooks, rules, and cross-project portals.
2. **`visual`** — Occipital lobe media items, perceptual hashes, and visual vector matches.
3. **`archivist`** — SQLite `FTS5` BM25 exact-term lexical retrieval.
4. **`associator`** — Quantized `int8` / `1-bit POPCNT` shortlist + optional CPU ONNX dense embeddings (`BAAI/bge-small-en-v1.5-int8`).
5. **`connector`** — Weighted associative graph expansion (`supports`, `fixes`, `caused_by`, `part_of`, `supersedes`).
6. **`historian`** — Chronological episodes, session timeline ordering, and time-bound commitments.
7. **`auditor`** — Trust calibration, `file_anchors` staleness checks, and Amygdala `warnings[]`.

### Stage 2: RRF Fusion, CPU Reranking & Session Delta Packing
- **Reciprocal Rank Fusion & Convergence:** Preserves rare high-precision lexical/permanent channel hits while rewarding candidates corroborated independently across multiple interns.
- **CPU Cross-Encoder Reranking & Pruning:** Applies local quantized ONNX reranking (`cross-encoder/ms-marco-MiniLM-L-6-v2-int8`) with MaxP sliding-window scoring on long transcripts, neural hard-noise pruning to suppress false-premise distractors, and soft per-title diversity to avoid single-session monopolies.
- **Greedy Compression (`L0 -> L1 -> L2`) & `--delta`:** Packs top items in full, supporting context as summaries, and omits unchanged items already delivered earlier in the active session (`-75%+` multi-turn prompt tokens).
- **Zero-Download Fallback:** When ONNX models are not pulled (`locira models pull`), recall runs `100%` locally via `FTS5` + quantized `int8`/1-bit vectors in `~1.2–3.1 ms` host CPU `p50`.

---

## Bi-Temporal Beliefs, Sleep Consolidation, Dreaming & Bounded CRSI

- **Bi-Temporal Belief Revision (`belief_triples`):** Tracks validity intervals and explicit `supersedes` chains so evolving decisions (`v1 -> v2 -> v3`) hide obsolete versions during current recall while `--as-of <timestamp>` reconstructs any prior era deterministically.
- **Sleep Consolidation, Revolving Collision Audit & Dreaming (`locira sleep`, `sleep_llm.rs`):** Connects to a local OpenAI-compatible endpoint (or OpenAI, Anthropic, Gemini, or deterministic CPU heuristics) with bounded `6`-way concurrent batching to refine region placement, propose associative edges, extract concise **atomic facts** linked via `part_of` edges back to source episodes, merge duplicate root-cause entries, and synthesize `dream_curiosity` research seeds and `self_reflections`. Auto-Sleep, Live DB Sync Watcher, and Active-Brain Dreaming (`/v1/dream/run-active`, `scope=active_brains`) operate strictly on **Active Brains** so inactive or archived brains remain untouched. At the end of consolidation (when `dream.collision_audit_enabled = true`), Locira runs a **revolving-cursor Pass-2 topic-cluster collision audit** (`meta.collision_audit_cursor`, pooling cross-topic singletons up to `dream.collision_cluster_size`), detecting `contradicts`, `collides_at_limit`, `incompatible_parameterization`, and `caveat_for` edges plus structured `model_schema` fields preserved in JSONL (`memories.jsonl` / `permanent.jsonl`).
- **Ephemeral Dream Lab, Guardrails & Single-Transaction Rollback (`dream_sandbox.rs`, `dream.rs`):** Gives dreaming sessions full local code/test execution inside an OS-isolated **Ephemeral Dream Lab** (`/tmp/locira-dream-<run_id>/`, using unprivileged `bwrap` + `overlayfs` on Linux or `git clone --shared` fallback, read-only `$HOME`/`~/.locira/`/`.locira/`, masked secrets, disabled `remote.origin.pushurl`, and scoped `X-Locira-Dream-Token`). Rust guardrails force `pinned`, `rule`/`preference`/`decision`, `file_anchors`, `Graduated` playbooks, and protected project mutations into `dream_proposals` (including pre-tested `repo_patch` diffs via `memory_propose_patch`), while Auto-Tidy consolidations/supersessions can be reverted cleanly in one SQLite transaction (`locira dream rollback <run_id>`).
- **L2 Caveat Co-Packing & Output Sanitization (`researcher.rs`):** Co-packs `[Schema Constraints]` (`parameterization`, `dimensionality_caveat`, `attribution_scope`, `limiting_cases`) and active `[Active Cross-Memory Collisions]` directly beneath top-ranked L2 memories within `dream.max_inline_collision_tokens` (default `90`), stripping raw `#<digits>` internal IDs and isolating domain sub-brains from unrelated Permanent formatting preferences.
- **Proactive Curiosity & Emergent Self-Model:** Opt-in Scanner #6 detects thin knowledge clusters, unresolved contradictions, and user seeds, emitting read-only Option-2 `curiosity_gap` pokes (`score <= 0.62`) scaled by the `0.0..=1.0` Proactivity Slider (`silent` / `selective` / `eager`). Research findings land as `Origin::SelfResearched` provisional items (`initial_research_trust = 0.65`), surface via the `discovery_share` gate, boost or demote on `loved` / `flopped` feedback, and update the emergent `locira_self` profile (default `"curious"` temperament, likes/dislikes, bi-temporal `supersedes` mind-changes, and user `prune`).
- **Self-Improvement Memory (SIM) & 5-Gate CRSI:** Records structured fix attempts (`predicted` vs `fixed`/`missed`), identifies recurring failure signatures, and validates any recall weight adjustment (`locira rsi`) against held-out regression and zero-forgetting gates with instant (`~6 ms`) rollback.

---

## Storage Engine, Privacy & Developer Interfaces

- **Concurrency & Secret Scrubbing:** Single-writer / pooled-reader WAL SQLite ensures non-blocking reads across CLI, MCP, and the UI. Secret redaction scrubs high-entropy tokens and key patterns before text reaches disk or search indexes.
- **Single-Binary Interfaces:** JSON-ready CLI (including `locira link` and `locira dream status|proposals|approve|reject|apply-patch|rollback`), stdio + Streamable HTTP MCP, WebSocket firing telemetry (including `brain_id`/`brain_name` on `MemoryCreated` events), portable `.ctxpack` bundles, and an embedded Three.js WebGL2 / WebXR 3D Living Brain Visualizer (`./scripts/open-viewer.sh`).
- **3D WebGL2 & Meta Quest 3 WebXR (`VR / MR`):** The embedded viewer features an information-only top bar (showing target brain badges on incoming memories and a `10s` auto-hiding brief card showing the exact memory brief returned to the LLM), a left hover/pin Legend rail, a 12-icon bottom quick-access dock organized into 4 workflow groups with hover tooltips across controls, a right-edge slide-out 2-layer tabbed drawer (`Review`, `Dream Lab`, `Settings`, `Trainer`, `Retrace`, `Manage` including `Merge`, with click-outside auto-close), compact click-to-expand `30s` memory/event cards, draggable floating Curiosity worker cards with **⤢ Bigger Terminal** / **↗ Pop Out** controls, and non-freezing **2s electric bolt → 2s fade → 5s automatic idle reset** recall animations. Entering WebXR `immersive-vr` or `immersive-ar` (Quest 3 color Passthrough Mixed Reality) scales `worldGroup` into a ~1 m room-scale hologram paired with a 7-button 3D Control Dock and Quest Touch controls (`./scripts/start-vr-https.sh`).
