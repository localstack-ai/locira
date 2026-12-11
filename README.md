<p align="center">
  <img src="./docs/assets/locira-logo.png" alt="Locira — Cognitive Memory Engine" width="680" />
</p>

<p align="center">
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="License" /></a>
  <a href="./.github/workflows/ci.yml"><img src="https://img.shields.io/badge/CI-GitHub%20Actions-2088FF.svg" alt="CI" /></a>
</p>

**A local-first, CPU-native Rust cognitive memory engine that learns across sessions without cloud dependencies.**

> **Work in Progress:** Locira is under active development — internal schemas, APIs, and retrieval heuristics continue to evolve.

Locira pairs an always-on **Permanent Brain** (`~/.locira/permanent/`) with isolated **Per-Project Brains** (`<project>/.locira/`), retrieves via **7 parallel CPU specialist interns + quantized local ONNX**, enforces a **Mastery Gate** before skills become permanent, and renders live synaptic recall in an embedded **3D WebGL2/WebXR Brain Atlas**.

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
  <img src="./docs/assets/locira-brain-viewer.png" alt="Locira 3D Living Brain Visualizer" width="100%" />
</p>

<p align="center"><em>Launch locally anytime with <code>./scripts/open-viewer.sh</code> — watch all 7 parallel specialist interns fire synaptic traces across anatomical brain lobes in real time.</em></p>

- **Desktop 3D & 7-Constellation Semantic View:** Switch between the anatomical `Brain Atlas` and structured 7-cluster `Semantic 3D` view with real-time synaptic firing traces across all 7 specialist interns.
- **Provisional Outer-Halo & Validation Lock-In:** Self-researched discoveries orbit in a pulsing cyan/violet outer halo around their target lobe or constellation, then smoothly lock inward with a gold-white flash once validated (`loved`) or flash crimson on `flopped`, controlled from the **Discoveries** and **Self** HUD tabs.
- **Meta Quest 3 VR (`Enter VR`) & Color Passthrough Mixed Reality (`Enter MR`):** Uses WebXR `immersive-ar` to float a ~1 m holographic 3D brain in your physical room, or `immersive-vr` for a full dark planetarium.
- **Floating 3D Control Dock & Closeable Memory Cards:** Aim with Quest controllers or hand pinches to toggle `View: Brain` / `View: Semantic`, `Cortex`, `Tracts`, `Team`, `Recenter`, `Close Card`, or `Exit VR`; click any neuron to open a floating 3D memory card with a clickable `✕ Close` pill.
- **Quest Touch Shortcuts:** Left stick moves X/Z (hold Grip for height Y), Right stick orbits and scales the hologram, **X/A** switches Brain/Semantic layout, **B/Y** closes open cards.

---

## Headline Benchmarks

Measured with `0` cloud API calls using local CPU retrieval and local/edge open-weight models. Public benchmarks ran with thinking disabled (`chat_template_kwargs: {"enable_thinking": false}`, `temperature: 0.0`). See full breakdowns, per-category diagnostics, and reproducible scripts in [Public Benchmarks](./benchmarks/PUBLIC_BENCHMARK_RESULTS.md) and [Why Locira?](./docs/WHY_LOCIRA.md).

| Benchmark | Model & Thinking | Baseline | **Locira v4.0** | Measured Result / CPU Latency |
| :--- | :--- | :---: | :---: | :--- |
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

---

## Key Features & Brain Architecture

- **Two-Tier Dual-Brain Isolation:** Universal skills and cross-project references live in `~/.locira/permanent/`; repo decisions and episodes live in git-friendly `<project>/.locira/` (`memories.jsonl` + gitignored `memory.db`).
- **Mastery Gate & Amygdala Quarantine:** Agent-learned procedures advance `candidate` (`1/3`) -> `probationary` (`2/3`) -> `graduated` only after `>=3` successes across `>=2` distinct sessions; repeated failures quarantine into `warnings[]`.
- **Bi-Temporal Time Travel & Bounded CRSI:** `belief_triples` tracks versioned state transitions (`--as-of`), while 5-gate CRSI verifies self-improvements against held-out regressions with `~6 ms` rollback.
- **Proactive Curiosity, Sleep Dreaming & Emergent Self-Model:** Opt-in awake idle gap-research via read-only Option-2 Pokes (`score <= 0.62`), a continuous `0.0..=1.0` Proactivity Slider (`silent` / `selective` / `eager`), overnight Dreaming inside `locira sleep`, and an emergent `curious` temperament (`locira_self`) tracking likes, dislikes, and bi-temporal `supersedes` mind-changes with user `prune` (auto-omitted under `--small-model`).
- **Multimodal & Attention Dispatch:** Local CPU thumbnails/`dHash` for images (`Occipital`), secret-scrubbed document/transcript ingestion (`Temporal`), proactive `Attention` reminders, and `Session --delta` token deduplication (`-75%+` multi-turn tokens).
- **Universal Interfaces:** Single native binary with CLI (`--json`), stdio + HTTP MCP server (`20` tools + `4` resources), WebSocket telemetry, and embedded 3D WebGL2/WebXR Brain UI.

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
- **[Operator & Architecture Guide](./docs/GUIDE.md)** — Dual-brain storage, Mastery Gate math, 3D Brain controls, and MCP setup
- **[Architecture & Design Philosophy](./docs/ARCHITECTURE.md)** — Cognitive recall model, multimodal memory (images/audio/video/docs), Attention Layer, 7-intern pipeline, bi-temporal beliefs, and sleep consolidation

| Crate | Purpose |
| :--- | :--- |
| `locira-core` | Domain types, Mastery Gate, `IntentRouter`, `LeadResearcher`, bi-temporal beliefs, Curiosity/Self, CRSI, secret scrubber |
| `locira-store-sqlite` | WAL SQLite (`FTS5`, `int8`/1-bit vectors), JSONL sync, Sleep consolidation & Dreaming, `.ctxpack` bundles |
| `locira-infer-onnx` | Local CPU quantized ONNX embeddings (`bge-small`) & MaxP cross-encoder reranking (`ms-marco-MiniLM`) |
| `locira-media` | Image thumbnails/`dHash`, audio/video metadata, secret-scrubbed document chunking |
| `locira-server` | `axum` HTTP/WS server, embedded 3D WebGL2/WebXR Brain UI (with outer-halo validation lock-in), HTTP MCP |
| `locira-mcp` | Stdio MCP server (`20` tools + `4` resources) |
| `locira-cli` | Single native `locira` CLI binary (`curiosity`, `self`, `poke`, `sleep`, `bench`) |
