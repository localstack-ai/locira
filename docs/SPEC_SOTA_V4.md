# Locira SOTA v4.0 Master Specification

**Version:** `v4.0-draft`  
**Status:** Architecture & Execution Specification  
**Baseline:** Locira v3.1 (`HEAD 6923330` — Dual-Brain SQLite/WAL, 7 CPU Interns, Mastery Gate, 3D Living Brain WebGL2/WebXR, Attention Pokes, SIM, 4-Tab Setup GUI)

This specification defines the **8 State-of-the-Art Pillars** required to move Locira from a fast local cognitive memory prototype to a benchmark-proven, self-improving, team-shareable, zero-friction memory & harness intelligence platform — including **Bounded Continual Recursive Self-Improvement (`locira rsi`)** engineered directly around the failure modes observed in both Google's CRSI/SIM paper (`arXiv:2611.18856v2`) and Locira's own local sample runs.

---

## 0. Executive Summary & Empirical Sample-Run Failure Analysis

### Where Locira v3.1 Stands Today
Locira already ships a distinctive architectural foundation that most competitor memory tools lack:
- **Two-Tier Cognitive Storage:** Always-on `~/.locira/permanent/brain.db` + per-project `<project>/.locira/memory.db` (`WAL` SQLite, `FTS5`, `int8` + binary quantized vectors, git-syncable JSONL).
- **Mastery Gate & Amygdala Quarantine:** Lessons progress `candidate (1/3)` $\rightarrow$ `probationary (2/3)` $\rightarrow$ `graduated (3/3+)` across distinct sessions (`trust_score >= 0.75`), while bad habits drop trust and quarantine to `amygdala`.
- **7 Parallel CPU Interns + 3D Living Brain:** `permanent`, `visual`, `archivist`, `associator`, `connector`, `historian`, and `auditor` firing live over WebSocket inside a WebGL2/WebXR anatomical brain.
- **Ferro-Inspired Attention Layer & SIM:** 7 proactive poke kinds across 4 delivery channels and 10 AI agents, paired with Self-Improvement Memory (`sim_problems`, `sim_attempts`, `sim_aliases`).

However, inspecting **both** the academic CRSI/SIM sample runs and Locira's own evaluation scorecard reveals why memory + SIM alone does **not** improve every task or model automatically.

---

### 0.1 Why the CRSI/SIM Paper (`arXiv:2611.18856v2`) Sample Runs Didn't Improve Everything

In *Self-Improvement Memory Enables Continual Recursive Self-Improvement* (Yu et al., Nov 2026), Full SIM beat Harness-Only continuation across all 6 cross-dataset and 4 Opus $\rightarrow$ Gemini cross-model runs (+2.43 to +11.33 pts), and won **9 of 10** paired Terminus-2 coding runs (`TB2.1` $\rightarrow$ `TB4`, mean `+2.36` pts, `21.70` vs `19.33`, paired $p = 0.003$, $d_z = 1.28$). Yet **7 concrete failure cases** prevented universal improvement:

| Failure Case (Observed in Paper) | Exact Numbers / Evidence | Root Cause |
| :--- | :--- | :--- |
| **1. Over-Evolved Scaffolding Drag on Stronger Models** | `Table 1 (TB2.1)`: CRSI beat Fresh RSI on Gemini 2.5 Flash (`22.4` vs `21.4`), 3.5 Flash (`76.8` vs `73.3`, `+3.5`), and 3.8 Flash (`90.5` vs `88.9`, `+1.6`), **but scored `-0.8` lower on Gemini 4 Argon (`94.8` vs `95.6`)**. | Harnesses evolved for weaker models retain defensive interlocks, verbose checklists, and step-budget guardrails that hold back a much stronger frontier model unless pruned. |
| **2. Zero-Fix Accepted Edits & Policy-Ceiling Confusion** | `Appendix F.2, Entry P8` (`photonic-waveguide-routing`, `production-planning`): Round 2 and Round 4 edits raised overall passes (`5/33` $\rightarrow$ `10/36`) and were accepted, yet achieved **`0/4` of their predicted target fixes** (`fixed: []`). | The inherited verifier checked only *constraint feasibility* (`check_routing.py`), while grading measured *continuous optimization quality* against theoretical bounds. Prompt scaffolding cannot break a frozen model's optimization search ceiling. |
| **3. Soft Prompt Guidelines Failing Hard Verifier Contracts** | `Appendix F.4, Entry P3`: Source R4 fixed `1/4` predicted tasks (`gpt2-codegolf`; missed `protein-assembly`, `torch-pipeline-parallelism`, `train-fasttext`); Target R5 fixed `0/2` (`atrx-vep-crispr`, `intrastat-meldung`); Target R6 fixed `1/2`. | Prose checklists and soft reminders cannot deterministically enforce strict schema/API contracts, file outputs, or prevent silent model truncation. |
| **4. Cross-Model & Cross-Dataset Negative Transfer** | `Fig. 4, Table 8, Appendix F.5`: Opus-evolved harnesses started **below Gemini's unevolved seed in all 4 domains** (Workspace `68.41` vs seed `73.89`; Coding `13.94` vs `16.36`; Engineering `34.78` vs `39.13`). | Model-specific parser repairs (unescaped quotes/control chars) and intervention thresholds (Opus `0.09%` vs Gemini `4.49%` zero-score rate; 600s wall-clock vs 0.75 step-budget triggers) broke when switched; domain post-processing (e.g., USPTO-50k SMILES normalization) went idle on new domains. |
| **5. Stochastic Rollout Variance & Over-Constrained Checks** | `Table 3, Coding Run 8 of 10`: SIM scored **`19.39` vs No SIM `20.00` (`-0.61`)**. | Single-rollout stochastic variance plus an accepted edit that over-constrained a specific verifier check. |
| **6. Minor Source Retention Forgetting** | `Appendix E.3, Fig. 8` (`TB2.1` $\rightarrow$ `TB4`): Full SIM retained `88.89` on held-out `TB2.1`, down **`1.33` pts** (3 of 225 rollouts) from `90.22` (still better than Harness Transfer `87.56` and Cold Start `85.33`). | Accepting candidates strictly on target-domain gain without a hard held-out retention floor allows mild forgetting. |
| **7. 4-Hour/Round Compute Wall & Frozen Weights** | `~4h` per coding RSI round (`1.7h` eval + `34m` candidate sampling) $\times 10$ rounds $\times 5$ candidates. | Full trajectory eval per candidate makes iterative harness tuning impractical for local developer machines; pure reasoning/math bottlenecks remain capped by frozen base weights. |

