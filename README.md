<p align="center">
  <img src="./docs/assets/locira-logo.png" alt="Locira — Cognitive Memory Engine" width="680" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Version-v1.1.0-emerald.svg" alt="Version v1.1.0" />
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="License" /></a>
  <a href="./.github/workflows/ci.yml"><img src="https://img.shields.io/badge/CI-GitHub%20Actions-2088FF.svg" alt="CI" /></a>
</p>

**A model-agnostic, CPU-native Rust cognitive memory engine that works with any cloud or local AI model and learns across sessions with no cloud dependencies required.**

> **Work in Progress:** Locira is under active development — internal schemas, APIs, and retrieval heuristics continue to evolve.

Locira pairs an always-on **Permanent Brain** (`~/.locira/permanent/`) with isolated **Per-Project Brains** (`<project>/.locira/`), retrieves via **7 parallel CPU specialist interns + quantized local ONNX**, enforces a **Mastery Gate** before skills become permanent, and renders live synaptic recall in an embedded **3D WebGL2/WebXR Brain Atlas**.

---

## What's New in v1.1.0

- **Multi-Brain Layer ON/OFF Toggles & Layer-Scoped Ops:** Independently toggle the Permanent Brain and individual Project Brains ON or OFF inside the 3D Brain Viewer (`X-Locira-Layers`), scoping Sleep Consolidation, Attention, Curiosity, and Recall strictly to the enabled layers — plus automatic overnight sleep across all registered project brains.
- **Autonomous Discovery Self-Validation & Pending-Only Inbox:** Self-researched discoveries now auto-verify or auto-debunk from explicit empirical verdicts (`VERDICT: VERIFIED` / `VERDICT: REFUTED`), Mastery Gate lesson evidence, repeated helpful recall usage, and Sleep consolidation (`locira_discovery_verify`, `memory_discovery_verify`, `locira curiosity verify|auto-validate`). Resolved items automatically clear out of the Discoveries tab while displaying live `pending · verified · debunked` counts.
- **Live Streaming Dispatch Terminal, Pop-Out Window & Target-Brain Isolation:** Stream Attention and Curiosity runs live inside the HUD card, **⤢ Expand** modal, or standalone **↗ Pop Out Window** backed by persisted disk logs (`logs/poke-<id>.log`), tail-prioritized failure excerpts, orphan `in_flight` recovery, and strict target-brain override isolation (`LOCIRA_HOME_OVERRIDE` / `LOCIRA_PROJECT_ROOT_OVERRIDE`).
- **Explicit Hermes YOLO Mode Toggle (`--yolo`):** Safe `false` factory default on the host with one-click toggle checkboxes in **⚙ Settings → Agent Harnesses** and the **Attention Ops** drawer (`attention.hermes_yolo`), alongside disposable Docker Lab sandboxes running with `hermes_yolo = true`.
- **Sandboxed Self-Improvement Arena (`lab/`):** Dockerized side-by-side and Locira-only autonomous benchmark harness ([lab/README.md](./lab/README.md)) with persistent Control Center (`:8790`), live charts & tooltips, containerized 3D Brain Viewer (`:8791`), and Lean 4 + Zig tracks.

## What's New in v1.0.0

