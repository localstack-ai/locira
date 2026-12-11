# Locira Architecture & Design Philosophy

## Why Locira Works Like a Brain

Most AI memory systems fall into one of two failure modes: they dump flat RAG chunks straight into context (retrieving stale drafts alongside current decisions), or they mutate system prompts blindly after a single session.

Locira is built around three simple ideas from human memory:

1. **Recall Like a Lead Researcher + 7 Specialist Interns:** Instead of running one flat vector search, a lightweight router classifies the query and fans out across **7 parallel CPU interns** — each responsible for one kind of cue (global rules, visual memories, exact lexical matches, semantic vectors, graph neighbors, session timelines, and failure warnings). A **Lead Researcher** fuses their findings, prunes noise, and packs a concise token-budgeted Research Brief.
2. **Learn Only After Repeated Proof ("More Than a Couple Times"):** Newly discovered procedures stay provisional inside the active project brain (`candidate 1/3` -> `probationary 2/3`). Only after proving useful **`>=3` times across `>=2` distinct sessions** (`trust_score >= 0.75`) does a lesson graduate into permanent procedural memory (**Basal Ganglia** / `~/.locira/permanent/`). Repeated failures lose trust and auto-quarantine into the **Amygdala** as explicit warnings.
3. **Separate Project Context from Universal Knowledge:** Every repository carries its own self-contained `<project>/.locira/` brain (`memories.jsonl` + local SQLite index), while `~/.locira/permanent/` holds cross-project knowledge and graduated skills — nothing leaks blindly between unrelated projects, and `0` cloud API calls are required.

---

## Two-Tier Dual-Brain & Neuroanatomical Map

- **Permanent Brain (`~/.locira/permanent/`):** Always loaded across projects for universal skills, preferences, warnings, and project directory references (`permanent.jsonl` + `brain.db`).
- **Per-Project Brain (`<project>/.locira/`):** Scoped automatically by walking up from the working directory to the project root (`.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`). Stored as git-syncable `memories.jsonl` paired with a local derived WAL SQLite database (`memory.db`).

| Brain Region | Anatomical Location | Stored Memory Role |
| :--- | :--- | :--- |
| `pfc` | Prefrontal Cortex (front) | Pinned rules, preferences, goals, upcoming deadlines (**Comets**) |
| `hippocampus` | Hippocampus (deep core) | Active project episodes, candidate (`1/3`) & probationary (`2/3`) lessons |
| `neocortex` | Neocortex (outer dome) | Permanent semantic facts & cross-project references |
| `basal_ganglia` | Basal Ganglia & Cerebellum | Graduated (`3/3+`) reusable playbooks and workflows |
| `occipital` | Occipital Lobe (back) | Visual memories, thumbnails, `64-bit dHash` & visual embeddings |
| `temporal` | Temporal Lobe (sides) | Audio notes, transcripts, ingested prose documents |
| `amygdala` | Amygdala (inner core) | Failure alerts, quarantined habits, and risk warnings |

---

## 7-Intern Hybrid CPU Recall Pipeline

### Stage 1: Parallel CPU Specialist Fan-Out
1. **`permanent`** — Universal graduated playbooks, rules, and cross-project portals.
2. **`visual`** — Occipital lobe media items and perceptual hash / visual vector matches.
3. **`archivist`** — SQLite `FTS5` BM25 exact-term lexical retrieval.
4. **`associator`** — Quantized `int8` / `1-bit POPCNT` shortlist + optional CPU ONNX dense embeddings (`BAAI/bge-small-en-v1.5-int8`).
5. **`connector`** — Weighted associative graph expansion (`supports`, `fixes`, `caused_by`, `part_of`, `supersedes`).
6. **`historian`** — Chronological episodes, session timeline ordering, and deadline tracking.
7. **`auditor`** — Trust calibration, `file_anchors` staleness checks, and Amygdala `warnings[]`.

### Stage 2: RRF Fusion, CPU Reranking & Session Delta Packing
- **Reciprocal Rank Fusion & Convergence:** Preserves rare high-precision lexical/permanent channel hits while rewarding candidates surfaced independently by multiple interns.
- **CPU Cross-Encoder Reranking & Pruning:** Runs local quantized ONNX (`cross-encoder/ms-marco-MiniLM-L-6-v2-int8`) with MaxP sliding-window chunking for long transcripts, neural hard-noise pruning to drop false-premise distractors, and soft per-title diversity to prevent single-session monopolies.
- **Greedy Compression (`L0 -> L1 -> L2`) & `--delta`:** Packs top items at full detail, older supporting items as summaries, and omits unchanged items already delivered earlier in the active session (`-75%+` multi-turn prompt tokens).
- **Zero-Download Fallback:** When ONNX models are not installed (`locira models pull`), retrieval stays `100%` functional using `FTS5` + quantized `int8`/1-bit vectors in `~1.2–3.1 ms` host CPU `p50`.

---

## Bi-Temporal Beliefs, Sleep Consolidation & Bounded CRSI

- **Bi-Temporal Belief Revision (`belief_triples`):** Tracks valid time windows and explicit `supersedes` chains so evolving project decisions (`v1 -> v2 -> v3`) hide obsolete versions during default current recall while `--as-of <timestamp>` reconstructs any historical era accurately.
- **Sleep Consolidation (`locira sleep`):** Runs locally via an OpenAI-compatible endpoint (or OpenAI, Anthropic, Gemini, or deterministic CPU fallback). Uses bounded `6`-way concurrent batching to reclassify regions, add associative edges, extract concise **atomic facts** linked via `part_of` edges to source sessions, and merge duplicate root-cause records.
- **Self-Improvement Memory (SIM) & 5-Gate CRSI:** Records root-cause attempts (`predicted` vs `fixed`/`missed`), automatically detects model/domain failure patterns, and gates any recall weight update (`locira rsi`) through held-out regression + zero-forgetting checks with instant (`~6 ms`) rollback.

---

## Storage, Privacy & Developer Interfaces

- **Concurrency & Secret Redaction:** WAL SQLite (1 writer, pooled readers) keeps CLI, MCP, and UI non-blocking. Built-in high-entropy and token pattern scrubbing redacts credentials before content hits disk or indexes.
- **Proactive Attention Layer:** Deterministic `urgency × importance × recency` scoring surfaces due deadlines, stale file anchors, `2/3` probationary lessons ready to verify, and open SIM bugs across CLI, MCP resources (`locira://attention/pending`), session hooks, and the 3D UI.
- **Single-Binary Interfaces:** CLI (`--json`), stdio + Streamable HTTP MCP (`16` tools + `2` resources), WebSocket telemetry, `.ctxpack` export/import bundles, and an embedded zero-build Three.js WebGL2 / WebXR 3D Brain Visualizer (`./scripts/open-viewer.sh`).