---

### 0.2 Why Locira's Own Sample Run (`tests/learning_scorecard.json`) Doesn't Improve Everything Yet

Inspecting Locira's saved sample output ([tests/learning_scorecard.json](file:///home/ai/Projects/Context%20engine/tests/learning_scorecard.json)) alongside `crates/locira-infer-onnx/src/lib.rs` and `tests/eval_small_model_learning.py` reveals four local bottlenecks:

1. **Lexical Hash Embeddings & Context Dilution (`crates/locira-infer-onnx/src/lib.rs`):**
   - `CpuInferenceProvider` currently uses deterministic FNV-1a unigram/bigram/trigram projection (`embed_text_384`) and word/bigram overlap (`cross_score_cpu`), with real ONNX sessions not yet wired (`ready: false` in `manifest.json`).
   - **Observed symptom in `tests/learning_scorecard.json`:** Every task query returned **all 6 playbooks** crammed into `recalled_summary` — including Project-Alpha-local playbooks (`Project Alpha worker daemon uses port 7412`) surfacing inside unrelated universal queries (`u_shard_failover`, `u_artifact_manifest`, `u_backoff_jitter`). On a real small LLM (`3B–8B`) with 1,000+ memories or zero-word-overlap paraphrases, lexical projection misses synonyms while unpruned 6-slot packing dilutes attention.
2. **Idle Pillar 4 Sleep & Unwired `proposed_weights`:**
   - In `tests/learning_scorecard.json`, `sleep_report` recorded: `duplicates_merged: 0`, `links_created: 0`, `lessons_graduated: 0`, `items_reclassified: 0`, `anchors_checked: 0`, `llm_items_processed: 0`, `proposed_weights: null`, `sleep_provider: "cpu_default"`.
   - `proposed_weights` exists as a field on `SleepReport` but has no CPU optimizer computing or applying weight improvements from past recall successes/failures.
3. **Synthetic Mock Grading Masks Real Failure Modes (`tests/eval_small_model_learning.py`):**
   - `_MockOpenAIHandler` (lines 412–431) inspects `RECALLED MEMORY:` directly for `required_tokens` and echoes `L['procedure']`. While great for plumbing smoke tests, it hides real small-model failures: **context distraction**, **contradictory/outdated facts**, **multi-hop synthesis**, and **verification truncation**.
4. **Open Loop Between SIM and Configuration/Harness Evolution:**
   - Locira logs SIM problems, attempts, predictions, and Mastery Gate evidence, but nothing automatically turns repeated `missed_json` failures into tuned `[interns.weights]`, stricter `verification_check` contracts, model-tiered brief formatting, or pruned over-scaffolding.

---

### 0.3 Failure-to-Pillar Remediation Matrix

| Observed Failure Mode (Paper + Locira Sample Runs) | SOTA v4.0 Pillar Fixing It |
| :--- | :--- |
| Zero-word-overlap paraphrase misses & noisy lexical retrieval | **Pillar 1:** Real Quantized ONNX `bge-small` + `MiniLM` cross-encoder reranker + score cutoff |
| Manual `locira remember` / `lesson add` friction | **Pillar 2:** Passive local transcript watcher (`locira watch`) |
| Synthetic mock eval blind spots & lack of third-party credibility | **Pillar 3:** Reproducible LoCoMo, LongMemEval, 4-Pillar v2 & Cross-Model benchmark suite |
| Outdated memories poisoning context alongside new decisions | **Pillar 4:** Bi-Temporal Belief Revision (`valid_from`/`valid_until`), Contradiction Graph & Time-Travel |
| Knowledge trapped on one machine; noisy JSONL diffs | **Pillar 5:** Git-native `locira diff/blame/pr-summary` & signed `.ctxpack` skill packs |
| Hard to inspect live SIM/Pokes or showcase 3D recall | **Pillar 6:** Zero-dependency 3D Demo Recorder + Live Attention/SIM HUD Drawer |
| Rust compile barrier & no multi-device/team revenue path | **Pillar 7:** Prebuilt GitHub Releases + `curl \| sh` + E2EE Cloud Sync / Hosted Team API |
| Run-8 variance, P8 zero-fix edits, P3 soft contracts, Argon `-0.8` drag, 4h RSI cost | **Pillar 8:** Bounded Continual RSI (`locira rsi`) with Failure Taxonomy, Model-Tiered Pruning & 5-Gate Anti-Regression Check |