- **3D Retrace Call History & Unified Flight Bar:** Inspect the last 50 recall and Curiosity calls in a spacious two-view drawer (full-height call history + selected trace breakdown with ranked **Prefrontal Cortex** finalists and **Brain Region** signal chips) paired with one unified bottom flight bar (`▶ Play/Pause`, `■ Stop`, scrubber, `0.1×`–`2×` speed slider, `Ride Along`/`Free Orbit`, `Lines: On/Off`, `Loop: On/Off`, `Recenter`, `🔊 Audio`, and `✕ Exit`), smooth speed-up/slow-down easing, camera-facing multimodal cards, scroll-to-cursor, and middle-mouse pan.
- **Minimalist HUD, Non-Truncating Status Pill, Rich Structured Tooltips & 7-Tab Settings:** Dedicated center **Live Firing State** pill with color-coded activity indicator (never truncated by the right toolbar), mutually exclusive right-side drawers, rich multi-row hover tooltips (`↑ Higher` / `↓ Lower`, `✓ On` / `○ Off`, `◆ Options`, `⌨ Shortcut`) on every control, a **7-tab Settings & Controls** center (**3D Viewer**, **Recall and Links**, **Sleep Consolidation**, **Proactive Curiosity**, **Agent Harnesses**, **Attention and Alerts**, **System and Learning**), automatic persistence to `~/.locira/config.toml`, and a built-in **6-tab Help Guide**.
- **Full Brain & Settings Backup and Restore:** Download or restore an entire verified `.tar.gz` archive containing every file needed to rebuild a brain from scratch — clean `VACUUM INTO` SQLite snapshots (`permanent/brain.db` and `project/memory.db`), JSONL mirrors, `assets/` and `thumbs/` media files, `config.toml`, `brains.json`, and 3D viewer settings — via **⬇ Backup Brain & Settings** / **⬆ Restore Brain & Settings** in Settings, `POST /v1/backup/export` & `POST /v1/backup/restore`, or `locira backup` & `locira restore` (with SHA-256 verification and automatic pre-restore safety backups).
- **Autonomous & Idle-Parallel Attention Queue + Hermes Desktop Streaming:** Wakeable background queue processor (`GET /v1/attention/status`, `POST /v1/attention/process`, `POST /v1/attention/clear`, `POST /v1/attention/open-desktop`) creating visible per-poke `Locira #ID` sessions in Hermes Desktop's Recents sidebar by default (`per_poke`), or optionally targeting Bot Mode's canonical `Bot Chat` (`bot_chat`) in Settings. Scales automatically from `1` concurrent agent when busy up to **`4` parallel agents when idle**, includes a 30-minute wait timeout with multi-bot snooze guidance, recovers stale `in_flight` pokes on restart, and blocks self-feeding poke loops.
- **Interactive Curiosity Invocation, Live Link-Threshold Sync & Multi-Brain Profiles:** One-click **Run Curiosity Cycle Now** with an optional spur question and 3D Curiosity Waves, live similarity-tract rebuild & pruning when tuning `media.link_threshold` / `media.near_dup`, multi-brain isolation with Hermes `profile.yaml` display names (`display_name` & Bot Mode detection), and all-harness discovery + dry-run/live/notification testing across 10+ harnesses (`Hermes`, `Claude Code`, `Codex`, `Gemini CLI`, `OpenCode`, `Pi`, `Antigravity`, `OpenClaw`, `Webhook`, `Custom`).

---

## Out-of-the-Box Defaults & Tuning to Your Liking

Fresh installs and releases ship with conservative, **100% offline factory defaults** so nothing runs or phones home unexpectedly out of the box:

- **Inference & Sleep:** Built-in local host-CPU quantized ONNX embeddings/reranking (`inference.provider = "cpu_builtin"`) and CPU-only Sleep consolidation (`sleep.provider = "cpu_default"`, zero external endpoints configured until you pick one).
- **Attention & Curiosity:** `attention.default_autonomy = "notify"` and `attention.executor = "none"` (inbox/desktop notifications only), while `curiosity.enabled = false`, `ambient.enabled = false`, and `rsi.auto_apply_cpu_weights = false` remain opt-in.
- **Parallel Concurrency & YOLO:** `attention.max_concurrent = 4` / `attention.idle_max_concurrent = 4`, with `attention.hermes_yolo = false` (safe on the host; toggleable anytime in Settings or the Attention Ops drawer).

Every brain region weight, similarity/duplicate threshold, autonomy mode, sleep model, harness profile, and viewer option can be tuned to your liking inside **⚙ Settings**:

