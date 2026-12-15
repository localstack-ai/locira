<p align="center">
  <img src="./docs/assets/locira-logo.png" alt="Locira — Cognitive Memory Engine" width="680" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Version-v2.0.0-emerald.svg" alt="Version v2.0.0" />
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="License" /></a>
  <a href="./.github/workflows/ci.yml"><img src="https://img.shields.io/badge/CI-GitHub%20Actions-2088FF.svg" alt="CI" /></a>
</p>

**Locira gives any AI assistant a real, local brain on your computer so it actually remembers your projects, learns from its mistakes, and gets smarter over time — without needing the cloud.**

> **Research & Technical Papers:**
> - **[Train Brains, Not Models (Plain-English Edition)](./docs/TRAIN_BRAINS_NOT_MODELS_SIMPLE.md)** — Quick, jargon-free overview of why fast competent models + portable brains beat retraining weights across coding, everyday AI, and science.
> - **[Train Brains, Not Models (Full Research Paper)](./docs/TRAIN_BRAINS_NOT_MODELS.md)** — Complete thesis, math framing, empirical benchmarks, cross-harness transplants, and honest limits.
> - **[Locira Technical Paper](./docs/TECHNICAL_PAPER.md)** — Complete architecture, scoring equations, database design, and full benchmark tables.

> **Heads Up:**
> - **Work in progress:** Locira is still being built and improved, so features and commands can change.
> - **What we test with most:** Locira is built to work with any cloud or local AI model and any coding assistant, though our day-to-day testing mostly uses **`Inkling-2-Mini-IQ4R`** and **`Hermes`** (`Hermes Agent`). You can tweak all settings anytime in **⚙ Settings** (`~/.locira/config.toml`).

---

## Wait — What Problem Does This Solve?

Every time you start a new chat with an AI, it basically wakes up with amnesia. Even AI tools with "memory" usually just dump everything into one giant messy search box — which means:
- Old, outdated notes get mixed up with current rules.
- A bad guess the AI tried once can accidentally get saved as "good advice."
- Giant wall-of-text search results waste space and confuse smaller AI models.

**Locira fixes that by giving your AI a brain organized like a human brain** — running fast on your own CPU (`100%` offline by default), with a live **3D Brain Viewer** where you can actually watch it think.

---

## How Locira Works (In Plain English)

### 1. Two Brains: Life Skills + Project Notes
Just like you don't want your math homework mixed up with your grocery list, Locira splits memory into two separate places:
- **Permanent Brain (`~/.locira/permanent/`):** Your universal habits, preferences, and proven tricks that apply to *everything* you do.
- **Project Brain (`<project>/.locira/`):** Notes, decisions, and lessons that belong only to *one* specific folder or coding project. You can even toggle individual project brains **ON or OFF** in the 3D viewer.

### 2. Seven Brain Areas (Not One Big Pile)
Instead of throwing every note into a single folder, Locira sorts memories into 7 areas inspired by real human brain lobes:

| Brain Area | Real-Life Job | What Locira Keeps Here |
| :--- | :--- | :--- |
| **Prefrontal Cortex** *(front)* | Focus & reminders | Rules you pinned, your preferences, active goals, and upcoming deadlines |
| **Hippocampus** *(deep center)* | Short-term practice | Notes from what you're working on right now + brand-new tricks still being tested |
| **Neocortex** *(outer shell)* | Long-term facts | Permanent facts and links connecting different projects together |
| **Basal Ganglia** *(muscle memory)* | Automatic habits | Proven step-by-step playbooks that have worked multiple times |
| **Occipital Lobe** *(back)* | Sight | Screenshots, diagrams, photos, and videos |
| **Temporal Lobe** *(sides)* | Sound & reading | Voice notes, transcripts, and imported documents |
| **Amygdala** *(inner alarm)* | Danger sensor | **"Don't do this!"** warnings for stuff that broke in the past |

### 3. Seven Helpers Searching at Once
When your AI needs to remember something, Locira doesn't just hit `Ctrl+F`. It sends **7 fast CPU helpers** looking at the same time — one checks exact words, one checks meaning, one checks images, one checks timelines, one follows connected ideas, one checks permanent skills, and one checks safety warnings — then packs only the best, non-repeated clues into a short brief.