---

## 1. Pillar 1 — Real Local Quantized ONNX Neural Stack (`locira models pull`)

### 1.1 Objectives
Deliver genuine semantic recall, zero-overlap paraphrase matching, cross-encoder precision reranking, visual CLIP search, and optional local speech transcription on CPU — **while preserving Locira's instant zero-dependency lexical fallback** when model files are not yet downloaded.

### 1.2 Crate Architecture (`crates/locira-infer-onnx`)
Keep `InferenceProvider` (`crates/locira-core/src/traits.rs`) unchanged at the trait boundary and upgrade `crates/locira-infer-onnx`:
- Add optional `ort = "2.0"` + `tokenizers = "0.21"` (pure-Rust/ONNX Runtime CPU execution provider, compiled behind Cargo feature `onnx`, enabled by default, disableable with `--no-default-features` for minimal static builds).
- Implement `HybridOnnxInferenceProvider`:
  - Loads verified INT8 ONNX models from `~/.locira/models/` if `manifest.json` marks them `ready: true` and their SHA-256 matches.
  - Falls back cleanly **per role** to `CpuInferenceProvider` (`embed_text_384`, `cross_score_cpu`, `embed_rgb_512`) whenever a specific ONNX artifact is absent, keeping `cargo test --workspace` deterministic offline.
  - Bounds CPU parallelism via `[runtime].max_onnx_threads` (default `min(4, num_cpus / 2)`).

### 1.3 Verified Model Lineup & CPU Budgets

| Role | Model ID | Format | Disk Size | Output | Target Host CPU Latency |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `text_embed` | `BAAI/bge-small-en-v1.5` | INT8 ONNX | ~33 MB | 384d $\rightarrow$ `QuantizedVec384` | `< 12 ms` per query |
| `reranker` | `cross-encoder/ms-marco-MiniLM-L-6-v2` | INT8 ONNX | ~23 MB | Logit relevance score | `< 15 ms` for top-12 docs |
| `visual_embed` | `MobileCLIP-S1` (text + vision) | INT8 ONNX | ~85 MB | 512d $\rightarrow$ `QuantizedVec512` | `< 35 ms` per image |
| `audio_stt` *(opt.)* | `openai/whisper-tiny.en` or `UsefulSensors/moonshine-tiny` | INT8 ONNX | ~40 MB | Transcript text | `< 0.25x` audio duration |

### 1.4 Fixing Context Dilution in `LeadResearcher` (`crates/locira-core/src/researcher.rs`)
Add two precision controls to `[recall]` in `LociraConfig`:
```toml
[recall]
min_rerank_score = 0.28     # Filter irrelevant playbooks/memories after sigmoid(rerank)
max_playbooks_packed = 3    # Prevent stuffing 6 unrelated rules into small-model prompts
mmr_lambda = 0.72           # Maximal Marginal Relevance diversity penalty against near-dupes
```
When `reranker` ONNX scores an unrelated Project-Alpha rule at `0.06` during a universal storage query, `min_rerank_score` drops it before packing, directly eliminating the context pollution seen in `tests/learning_scorecard.json`.

### 1.5 CLI, Reindexing & Setup GUI
- `locira models list` — prints installed vs missing models, SHA-256 status, disk usage, and live benchmark ms.
- `locira models pull [--all | --role text_embed|reranker|visual_embed|audio_stt]` — streaming download with SHA-256 verification and atomic rename into `~/.locira/models/`.
- `locira models verify` — checks manifest integrity.
- `locira reindex [--store all|permanent|project]` — streams existing `items` through active ONNX encoders in batches of 64, refreshes `vec_text`, `vec_text_bin`, and `vec_visual`, and records `meta.embed_model_id` so lexical vs neural embeddings are never mixed silently.
- **Setup GUI Tab 2 ("Neural Models" card):** One-click pull buttons + "Run CPU Latency Check" showing lexical vs ONNX p50 latency.

---

## 2. Pillar 2 — Ambient Memory (Zero-Friction Passive Transcript Watcher)

### 2.1 Objectives
Most memory tools fail in practice because developers do not manually invoke `remember` 20 times a day. Pillar 2 adds an opt-in, privacy-first **local transcript watcher** that converts real work across installed AI agents into structured memories, candidate `1/3` lessons, Attention pokes, and SIM records without polluting storage with raw logs.

### 2.2 Watched Agent Sources (`crates/locira-core/src/ambient.rs`)
Strictly **opt-in per agent** (configured in Setup GUI Tab 1 or `[ambient]`):
- **Claude Code:** `~/.claude/projects/**/*.jsonl`
- **Codex CLI:** `~/.codex/sessions/**/*.jsonl`
- **Gemini CLI:** `~/.gemini/tmp/**/chats/*.json`
- **OpenCode / Cursor / Hermes:** configurable glob paths via `[ambient.sources]`

A new `ambient_cursors` table in `~/.locira/permanent/brain.db` stores `(file_path, byte_offset, file_mtime, last_hash, agent_id)` so restarts resume cleanly without reprocessing historical transcripts.