- Every adjustment saves automatically to both your project (`.locira/config.toml`) and your global defaults (`~/.locira/config.toml`).
- Use **✓ Save All as Global Default** to copy your current profile globally, **↺ Reset Factory Defaults** to return cleanly to factory defaults, or **⬇ Backup Brain & Settings** / **⬆ Restore Brain & Settings** to snapshot and restore everything all at once.

---

## Quick Start

```bash
# 1. Install the binary and quantized CPU ONNX SOTA models by default (bge-small + MiniLM)
#    Optional flags: --no-onnx, --from-source, --with-autostart, --with-setup
./scripts/install.sh

# 2. Initialize a project brain, store memories, and recall on CPU
locira init --name my-project --summary "Core workspace"
locira remember --kind decision --title "API format" --content "All endpoints use snake_case JSON."
locira recall "API format" --json

# 3. Start (or reuse) the 3D Brain Viewer and open it in your browser
./scripts/open-viewer.sh
```

- **Agent Setup & Settings UI:** `./scripts/setup-locira.sh` (interactive 4-tab web UI for MCP setup across 11 coding agents including Pi and Hermes native `MemoryProvider`, sleep model config, Curiosity/Dreaming proactivity slider, and attention alerts; `--cli` for headless shells)
- **Boot Autostart:** `./scripts/install-autostart.sh` (user-level `systemd` + desktop autostart, auto-picks free port `8777..8797`)
- **Sleep Consolidation, Auto-Scheduler & Dreaming:** `locira sleep` (supports local OpenAI-compatible endpoints, OpenAI, Anthropic, Gemini, or zero-network CPU heuristics, automatic nightly scheduling inside `locira ui` honoring `sleep.window`, bounded drift deduplication, and opt-in **Sleep Dreaming** generating `dream_curiosity` seeds & `self_reflections`)
- **Meta Quest 3 VR & Mixed Reality (LAN HTTPS):** `./scripts/start-vr-https.sh` (starts a local Caddy + self-signed TLS proxy on `https://<LAN-IP>:8778` so Quest Browser enables WebXR)

---

## 3D Living Brain Visualizer & Quest 3 VR / Mixed Reality

<p align="center">
  <img src="./docs/assets/locira-brain-viewer-v1.1.png" alt="Locira 3D Living Brain Visualizer" width="100%" />
</p>

<p align="center"><em>Launch locally anytime with <code>./scripts/open-viewer.sh</code> — watch all 7 parallel specialist interns fire synaptic traces across anatomical brain lobes in real time.</em></p>

- **Minimalist HUD, Desktop 3D & 7-Constellation Semantic View:** Clean top pills (with dedicated center Live Firing State indicator) and bottom dock with mutually exclusive drawers, structured tooltips showing higher/lower and on/off effects, **7-tab Settings & Controls** (auto-saved globally + 1-click full Backup & Restore), a **6-tab Help Guide**, and seamless switching between the anatomical **Brain Atlas** and structured **Semantic 3D** view labeled by anatomical **Brain Region** across all 7 specialist interns.
- **Retrace Fly-Through Ride (Last 50 Calls):** Replay any of the last 50 recall or Curiosity calls in 3D: fly smoothly along the ranked **Prefrontal Cortex** finalist path with camera zoom/scroll-to-cursor/middle-mouse-pan, speed presets (`0.1×`–`2×`), always-facing multimodal cards (proximity audio/video), and toggleable thin Brain Region signal lines.
- **Provisional Outer-Halo & Validation Lock-In:** Self-researched discoveries orbit in a pulsing cyan/violet outer halo around their target lobe or constellation, then smoothly lock inward with a gold-white flash once `auto-verified` (from empirical tests, recall usage, sleep, or optional **Discoveries** tab `✓ Verify` / `✕ Debunk` overrides) or flash crimson when `debunked`.
- **Meta Quest 3 VR (`Enter VR`) & Color Passthrough Mixed Reality (`Enter MR`):** Uses WebXR `immersive-ar` to float a ~1 m holographic 3D brain in your physical room, or `immersive-vr` for a full dark planetarium.
- **Floating 3D Control Dock & Closeable Memory Cards:** Aim with Quest controllers or hand pinches to toggle `View: Brain` / `View: Semantic`, `Cortex`, `Tracts`, `Team`, `Recenter`, `Close Card`, or `Exit VR`; click any neuron to open a floating 3D memory card with a clickable `✕ Close` pill.
- **Quest Touch Shortcuts:** Left stick moves X/Z (hold Grip for height Y), Right stick orbits and scales the hologram, **X/A** switches Brain/Semantic layout, **B/Y** closes open cards.

