# Locira: A CPU-Native, Mastery-Gated Cognitive Memory Engine for Local and Cloud AI Agents

**Version:** `v2.0.0` · **License:** Apache-2.0 · **Implementation:** 7-crate Rust workspace ([`Cargo.toml`](../Cargo.toml))

> **Working Status & Testing Disclosure:** Locira is under active research and engineering development; internal schemas, retrieval heuristics, and UI surfaces continue to evolve. While Locira is model- and harness-agnostic across cloud/local LLMs and MCP/CLI agents, primary day-to-day testing, autonomous agent workflows, and sandboxed arena runs have been conducted with **`Inkling-2-Mini-IQ4R`** and **`Hermes`** (`Hermes Agent`), alongside a 6-model scaling ladder (`0.8B`–`35B`) and 11-harness clean-container verification.

---

## Abstract

Contemporary AI agent memory architectures typically fail along one of four axes: (1) flat chunk/vector Retrieval-Augmented Generation (RAG) conflates obsolete drafts and toxic mistakes with current ground truth whenever keywords overlap; (2) cloud-coupled knowledge-graph stores introduce external embedding/LLM round-trips and per-turn API latency; (3) unbounded prompt-reflection systems rewrite system instructions after isolated trials without regression gates; and (4) raw transcript stuffing inflates prompt token overhead across multi-turn sessions.

**Locira** addresses these failure modes by decoupling **crystallized intelligence** (portable, structured, verified memory artifacts stored in SQLite WAL and plain-text JSONL) from **fluid intelligence** (base model weights). Implemented as a single CPU-native Rust binary with zero required cloud dependencies, Locira combines a **Two-Tier Dual-Brain** topology (`~/.locira/permanent/` and `<project>/.locira/`), a deterministic **7-region neuroanatomical map**, a **Two-Stage 7-Intern Hybrid CPU Recall Pipeline** (with scalar `int8` + 1-bit `POPCNT` vectors and optional local quantized ONNX embeddings/reranking), an anti-gaming **Mastery Gate** (`>=3` successes across `>=2` distinct sessions) with **Amygdala Quarantine**, deterministic **bi-temporal `belief_triples`** (`--as-of` time travel), **Sleep Consolidation & Dreaming**, opt-in **Proactive Curiosity** with autonomous empirical self-validation, **Self-Improvement Memory (SIM)** gated by **5-Invariant Bounded Continual Recursive Self-Improvement (CRSI)**, and an embedded **3D WebGL2/WebXR Brain Atlas**.

Across unmodified public benchmarks (`Qwen4-35B-A3B-Unbound`, thinking OFF, `0` cloud API calls), Locira improves judge accuracy over Naive Flat RAG by **`+10.8 pp`** on **`LoCoMo` (`N=1,986`: `71.5%` vs. `60.7%`)** at `36.46 ms` host CPU `p50` and **`+10.4 pp`** on **`LongMemEval-S` (`N=500`: `76.4%` vs. `66.0%`)** at `223.60 ms` CPU `p50`, while `locira sleep` raises `LongMemEval-S multi-session` (`N=30`) from `36.7%` to **`46.7%`** (`+30.0 pp` over Naive RAG `16.7%`) and cuts CPU `p50` latency by **`-40%`**. On 3-era evolving Python APIs (`36` unit-tested tasks across `3B`–`35B` models), Locira reaches **`100.0%` (`36/36`)** vs. **`30.6%` (`11/36`)** for Naive RAG. In the sandboxed **Lean 4 Self-Improvement Arena** (`5` full 12-task exams, `Inkling-2-Mini-IQ4R`), a trained Locira brain achieves **`58/60` (`96.7%`, `3×` `12/12`)** while reducing turns by **`-19.6%`**, tool calls by **`-22.5%`**, wall time by **`-11.7%`**, and total tokens by **`-12.8%`** relative to the stock baseline. Warm in-memory ONNX recall runs in **`11.01 ms` `p50`** (`13.27 ms` `p95`), and zero-download lexical (`FTS5 + int8`) recall runs in **`1.24 ms` `p50`** (`1.72 ms` `p95`).

---

## 1. Introduction & Architectural Thesis

Large language models encode two functionally distinct capabilities inside static parameters: *fluid reasoning* (syntax synthesis, decomposition, pattern inference) and *crystallized domain memory* (private APIs, post-cutoff conventions, environment quirks, and scar tissue from prior failures). Relying on model weights alone forces recurring discovery costs and fails on private or evolving state. Conversely, naive external memory pipelines degrade model accuracy when they inject unverified, stale, or contradictory snippets into finite context windows.

| Architectural Dimension | Static Prompt File (`CLAUDE.md`) | Naive / Stuffed Vector RAG | Cloud / LLM Graph Memory | **Locira (`v2.0.0`)** |
| :--- | :---: | :---: | :---: | :--- |
| **Runtime & CPU Latency** | Zero (static text) | 20–250 ms (+ embed API) | 150–1,500+ ms (cloud LLM calls) | `1.24 ms` lexical `p50`; `11.01 ms` warm ONNX `p50` |
| **Cloud Dependency** | Local markdown | Usually embed API | Cloud LLM/DB dependent | **100% local Rust + SQLite + quantized ONNX** |
| **Skill Verification** | Manual edits only | Flat storage (no gate) | Heuristic extraction | **Mastery Gate**: `>=3` wins across `>=2` sessions |
| **Failure Defense** | None | Retrieves errors blindly | Partial confidence decay | **Amygdala Quarantine** (`warnings[]`, suppressed) |
| **Temporal Evolution** | Manual overwrite | Version collision (`0%–43.3%` on 3-era) | LLM-extracted graph edges | **Deterministic `belief_triples` + `--as-of`** (`73.3%–100%`) |
| **Self-Improvement Guard** | Unbounded edits | None | Unbounded prompt/memory rewrites | **SIM + 5-Gate CRSI** + `~5.7–6.3 ms` rollback |
| **Multi-Turn Efficiency** | Re-sent every turn | Re-sent every turn (`top-k`) | Re-sent or summarized | **Session `--delta`** (`-75.2%` to `-76.5%` tokens) |
| **Spatial & Tool Surface** | Text editor | None | Web dashboard | **3D WebGL2/WebXR Brain, 20-tool MCP, 11 harnesses** |

Because a Locira brain is pure portable data (`SQLite` + `JSONL`, `.ctxpack` bundles, and SHA-256 verified `.tar.gz` snapshots) rather than model-specific LoRA weights, a brain trained via live engineering, `locira sleep`, or sandboxed study loops transfers cleanly across edge models (`2B–9B`), local workstation models (`27B–70B`), and frontier cloud models with zero retraining.

---

## 2. Dual-Brain Topology, Storage Engine & Neuroanatomical Mapping

### 2.1 Two-Tier Dual-Brain Isolation & Layer Scoping
Locira separates authored, git-friendly plain-text logs from derived SQLite WAL indexes across two cooperative tiers:

1. **Permanent Brain (`~/.locira/permanent/`):** Always-on global store (`permanent.jsonl`, `brain.db`, `assets/`, `thumbs/`) holding universal graduated playbooks, user preferences, warnings, and cross-project portals (`projects` table).
2. **Per-Project Brain (`<project>/.locira/`):** Discovered automatically by walking upward from the working directory to the repository root (`.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, or `go.mod`, stopping strictly before `$HOME` or `/`). Contains git-tracked `config.toml` and `memories.jsonl` paired with gitignored `memory.db` and `thumbs/`.

Target-brain isolation in multi-project or containerized runs is enforced via `LOCIRA_HOME_OVERRIDE` and `LOCIRA_PROJECT_ROOT_OVERRIDE`. In `v1.1.0`, the 3D viewer and HTTP API support **independent per-layer ON/OFF toggles** transmitted via the `X-Locira-Layers` header, scoping Recall, Sleep Consolidation, Attention, and Curiosity strictly to enabled brain layers while enabling automatic overnight sleep across all registered project brains.

### 2.2 Relational & Vector Schema (`crates/locira-store-sqlite/src/schema.rs`)
The SQLite WAL engine operates under a single-writer / pooled-reader concurrency model across 21 tables and 1 virtual table:

- **Core Memory & Organization:** `meta`, `projects`, `topics` (hierarchical tree), `items` (typed records with `origin`, `brain_region`, `tier`, `compression`, `pinned`, `ephemeral`, `event_time`, `freshness`, `superseded_by`, `valid_from`, `valid_until`, `trust_score`, `quarantined`, `access_count`, `salience_score`, `decay_score`), and `file_anchors` (`file_path` + `sha256` staleness detection without AST-crawling source trees).
- **Mastery & Evidence:** `lessons` (`scope`, `stage`, `trigger_pattern`, `procedure_text`, `anti_pattern`, `verification_check`, `success_count`, `failure_count`, `distinct_sessions`, `distinct_projects`) and `evidence_log` (`session_id`, `outcome`).
- **Multimodal & Graph:** `media_assets` (`sha256`, `phash`, `width`, `height`, `duration_ms`, `thumb_path`, `ocr_text`, `transcript_text`, `exif_json`, `parent_asset_id`) and `edges` (`src_id`, `dst_id`, `rel`, `weight`, `origin`, `valid_until`).
- **Search Indexes:** `items_fts` (`FTS5` over `title`, `content`, `summary_l1`, `ocr_text`, `transcript_text` using `unicode61 tokenchars '_.:/-'`), `vec_text` (`384`-d `int8` blob), `vec_text_bin` (`48`-byte 1-bit sign shortlist), and `vec_visual` (`512`-d `int8` blob).
- **Sessions, Feedback & Traces:** `sessions`, `session_deliveries` (hash-keyed `--delta` tracking), `feedback_events`, `ambient_cursors`, and `recall_traces` (persisted 3D Retrace telemetry).
- **Attention, SIM, Bi-Temporal & CRSI:** `attention_items`, `sim_problems`, `sim_attempts`, `sim_aliases`, `belief_triples`, `harness_profiles`, `rsi_runs`, and `rsi_candidates`.

### 2.3 Deterministic Neuroanatomical Region Assignment (`region.rs`)
Every item is mapped deterministically to one of seven anatomical brain regions in strict priority order:

| Priority | Region ID | Anatomical Lobe | Assigned Memory Role |
| :---: | :--- | :--- | :--- |
| 1 | `amygdala` | Amygdala (inner core) | `quarantined = true`, `kind = warning`, or lessons/playbooks with `trust_score < 0.50` |
| 2 | `occipital` | Occipital Lobe (posterior) | Visual Cortex: images, video assets, and keyframes (`vec_visual`) |
| 3 | `temporal` | Temporal Lobe (lateral) | Auditory & Language Cortex: audio memos, transcripts, and chunked documents |
| 4 | `basal_ganglia` | Basal Ganglia & Cerebellum | `graduated` (`3/3+`) procedural playbooks and reusable skills |
| 5 | `pfc` | Prefrontal Cortex (anterior) | Executive control: `ephemeral` **Comets** (deadlines), `rule`, `preference`, or pinned Permanent items |
| 6 | `neocortex` | Neocortex (outer dome) | Always-on Permanent semantic facts, decisions, people, and `project_ref` portals |
| 7 | `hippocampus` | Hippocampus (deep core) | Active project episodes, working notes, and provisional `candidate` / `probationary` lessons |

### 2.4 Privacy Scrubbing & Atomic Backups
Before text reaches disk or search indexes, `scrubber.rs` deterministically redacts `PEM` private keys, AWS `AKIA...` keys, GitHub tokens (`ghp_`/`gho_`/`ghu_`/`ghs_`/`ghr_`), API keys (`sk-`/`rk-`/`pk-`), JWTs (`eyJ...`), `KEY=VALUE` credentials, and unknown alphanumeric strings of length $\ge 28$ with Shannon entropy $H \ge 4.5$ bits/char. Full-brain backups (`locira backup` / `POST /v1/backup/export`) generate SHA-256 verified POSIX USTAR `.tar.gz` archives containing clean `VACUUM INTO` SQLite snapshots, JSONL mirrors, `assets/`, `thumbs/`, `config.toml`, `brains.json`, and 3D viewer settings, with automatic pre-restore safety snapshots on restore.

---

## 3. Two-Stage Hybrid CPU Retrieval Pipeline

```mermaid
flowchart LR
    Q["Query + Optional Image"] --> IR["Intent Router (<1ms)"]
    IR --> EMB["Shared CPU ONNX Embed (Optional)"]
    EMB --> FAN{"7 Parallel CPU Interns"}
    FAN --> P["Permanent"]
    FAN --> V["Visual (Occipital)"]
    FAN --> A["Archivist (FTS5 BM25)"]
    FAN --> S["Associator (int8 / 1-bit + ONNX)"]
    FAN --> C["Connector (1-2 Hop Graph)"]
    FAN --> H["Historian (Timeline / Comets)"]
    FAN --> U["Auditor (Warnings / Anchors)"]
    P & V & A & S & C & H & U --> FUSE["Weighted RRF + Spreading Activation + Convergence"]
    FUSE --> R2["Optional Round-2 Cross-Project (<=40ms)"]
    R2 --> RERANK["Stage-2 MiniLM MaxP Rerank + Cognitive Scoring + Pruning"]
    RERANK --> PACK["Session --delta + L0-L2 Greedy Budget Pack"]
    PACK --> OUT["Research Brief + Live 3D WebSocket Telemetry"]
```

### 3.1 Zero-Allocation Intent Router (`router.rs`)
`IntentRouter::route` classifies each query in `<1 ms` into one of six intents (`how_to_procedure`, `why_history`, `visual_media`, `cross_project`, `exact_fact`, `broad_recall`) and multiplies base `InternWeights` (`[permanent, visual, archivist, associator, connector, historian, auditor]`) by an intent-specific vector:

| Intent | `permanent` | `visual` | `archivist` | `associator` | `connector` | `historian` | `auditor` | Rerank Skip Allowed | Round-2 Cross-Proj |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `how_to_procedure` | 1.35 | 0.50 | 0.85 | 0.95 | 0.90 | 1.10 | 1.20 | No | Yes |
| `why_history` | 0.95 | 0.40 | 0.75 | 0.90 | 1.15 | 1.35 | 0.85 | No | No |
| `visual_media` | 0.60 | 1.60 | 0.85 | 0.65 | 1.05 | 0.70 | 0.60 | Yes | No |
| `cross_project` | 1.50 | 0.65 | 0.80 | 0.95 | 1.20 | 0.80 | 0.80 | No | Yes |
| `exact_fact` | 1.10 | 0.30 | 1.45 | 0.55 | 0.60 | 0.60 | 0.90 | Yes | No |
| `broad_recall` | 1.00 | 0.80 | 0.90 | 1.00 | 0.95 | 0.95 | 1.00 | No | Yes |

For `exact_fact` and `visual_media`, Stage-2 cross-encoder reranking is safely skipped when the top Stage-1 candidate dominates the runner-up ($S_1^{(0)} > 2.5 \cdot S_1^{(1)}$). When Round-2 cross-project search is enabled, up to `max_round2_projects = 2` matched sibling project stores are queried with a hard `round2_timeout_ms = 40` ms cap.

### 3.2 Scalar `int8` & 1-Bit `POPCNT` Vector Engine (`vector.rs`)
Dense embeddings (`384`-d text from `BAAI/bge-small-en-v1.5-int8` via `ort` + pure-Rust `tokenizers`; `512`-d visual) are L2-normalized and scalar-quantized to `i8` in `[-127, 127]`. Cosine similarity executes in integer arithmetic (`i32` dot products), and signs are bit-packed into `48`-byte binary vectors (`quantize_i8_to_bits`) for fast `u64` `POPCNT` Hamming shortlisting above `50k` items. When ONNX models are not downloaded, Locira automatically falls back to `100%` local `FTS5` + quantized `int8`/1-bit recall (`~1.24–3.10 ms` `p50`).

### 3.3 Stage 1: Parallel Fan-Out, RRF, Spreading Activation & Convergence (`researcher.rs`)
The Lead Researcher computes shared query embeddings once and fans out seven specialist tasks concurrently over the read-only SQLite pool (`tokio::join!`):
1. **`permanent`:** FTS + vector queries against `~/.locira/permanent/brain.db`.
2. **`visual`:** `vec_visual` queries across permanent and project stores.
3. **`archivist`:** `items_fts` BM25 exact-term lexical retrieval.
4. **`associator`:** `vec_text` quantized/ONNX semantic similarity.
5. **`connector`:** 1–2 hop traversal over `edges` seeded by top hits, weighted by $w_{\text{edge}} \cdot 0.65^{\text{depth}}$.
6. **`historian`:** Chronological episodes, active candidate/probationary lessons, and Comets.
7. **`auditor`:** Linked safety warnings, `file_anchors` staleness verification, and quarantine filtering.

Let $I(d)$ denote the set of interns returning item $d$, $\text{rank}_i(d)$ its zero-based rank in intern $i$, and $w_i$ the routed intern weight. Stage-1 fusion applies **Weighted Reciprocal Rank Fusion** ($K = 60$), **Spreading Activation** ($\beta_{\text{spread}} = 0.15$), and **Multi-Intern Convergence** ($\alpha_{\text{conv}} = 0.25$):

$$S_{\text{RRF}}(d) = \sum_{i \in I(d)} \frac{w_i}{60 + \text{rank}_i(d) + 1}$$

$$S'(v) = S_{\text{RRF}}(v) + \beta_{\text{spread}} \sum_{(u,v) \in E} w_{uv} \cdot S_{\text{RRF}}(u)$$

$$S_1(d) = S'(d) \cdot \left(1 + \alpha_{\text{conv}} \cdot (|I(d)| - 1)\right)$$

To prevent dense vectors or high-frequency channels from crowding out rare exact lexical or permanent hits, the top-6 hits each from `archivist`, `associator`, and `permanent` are guaranteed survivor slots when slicing Stage-1 candidates down to `rerank_top_n = 22`.

### 3.4 Stage 2: Cross-Encoder Reranking, Cognitive Scoring, Pruning & Packing
When not skipped, Stage 2 scores up to `rerank_top_n` hydrated items using local quantized ONNX **`cross-encoder/ms-marco-MiniLM-L-6-v2-int8`** with MaxP sliding-window aggregation on long transcripts (`max_rerank_tokens = 256`). Raw reranker logits $r$ are mapped via $\sigma_{\text{rr}}(r) = (1 + e^{-r/2.2})^{-1}$, and normalized Stage-1 score $\tilde{S}_1 = S_1 / \max_k S_1(k)$ is blended as:

$$S_{\text{base}} = 0.78\,\sigma_{\text{rr}} + 0.22\,\tilde{S}_1\,(0.25 + 0.75\,\sigma_{\text{rr}})$$

Cognitive salience combines access frequency, exponential recency decay ($\tau = 69$ days), explicit pinning, and Gaussian Comet deadline urgency ($\sigma = 3.0$ days, `mastery.rs`):

$$\text{salience} = \operatorname{clamp}\!\left(0.5 + 0.12\ln(1 + c),\, 0.5,\, 1.5\right) \cdot e^{-\Delta t / 69} + 0.35\,\mathbb{I}[\text{pinned}] + 0.60\,\mathbb{I}[\text{ephemeral}] \exp\!\left(-\frac{\Delta t_{\text{ev}}^2}{2 \cdot 3^2}\right)$$

The final ranking score scales $S_{\text{base}}$ by salience, Mastery multiplier ($1.25$ Graduated, $1.00$ Probationary/untyped, $0.75$ Candidate, $0.0$ Demoted/Quarantined), item `trust_score`, and freshness ($1.0$ Fresh, $0.85$ AnchorChanged, $0.55$ Stale, $0.15$ Superseded; bypassed to $1.0$ under `--as-of`):

$$S_{\text{final}} = S_{\text{base}} \cdot \text{salience} \cdot m_{\text{mastery}} \cdot \text{trust} \cdot m_{\text{fresh}}$$

Before packing into `default_token_budget = 3500`, Stage 2 applies four precision guards:
1. **Hard Neural Rejection Guard:** Suppresses false-premise distractors when MiniLM strongly rejects candidates ($\sigma_{\text{rr}} < 0.015$, or $\sigma_{\text{rr}} < 0.025$ at `rank >= 2` without lexical/vector backing), while preserving high-cosine neural hits (`vec_text >= 0.72`, or `>= 0.45` for Graduated playbooks).
2. **Diversity & Anti-Monopoly:** Token-Jaccard redundancy pruning (`mmr_lambda = 0.75`, dropping near-identical siblings with `max_sim > 0.88`) and a per-title cap of `2` items before deferral.
3. **L2 Caveat Co-Packing & `#ID` Sanitization (`researcher.rs`):** Directly beneath each packed L2 memory (using its true `StoreKind` including `CrossProject`), `LeadResearcher` renders up to `dream.max_inline_collision_tokens = 90` tokens of structured `[Schema Constraints]` (`parameterization`, `dimensionality_caveat`, `attribution_scope`, `limiting_cases`) and active `[Active Cross-Memory Collisions]` (`valid_until IS NULL` edges across `COLLISION_RELS`, respecting `include_private`), stripping any raw `#<digits>` internal IDs and isolating scientific domain sub-brains from unrelated Permanent formatting `Preference` noise.
4. **Greedy `L0–L2` Packing & `--delta`:** Packs up to `max_playbooks_packed = 6` playbooks, redacts `anti_pattern` / warning bodies when `small_model_safe = true` (`--small-model`), and omits unchanged items already recorded in `session_deliveries` (`-75.2%` to `-76.5%` cumulative 10-turn tokens).

---

## 4. Mastery Gate, Trust Dynamics & Amygdala Quarantine

To prevent one-shot hallucinations or lucky shortcuts from polluting global memory, procedural lessons and playbooks must pass the **Mastery Gate** (`crates/locira-core/src/mastery.rs`).

### 4.1 Exponential Moving Average (EMA) Trust Updates
On every `locira_report_outcome` signal, trust $T_t \in [0, 1]$ updates as:

$$T_{t+1} = \begin{cases} T_t + 0.14\,(1 - T_t) & \text{if Success} \\ 0.93\,T_t & \text{if Partial} \\ T_t - 0.28\,T_t & \text{if Failure} \end{cases}$$

### 4.2 Stage Transitions & Anti-Gaming Invariants
1. **`candidate` (`1/3`):** Initial stage in `<project>/.locira/` (`Hippocampus`, `m_mastery = 0.75`). Never copied to Permanent Brain.
2. **`probationary` (`2/3`):** Reached at `success_count >= 2` (`m_mastery = 1.00`). Surfaced for explicit verification.
3. **`graduated` (`3/3+`):** Requires all four invariants simultaneously (`MasterySection::default()`):
   - `success_count >= 3` (`min_successes`)
   - `distinct_sessions >= 2` (`min_distinct_sessions`, preventing single-session self-gaming)
   - `trust_score >= 0.75` (`min_trust`)
   - `failure_count / max(1, success_count + failure_count) <= 0.20` (`max_failure_ratio`)
   
   Universal lessons atomically promote from `Hippocampus` into `~/.locira/permanent/` (`BasalGanglia` for playbooks/lessons, `Neocortex` for semantic rules/facts).
4. **`demoted` / `quarantined`:** If `trust_score < 0.35` (`quarantine_threshold`), the item is demoted and quarantined (`brain_region = 'amygdala'`, `m_mastery = 0.0`), suppressing it from normal recall and surfacing explicit `warnings[]` on related queries.

---

## 5. Bi-Temporal Belief Revision (`belief.rs`)

Standard vector RAG fails when configurations or APIs evolve (`v1 -> v2 -> v3`) without explicit `"Update"` labels in prose. Locira performs deterministic, zero-LLM triple extraction (`extract_belief_triples`, capped at `8` triples/item) across three syntactic patterns:
- Key-value pairs (`key: value` / `key = value`) $\rightarrow$ normalized key `<subject>::value`
- Imperative state transitions (`set|switch|update|change|migrate <subj> to <obj>`) $\rightarrow$ `<subject>::value`
- Canonical relational predicates (`uses`, `is set to`, `runs on`, `binds to`, `stores`, `targets`, `defaults to`, `equals`) $\rightarrow$ `<subject>::<predicate>`

When a new item emits a triple sharing `normalized_key` with an active triple whose normalized `object_val` disagrees (`values_conflict`), the prior triple and item receive `valid_until = now_ts`, `superseded_by_item_id`, and `freshness = Superseded`. Default recall hides superseded items (`freshness != Superseded && valid_until > now_ts`), while `--as-of <timestamp>` (accepting Unix seconds, RFC3339, `YYYY-MM-DD`, `-Nd`, or `-Nh`) deterministically reconstructs any historical era via `valid_from <= ts < valid_until`.

---

## 6. Sleep Consolidation, Dreaming, Proactive Curiosity & Self-Model

### 6.1 Sleep Consolidation, Revolving Collision Audit & Ephemeral Dream Lab (`locira sleep`, `dream.rs`)
Designed for offline or overnight execution (automatically scheduled inside `locira ui` honoring `sleep.window`, default `22:00`–`08:00`), `locira sleep` supports `7` providers (`cpu_default`, `switchgear`, `openai_compatible`, `openai`, `anthropic`, `gemini`, `openrouter`) with graceful fallback to zero-network CPU heuristics:
- Refines `brain_region` placement across untyped items.
- Extracts concise **atomic facts** linked via `part_of` edges back to source episodes (via `6`-way concurrent LLM batching when an LLM provider is configured), preserving evolving equations and parameters inside structured `ModelSchema` metadata (`primary_citation`, `attribution_scope`, `ir_cutoff_or_domain_assumptions`, `uv_cutoff_or_free_parameters`, `governing_equation`, `parameterization`, `snapshot_and_derivative_tuple`, `dimensionality_caveat`, `limiting_cases`, `taxonomy_class`) preserved across SQLite and JSONL mirrors.
- Proposes associative graph edges (`supports`, `fixes`, `caused_by`) and merges duplicate SIM root-cause records via `sim_aliases`.
- **Revolving Offline Cross-Chunk Collision Audit (`audit_topic_cluster_collisions`, `run_collision_audit`):** When `dream.collision_audit_enabled = true`, Sleep Consolidation executes a Pass-2 cluster audit advancing a persistent `meta.collision_audit_cursor` across active non-archived items (pooling cross-topic singletons up to `dream.collision_cluster_size = 10`). The audit persists typed collision edges (`COLLISION_RELS = {contradicts, collides_at_limit, incompatible_parameterization, caveat_for}`), patches `model_schema`, and strictly reserves `dream_proposals(kind='demote_playbook')` (+ an immediate `contradicts` edge) for genuine factual or behavioral contradictions.
- **Ephemeral Dream Lab, Guardrails & Rollback (`dream_sandbox.rs`, `dream.rs`):** Gives dreaming sessions isolated code/test execution inside `/tmp/locira-dream-<run_id>/` (Linux unprivileged `bwrap` + `overlayfs` mounting live repos read-only with copy-on-write `upper/`, or `git clone --shared` fallback; masked `.ssh`/`.aws`/`.env*`; disabled `remote.origin.pushurl`; scoped per-run `X-Locira-Dream-Token`). Rust guardrails force protected items (`pinned = 1`, `rule`/`preference`/`decision`, `file_anchors`, `Graduated` playbooks, and tracked `.locira/` writes under `auto_untracked`) into `dream_proposals` (supporting single or bulk rejection via `locira dream reject --all [--kind <kind>]` / `POST /v1/dream/proposals/reject-all`), while Auto-Tidy runs remain atomically reversible in one transaction (`rollback_dream_run` soft-deletes dream items/edges, restores archived parents, and marks that run's pending proposals `'rejected'`).
- When `curiosity.dream_in_sleep = true`, synthesizes `dream_curiosity` research seeds and `self_reflections`.

### 6.2 Proactive Curiosity, Autonomous Validation & Emergent `locira_self`
Locira's opt-in curiosity loop (`curiosity.enabled = false` by default) uses **Option-2 Delegated Architecture**:
1. **CPU Gap Detection:** Scanner #6 inspects high-salience (`min_salience = 0.45`), thinly linked (`<= 1` edge) nodes, contradictions, and user/dream seeds, queuing `CuriosityGap` pokes capped at `score_cap = 0.62` (strictly below deadlines and unresolved SIM) and `max_pokes_per_day = 2` with `max_hop_depth = 2`.
2. **Read-Only Research & Provisional Ingestion:** External agents research via MCP and store findings as `Origin::SelfResearched` with provisional `initial_research_trust = 0.65`, orbiting in the 3D viewer's outer cyan/violet halo.
3. **Proactivity Slider (`0.0..=1.0`, default `0.45`):** Governs sharing thresholds (`silent` / `selective` / `eager`) for `DiscoveryShare` notifications without halting quiet graph enrichment.
4. **v1.1.0 Autonomous Discovery Self-Validation:** Self-researched discoveries auto-verify or auto-debunk via explicit empirical verdicts (`VERDICT: VERIFIED` / `VERDICT: REFUTED`), Mastery Gate lesson evidence, repeated helpful recall usage, and Sleep consolidation (`locira_discovery_verify`, `locira curiosity verify|auto-validate`). Resolved items clear from the pending inbox while reporting `pending · verified · debunked` counters.
5. **Emergent `locira_self`:** Bootstraps with `base_temperament = "curious"` and tracks bi-temporal `likes`/`dislikes` and `supersedes` mind-changes grounded in `loved`/`flopped` outcomes and Mastery/Amygdala events. Recall injects up to `120` tokens of `self_context` (automatically omitted when `small_model_safe = true`).

---

## 7. Self-Improvement Memory (SIM) & Bounded 5-Gate CRSI (`rsi.rs`)

Unbounded self-reflection degrades capable models by rewriting instructions on noisy or unverified runs. Locira separates **problem diagnosis (SIM)** from **parameter/prompt promotion (CRSI)**:

- **Mutually Exclusive `FailureClass` Classifier (`classify_sim_failure`):** Disambiguates `StaleContradiction`, `InterfaceContract`, `CompletionGate`, `PolicyCeiling` (base-model reasoning ceilings that retrieval edits cannot fix), `RetrievalMiss`, `ContextDilution`, and `Unknown`.
- **Capability-Tiered Brief Templates (`default_template_for_tier`):** Adapts formatting to `TierSmall` (imperative bullets, anti-patterns first, max `3` playbooks / `5` memories), `TierMid` (compact structured, `4` / `7`), and `TierFrontier` (minimal anchors, omits scaffolding drag, `3` / `8`).
- **Zero-LLM Coordinate Weight Optimizer (`optimize_intern_weights_cpu`):** Adjusts the 7 intern weights in `<2 ms` on CPU from logged `feedback_events`.
- **5-Invariant Anti-Regression Gate (`evaluate_promotion_gate`):** Any candidate weight, template, or verifier change must satisfy all five invariants before promotion:
  1. **Target Gain:** $\Delta_{\text{target}} > \text{min\_target\_gain}$ (`0.01`)
  2. **Realized Prediction Match:** If `require_predicted_fix = true` (`surface != "weights"`), the candidate must actually fix at least one failure ID it explicitly predicted prior to verification.
  3. **Held-Out Retention Floor:** $\Delta_{\text{heldout}} \ge -\text{max\_heldout\_drop}$ (`-0.01`), blocking overfitting.
  4. **CPU Latency Budget:** `recall_p95_ms <= latency_budget_ms` (`25.0 ms`).
  5. **Multi-Seed Stability:** `confirmed_passes >= confirm_seeds` (`2`).
- **Instant Rollback:** Reverts active `harness_profiles` in `~5.7–6.3 ms` CLI wall time (`6.45–7.0 ms` in live E2E runs).

---

## 8. Attention Layer, Multimodal Ingestion & Spatial Interfaces

### 8.1 Proactive Attention Layer & Autonomous Dispatch
The Attention Layer evaluates `attention_items` (`urgency × importance × recency`) across deadlines, stalled projects, `2/3` probationary lessons, stale `file_anchors`, open SIM issues, and curiosity gaps. Key operational controls (`AttentionSection::default()`):
- **Safe Factory Defaults:** `default_autonomy = "notify"`, `executor = "none"`, `hermes_yolo = false`, quiet hours `22:00–08:00`, `dispatch_timeout_secs = 1800`.
- **Idle-Aware Concurrency & Loop Prevention:** Scales up to `max_concurrent = 4` / `idle_max_concurrent = 4` (clamped `1..=8`; server throttles to `1` during active user/gateway/sleep load and scales up when idle), blocks self-feeding `[LOCIRA ATTENTION POKE` loops in both the Hermes plugin and SQLite scanner, recovers stale `in_flight` pokes on restart, and streams live dispatch output to `logs/poke-<id>.log` and the HUD/pop-out terminal.
- **Hermes Desktop Session Modes:** Supports `per_poke` (visible `Locira #ID` sessions in Recents) or `bot_chat`.

### 8.2 Local CPU Multimodal Pipeline (`locira-media`)
- **Images (`png/jpg/webp/gif`):** `SHA-256` hashed, decoded on CPU, fingerprinted with `64-bit dHash`, thumbnailed at `256×256`, and embedded into `512`-d `vec_visual` (`Occipital Lobe`).
- **Documents & Transcripts (`md/txt/html/json/toml`):** Secret-scrubbed, split via heading-aware overlapping chunking (`1,800`-char windows, `200`-char overlap), and anchored to source paths (`Temporal Lobe`).
- **Audio & Video (`wav/mp3/m4a/ogg/flac/mp4/mov/webm/mkv`):** `SHA-256` hashed with MIME metadata and `file_anchors` indexed in `Temporal` / `Occipital` lobes without sending bytes off-device.

### 8.3 Embedded 3D WebGL2/WebXR Brain Atlas & Agent Surfaces
`locira-server` (`axum` HTTP/WebSocket) embeds a Three.js WebGL2/WebXR Brain UI (`./scripts/open-viewer.sh`):
- **Clean HUD, 12-Icon Dock, Slide-Out Drawer & Non-Freezing 5-Second Auto-Reset:** Replaces overlapping panels with an information-only top pill (`Live` count, active brain, `Brain Idle` status chip, and a `10s` auto-hiding card showing the exact memory brief returned to the LLM), a left-edge hover/pin **Legend** rail with 7 plain-English Connection String toggles (`Contradicts`, `Edge-Case Clash`, `Apples vs Oranges`, `Important Catch`, `Backs It Up`, `Cause & Updates`, `Related Ideas`), a 12-icon bottom quick-access dock (**Brains** with inline brain/project rename & direct in-place retraining, **Recall**, **Filter**, **View**, **Sleep**, **Curiosity**, **Dream**, **Trainer**, **Retrace**, **Backup**, **Settings**, **Panel**), a right-edge slide-out 2-layer tabbed drawer (`Review`, `Dream Lab`, `Settings` in Simple mode; unlocking `Trainer`, `Retrace`, `Manage` and advanced tuning tabs in Advanced mode, closing on click-outside), compact `30s` memory/notification cards that expand on click to show **Model Schema** and clickable **Cross-Memory Collisions**, and movable/expandable floating Curiosity worker cards. Triggering a recall or clicking a neuron sends non-freezing 2s electric bolts across white-matter/collision synapses, fades cleanly over 2s, and automatically returns 100% to calm idle after 5s.
- **Anatomical, Semantic & Collision-Isolated 3D Views:** Dual-hemisphere anatomical cortex + cerebellum + brainstem + corpus callosum + amygdala/hippocampal arches, or 7-constellation Semantic 3D, with a **Collisions** toggle highlighting `contradicts` (crimson), `collides_at_limit` (amber), `incompatible_parameterization` (pink), and `caveat_for` (violet) synapses, plus **Retrace** playback over the last `50` recall/curiosity calls (`0.1×`–`2×` speed, Ride Along / Free Orbit, camera-facing multimodal cards).
- **Outer-Halo Validation Lock-In:** Provisional `self_researched` discoveries orbit in a cyan/violet halo before locking inward (gold-white flash) on verification or flashing crimson on debunk.
- **Meta Quest 3 VR & Mixed Reality:** `Enter VR` (`immersive-vr`) and color-passthrough `Enter MR` (`immersive-ar`) via `./scripts/start-vr-https.sh` (local Caddy self-signed TLS proxy on port `8778`), scaling the scene to a ~1 m hologram with a 7-button 3D Control Dock and Quest Touch shortcuts.
- **MCP, CLI, In-Place Retraining & 8-Tab Settings:** Exposes `locira dream` CLI subcommands, Dream Lab routes (`/v1/dream/*` + `X-Locira-Dream-Token`), brain/project rename routes (`/v1/brains/{id}/rename`, `/v1/projects/{uid}/rename`), direct in-place trainer attachment (`--target-locira-home` / `--target-workspace`), and stdio / Streamable HTTP MCP (`/mcp`), auto-configured across `11` harnesses via `scripts/install-agents.sh`. All settings persist across `<project>/.locira/config.toml` and `~/.locira/config.toml` across 8 Settings sub-tabs (`Dreaming`, `Sleep LLM`, `Privacy`, `Recall`, `Curiosity`, `Harnesses`, `Alerts`, `System`).

---

## 9. Empirical Evaluation & Benchmarks

All public and local model evaluations ran with **`0` cloud API calls** (`enable_thinking: false`, `temperature: 0.0` for public/ladder benchmarks; `reasoning_effort = "max"` for Lean 4 Arena).

### 9.1 Unmodified Public Third-Party Benchmarks (`Qwen4-35B-A3B-Unbound`, Thinking OFF)
Source: [`PUBLIC_BENCHMARK_RESULTS.md`](../benchmarks/PUBLIC_BENCHMARK_RESULTS.md)

| Benchmark | Arm | Judge Accuracy | Avg Token-F1 | Host CPU Recall Latency | Category Highlights |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **`LoCoMo` (`N=1,986` Full)** | No Memory | `446/1986 (22.5%)` | `0.225` | — | `100.0%` Cat-5 abstention; `0.0%` factual recall |
| **`LoCoMo` (`N=1,986` Full)** | Naive Flat RAG (top-6) | `1205/1986 (60.7%)` | `0.294` | — | Single-Hop `21.6%`, Temporal `57.3%`, Multi-Hop `65.8%`, Adversarial `85.9%` |
| **`LoCoMo` (`N=1,986` Full)** | **Locira (Neural ONNX CPU)** | **`1420/1986 (71.5%)`** | `0.299` | **`36.46 ms` `p50` / `46.66 ms` `p95`** | **`+10.8 pp`**: Single-Hop `36.9%` (`+15.3`), Temporal `73.8%` (`+16.5`), Open-Domain `34.4%` (`+9.4`), Multi-Hop `81.1%` (`+15.3`), Adversarial `81.6%` |
| **`LongMemEval-S` (`N=500` Full)** | Naive Flat RAG (top-6) | `330/500 (66.0%)` | `0.153` | — | `88.6%` s-user, `78.6%` s-asst, `66.7%` pref, `45.1%` multi-session, `56.4%` temporal, `88.5%` update |
| **`LongMemEval-S` (`N=500` Full)** | **Locira (Neural ONNX CPU)** | **`382/500 (76.4%)`** | `0.159` | **`223.60 ms` `p50` / `280.85 ms` `p95`** | **`+10.4 pp`** (ties/leads all 6): `94.3%` s-user, `78.6%` s-asst, `76.7%` pref, **`64.7%` multi-session (`+19.6 pp`)**, **`70.7%` temporal (`+14.3 pp`)**, `88.5%` update |
| **`LongMemEval-S multi-session` (`N=30`)** | Naive / Pre-Sleep / **+ `locira sleep`** | `16.7%` / `36.7%` / **`46.7%` (`14/30`)** | `0.052` / `0.060` / `0.064` | **`217.56 -> 130.32 ms` `p50` (`-40%`)** | `3,610` atomic facts extracted (`+10.0 pp` vs pre-sleep, `+30.0 pp` vs Naive RAG) |
| **Lexical CPU Ref (No ONNX)** | `LoCoMo` (`N=97`) / `LongMemEval-S` (`N=60`) | `38.1%` vs `40.2%` / `56.7%` vs `58.3%` | `0.144` / `0.134` | **`2.51 ms` / `3.10 ms` `p50`** | Zero model downloads (`FTS5 + int8 + graph + historian`) |

### 9.2 Six-Model Scaling Ladder (`0.8B` to `35B`)
Source: [`WHY_LOCIRA.md`](./WHY_LOCIRA.md)

1. **3-Era Bi-Temporal Chain (`v1 -> v2 -> v3`, `30` queries + `150` distracting logs, neutral titles):**
   - Naive Flat RAG collapsed across all 6 models: `Qwen3.5-0.8B` (`36.7%`), `Qwen3.5-2B` (`0.0%`), `Gemma-4-E2B` (`23.3%`), `Granite-4.2-3B` (`43.3%`), `Inkling-2-Mini` (`20.0%`), `Qwen4-35B` (`0.0%`).
   - **Locira (`belief_triples` + `--as-of`):** `Qwen3.5-0.8B` **`96.7%` (`29/30`)**, `Qwen3.5-2B` **`73.3%` (`22/30`)**, `Gemma-4-E2B` **`100.0%` (`30/30`)**, `Granite-4.2-3B` **`100.0%` (`30/30`)**, `Inkling-2-Mini` **`96.7%` (`29/30`)**, `Qwen4-35B` **`100.0%` (`30/30`)**.
2. **Breaking Evolving-API Python Coding (`v1 -> v2 -> v3`, `12` `python3 -I` unit tests/model, `120` distracting PR logs):**
   - Naive Flat RAG: `Granite-4.2-3B` `3/12 (25.0%)`, `Inkling-2-Mini` `2/12 (16.7%)`, `Qwen4-35B` `6/12 (50.0%)` $\rightarrow$ **`11/36 (30.6%)`** aggregate.
   - **Locira:** **`12/12 (100.0%)`** on all three models $\rightarrow$ **`36/36 (100.0%)`** aggregate.
3. **Executable Python Coding (`10` tasks, `30` noise episodes + `3` poison hotfixes):**
   - Cold start: `0/10` across all 6 models. Locira achieved `10/10` on `Qwen3.5-2B`, `Granite-4.2-3B` (`+30.0 pp` over Naive `7/10`), `Inkling-2-Mini`, and `Qwen4-35B`, and `9/10` on `Gemma-4-E2B`. (`Qwen3.5-0.8B` scored `6/10` raw and `7/10` with `--small-model`; see Section 10.2).
4. **CRSI Self-Improvement Without Self-Poisoning (Track A) & 644-Item Haystack (Track B):**
   - Unbounded reflection poisoned `Qwen4-35B` down to `7/12 (58.3%)` target / `6/8 (75.0%)` held-out; **Locira SIM + Amygdala + Mastery** restored `12/12` and `8/8` (`Gemma-4-E2B`, `Inkling-2-Mini`, `Qwen4-35B`) and `12/12, 7/8` (`Qwen3.5-2B`), while Gate 4 safely blocked unverified drift on `0.8B`/`3B` and Gate 3 rejected every overfitted Trial-3 probe (`~5.70–6.33 ms` rollback).
   - On the 644-item haystack, `Inkling-2-Mini` and `Qwen4-35B` reached **`16/16 (100.0%)`** using **`231.7–231.8` avg tokens** vs. `631.6` for Stuffed RAG (**`-63.3%` tokens**).
   - Over 10-turn sessions (Track D), `--delta` deduplicated `54–55` items and cut cumulative prompt tokens by **`-75.2%` to `-76.5%`** (`2,240 -> 527–556`).

### 9.3 Sandboxed Lean 4 Self-Improvement Arena (`./lab`, Runs #9–#12)
Source: [`LEAN4_ARENA_RESULTS.md`](../benchmarks/LEAN4_ARENA_RESULTS.md) · [`lab/README.md`](../lab/README.md)

Evaluated on `12` held-out Lean `4.36.0` inductive/BST/sorting proof tasks (`lt1`–`lt12`) verified by the Lean kernel inside `--cap-drop=ALL` Docker containers (`Inkling-2-Mini-IQ4R`, `reasoning_effort = "max"`, `max_playbooks_packed = 4`, `budget = 1400`):

| Arm | Pass Rate | Avg Turns | Total Tool Calls | Avg Time / Task | Total Tokens |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Hermes Stock Baseline (`R9 C0`)** | `12/12 (100.0%)` | `16.67` | `197` | `171.1s` | `1,017,907` |
| **Locira Best Single Exam (`R11 C0`)** | **`12/12 (100.0%)`** | **`12.92` (`-22.5%`)** | **`146` (`-25.9%`)** | `133.5s` | **`796,970` (`-21.7%`)** |
| **Locira Fastest Exam (`R11 C4`)** | `11/12 (91.7%)` | `13.25` | `152` | **`129.9s` (`-24.1%`)** | `813,138` |
| **Locira `R11–R12` 5-Exam Average (`60` tasks)** | **`58/60 (96.7%)`** (`3× 12/12`) | **`13.40` (`-19.6%`)** | **`152.6` (`-22.5%`)** | **`151.1s` (`-11.7%`)** | **`887,430` (`-12.8%`)** |

During study cycles `1`–`9` + sleep/dreaming, Locira accumulated **`5` permanent graduated lessons** (`70` items) and **`8` project graduated playbooks** (`237` items, `0` quarantined) with `29` `self_researched` discoveries (`20` auto-verified, `1` auto-debunked, `8` partial/pending). Measured per-turn recall injection averaged `4,002–4,098` characters (`~1,000–1,024` tokens, `~0.5%` of a `200k` context window), injecting `0` of `43` warnings unless relevant.

### 9.4 Systems Latency, Comparative Suites & E2E Matrix

| Benchmark / Check | Scope & Conditions | Measured Outcome | Source |
| :--- | :--- | :--- | :--- |
| **Warm Persistent ONNX vs. Cold CLI** | `500` items, host CPU (`bge-small` + `MiniLM`) | Warm HTTP **`11.01 ms` `p50` / `13.27 ms` `p95`** (`10.41 ms` engine `p50`) vs. Cold CLI `150.97 ms` `p50` | [`warm_onnx_latency.json`](../benchmarks/warm_onnx_latency.json) |
| **Synthetic Lexical Engine** | `locira bench --items 1000` (CPU, no LLM) | **`1.24 ms` `p50` / `1.72 ms` `p95`** (`1,050 ms` 1k ingest) | `locira bench` |
| **Hard Multi-Model Comparative** | Suites 1–4 (`60` tasks) + Suite 5 CRSI (`6` checks), ONNX | `Qwen4-35B`: **`59/60 (98.3%)`** (`+5.0 pp`), `6/6` CRSI (`123.55 ms` cold `p50`); `Inkling-2-Mini`: **`58/60 (96.7%)`**, `6/6` CRSI (`123.7 ms` cold `p50`) | [`LIVE_HARD_CURIOSITY_RESULTS.md`](../benchmarks/LIVE_HARD_CURIOSITY_RESULTS.md) |
| **Live v4 SOTA Suite** | `4` tracks (`Qwen4-35B`, ONNX) | **`4/4` tracks passed** (`100%` LoCoMo-Micro, zero-overlap paraphrase `113.59 ms`, `--as-of`, CRSI `6.45 ms` rollback) | [`LIVE_V4_CURIOSITY_RESULTS.md`](../benchmarks/LIVE_V4_CURIOSITY_RESULTS.md) |
| **Proactive Curiosity + Dreaming** | `12` live E2E checks (`Qwen4-35B` & `Inkling-2-Mini`) | **`12/12` on both** (`2–3` dream seeds, Option-2 poke, `0.65 -> 0.85 / 0.3` trust, `~150 ms` recall) | [`PROACTIVE_CURIOSITY_RESULTS.md`](../benchmarks/PROACTIVE_CURIOSITY_RESULTS.md) |
| **Unattended Autonomous Poke E2E** | Non-dry-run `locira poke dispatch` (`Qwen4-35B`) | **`6/6` (`2,691.2 ms` wall)** -> MCP synthesis -> `0.65` discovery -> `done` | [`UNATTENDED_POKE_E2E_RESULTS.md`](../benchmarks/UNATTENDED_POKE_E2E_RESULTS.md) |
| **Real Hermes CLI Poke E2E** | `hermes chat -Q --oneshot` + `locira mcp` | **`3` discoveries saved (`4/7` checks)**; hit `max_turns=20` before `locira_poke_resolve` | [`HERMES_LIVE_POKE_RESULTS.md`](../benchmarks/HERMES_LIVE_POKE_RESULTS.md) |
| **11-Harness Container Install** | Fresh `ubuntu:26.04` installs (`6` live CLIs + `5` IDE/Desktop) | **`11/11` harnesses passed** config, `.bak.*` backup, sibling preservation & uninstall | [`HARNESS_INSTALL_RESULTS.md`](../benchmarks/HARNESS_INSTALL_RESULTS.md) |
| **Stochastic Calculus A/B (`60` Cycles)** | Novel Itô–Stratonovich SDEs & limit caveats (`Qwen4-35B-A3B-Unbound`, 10-Q scored A/B) | Baseline **`68.3%`** → **With Locira `78.3%` (`+10.0 pp`)**; `755` active items (`664` `.ctxpack`), `174` graduated playbooks, `52` sleep `dream_runs`, `1,886` active collision edges (`903` limit, `502` contradicts, `289` parameterization, `192` caveat), `660` schema-annotated memories | `trainer/brains/stochastic-calculus-ito-stratonovich/` |
| **Gravity Revolving Collision Audit** | Live Pass-2 audit on `emergent-spacetime-quantum` workspace | **`482` active collision edges** (`198` `collides_at_limit`, `176` `contradicts`, `62` `incompatible_parameterization`, `46` `caveat_for`) surfaced via L2 recall co-packing | `trainer/brains/emergent-spacetime-quantum/` |

---

## 10. Model Scaling Thesis & Honest Boundaries

### 10.1 Why Trained Brains Scale Across Model Tiers
- **Edge / Small (`2B–9B`):** Supplying exact graduated recipes, bi-temporal API specs, and compact constraints enables tiny local models (e.g., CPU-only `Granite-4.2-3B`) to match `35B` models at `100%` on 3-era evolving API tasks.
- **Local Sweet Spot (`27B–70B`):** Models above the reasoning floor *compose* multiple graduated playbooks, diagnostic mental models, and Amygdala `DO NOT DO` warnings on unseen problems—closing the long-tail and post-cutoff memorization gap against cold frontier models without RL retraining.
- **Model Upgrades:** Upgrading base weights preserves `100%` of accumulated domain expertise.

### 10.2 Honest Architectural Boundaries
1. **Sub-1B Negative-Example Priming:** Verbatim broken-code `DO NOT DO` snippets degraded `Qwen3.5-0.8B` (`6/10` vs. `9/10` Naive RAG). Enabling `--small-model` (`small_model_safe = true`) strips `anti_pattern`, redacts warning bodies, omits `self_context`, and caps episode clutter (`6/10 -> 7/10` on `0.8B`).
2. **Adversarial Abstention Tradeoff on Neural Vectors:** On `LoCoMo` Cat-5 false-premise abstention, Stage-2 neural pruning reaches `81.6%` (`364/446`), slightly below strict lexical TF-IDF (`85.9%`, `383/446`) because dense embeddings retrieve more topically adjacent context.
3. **Unmapped Territory & Non-Verifiable Domains:** Novel problems with zero prior memory still favor raw frontier reasoning on turn 1, and subjective domains without compilers or ground-truth checks cannot leverage Mastery-Gated verification.
4. **Suite Ceilings & Static/Book Tasks:** On benchmarks where stock models already score `100%` (e.g., core Lean 4 without Mathlib), Locira manifests as turn/tool/token efficiency rather than pass-rate separation. Ten-line static style guides are simpler as a checked-in `CLAUDE.md`, and book-length prose retrieval benefits from pairing Locira with a dedicated page index.

---

## 11. Workspace Crates & Conservative Factory Defaults

| Crate | Responsibility |
| :--- | :--- |
| `locira-core` | Domain types (`ModelSchema`, `COLLISION_RELS`), `DreamConfig`, `DreamSandbox`, Mastery Gate (`mastery.rs`), `IntentRouter`, `LeadResearcher` caveat co-packing, bi-temporal `belief.rs`, Curiosity/Self, CRSI (`rsi.rs`), `brains` discovery, idle-aware Attention dispatch, `scrubber.rs` |
| `locira-store-sqlite` | WAL SQLite (`FTS5`, `int8`/1-bit vectors), JSONL sync (`metadata_json` preservation), `dream.rs` (bi-temporal tidying, guardrails, atomic `rollback_dream_run`, revolving collision audit), Sleep Consolidation & Dreaming, autonomous discovery validation, layer-filtered ops (`X-Locira-Layers`), `.tar.gz` backup/restore, `.ctxpack` bundles |
| `locira-infer-onnx` | Local CPU quantized ONNX embeddings (`bge-small`) & MaxP cross-encoder reranking (`ms-marco-MiniLM`) |
| `locira-media` | Image thumbnails/`dHash`, audio/video metadata, secret-scrubbed `1,800`/`200` document chunking |
| `locira-server` | `axum` HTTP/WS server, 3D WebGL2/WebXR Brain UI (12-icon dock, hover/pin legend, slide-out 2-layer drawer, 5s auto-resetting synapse bolts), multi-brain layer toggles, Dream Lab routes (`/v1/dream/*` + `X-Locira-Dream-Token`), Retrace traces, Settings + Backup/Restore API, Streamable HTTP MCP |
| `locira-mcp` | Stdio MCP server (memory, Dream Lab consolidation/supersession/link/patch, SIM, Curiosity, Self resources) |
| `locira-cli` | Single native `locira` CLI binary (`init`, `remember`, `recall`, `sleep`, `dream`, `poke`, `curiosity`, `self`, `sim`, `rsi`, `backup`, `restore`, `bench`, `ui`, `mcp`, `doctor`) |

**Factory Release Defaults (100% Offline):** `inference.provider = "cpu_builtin"`, `sleep.provider = "cpu_default"`, `attention.default_autonomy = "notify"`, `attention.executor = "none"`, `attention.hermes_yolo = false`, `curiosity.enabled = false`, `ambient.enabled = false`, `rsi.auto_apply_cpu_weights = false`.

---

## Further Reading
- [Operator & Architecture Guide](./GUIDE.md) · [Architecture & Design Philosophy](./ARCHITECTURE.md) · [Why Locira?](./WHY_LOCIRA.md)
- [Sandboxed Arena README](../lab/README.md) · [CHANGELOG](../CHANGELOG.md)