### 2.3 Three-Stage Privacy-First Extraction Pipeline
1. **Stage 1 — Streaming Secret Scrubber & PII Gate (Deterministic, CPU):** Every tailed turn runs through `locira-core::scrubber` before touching any buffer or LLM prompt; API keys, bearer tokens, PEM blocks, and high-entropy credentials are redacted, and files inside `exclude_paths` (e.g., `.env`, secrets directories) are ignored. Raw transcripts are **never copied** into `brain.db` or `memory.db`.
2. **Stage 2 — Heuristic Salience Gate (`< 1 ms`, CPU):** Drops boilerplate tool chatter (`ls`, `cat`, formatting diffs) and promotes only high-signal turns matching:
   - User corrections (`"no, don't use..."`, `"always use..."`, `"from now on..."`)
   - Decisions (`"we'll store X as..."`, `"let's switch to..."`)
   - Temporal commitments / deadlines (fed through `attention::parse_temporal_cue`)
   - Repeated command/test failures followed by a passing fix (candidate `lesson` + `sim_problem` evidence).
3. **Stage 3 — Structured Consolidation:** Uses configured `[sleep]` LLM (or deterministic CPU fallback) to emit typed inserts:
   - Decisions/facts $\rightarrow$ `items` (`origin = "ambient_watcher"`)
   - Fix patterns $\rightarrow$ `lessons` at `stage = "candidate"` (`1/3`), deduplicated against existing lessons
   - Dates/todos $\rightarrow$ `attention_items` (`status = "open"`)
   - Multi-step bug patterns $\rightarrow$ `sim_problems` / `sim_attempts`.

### 2.4 Configuration (`[ambient]` in `LociraConfig`)
```toml
[ambient]
enabled = false
poll_secs = 15
max_bytes_per_tick = 262144
auto_extract_lessons = true
auto_extract_pokes = true
auto_extract_sim = true
min_salience = 0.55
sources = ["claude-code", "codex", "gemini-cli"]
exclude_paths = ["**/secrets/**", "**/.env*"]
```
CLI: `locira watch [--once | --daemon]`, integrated automatically as an optional background task in `locira ui`.

---

## 3. Pillar 3 — Public Reproducible Benchmark Suite (`benchmarks/`)

### 3.1 Objectives
To earn external credibility, Locira must publish reproducible numbers against industry benchmarks under strict, apples-to-apples controls alongside its 4-Pillar Small-Model Learning harness.

### 3.2 Unified Suite (`benchmarks/run_benchmarks.py`)
1. **LoCoMo (Long-Horizon Conversational Memory):** Multi-session dialogues evaluated across 5 categories (`single_hop`, `multi_hop`, `temporal`, `open_domain`, `adversarial_abstention`).
2. **LongMemEval (500-Question Suite):** Information extraction, multi-session synthesis, **knowledge updates / belief revision**, temporal reasoning, and abstention.
3. **Locira 4-Pillar Small-Model Learning v2:** Upgrades `tests/small_model_learning_suite.json` to eliminate mock blind spots:
   - **Zero-word-overlap semantic paraphrases** (testing Pillar 1 ONNX vs lexical hash),
   - **1,000-distractor haystack precision test** (measuring precision degradation and context bloat),
   - **Contradiction & temporal overwrite suite** (Fact A superseded by Fact B in Session 3 $\rightarrow$ query must return B by default and A only under `--as-of`),
   - **Stale file-anchor detection + Sleep LLM consolidation** (forcing real Sleep merge/reclassify/graduation).
4. **Cross-Model & Cross-Project SIM/CRSI Transfer Suite:** Runs paired `(seed -> tuned)` loops across `qwen2.5:3b` $\leftrightarrow$ `qwen4` $\leftrightarrow$ frontier API models, reporting **Target Uplift**, **Held-Out Retention Delta**, and **Cross-Model Transfer Delta**.

### 3.3 Fair-Comparison Matrix & Outputs
Every run evaluates identical frozen models and equal context token budgets across four arms:
1. `no_memory` (base model alone)
2. `naive_rag` (flat chunk embedding top-k, no Mastery Gate, no reranker, no bi-temporal)
3. `locira_v3_lexical` (hash vectors, no contradiction graph)
4. `locira_v4_full` (ONNX `bge-small` + `MiniLM` rerank + Bi-Temporal + Bounded RSI)

Emits `benchmarks/results/<timestamp>_scorecard.json`, publication Markdown tables, and an interactive HTML report with recall p50/p95 ms, RAM RSS, and token savings.

---

## 4. Pillar 4 — Bi-Temporal Belief Revision, Contradiction Graph & 3D Time-Travel

### 4.1 Schema Extension (`crates/locira-store-sqlite/src/schema.rs`)
The core `items` table already includes `valid_from`, `valid_until`, `superseded_by`, and `edges` supports typed relations. Pillar 4 activates true **bi-temporal belief revision** by adding:

```sql
CREATE TABLE IF NOT EXISTS belief_triples (
    id                    INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id               INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    subject               TEXT NOT NULL,
    predicate             TEXT NOT NULL,
    object_val            TEXT NOT NULL,
    normalized_key        TEXT NOT NULL,   -- lower(subject || '::' || predicate)
    confidence            REAL NOT NULL DEFAULT 0.85,
    valid_from            INTEGER NOT NULL,
    valid_until           INTEGER,
    superseded_by_item_id INTEGER REFERENCES items(id) ON DELETE SET NULL,
    created_at            INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_belief_key ON belief_triples(normalized_key, valid_until);
CREATE INDEX IF NOT EXISTS idx_belief_item ON belief_triples(item_id);
```