---

## Headline Benchmarks

Measured with `0` cloud API calls using local CPU retrieval and local/edge open-weight models. Public benchmarks ran with thinking disabled (`chat_template_kwargs: {"enable_thinking": false}`, `temperature: 0.0`). See full breakdowns, per-category diagnostics, and reproducible scripts in [Public Benchmarks](./benchmarks/PUBLIC_BENCHMARK_RESULTS.md) and [Why Locira?](./docs/WHY_LOCIRA.md).

| Benchmark | Model & Thinking | Baseline | **Locira** | Measured Result / CPU Latency |
| :--- | :--- | :---: | :---: | :--- |
| **Sandboxed Lean 4 Self-Improvement Arena (`5` full 12-task exams, `R11–R12`)** | `Inkling-2-Mini-IQ4R` (`max` reasoning, open-book web) | Hermes Stock `12/12` (`16.67` turns, `197` tools, `171.1s`/task, `1.02M` tok) | **`58/60` (`96.7%`, `3×` `12/12`) · `13.40` turns (`12.92` best)** | **`-19.6%` turns, `-22.5%` tool calls (`152.6`), `-11.7%` time (`151.1s`, best `129.9s`), `-12.8%` tokens (`887k`, best `797k`), `8` autonomously graduated playbooks** ([Lean 4 Arena Results](./benchmarks/LEAN4_ARENA_RESULTS.md) · [Arena README](./lab/README.md)) |
| **Official `LoCoMo` (`N=1,986` Full Dataset)** | `Qwen4-35B-A3B-Unbound` (**thinking OFF**) | Naive Flat RAG `60.7%` | **`71.5%` (`1420/1986`)** | **`+10.8 pp`** (`36.46 ms` host CPU `p50` w/ ONNX) |
| **Official `LongMemEval-S` (`N=500` Full Dataset)** | `Qwen4-35B-A3B-Unbound` (**thinking OFF**) | Naive Flat RAG `66.0%` | **`76.4%` (`382/500`)** | **`+10.4 pp`**; ties or leads all 6 categories (`223.60 ms` CPU `p50`) |
| **`LongMemEval-S multi-session` + `locira sleep` (`N=30`)** | `Qwen4-35B-A3B-Unbound` (**thinking OFF**) | Naive `16.7%` / Pre-Sleep `36.7%` | **`46.7%` (`14/30`)** | **`3,610`** atomic facts extracted; **`-40%` CPU `p50`** (`217.56 -> 130.32 ms`) |
| **3-Era Evolving-API Python Coding (`v1 -> v2 -> v3`, `36` tests)** | `Granite-4.2-3B` (CPU, `--reasoning off`), `Inkling-2-Mini-IQ4R`, `Qwen4-35B-A3B-Unbound` (`temp=0.0`) | Naive Flat RAG `30.6%` (`11/36`) | **`100.0%` (`36/36`)** | Deterministic bi-temporal `--as-of` verified with `python3 -I` unit tests |
| **Hard Multi-Model Comparative (Suites 1–4 + Suite 5 CRSI, ONNX default)** | `Qwen4-35B-A3B-Unbound` & `Inkling-2-Mini-IQ4R` | Naive `93.3%` / `96.7%` | **`98.3%` (`59/60`)** / **`96.7%` (`58/60`)** | **`6/6` CRSI on both** (`123.55 ms` / `123.7 ms` cold CLI ONNX `p50`; [Hard Results](./benchmarks/LIVE_HARD_CURIOSITY_RESULTS.md)) |
| **Live v4 SOTA Suite (`4` Tracks, ONNX default)** | `Qwen4-35B-A3B-Unbound` | Baseline `0%` | **`100%` LoCoMo-Micro (`4/4` tracks)** | Zero-overlap paraphrase hit `true` (`113.59 ms`), Bi-temporal `--as-of` `true`, Bounded CRSI `true` ([Live v4 Results](./benchmarks/LIVE_V4_CURIOSITY_RESULTS.md)) |
| **Unattended Autonomous Poke E2E (`6` live checks, ONNX default)** | `Qwen4-35B-A3B-Unbound` | — | **`6/6` (`2.69 s` wall)** | Non-dry-run `locira poke dispatch` -> live MCP recall + synthesis -> `self_researched` discovery (`0.65`) -> `done` ([Poke E2E Results](./benchmarks/UNATTENDED_POKE_E2E_RESULTS.md)) |
| **Real Hermes CLI Autonomous Poke E2E (`hermes chat -Q --oneshot`)** | `Qwen4-35B-A3B-Unbound` + `Hermes v1.0.2` | — | **`3` discoveries saved (`4/7` checks)** | Live `hermes` -> `locira mcp` saved `3` `self_researched` discoveries (`0.65`) + queued `discovery_share`; hit `max_turns=20` before `locira_poke_resolve` ([Hermes E2E](./benchmarks/HERMES_LIVE_POKE_RESULTS.md)) |
| **Warm Persistent ONNX vs. Cold CLI (`500` items)** | Host CPU + ONNX (`bge-small` + `MiniLM`) | Cold CLI `150.97 ms` p50 | **`11.01 ms` p50 / `13.27 ms` p95** | Persistent `locira ui` / `locira mcp` in-memory ONNX (`10.41 ms` internal engine `p50`; [Latency JSON](./benchmarks/warm_onnx_latency.json)) |
| **Live Proactive Curiosity + Sleep Dreaming (`12` E2E checks, ONNX default)** | `Qwen4-35B-A3B-Unbound` & `Inkling-2-Mini-IQ4R` | — | **`12/12` on both** | Live Sleep Dreaming (`2–3` seeds, `0–2` reflections), Option-2 poke, `0.65 -> 0.85 / 0.3` trust, `~150 ms` ONNX recall |
| **Fresh 11-Harness Container Install (`ubuntu:26.04`)** | Real fresh installs (`Hermes`, `OpenCode`, `Pi`, `Codex`, `Claude`, `Gemini`) | — | **`11/11` harnesses** | `opencode mcp list` live connected, native Hermes `MemoryProvider`, backups + sibling preservation ([Matrix](./benchmarks/HARNESS_INSTALL_RESULTS.md)) |
| **Synthetic Lexical Engine (`locira bench --items 1000`)** | Host CPU only (no LLM) | — | **`1.24 ms` p50 / `1.72 ms` p95** | Zero-download `FTS5 + int8` 7-intern recall (`1,050 ms` 1k ingest) |

