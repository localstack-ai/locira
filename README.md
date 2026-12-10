# Locira

[![License](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](./LICENSE)
[![CI](https://img.shields.io/badge/CI-GitHub%20Actions-2088FF.svg)](./.github/workflows/ci.yml)

**A local-first, CPU-native Rust cognitive multimodal memory engine that learns like a human and makes small models smarter over time.**

Locira replaces raw codebase crawling with a **Two-Tier Brain Topology**: an always-on **Permanent Brain (`~/.locira/permanent/`)** holding universal skills, rules, and cross-project references, paired with a self-contained **Per-Project Brain (`<project>/.locira/`)** inside every project folder. Recall executes via a **Lead Researcher + 7 Parallel Specialist Interns**, enforces a **Mastery Gate** so AI-learned procedures only become permanent after repeated proven success, and renders live inside an embedded **3D Living Brain Atlas & Tuning GUI** (WebGL2 + Meta Quest WebXR VR).

---

## Why Locira?

- **Two-Tier Brain (`~/.locira/permanent/` + `<project>/.locira/`):** Every project carries its own git-friendly memory (`memories.jsonl` + `config.toml` + gitignored `memory.db`), while Permanent Memory travels everywhere with universal playbooks and cross-project references.
- **Mastery Gate ("More Than a Couple Times" Learning):** AI-discovered lessons start as `candidate` (`1/3`) -> `probationary` (`2/3`) -> **`graduated`** into Permanent Memory only after `>= 3` successes across `>= 2` distinct sessions (`trust_score >= 0.75`). Bad advice loses trust and auto-quarantines to the **Amygdala**.
- **7 Parallel CPU Specialist Interns:** `permanent`, `visual`, `archivist` (`FTS5` BM25), `associator` (`int8` + 1-bit binary shortlist), `connector` (graph walk), `historian` (timeline & deadlines), and `auditor` (trust, warnings, `file_anchors`).
- **3D Living Brain Visualizer & Tuner:** Embedded zero-build Three.js WebGL2 + WebXR VR anatomical brain with Fresnel sulci/gyri shaders, GLSL white-matter synaptic firing pulses, live cross-process telemetry, and real-time Intern/Mastery sliders.
- **All-Media Local CPU Pipeline:** Images (`MobileCLIP`/visual projection + `64-bit dHash` + thumbnails), documents (secret-scrubbed chunking), audio, and video metadata.
- **Ferro-Inspired Attention Layer ("Pokes") & Autonomous Dispatch:** Deterministic `urgency × importance × recency` alerts for deadlines, stalled projects, 2/3 probationary lessons, stale file anchors, and unresolved SIM bugs — delivered via MCP piggyback, `locira://attention/pending`, `SessionStart` hooks, 3D Prefrontal Cortex pulses, desktop alerts, and opt-in headless CLI/webhook executors across all 10 agents.
- **Self-Improvement Memory (SIM):** Groups edits/fixes under persistent root-cause problems with pre-verification predictions (`predicted` vs `fixed`/`missed`), `(model_id, provider, domain)` provenance, and Sleep-time duplicate alias merging (`locira sleep`).
- **Universal Interfaces & Interactive Setup GUI:** Single Rust binary (`locira`) providing CLI (`--json`), stdio + HTTP MCP server (16 tools + 2 resources), HTTP/WebSocket API, plus a 4-tab browser Setup & Install GUI (`./scripts/setup-locira.sh`).

> **Why choose Locira over Naive RAG, Mem0, Zep, Letta, or static `CLAUDE.md`?** Read the full architectural comparison and live adversarial numbers in **[`docs/WHY_LOCIRA.md`](./docs/WHY_LOCIRA.md)**.

---

## Measured Host CPU Performance (`locira bench --items 1000`)

Measured on host CPU with the release binary (`target/release/locira`):

| Metric | Measured Result |
| :--- | :--- |
| **1,000-Item Ingest + Index** | `1050.44 ms` (~1.05 ms/item) |
| **7-Intern Recall Latency (p50)** | **`1.24 ms`** |
| **7-Intern Recall Latency (p95)** | **`1.72 ms`** |
| **Mastery Gate 3-Win Promotion** | Verified (`candidate` -> `probationary` -> `graduated` in `basal_ganglia`) |
| **Session Delta Savings** | `1080` tokens saved (`14` unchanged items omitted) |

---

## Live Local-Model Benchmark Results (Hard Multi-Suite Comparison)

Evaluated sequentially in isolated temporary brains via [`benchmarks/hard_benchmark.py`](./benchmarks/hard_benchmark.py) (`2026-12-10T16:27:58Z`), comparing **No Memory**, **Naive Flat RAG** (top-6 TF-IDF chunks with no Mastery Gate, quarantine, or temporal pruning), and **Locira v4.0**. See full breakdowns and diagnosed misses in [`benchmarks/HARD_BENCHMARK_RESULTS.md`](./benchmarks/HARD_BENCHMARK_RESULTS.md) and [`benchmarks/hard_scorecard.json`](./benchmarks/hard_scorecard.json).

| Local Model | Suite | No Memory | Naive Flat RAG | Locira v4.0 | Uplift vs. Naive RAG |
| :--- | :--- | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | 1. 500-Distractor Haystack + Unseen Rules + Poison (16) | 4/16 (25.0%) | 15/16 (93.8%) | **15/16 (93.8%)** | +0.0 pp |
| `Inkling-2-Mini-IQ4R` | 2. LoCoMo-Hard 5-Session / 60-Turn + Abstentions (12) | 3/12 (25.0%) | 12/12 (100.0%) | **12/12 (100.0%)** | +0.0 pp |
| `Inkling-2-Mini-IQ4R` | 3. LongMemEval-Hard Bi-Temporal & `--as-of` (16) | N/A | 16/16 (100.0%) | **16/16 (100.0%)** | +0.0 pp |
| `Inkling-2-Mini-IQ4R` | 4. Cross-Project Zero-Shot Transfer + Quarantine (16) | 8/16 (50.0%) | 15/16 (93.8%) | **16/16 (100.0%)** | **+6.2 pp** |
| `Inkling-2-Mini-IQ4R` | 5. Bounded CRSI 5-Gate Proof + Verify + Rollback (6) | N/A | N/A | **6/6 (100.0%)** | N/A |
| `Inkling-2-Mini-IQ4R` | **Total Comparative (Suites 1–4)** | 15/44 (34.1%) | 58/60 (96.7%) | **59/60 (98.3%)** | **+1.6 pp** |
| `Qwen4-35B-A3B-Unbound` | 1. 500-Distractor Haystack + Unseen Rules + Poison (16) | 4/16 (25.0%) | 15/16 (93.8%) | **16/16 (100.0%)** | **+6.2 pp** |
| `Qwen4-35B-A3B-Unbound` | 2. LoCoMo-Hard 5-Session / 60-Turn + Abstentions (12) | 3/12 (25.0%) | 12/12 (100.0%) | **12/12 (100.0%)** | +0.0 pp |
| `Qwen4-35B-A3B-Unbound` | 3. LongMemEval-Hard Bi-Temporal & `--as-of` (16) | N/A | 16/16 (100.0%) | **16/16 (100.0%)** | +0.0 pp |
| `Qwen4-35B-A3B-Unbound` | 4. Cross-Project Zero-Shot Transfer + Quarantine (16) | 8/16 (50.0%) | 13/16 (81.2%) | **15/16 (93.8%)** | **+12.6 pp** |
| `Qwen4-35B-A3B-Unbound` | 5. Bounded CRSI 5-Gate Proof + Verify + Rollback (6) | N/A | N/A | **6/6 (100.0%)** | N/A |
| `Qwen4-35B-A3B-Unbound` | **Total Comparative (Suites 1–4)** | 15/44 (34.1%) | 56/60 (93.3%) | **59/60 (98.3%)** | **+5.0 pp** |

- **Measured CPU Deep-Recall Latency during benchmark (`N=60` calls/model, incl. 500-distractor DB):** `p50=1.51–1.54 ms`, `p95=2.06–2.09 ms`, `p99=3.03–3.13 ms`.
- **Key Differentiators Measured:** Locira scored `100%` (`8/8` combined across both models) on Amygdala Quarantine resistance (`Suite 4`), whereas Naive Flat RAG fell for un-quarantined bad habits (`3/4` on Inkling, `2/4` on Qwen4). Locira achieved `12/12` rule retrieval under 500 distractors, `16/16` bi-temporal precision (`8/8` current + `8/8` `--as-of`), `6/6` CRSI 5-Gate checks, and `5.59–5.78 ms` CLI rollback wall time. (The sole literal grader miss per model was strict substring formatting: `Inkling` wrote `"30-second"` for `"30s"` in `r4_vesper`, and `Qwen4` wrote `"24-hour"` for `"24h"` in `u2_idem`.)

### Closed-Loop Self-Improvement & 6-Model 2026 Scaling Ladder (`0.8B` to `35B`)

Evaluated sequentially across 4 modern 2026 CPU edge models (`Qwen3.5-0.8B`, `Qwen3.5-2B`, `Gemma-4-E2B-it`, `Granite-4.2-3B` via `llama-server --reasoning off`) and 2 Radiance GPU models (`Inkling-2-Mini-IQ4R`, `Qwen4-35B-A3B-Unbound`), covering deterministic `verify-check` CRSI (`Track A`), 644 confusable same-entity items (`Track B`), neutral-title 3-era `v1 -> v2 -> v3` bi-temporal chains (`Track C`), and isolated `python3 -I` unit-test coding verification (`dumb_model_coding_benchmark.py`). Full reports: [`benchmarks/SMALL_MODEL_LADDER_RESULTS.md`](./benchmarks/SMALL_MODEL_LADDER_RESULTS.md), [`benchmarks/CRSI_ADVERSARIAL_RESULTS.md`](./benchmarks/CRSI_ADVERSARIAL_RESULTS.md), [`benchmarks/RADIANCE_CODING_RESULTS.md`](./benchmarks/RADIANCE_CODING_RESULTS.md).

| Model | Track A Cold -> Locira (`12` Target / `8` Held-Out) | Track B 644-Item Confusable (Naive -> **Locira**) | Track C 3-Era `v1->v2->v3` (Naive -> **Locira**) | Executable Python Coding (Cold / Naive -> **Locira**) | Overfit Rollback |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `Qwen3.5-0.8B-Q4_K_M` (`CPU`) | `0/12,0/8` -> `9/12, 7/8` (`Promo=False`) | `10/16` -> **`15/16 (93.8%)`** (`+31.3 pp`) | `11/30` -> **`29/30 (96.7%)`** (`+60.0 pp`) | `0/10` / `9/10` -> `6/10` | Blocked, `6.23 ms` |
| `Qwen3.5-2B-Q4_K_M` (`CPU`) | `0/12,0/8` -> **`12/12, 7/8`** (`Promo=True`) | `13/16` -> **`15/16 (93.8%)`** (`+12.6 pp`) | `0/30` -> **`22/30 (73.3%)`** (`+73.3 pp`) | `0/10` / `10/10` -> **`10/10`** | Blocked, `6.18 ms` |
| `Gemma-4-E2B-it-Q4_K_M` (`CPU`) | `0/12,0/8` -> **`12/12, 8/8`** (`Promo=True`) | `15/16` -> **`16/16 (100.0%)`** (`+6.2 pp`) | `7/30` -> **`30/30 (100.0%)`** (`+76.7 pp`) | `0/10` / `10/10` -> `9/10` | Blocked, `6.33 ms` |
| `Granite-4.2-3B-Q4_K_M` (`CPU`) | `0/12,0/8` -> `10/12, 6/8` (`Promo=False`) | `15/16` -> **`15/16 (93.8%)`** (`222.4` tok) | `13/30` -> **`30/30 (100.0%)`** (`+56.7 pp`) | `0/10` / `7/10` -> **`10/10`** (`+30.0 pp`) | Blocked, `5.89 ms` |
| `Inkling-2-Mini-IQ4R` (`GPU`) | `0/12,0/8` -> **`12/12, 8/8`** (`Promo=True`) | `15/16` -> **`16/16 (100.0%)`** (`+6.2 pp`) | `6/30` -> **`29/30 (96.7%)`** (`+76.7 pp`) | `0/10` / `10/10` -> **`10/10`** | Blocked, `5.70 ms` |
| `Qwen4-35B-A3B-Unbound` (`GPU`) | `0/12,0/8` -> **`12/12, 8/8`** (`Promo=True`) | `15/16` -> **`16/16 (100.0%)`** (`+6.2 pp`) | `0/30` -> **`30/30 (100.0%)`** (`+100.0 pp`) | `0/10` / `10/10` -> **`10/10`** | Blocked, `6.06 ms` |

- **2,000-Item CPU Scaling & Session `--delta` (`Track D`):** `3762.94 ms` ingest (`1.88 ms/item`), **`p50 = 1.89 ms` / `p95 = 2.46 ms`** 7-intern recall; 10-turn session `--delta` cut cumulative prompt tokens from `2,240` to **`527`** (**`-76.5%`**, `55` unchanged items deduplicated).
- **Key Takeaways & `--small-model` Mode:** Fixing `query_fts` playbook starvation pushed both Radiance models to **`16/16 (100.0%)`** on the 644-item confusable haystack at **`-63.3%`** fewer prompt tokens than Stuffed RAG top-15 (`231.8` vs `631.6`). On `Qwen4-35B`, Unbounded Reflection fell to `7/12 (58.3%)` / `6/8 (75.0%)` under noisy shortcuts while Locira `SIM + Amygdala` hit `12/12 (100%)` / `8/8 (100%)`. For `<2B` edge models, `locira recall --small-model` strips anti-patterns, redacts toxic warning bodies, and caps episode clutter (`Qwen3.5-0.8B` coding improved `6/10 -> 7/10` cleanly; full A/B in [`benchmarks/SMALL_MODEL_MODE_AB.md`](./benchmarks/SMALL_MODEL_MODE_AB.md)).

### Evolving-API Executable Coding (`v1 -> v2 -> v3`) & Official Public Benchmarks (`LoCoMo` & `LongMemEval-S`)

Verified with isolated `python3 -I` unit tests ([`benchmarks/EVOLVING_API_CODING_RESULTS.md`](./benchmarks/EVOLVING_API_CODING_RESULTS.md)) and unmodified public datasets ([`benchmarks/PUBLIC_BENCHMARK_RESULTS.md`](./benchmarks/PUBLIC_BENCHMARK_RESULTS.md)):

| Suite | Model | Baseline (NoMem / Naive RAG) | **Locira v4.0** | Measured Delta / Notes |
| :--- | :--- | :---: | :---: | :--- |
| **3-Era Evolving-API Coding (`12` tests)** | `Granite-4.2-3B-Q4_K_M` (`CPU`) | Naive `3/12 (25.0%)` | **`12/12 (100.0%)`** | **`+75.0 pp`** (`v3: 4/4, v2: 4/4, v1: 4/4`) |
| **3-Era Evolving-API Coding (`12` tests)** | `Inkling-2-Mini-IQ4R` (`GPU`) | Naive `2/12 (16.7%)` | **`12/12 (100.0%)`** | **`+83.3 pp`** (`v3: 4/4, v2: 4/4, v1: 4/4`) |
| **3-Era Evolving-API Coding (`12` tests)** | `Qwen4-35B-A3B-Unbound` (`GPU`) | Naive `6/12 (50.0%)` | **`12/12 (100.0%)`** | **`+50.0 pp`** (`v3: 4/4, v2: 4/4, v1: 4/4`) |
| **Official Public `LoCoMo` (`N=1,986` Full)** | `Qwen4-35B-A3B-Unbound` (`GPU`) | NoMem `446/1986 (22.5%)` / Naive `1205/1986 (60.7%)` | **`1420/1986 (71.5%)`** *(Neural ONNX CPU)* | **`+10.8 pp` vs Naive RAG**: Multi-Hop **`81.1%`**, Temporal **`73.8%`**, Single-Hop **`36.9%`**, Open-Domain **`34.4%`**, Adversarial **`81.6%`**, `36.46 ms` CPU `p50` |
| **Official Public `LongMemEval-S` (`N=500` Full)** | `Qwen4-35B-A3B-Unbound` (`GPU`) | Naive `330/500 (66.0%)` | **`382/500 (76.4%)`** *(Neural ONNX CPU)* | **`+10.4 pp` vs Naive RAG** (ties or beats Naive on all 6 categories): **`64.7%` vs `45.1%`** `multi-session`, **`70.7%` vs `56.4%`** `temporal`, `94.3%` `s-user`, `223.60 ms` CPU `p50` |
| **`LongMemEval-S multi-session` + `locira sleep` (`N=30` A/B)** | `Qwen4-35B-A3B-Unbound` (`GPU`) | Naive `5/30 (16.7%)` / Pre-Sleep `11/30 (36.7%)` | **`14/30 (46.7%)`** *(ONNX + Sleep Atomic Facts)* | **`+10.0 pp` over Pre-Sleep (`+30.0 pp` over Naive RAG)**: `3,610` atomic facts extracted, CPU recall `217.56 ms -> 130.32 ms p50` (`-40%`) |

---

## Recall Architecture & Brain Atlas

```mermaid
flowchart LR
    Q["Task / Query"] --> IR["Intent Router (<1ms)"]
    IR --> FAN{"7 Parallel CPU Interns"}
    FAN --> P["Permanent Brain (brain.db)"]
    FAN --> V["Visual (Occipital)"]
    FAN --> A["Archivist (FTS5 BM25)"]
    FAN --> S["Associator (int8 / 1-bit Vec)"]
    FAN --> C["Connector (Graph Hops)"]
    FAN --> H["Historian (Episodes & Comets)"]
    FAN --> U["Auditor (Trust & Warnings)"]
    P & V & A & S & C & H & U --> LR["Lead Researcher: RRF + Convergence + Rerank + Delta Pack"]
    LR --> B["Research Brief + Live 3D Synaptic Firing"]
```

| Brain Region | Anatomical Spot | What Lives There |
| :--- | :--- | :--- |
| **`pfc`** | Prefrontal Cortex (front) | Pinned rules, preferences, active goals, deadlines (**Comets**) |
| **`hippocampus`** | Hippocampus (deep core) | Active project memory, `candidate` (`1/3`) & `probationary` (`2/3`) lessons |
| **`neocortex`** | Neocortex (outer dome) | Always-on Permanent semantic facts & cross-project reference portals |
| **`basal_ganglia`** | Basal Ganglia & Cerebellum | **Graduated `3/3+` procedural playbooks & skills** |
| **`occipital`** | Occipital Lobe (back) | Visual Cortex: images, diagrams, screenshots, keyframes |
| **`temporal`** | Temporal Lobe (sides) | Auditory & Language Cortex: audio, transcripts, documents |
| **`amygdala`** | Amygdala (inner) | Failure-first warnings, Trust & Quarantine alarms |

---

## Quick Start

### 1. Portable Install or Build From Source
```bash
# Portable installer (downloads release tarball or builds via Cargo, + pulls CPU ONNX models)
./scripts/install.sh --with-onnx

# Or build & test directly via Cargo
cargo build --release --bin locira
cargo test --workspace
```

### 2. Initialize & Use in Any Project
```bash
# Inside your project directory
locira init --name my-project --summary "Core workspace"

# Store a decision or rule
locira remember --kind decision --title "API format" --content "All endpoints use snake_case JSON."

# Record an AI-discovered procedure (starts as candidate 1/3)
locira lesson add --title "Check routes before UI edits" \
  --trigger "modifying frontend adapters" \
  --procedure "Read backend route JSON keys first, then patch UI." \
  --scope universal --session sess_1

# Advance Mastery Gate across sessions (graduates at 3/3 into Permanent Basal Ganglia)
locira lesson outcome 2 --success --session sess_2
locira lesson outcome 2 --success --session sess_3

# Recall across Permanent + Project brains
locira recall "modifying frontend adapters" --json

# Optional: Pull quantized local CPU ONNX semantic embedder (34 MB) + cross-encoder reranker (23 MB)
locira models pull --role text_embed
locira models pull --role reranker

# Launch the 3D Living Brain Visualizer & Live Tuner (http://127.0.0.1:8777)
locira ui
```

### 3. Interactive Setup GUI, Always-On Viewer & Auto-Install Into Agents
Run the browser Setup & Control Center (or `--cli` in SSH/headless shells):

```bash
# Interactive 4-tab Web Setup & Install GUI (http://127.0.0.1:8789)
# Pick agents, install MCP + SessionStart hooks, configure models & Attention pokes, manage services
./scripts/setup-locira.sh
./scripts/setup-locira.sh --cli   # Terminal wizard fallback

# Or install into AI agents directly (10 supported: Claude Code/Desktop, Cursor,
# Windsurf, Codex CLI, Gemini CLI, Antigravity, OpenCode, VS Code, Hermes)
./scripts/install-agents.sh --list
./scripts/install-agents.sh --detected --hooks
./scripts/install-agents.sh --agents claude-code,cursor,codex,antigravity --hooks

# Manage Attention pokes, SIM problem histories & health diagnostics
locira poke list
locira poke dispatch --dry-run
locira sim list
locira doctor
```

Each installed agent launches `locira mcp --auto-init`: inside any code project (`.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`), Locira automatically creates/uses `<project>/.locira/` for project memory while sharing `~/.locira/permanent/` across everything; outside any project folder, it saves safely to Permanent Memory only.

### 4. Evaluate Small Models on Switchyard
Test whether Locira makes a small model (e.g., `qwen4`, `qwen2.5:3b`) learn across 4 pillars (learning curve + paraphrase generalization, zero-shot cross-project transfer, bad-habit Amygdala quarantine, sleep consolidation):

```bash
# Launch interactive HTML Learning Lab web dashboard (http://127.0.0.1:8788)
./scripts/start-learning-lab.sh

# Or run live against Switchyard (qwen4) & export standalone HTML report
python3 tests/eval_small_model_learning.py --mode live \
  --provider switchyard --api-base http://127.0.0.1:8899/v1 --model qwen4 \
  --html-out tests/learning_report.html
```

---

## Documentation & Workspace Crates

- **[Why Choose Locira? (Competitive Comparison & Proof)](./docs/WHY_LOCIRA.md)** — Architectural comparison against Naive/Stuffed RAG, Mem0, Zep/Graphiti, Letta/MemGPT, static `CLAUDE.md`, and unbounded reflection loops, backed by live local-model benchmarks.
- **[Operator & Architecture Guide](./docs/GUIDE.md)** — Complete walkthrough of Dual-Brain storage, Mastery Gate math, 3D Brain controls, MCP tools, and Switchyard evaluation.
- **[Attention, SIM & Setup GUI Spec](./docs/SPEC_ATTENTION_SIM_SETUP.md)** — Specification for Ferro-style Attention pokes, 4-channel agent dispatch, Self-Improvement Memory (SIM), and Setup GUI.
- **[SOTA v4.0 Master Spec (ONNX, Ambient, Benchmarks, Bi-Temporal, RSI)](./docs/SPEC_SOTA_V4.md)** — Full architecture for local quantized ONNX semantics, passive transcript capture, LoCoMo/LongMemEval benchmarks, bi-temporal belief revision, `.ctxpack` sharing, 3D demo recorder, and Bounded Continual RSI (`locira rsi`).
- **[Engineering Specification (`SPEC.md`)](./SPEC.md)** — Full `v3.0-detailed` schema, CPU concurrency budgets, GLSL shaders, and Hosted API traits.

| Crate | Purpose |
| :--- | :--- |
| `locira-core` | Domain types, `brain_region` mapping, Mastery Gate, `IntentRouter`, `LeadResearcher`, secret scrubber, vector math |
| `locira-store-sqlite` | WAL SQLite (1-Writer / N-RO pool), `FTS5`, `int8` + 1-bit POPCNT vectors, JSONL sync, Sleep Consolidation, `.ctxpack` |
| `locira-infer-onnx` | Local CPU inference provider & model manifest manager (`~/.locira/models/`) |
| `locira-media` | Two-phase image thumbnails/`dHash`, audio/video registration, secret-scrubbed document chunking |
| `locira-server` | `axum` HTTP/WS server, embedded 3D Living Brain WebGL2/WebXR UI, cross-process telemetry bridge, HTTP MCP |
| `locira-mcp` | Stdio MCP server exposing 16 memory, Mastery Gate, Attention & SIM tools + 2 resources |
| `locira-cli` | Single native `locira` binary & `locira bench` suite |