```mermaid
flowchart LR
    Q["Your Question"] --> R["Traffic Router (<1ms)"]
    R --> H{"7 Helpers Search at Once"}
    H --> H1["Permanent Skills"]
    H --> H2["Images & Video"]
    H --> H3["Exact Words"]
    H --> H4["Meaning Match"]
    H --> H5["Connected Ideas"]
    H --> H6["Timeline & Deadlines"]
    H --> H7["Safety Warnings"]
    H1 & H2 & H3 & H4 & H5 & H6 & H7 --> B["Best Short Brief + Live 3D Brain Glow"]
```

### 4. The "3-Win Rule" (No Fake Lessons)
A lot of AI tools learn the wrong lesson from one lucky fluke. Locira refuses to make a new trick permanent until it passes the **Mastery Gate**:
1. Works **1 time** → Saved as a *Candidate* (`1/3`) just for that project.
2. Works **2 times** → Moves up to *Probationary* (`2/3`).
3. Works **3+ times across at least 2 different sessions** → **Graduates** into permanent muscle memory!
4. Keeps failing? → Locked into the **Amygdala** as a *"Do NOT do this"* warning so the AI stops repeating the same mistake.

### 5. A Time Machine for Changing Rules
Projects change. Maybe last month your app used *Config A*, and this week you switched to *Config B*. Normal AI search gets confused and shows both. Locira automatically marks *Config A* as outdated so your AI uses *Config B* today — while still letting you ask *"Wait, what did we use back in October?"* (`--as-of`).

### 6. Sleep, Optional Curiosity & Swapping AI Models
- **Overnight Sleep (`locira sleep`):** Just like human sleep cleans up messy memories, Locira can review recent notes overnight, pull out simple facts, link related ideas, and clean up duplicates.
- **Optional Curiosity:** If you turn it on, Locira can notice gaps in its own notes when your computer is idle, ask your AI agent to research how something works, and even **auto-verify or debunk** its own discoveries after testing them.
- **Keep Your Brain Forever:** Because a Locira brain is saved as normal files on your drive (not locked inside one AI model), you can train a brain with one AI, upgrade to a newer or smaller AI later, and keep 100% of what you taught it. Even small local models get huge boosts when they have a well-trained brain plugged in!
- **Honest Limits:** Memory isn't magic. If a problem is brand new with zero history, or there's no way to test whether an answer worked (like pure creative taste), a bigger model still helps on try #1. And very tiny sub-1B models need `--small-model` mode so long warnings don't clutter their small brains.

---

## Watch It Think in 3D (Desktop & Meta Quest 3 VR/MR)

<p align="center">
  <img src="./docs/assets/locira-brain-viewer-v1.1.png" alt="Locira Apple/DJI Single-Panel 3D Living Brain Visualizer" width="100%" />
</p>

<p align="center"><em>Simple Mode: floating top pill + unified collapsible right-hand drawer (<code>./scripts/open-viewer.sh</code>).</em></p>

<p align="center">
  <img src="./docs/assets/locira-memory-firing.gif" alt="Locira 3D Memory Firing — 2s electric bolt, 2s fade, 5s auto-reset" width="88%" />
</p>

<p align="center">
  <em>Non-freezing electric synapse firing (2s bolt → 2s fade → automatic return to calm idle at 5s — <a href="./docs/assets/locira-memory-firing.mp4">watch full MP4</a>).</em>
</p>

<table>
  <tr>
    <td width="50%" align="center">
      <img src="./docs/assets/locira-ui-advanced-dreamlab.png" alt="Advanced Mode — Dream Lab & Collision Audit" width="100%" /><br/>
      <sub><strong>Advanced Mode &amp; Dream Lab:</strong> run history, single-click rollback &amp; collision synapses</sub>
    </td>
    <td width="50%" align="center">
      <img src="./docs/assets/locira-node-inspector-schema.png" alt="Node Inspector — Model Schema & Cross-Memory Collisions" width="100%" /><br/>
      <sub><strong>Node Inspector:</strong> structured <code>Model Schema</code> &amp; clickable <code>Cross-Memory Collisions</code></sub>
    </td>
  </tr>