### Sandboxed Self-Improvement Arena (`./lab`)

<p align="center">
  <img src="./docs/assets/locira-arena-dashboard.png" alt="Locira Sandboxed Self-Improvement Arena Dashboard" width="100%" />
</p>

<p align="center"><em>Run isolated Docker study + held-out compiler verification loops anytime with <code>./lab/ui.sh</code> — tracks pass rates, turns, tokens, and autonomous brain graduation in real time (<a href="./benchmarks/LEAN4_ARENA_RESULTS.md">Full Lean 4 Results</a>).</em></p>

---

## Key Features & Brain Architecture

- **Two-Tier Dual-Brain Isolation:** Universal skills and cross-project references live in `~/.locira/permanent/`; repo decisions and episodes live in git-friendly `<project>/.locira/` (`memories.jsonl` + gitignored `memory.db`).
- **Mastery Gate & Amygdala Quarantine:** Agent-learned procedures advance `candidate` (`1/3`) -> `probationary` (`2/3`) -> `graduated` only after `>=3` successes across `>=2` distinct sessions; repeated failures quarantine into `warnings[]`.
- **Bi-Temporal Time Travel & Bounded CRSI:** `belief_triples` tracks versioned state transitions (`--as-of`), while 5-gate CRSI verifies self-improvements against held-out regressions with `~6 ms` rollback.
- **Proactive Curiosity, Sleep Dreaming & Emergent Self-Model:** Opt-in awake idle gap-research via read-only Option-2 Pokes (`score <= 0.62`), a continuous `0.0..=1.0` Proactivity Slider (`silent` / `selective` / `eager`), overnight Dreaming inside `locira sleep`, and an emergent `curious` temperament (`locira_self`) tracking likes, dislikes, and bi-temporal `supersedes` mind-changes with user `prune` (auto-omitted under `--small-model`).
- **Multimodal & Attention Dispatch:** Local CPU thumbnails/`dHash` for images (`Occipital`), secret-scrubbed document/transcript ingestion (`Temporal`), proactive `Attention` reminders, and `Session --delta` token deduplication (`-75%+` multi-turn tokens).
- **Universal Interfaces:** Single native binary with CLI (`--json`), stdio + HTTP MCP server (`21` tools + `4` resources), WebSocket telemetry, and embedded 3D WebGL2/WebXR Brain UI.