### 4.2 Write-Time & Sleep-Time Contradiction Resolution
When a new `decision`, `fact`, `preference`, or `lesson` is ingested:
1. **Subject–Predicate Extraction:** Lightweight rule/regex extractor (upgraded by Sleep LLM when enabled) extracts canonical `(subject, predicate, object_val)` triples (e.g., `("project_alpha_port", "uses", "7412")`, `("auth_scheme", "uses", "jwt_ed25519")`).
2. **Conflict Detection:** Queries active triples (`valid_until IS NULL`) sharing `normalized_key` OR high semantic similarity ($\cos \ge 0.86$) with distinct `object_val` or opposing polarity.
3. **Atomic Supersession:**
   - Sets old item `valid_until = now`, `freshness = 'stale'`, `superseded_by = new_item_id`.
   - Inserts `edges` row `(src=new_item_id, dst=old_item_id, rel='supersedes', weight=1.0)` (and `rel='contradicts'` during Sleep when ambiguity requires user review).
   - Emits `TelemetryEvent::EdgeUpdated` so the 3D Living Brain reflects the revision live.

### 4.3 Time-Travel Recall & 3D Brain Scrubber
- Extend `RecallRequest` (`crates/locira-core/src/types.rs`) with `pub as_of: Option<i64>` and `pub include_superseded: bool`.
- Default queries enforce `(valid_until IS NULL OR valid_until > now)` so superseded decisions never poison active prompts.
- `locira recall "auth scheme" --as-of "2026-10-01"` filters `valid_from <= as_of AND (valid_until IS NULL OR valid_until > as_of)` to reconstruct historical knowledge accurately.
- **3D Living Brain Time-Travel Scrubber (`ui/`):** Adds a timeline slider to the HUD backed by `GET /v1/atlas?as_of=<ts>` that dims future nodes, lights nodes active at `ts`, tints superseded nodes muted amber, and renders pulsing red/amber contradiction arcs.

---

## 5. Pillar 5 — Git-Native Team Memory & Shareable `.ctxpack` Skill Packs

### 5.1 Deterministic Git-Friendly JSONL & Developer Git Commands
Upgrade JSONL export in `crates/locira-store-sqlite` so `<project>/.locira/memories.jsonl` is **canonically sorted by `uid` with stable key ordering and normalized volatile counters (`access_count` excluded from git-tracked JSONL)** so PR diffs only show real knowledge changes.

New CLI subcommands in `crates/locira-cli`:
- **`locira diff [git-ref]`:** Parses `memories.jsonl` at `git-ref` (default `HEAD`) vs working tree / another ref and prints structured added/updated/superseded items, lesson graduations, and resolved SIM problems.
- **`locira blame <item-id-or-uid>`:** Displays the full provenance chain: `origin`, `git diff` commit introducing the memory, `evidence_log` sessions, `file_anchors`, and linked `sim_attempts`.
- **`locira pr-summary [base-ref]`:** Generates a concise Markdown summary block (`### 🧠 Locira Memory Delta`) for GitHub/GitLab PR descriptions.

### 5.2 Signed `.ctxpack` Basal Ganglia Skill Packs
Make procedural skills portable across developers and AI agents:
```json
{
  "format": "ctxpack/v1",
  "pack_id": "rust-axum-production",
  "version": "1.2.0",
  "domain": "rust-backend",
  "min_trust": 0.78,
  "tested_models": ["qwen4", "claude-sonnet-4", "gemini-3.8-flash"],
  "blake3_digest": "...",
  "signature_ed25519": "optional",
  "skills": [ /* ONLY scrubbed graduated basal_ganglia lessons, zero secrets/local paths */ ]
}
```
- `locira pack export <out.ctxpack> [--domain rust] [--min-trust 0.78] [--sign-key <path>]`
- `locira pack inspect <file.ctxpack>` — previews skills, anti-patterns, `verification_check` rules, and tested model compatibility.
- `locira pack install <file.ctxpack> [--trust-pack]` — verifies BLAKE3 digest (and Ed25519 signature if present). By default, imported skills enter `probationary (2/3)` (`origin = "imported_pack"`) so they graduate locally after **1 real local win**; `--trust-pack` promotes verified signed packs directly to `graduated`.

---

## 6. Pillar 6 — 3D Living Brain Demo Recorder & Live SIM/Attention HUD Drawer

### 6.1 Zero-Dependency 1080p Demo Recorder (`ui/js/recorder.js`)
Enable one-click shareable demos for GitHub READMEs, social posts, and release notes with zero FFmpeg/server dependencies:
- Uses browser `canvas.captureStream(60)` + `MediaRecorder` (`video/webm;codecs=vp9` with VP8 fallback) directly on the Three.js WebGL2 canvas.
- **"Record 15s Demo" button + `Demo Mode` toggle:** `Demo Mode` automatically masks private paths/API tokens and can trigger a curated choreography (Recall sweep $\rightarrow$ Attention PFC pulse $\rightarrow$ Time-Travel scrub) while capturing clean 60fps WebM video for instant download.

### 6.2 Live Attention, SIM & RSI HUD Drawer (`ui/js/hud.js`)
Upgrade the existing 3D UI HUD with a collapsible right-hand drawer containing 3 live operational tabs backed by existing + new `/v1/*` routes:
1. **Attention Inbox:** Lists active pokes sorted by score (`deadline`, `unresolved_sim`, `probationary_lesson`, `stale_anchor`, `project_stall`) with 1-click **Resolve**, **Snooze 24h**, and **Dry-Run Dispatch** actions.
2. **SIM Inspector:** Lists `P1..Pn` root-cause problems with failure-class badges, attempt timelines, `predicted` vs `fixed`/`missed` diffs, and model provenance tags.
3. **RSI Monitor:** Displays active `harness_profiles` per capability tier, recent `locira rsi` candidate gains vs held-out retention, and 1-click Rollback.