</table>

- **Apple/DJI Single-Panel Interface (`Simple` & `Advanced` Modes):** One floating glass top pill (`Locira` status, live firing pill, instant search/recall, layer toggles, `Simple | Advanced` switch, and `Panel` toggle) plus a single unified right-hand drawer and non-overlapping left Node Inspector (`Explore`, `Actions`, `Review`, `Settings` in Simple mode; unlocking `Dream Lab`, `Trainer`, `Retrace`, and `Brains` in Advanced mode).
- **Non-Freezing 5-Second Synapse Firing:** Selecting a neuron or triggering a recall sends bright 3D electric bolts along white-matter and collision pathways for `2s`, fades smoothly over `2s`, and **automatically resets 100% back to calm idle after `5s`** with zero manual clearing required.
- **One-Click Backups & 7-Tab Cognitive Tuner:** Tune all 7 Intern weights, Mastery Gate rules, `[dream]` safety policies, turn individual project brains on/off, or download a single `.tar.gz` backup of your whole brain and settings anytime.
- **Meta Quest 3 VR & Mixed Reality:** Hit **Mixed Reality** on a Quest 3 to float a 1-meter holographic brain right in your room, point with controllers or hand pinches, and open memory cards in mid-air (`./scripts/start-vr-https.sh`).

---

## What's New in v2.0.0

- **Ephemeral Dream Lab, Bi-Temporal Tidying & Single-Transaction Rollback (`dream_sandbox.rs`, `dream.rs`):** OS-isolated execution wrapper (`bwrap` + `overlayfs` on Linux, `git clone --shared` fallback) lets dreaming agents run verification checks and test patches safely against read-only live repos. Rust-enforced guardrails keep `pinned`, `rule`/`preference`/`decision`, `file_anchors`, and `Graduated` playbooks out of auto-mutations by staging them in `dream_proposals`, while unpinned episodes/facts support single-transaction `locira dream rollback <run_id>`.
- **Revolving Offline Cross-Chunk Collision Audit & L2 Caveat Co-Packing (`sleep_llm.rs`, `researcher.rs`):** Sleep consolidation automatically runs a revolving-cursor (`meta.collision_audit_cursor`) topic-cluster audit detecting `collides_at_limit`, `incompatible_parameterization`, `caveat_for`, and `contradicts` edges plus structured `model_schema` constraints. `LeadResearcher` co-packs `[Schema Constraints]` and `[Active Cross-Memory Collisions]` directly beneath top-ranked L2 memories without leaking raw `#ID`s.
- **Overnight Multimodal Brain Trainer & Primary-Source arXiv Verification (`trainer/`, `Brain Trainer` UI tab):** Train isolated sub-brain `.ctxpack` plugins from curated presets or freeform questions with Phase-0 web surveys, configurable research sampling styles (`exact`, `balanced`, `creative`, `frontier`), full arXiv equation/MathML verification (`trainer/arxiv_reader.py`), and `.locira/media_staging/` multimodal ingestion.
- **Apple/DJI-Style 3D Living Brain Remodel (`crates/locira-server/ui/`):** Clean single-panel `Simple | Advanced` interface with live collision-synapse filtering, Dream Lab proposal/rollback controls, Node Inspector schema/collision cards, and 5-second auto-resetting synapse bolts.
- **Pi Coding Agent Extension & Hardening (`plugins/pi/locira.ts`, [Spec](./docs/LOCIRA_V2_0_0_SPEC.md)):** Cross-harness TypeScript extension with host binary discovery + `--session --delta`, loopback CORS/`Origin` mutation lockdown, atomic SQLite snapshot staging, bounded gzip pack decoding, ONNX query-truncation fixes, and multi-layer 3D UI routing.

---

## What's New in v1.1.0