```mermaid
flowchart LR
    Q["Task / Query"] --> IR["Intent Router (<1ms)"]
    IR --> FAN{"7 Parallel CPU Interns"}
    FAN --> P["Permanent Brain"]
    FAN --> V["Visual (Occipital)"]
    FAN --> A["Archivist (FTS5)"]
    FAN --> S["Associator (Vector)"]
    FAN --> C["Connector (Graph)"]
    FAN --> H["Historian (Timeline)"]
    FAN --> U["Auditor (Warnings)"]
    P & V & A & S & C & H & U --> LR["Lead Researcher: RRF + Rerank + Delta Pack"]
    LR --> B["Research Brief + Live 3D Synaptic Firing"]
```

| Brain Region | Anatomical Spot | What Lives There |
| :--- | :--- | :--- |
| **`pfc`** | Prefrontal Cortex (front) | Pinned rules, preferences, active goals, deadlines (**Comets**) |
| **`hippocampus`** | Hippocampus (deep core) | Active project memory, `candidate` (`1/3`) & `probationary` (`2/3`) lessons |
| **`neocortex`** | Neocortex (outer dome) | Permanent semantic facts & cross-project reference portals |
| **`basal_ganglia`** | Basal Ganglia & Cerebellum | Graduated `3/3+` procedural playbooks & skills |
| **`occipital`** | Occipital Lobe (back) | Visual memory: images, diagrams, screenshots, keyframes |
| **`temporal`** | Temporal Lobe (sides) | Audio memos, transcripts, ingested documents |
| **`amygdala`** | Amygdala (inner) | Failure-first warnings, Trust & Quarantine alerts |

---

## Portable Trained Brains & Scaling Local Models

Because a Locira brain is pure portable data (`SQLite` + `JSONL`, `.ctxpack`, and full `.tar.gz` backups) rather than model-specific LoRA weights, it separates **crystallized intelligence** (verified playbooks, domain facts, API changes, and failure guardrails) from **fluid intelligence** (base model weights). You can **train a brain once** — through live work, overnight `locira sleep` consolidation, or sandboxed self-improvement loops — and **plug it into any cloud or local agent harness** with zero retraining and zero catastrophic forgetting.

### How a Trained Brain Scales Across Model Tiers