---

## 7. Pillar 7 — Zero-Compile Distribution & Encrypted Cloud Sync / Hosted API Tier

### 7.1 Zero-Compile Distribution
Remove the Rust toolchain requirement for end users:
1. **GitHub Actions Release Matrix:** Automatically cross-compiles and publishes signed tarballs/zips + `SHA256SUMS` for:
   - `x86_64-unknown-linux-gnu`
   - `aarch64-unknown-linux-gnu`
   - `x86_64-apple-darwin` & `aarch64-apple-darwin`
   - `x86_64-pc-windows-msvc`
2. **One-Liner Installer (`scripts/install.sh`):**
   ```bash
   curl -fsSL https://locira.dev/install.sh | sh
   ```
   Verifies checksum, installs `locira` to `~/.local/bin`, offers to pull default ONNX `bge-small` + `MiniLM` models (~56 MB total), and launches the 4-tab Setup GUI (`setup-gui.py` / embedded setup page).
3. **Package Managers:** Homebrew formula (`brew install locira`) and `cargo install locira-cli`.

### 7.2 Paid Encrypted Sync & Hosted Team API (Layered Cleanly Over Existing Traits)
Locira remains **Apache-2.0 / MIT local-first** at its core. Paid tiers layer cleanly onto the two existing extension seams in `crates/locira-core/src/traits.rs` (`StorageBackend` and `AuthTenantPolicy`):

| Tier | Architecture | Capabilities |
| :--- | :--- | :--- |
| **OSS Local (Free Forever)** | `SqliteDualBrain` + `LocalSingleUserPolicy` | Unlimited local Dual-Brain, ONNX models, Ambient watcher, Mastery Gate, SIM, Attention pokes, 3D Brain, Bounded RSI |
| **Pro Cloud Sync** | Client-side `XChaCha20-Poly1305` encrypted WAL/JSONL delta chunks $\rightarrow$ `locira sync push/pull` | Multi-device encrypted Permanent Brain sync, zero-knowledge server (server never holds plaintext memories), encrypted snapshot history |
| **Team Hosted Brain & API** | Multi-tenant `PostgresBackend` (`pgvector` + `tsvector`) implementing `StorageBackend` + API-key/RBAC `AuthTenantPolicy` | Shared org Permanent Brain & `.ctxpack` registry, hosted HTTP/SSE MCP endpoint for CI/cloud agents, cross-developer SIM history, audit trail |

---

## 8. Pillar 8 — Bounded Continual Recursive Self-Improvement (`locira rsi`)

### 8.1 Answering "Will We Have RSI?"
**Yes — Locira v4.0 introduces Bounded Continual RSI (`locira rsi`).**  
Unlike the paper's 4-hour/round unconstrained Python harness rewrites — which suffered from over-evolved stronger-model drag (Gemini 4 Argon `-0.8`), zero-fix accepted edits (`P8`), soft verifier misses (`P3`), and negative cross-model transfer — Locira's RSI is **structured, fast, failure-aware, and strictly regression-gated**.

---

### 8.2 Failure-Class Taxonomy in SIM (Fixing P8 & P3)
Extend `sim_problems` in `permanent/brain.db` with two columns:

```sql
ALTER TABLE sim_problems ADD COLUMN failure_class TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE sim_problems ADD COLUMN capability_tier TEXT; -- tier_small | tier_mid | tier_frontier
```

Every failed task/rollout recorded in SIM is classified into one of **6 mutually exclusive classes** so RSI stops mutating the wrong layer:

| `failure_class` | Meaning | RSI Action |
| :--- | :--- | :--- |
| `retrieval_miss` | Needed memory/lesson existed, failed to rank into top-k brief | Tune intern weights, FTS/vector blend, or query expansion |
| `context_dilution` | Needed memory ranked in top-k, buried under irrelevant items/playbooks | Tighten `min_rerank_score`, lower `max_playbooks_packed`, or evolve brief template |
| `stale_contradiction` | Outdated fact competed with newer truth | Trigger Bi-Temporal supersession + Auditor penalty (Pillar 4) |
| `interface_contract` | Schema, CLI flag, or output format mismatch despite clear rule | Upgrade soft prose into deterministic `verification_check` validator (**fixes P3**) |
| `completion_gate` | Agent terminated early or skipped self-check | Inject model-tier-appropriate completion gate or tool hook |
| `policy_ceiling` | Exact right memory & verifier provided, base model failed continuous math/optimization | Mark **`non_harness_fixable`** — stop RSI churn; route problem to stronger model (**fixes P8's `0/4` churn**) |

---

### 8.3 Four Safe, Bounded Evolvable Surfaces

Locira RSI evolves **four explicitly bounded artifact surfaces** (never unreviewed arbitrary host execution):

1. **Surface A — CPU Retrieval & Intern Weights (`[interns.weights]` + `[recall]`):**
   - Zero-LLM numerical optimization (coordinate search / Nelder-Mead) over `permanent`, `visual`, `archivist`, `associator`, `connector`, `historian`, `auditor`, `alpha_conv`, `beta_spread`, `min_rerank_score`, and `max_playbooks_packed`.
   - Runs in **`< 2 seconds`** on CPU against real logged `(query, helpful_item_ids, unhelpful_item_ids)` telemetry and benchmark fixtures — directly wiring the previously dead `SleepReport.proposed_weights` field.
2. **Surface B — Model-Tiered Brief Packing Profiles (`harness_profiles` table):**
   - Separate brief formatting, ordering, warning placement, and instruction verbosity per capability tier:
     - `tier_small` ($\le 14\text{B}$ local models, e.g., Qwen-3B/4B): concise imperative bullets, max 2–3 playbooks, explicit `Avoid:` traps up front.
     - `tier_mid` ($15\text{B} - 70\text{B}$, e.g., Qwen4-35B): compact structured brief + SIM rationale hints.
     - `tier_frontier` ($> 70\text{B}$ / API models): minimal high-signal anchors & hard verifier constraints only — strips redundant checklists so frontier models aren't held back (**directly prevents Gemini 4 Argon `-0.8` drag**).
3. **Surface C — Model-Scoped Playbook Pruning & Recalibration (`locira rsi prune`):**
   - Tags every SIM attempt and Mastery evidence row with `(model_id, model_family, capability_tier, helpful_delta)`.
   - When the active model is upgraded (e.g., `qwen2.5:3b` $\rightarrow$ `qwen4` $\rightarrow$ frontier API), RSI measures which defensive rules have `helpful_delta <= 0` on the stronger tier and scopes them to `tier_small` only instead of globally imposing or globally deleting them.
4. **Surface D — Executable Verification Contracts (`lessons.verification_check`):**
   - Synthesizes deterministic local checks (regex patterns, JSON Schema validation, allowed exit-code/file checks) run before task completion when `failure_class == 'interface_contract'`, turning fragile prose hints into machine-checked gates (**fixes P3**).

---

### 8.4 New SQLite Tables (`rsi_runs`, `rsi_candidates`, `harness_profiles`)

Stored inside `~/.locira/permanent/brain.db`:

```sql
CREATE TABLE IF NOT EXISTS harness_profiles (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_key     TEXT NOT NULL,          -- e.g. 'tier_small:qwen' | 'default'
    capability_tier TEXT NOT NULL,          -- tier_small | tier_mid | tier_frontier
    model_family    TEXT,
    weights_json    TEXT NOT NULL,          -- serialized InternWeights + RecallSection subset
    template_json   TEXT NOT NULL,          -- brief packing rules, ordering, verbosity caps
    active          INTEGER NOT NULL DEFAULT 0,
    parent_id       INTEGER REFERENCES harness_profiles(id) ON DELETE SET NULL,
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_harness_active ON harness_profiles(capability_tier, active);

CREATE TABLE IF NOT EXISTS rsi_runs (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    mode                TEXT NOT NULL,      -- 'cpu_weights' | 'full_loop'
    suite_name          TEXT NOT NULL,
    heldout_suite_name  TEXT,
    target_model_id     TEXT NOT NULL,
    base_profile_id     INTEGER REFERENCES harness_profiles(id),
    promoted_profile_id INTEGER REFERENCES harness_profiles(id),
    rounds_planned      INTEGER NOT NULL,
    rounds_completed    INTEGER NOT NULL DEFAULT 0,
    baseline_score      REAL NOT NULL,
    final_score         REAL NOT NULL,
    baseline_heldout    REAL,
    final_heldout       REAL,
    status              TEXT NOT NULL DEFAULT 'running', -- running | completed | rolled_back | failed
    summary_json        TEXT NOT NULL DEFAULT '{}',
    created_at          INTEGER NOT NULL,
    finished_at         INTEGER
);

CREATE TABLE IF NOT EXISTS rsi_candidates (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id              INTEGER NOT NULL REFERENCES rsi_runs(id) ON DELETE CASCADE,
    round_num           INTEGER NOT NULL,
    candidate_idx       INTEGER NOT NULL,
    sim_attempt_id      INTEGER REFERENCES sim_attempts(id) ON DELETE SET NULL,
    surface             TEXT NOT NULL,      -- weights | brief_template | pruning | verifier
    mutation_diff_json  TEXT NOT NULL,
    predicted_fixes_json TEXT NOT NULL DEFAULT '[]',
    actual_fixed_json   TEXT NOT NULL DEFAULT '[]',
    actual_missed_json  TEXT NOT NULL DEFAULT '[]',
    target_score        REAL NOT NULL,
    heldout_score       REAL,
    recall_p95_ms       REAL NOT NULL,
    accepted            INTEGER NOT NULL DEFAULT 0,
    reject_reason       TEXT,
    created_at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_rsi_cand_run ON rsi_candidates(run_id, round_num);
```

---

### 8.5 Five-Invariant Anti-Regression Promotion Gate

Directly encoding lessons from every paper failure case, a candidate `C` is promoted **if and only if all 5 invariants pass**:

1. **Strict Target Gain:** `target_score(C) > target_score(base) + min_delta` (default `min_delta = 0.01`).
2. **Realized Prediction Gate (Fixes Paper Entry P8):** Unless optimizing pure scalar recall weights, `len(predicted_fixes ∩ actual_fixed) >= 1`. A candidate whose overall score bumped accidentally while fixing `0` of its claimed root-cause predictions is rejected and recorded in SIM so the planner diagnoses why.
3. **Held-Out Retention Floor (Fixes TB2.1 Forgetting):** `heldout_score(C) >= heldout_score(base) - max_heldout_drop` (default `max_heldout_drop = 0.01`, i.e., $\le 1\%$ maximum regression).
4. **Latency & Token Budget Guard:** `recall_p95_ms(C) <= latency_budget_ms` (default `25.0 ms` ONNX / `5.0 ms` lexical) and packed brief tokens $\le$ `default_token_budget`.
5. **Anti-Variance Verification (Fixes Paper Coding Run 8):** Top candidate must win across `k >= 2` deterministic/reseeded passes (or deterministic trace replay for CPU weights) before promoting `active = 1`.

Every promotion preserves `parent_id`, enabling instant `< 5 ms` rollback: `locira rsi rollback <run-id>`.

---

### 8.6 Two Operating Modes, CLI & Configuration

1. **Fast CPU Mode (`locira rsi tune-recall [--apply]`, `< 2 s`, zero LLM cost):**
   - Runs automatically inside `locira sleep` when `[rsi].auto_tune_recall_in_sleep = true` (shadow mode logs `proposed_weights`; `--apply` or `[rsi].auto_apply_weights = true` promotes when all 5 gates pass on held-out recall traces).
2. **Full Continual RSI Loop (`locira rsi run --suite <path> --heldout <path> --rounds 3 --candidates 3`):**
   - Designed for **minutes-not-hours** iteration on local curated micro-suites via Switchyard/Ollama/API.
   - Loop per round:
     1. Read open `sim_problems` + recent `missed_json` (skipping `policy_ceiling`).
     2. Generate `N` targeted mutations across Surfaces A–D (one failure hypothesis per candidate) and log `locira sim attempt` **before** running eval.
     3. Evaluate on target + held-out slices; stream `TelemetryEvent::RsiProgress` to 3D Brain & Learning Lab UI.
     4. Score against the **5-Invariant Promotion Gate**; promote winner or reject with explicit `reject_reason`.
     5. Run `locira sim verify` so next round (or next model) inherits exact provenance of what worked and what did not.

```toml
[rsi]
enabled = true
auto_tune_recall_in_sleep = true
auto_apply_cpu_weights = false
max_rounds = 3
candidates_per_round = 3
min_target_gain = 0.01
max_heldout_drop = 0.01
require_predicted_fix = true
latency_budget_ms = 25.0
confirm_seeds = 2
allow_prompt_evolution = true
allow_verifier_synthesis = true
```

**CLI & MCP Surface:**
- `locira rsi status`
- `locira rsi tune-recall [--apply]`
- `locira rsi run --suite <file> [--heldout <file>] [--rounds 3] [--candidates 3]`
- `locira rsi prune --model <model_id> [--dry-run]`
- `locira rsi history`
- `locira rsi rollback <run_id>`
- New MCP tool: `locira_rsi_status` (read-only active `harness_profile` + latest run summary for agent introspection).

---

## 9. Phased Implementation Roadmap & Verification Matrix

| Phase | Scope (Pillars) | Key Deliverables | Acceptance / Verification Criteria |
| :--- | :--- | :--- | :--- |
| **Phase 1: Core Intelligence Leap** *(Highest ROI First)* | **Pillar 1** (ONNX), **Pillar 4** (Bi-Temporal), **Pillar 8a** (SIM `failure_class` + Fast CPU RSI) | `ort` INT8 `bge-small` + `MiniLM` reranker + `locira models pull/reindex`, `min_rerank_score` cutoff, `belief_triples` + `--as-of` + contradiction supersession, `locira rsi tune-recall` wired to `SleepReport.proposed_weights` | Zero-word-overlap paraphrase precision $> 90\%$; 0 unrelated Project-Alpha rules in universal recall; contradicted facts hidden by default & recovered with `--as-of`; recall p95 $\le 25\text{ ms}$ CPU; `cargo test --workspace` green |
| **Phase 2: Proof & Full Continual RSI** | **Pillar 3** (Benchmarks), **Pillar 8b** (`locira rsi run` + Pruning + Learning Lab RSI) | `benchmarks/run_benchmarks.py` (LoCoMo, LongMemEval, 4-Pillar v2, Cross-Model Transfer), `harness_profiles` + `rsi_runs` + `rsi_candidates`, 5-gate promoter, model-scoped pruning, Learning Lab RSI tab | Reproducible LoCoMo/LongMemEval scorecards comparing Base vs RAG vs v3 vs v4; verified rejection of zero-fix (`P8`-style) and held-out-regressing candidates; `< 5 ms` `locira rsi rollback` |
| **Phase 3: Zero-Friction UX & Viral Polish** | **Pillar 2** (Ambient Watcher), **Pillar 6** (3D Demo Recorder, SIM/Attention Drawer, Time-Travel) | `ambient.rs` opt-in tailer + `ambient_cursors`, `locira watch`, Setup GUI Ambient toggles, `recorder.js` 60fps WebM capture + Demo Mode, `hud.js` Attention/SIM/RSI drawer & `--as-of` scrubber | Isolated transcript tailing scrubs secrets cleanly (0 secret leaks), emits candidates + pokes; live WebM recording downloads valid VP9/VP8 video; HUD resolves pokes & scrubs brain history |
| **Phase 4: Ecosystem & Monetization** | **Pillar 5** (Git Memory & `.ctxpack`), **Pillar 7** (Releases + Sync/Team API) | Canonical sorted `memories.jsonl`, `locira diff/blame/pr-summary`, signed `.ctxpack`, GitHub Release CI matrix + `install.sh`, E2EE `locira sync` + Postgres `StorageBackend` MVP | Zero-noise JSONL PR diffs; `.ctxpack` roundtrip with BLAKE3/Ed25519 verify; cross-compiled binaries run clean offline smoke tests |