- **Layer ON/OFF Toggles:** Flip your Permanent Brain and individual Project Brains ON or OFF right in the 3D viewer so search, sleep, and curiosity only touch the brains you want.
- **Self-Checking Discoveries:** When Curiosity is enabled, Locira can automatically verify or debunk its own research from test results, repeated helpful recalls, or Sleep — keeping your Discoveries tab clean.
- **Live Streaming Dispatch Terminal:** Watch background tasks run live inside the viewer (or pop them out into their own window) with saved log files and strict brain isolation.
- **Safe Hermes `--yolo` Toggle:** Off by default on your main PC (safe mode), with a one-click checkbox in Settings if you want autonomous runs, while Docker test sandboxes run with it on.
- **Sandboxed Self-Improvement Arena (`lab/`):** A Docker test lab with a live Control Center (`:8790`) and 3D viewer (`:8791`) where an AI practices hard math proofs and coding challenges to measure how much faster and smarter a trained brain makes it.

---

## Does It Actually Work? (Simple Scorecard)

<p align="center">
  <img src="./docs/assets/locira-arena-dashboard.png" alt="Locira Sandboxed Self-Improvement Arena Dashboard" width="100%" />
</p>

<p align="center"><em>The Sandboxed Arena dashboard (<code>./lab/ui.sh</code>) tracking pass rates, turns, tokens, and learned playbooks across practice runs.</em></p>

All tests below ran locally with **zero cloud API calls** — see the **[Technical Paper](./docs/TECHNICAL_PAPER.md)** and [Public Benchmarks](./benchmarks/PUBLIC_BENCHMARK_RESULTS.md) for every detail:

| Test | What It Measured | Normal AI Search | **With Locira** |
| :--- | :--- | :---: | :---: |
| **Lean 4 Proof Arena (`5` exams)** | Solving 12 formal math proofs in Docker (`Inkling-2-Mini-IQ4R`) | `12/12` (`16.7` turns, `197` tools) | **`58/60` (`96.7%`) · `19.6%` fewer turns & `22.5%` fewer tool calls** |
| **Stochastic Calculus A/B (`60` cycles)** | Novel Itô–Stratonovich SDEs & limit caveats (`Qwen4-35B-A3B-Unbound`, 10-Q scored A/B) | `68.3%` baseline | **`78.3%` (`+10.0 pp`) · `1,886` collision edges & `660` schemas** |
| **`LoCoMo` Memory Exam (`1,986` Qs)** | Remembering long multi-week conversations (`Qwen4-35B`) | `60.7%` | **`71.5%`** (`+10.8` points, `36.5 ms` CPU) |
| **`LongMemEval-S` (`500` Qs)** | Multi-chat memory & timeline reasoning (`Qwen4-35B`) | `66.0%` | **`76.4%`** (`+10.4` points, wins all 6 types) |
| **3-Era Changing APIs (`36` Python tests)** | Using the right code version after 3 breaking updates | `30.6%` (`11/36`) | **`100.0%` (`36/36`)** — even on a 3B CPU model! |
| **Multi-Turn Token Diet (`10` turns)** | Avoiding re-sending the exact same notes every message | `2,240` tokens | **`527–556` tokens (`-75%+` smaller)** |
| **Raw CPU Speed (`500`–`1,000` items)** | How fast Locira searches on your CPU | — | **`11.01 ms` (warm AI search) · `1.24 ms` (keyword search)** |

---

## Safe Out of the Box

When you first install Locira, **everything stays 100% offline and passive**:
- Search and Sleep run locally on your CPU (`cpu_builtin` / `cpu_default`) with no external AI endpoints configured.
- Background Curiosity, passive chat watching, and auto-tuning weights are **turned OFF** until you turn them on in **⚙ Settings**.
- All settings auto-save to `~/.locira/config.toml` and `<project>/.locira/config.toml`, and you can reset or back up everything anytime.

---

## Try It in 3 Steps (Quick Start)

```bash
# 1. Install Locira and its default local CPU search models
#    (Optional flags: --no-onnx, --from-source, --with-autostart, --with-setup)
./scripts/install.sh

# 2. Create a brain in your project, save a memory, and search it on CPU
locira init --name my-project --summary "Core workspace"
locira remember --kind decision --title "API format" --content "All endpoints use snake_case JSON."
locira recall "API format" --json

# 3. Open the 3D Brain Viewer in your browser
./scripts/open-viewer.sh
```