| Model Tier | How the Brain Helps | Best Fit & Notes |
| :--- | :--- | :--- |
| **Edge / Small (`2B–9B`)** | Supplies exact graduated recipes, bi-temporal API specs, and compact rules so tiny local models execute repeatable domain tasks reliably (e.g., CPU-only `Granite-4.2-3B` matching `Qwen4-35B` at `100%` on 3-era evolving Python APIs). | Use `--small-model` below `~3B` to strip verbose negative snippets and avoid prompt clutter; relies on tight, step-by-step playbooks. |
| **Local Sweet Spot (`27B–70B`)** | Clears the instruction-following and reasoning floor completely. Models at this scale don't just parrot recipes — they **compose** multiple graduated playbooks, diagnostic mental models, and Amygdala `DO NOT DO` warnings to solve unseen tasks, letting local lower-VRAM models rival or outperform cold frontier models in trained domains. | Strong enough to **self-bootstrap** its own brain via compile/test/search/sleep loops (or inherit a brain trained by a larger teacher model). |
| **Model Upgrades Over Time** | Unplug an older model, plug in a newer open-weight or frontier model, and keep `100%` of your accumulated domain expertise. | Every improvement in base weights compounds directly on top of your existing trained brain. |

### Why `27B–70B` + Trained Brain Can Compete With Cold Frontier Models

- **Closes the long-tail & post-cutoff gap:** Frontier models often win simply by memorizing obscure libraries, compiler flags, and rare edge cases in massive weights. A trained Locira brain externalizes that knowledge — and stays current on post-cutoff releases and private codebases that cold frontier models have never seen.
- **Explicit "scar tissue" without RL retraining:** Mastery-Gated graduation (`>=3` wins across `>=2` sessions) plus Amygdala quarantine builds domain-specific intuition about what silently breaks, turning offline trial-and-error into turn-1 competence.
- **High-leverage distillation via `locira sleep`:** Because `27B–70B` models generalize from principles, the strongest memories to consolidate aren't raw transcripts — they're **diagnostic mental models** (*"error X in version Y means Z changed"*), **invariants**, and **failure-mode guardrails**.

### Honest Boundaries

- **Unmapped territory (zero prior memory):** On completely novel, high-complexity problems where the brain has no relevant memories yet (e.g., inventing a brand-new algorithm or untangling an unfamiliar distributed race condition from scratch), raw frontier reasoning still leads on the first encounter — though once solved and consolidated, the brain closes the gap for future sessions.
- **Unverifiable judgment:** Open-ended tasks without compilers, tests, or ground truth (pure taste or ambiguous product strategy) cannot rely on Mastery-Gated verification the way verifiable engineering domains can.
- **Signal-to-noise discipline:** Smaller models are more sensitive to cluttered context than frontier models, making Mastery Gate filtering, `--small-model` compaction, and clean `locira sleep` consolidation essential.

---

## Documentation & Workspace Crates

- **[Public Benchmarks](./benchmarks/PUBLIC_BENCHMARK_RESULTS.md)** — Full `LoCoMo` (`N=1,986`), `LongMemEval-S` (`N=500`), and `locira sleep` (`N=30`) results
- **[Unattended Autonomous Poke E2E](./benchmarks/UNATTENDED_POKE_E2E_RESULTS.md)** — Live `6/6` non-dry-run `locira poke dispatch` -> MCP synthesis -> discovery lifecycle with ONNX active
- **[Real Hermes CLI Poke E2E](./benchmarks/HERMES_LIVE_POKE_RESULTS.md)** — Live `hermes chat -Q --oneshot` dispatch + `locira mcp` discovery creation + [Warm ONNX Latency JSON](./benchmarks/warm_onnx_latency.json) (`11.01 ms` warm `p50`)
- **[Proactive Curiosity & Dreaming Benchmark](./benchmarks/PROACTIVE_CURIOSITY_RESULTS.md)** — Live `12/12` Dreaming, Option-2 Poke, Slider, and Self-Model validation across local models
- **[Hard Multi-Model Benchmark](./benchmarks/LIVE_HARD_CURIOSITY_RESULTS.md)** — ONNX-default `59/60` (`98.3%`) `Qwen4-35B-A3B-Unbound` and `58/60` (`96.7%`) `Inkling-2-Mini-IQ4R` comparative runs, **`6/6` CRSI on both**
- **[Live v4 SOTA Suite](./benchmarks/LIVE_V4_CURIOSITY_RESULTS.md)** — ONNX-default `4/4` tracks passing (`100%` LoCoMo-Micro, zero-word-overlap paraphrase recall, bi-temporal `--as-of`, CRSI)
- **[11-Harness Fresh Install Verification](./benchmarks/HARNESS_INSTALL_RESULTS.md)** — Clean container installs (`Hermes v1.0.2`, `OpenCode 1.19.6`, `Pi 0.73.1`, `Codex 0.177.1`, `Claude Code 2.1.341`, `Gemini CLI 0.73.0`, + 5 IDE/Desktop configs)
- **[Proactive Curiosity & Emergent Self-Model Spec](./docs/CURIOSITY_AND_SELF_SPEC.md)** — Full design specification for Option-2 research pokes, Dreaming, Discovery Gate, `locira_self`, and 3D outer-halo visualization
- **[Why Locira?](./docs/WHY_LOCIRA.md)** — Architecture comparison, local model scaling ladder (`0.8B–35B`), and honest boundaries
- **[Sandboxed Lean 4 Self-Improvement Arena Results](./benchmarks/LEAN4_ARENA_RESULTS.md)** — Runs #9–#12 comparative metrics (`58/60`, `-19.6%` turns, `-22.5%` tool calls), `8` graduated Lean 4 playbooks, and measured per-turn recall footprint
- **[Sandboxed Self-Improvement Arena](./lab/README.md)** — Dockerized Control Center, containerized 3D Brain Viewer, and Lean 4 + Zig self-improvement evaluation harness
- **[Operator & Architecture Guide](./docs/GUIDE.md)** — Dual-brain storage, Mastery Gate math, 3D Brain controls, and MCP setup
- **[Architecture & Design Philosophy](./docs/ARCHITECTURE.md)** — Cognitive recall model, multimodal memory (images/audio/video/docs), Attention Layer, 7-intern pipeline, bi-temporal beliefs, and sleep consolidation

| Crate | Purpose |
| :--- | :--- |
| `locira-core` | Domain types, Mastery Gate, `IntentRouter`, `LeadResearcher`, bi-temporal beliefs, Curiosity/Self, CRSI, `brains` multi-brain & Hermes profile discovery, idle-aware parallel Attention dispatch, secret scrubber |
| `locira-store-sqlite` | WAL SQLite (`FTS5`, `int8`/1-bit vectors), JSONL sync, Sleep consolidation & Dreaming, autonomous discovery self-validation, layer-filtered viewer/sleep/curiosity ops, live similarity-edge threshold sync/pruning, full `.tar.gz` brain & settings backup/restore, `.ctxpack` bundles |
| `locira-infer-onnx` | Local CPU quantized ONNX embeddings (`bge-small`) & MaxP cross-encoder reranking (`ms-marco-MiniLM`) |
| `locira-media` | Image thumbnails/`dHash`, audio/video metadata, secret-scrubbed document chunking |
| `locira-server` | `axum` HTTP/WS server, embedded minimalist 3D WebGL2/WebXR Brain UI, multi-brain layer toggles (`X-Locira-Layers`), streaming dispatch logs & pop-out viewer, unified Retrace call traces, 7-tab Settings + Backup/Restore API, HTTP MCP |
| `locira-mcp` | Stdio MCP server (`21` tools + `4` resources) |
| `locira-cli` | Single native `locira` CLI binary (`curiosity`, `self`, `poke`, `sleep`, `bench`) |

## Versioning

Workspace crate versions are indexed in [Cargo.toml](./Cargo.toml) (`1.1.0`) on every push/release and tracked in [CHANGELOG.md](./CHANGELOG.md).