**Helpful extras:**
- **Connect to your AI coding apps:** `./scripts/setup-locira.sh` (connects up to 11 tools like Hermes, Claude Code, Codex, Gemini CLI, OpenCode, Pi, Cursor, and more)
- **Start automatically on boot:** `./scripts/install-autostart.sh`
- **Clean up, consolidate & audit collisions:** `locira sleep`
- **Inspect & manage Dream Lab runs / proposals:** `locira dream status`, `locira dream proposals`, `locira dream approve <id|--all>`, `locira dream reject <id>`, `locira dream apply-patch <id>`, `locira dream rollback <run_id>`
- **Open in Meta Quest 3 VR/MR:** `./scripts/start-vr-https.sh`

---

## Ephemeral Dream Lab & Offline Collision Engine

Locira includes an OS-isolated **Ephemeral Dream Lab** (`bwrap` + `overlayfs` on Linux, `git clone --shared` fallback) and a **Revolving Offline Collision Audit**:
- **Bi-Temporal Tidying & Guardrails:** Unpinned episodes/facts can be consolidated or superseded with single-transaction rollback (`locira dream rollback <run_id>`), while `pinned`, `rule`/`preference`/`decision`, `file_anchors`, and `Graduated` playbooks are automatically staged in `dream_proposals` for human approval (`locira dream approve <id>`).
- **Revolving Cross-Chunk Collision Audit:** Advances a `collision_audit_cursor` across all active memories (pooling cross-topic singletons) to detect `collides_at_limit`, `incompatible_parameterization`, `caveat_for`, and `contradicts` edges plus structured `model_schema` metadata.
- **Recall Co-Packing:** `LeadResearcher` co-packs `[Schema Constraints]` and `[Active Cross-Memory Collisions]` directly beneath top-ranked L2 memories without leaking internal `#ID`s.
- **Apple/DJI Single-Panel Web Viewer:** One floating top pill + one collapsible glassmorphic popout drawer (`Simple` mode: Explore, Actions, Review, Settings; `Advanced` mode: Dream Lab, Trainer, Retrace, Brains) with color-coded 3D collision synapses and non-freezing 2s electric bolt + 2s fade animations on memory recall.

---

## Want the Nerd Details?

- **[Train Brains, Not Models — Plain English](./docs/TRAIN_BRAINS_NOT_MODELS_SIMPLE.md)** — Jargon-free companion on why we should train portable brains instead of model weights
- **[Train Brains, Not Models (Research Paper)](./docs/TRAIN_BRAINS_NOT_MODELS.md)** — Why we should train portable brains rather than static model weights
- **[Technical Paper](./docs/TECHNICAL_PAPER.md)** — Complete architecture, math equations, schema, and full benchmark tables
- **[Why Locira?](./docs/WHY_LOCIRA.md)** — Side-by-side comparison and `0.8B–35B` model scaling ladder
- **[Brain Trainer User Guide](./docs/BRAIN_TRAINER_GUIDE.md)** — Standalone `.ctxpack` training, question-driven curricula, arXiv verification, and plugging sub-brains into `~/.locira`
- **[v2.0.0 Engineering Spec](./docs/LOCIRA_V2_0_0_SPEC.md)** — Complete `v2.0.0` reliability, security, plugin, Dream Lab, collision, and UI specification
- **[Operator & Architecture Guide](./docs/GUIDE.md)** — CLI/MCP commands, Mastery Gate rules, and setup guide
- **[Architecture & Design Philosophy](./docs/ARCHITECTURE.md)** — Deep dive into multimodal memory, 7-intern pipeline, and sleep
- **[Sandboxed Self-Improvement Arena](./lab/README.md)** — Docker evaluation lab ([Lean 4 Arena Results](./benchmarks/LEAN4_ARENA_RESULTS.md))
- **[All Benchmark Reports](./benchmarks/README.md)** — Raw scorecards (`LoCoMo`, `LongMemEval-S`, `Hard Multi-Model`, `Warm ONNX`, `11-Harness Install`)
- **Versioning:** Tracked in [`Cargo.toml`](./Cargo.toml) (`2.0.0`) and [`CHANGELOG.md`](./CHANGELOG.md).
