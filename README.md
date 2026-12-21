<p align="center">
  <strong>THE FRONTIER OF AI REASONING &amp; MEMORY</strong>
</p>

<p align="center">
  <img src="./docs/assets/locira-logo.png" alt="Locira — Cognitive Memory Engine" width="680" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Version-v2.0.0-emerald.svg" alt="Version v2.0.0" />
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="License" /></a>
  <a href="./.github/workflows/ci.yml"><img src="https://img.shields.io/badge/CI-GitHub%20Actions-2088FF.svg" alt="CI" /></a>
</p>

**Locira gives any AI assistant a real, local brain on your computer so it remembers your projects, catches contradictions before they cause bugs, learns only from proven wins, and stays portable across models — 100% offline on CPU by default.** Pairs with **[Callosa](https://github.com/localstack-ai/callosa)**, its real-time mid-`<think>` inner-voice companion app.

> **Research & Technical Papers:**
> - **[Visual UI & Help Guide (Every Button & Tab)](./docs/HELP_GUIDE.md)** — Screenshot-illustrated plain-English guide to every dock icon, drawer tab, Dream Lab vs. Sleep, model auto-detection, Save-as-Default, and deleting/restoring memories.
> - **[Train Brains, Not Models (Plain-English Edition)](./docs/TRAIN_BRAINS_NOT_MODELS_SIMPLE.md)** — Quick, jargon-free overview of why fast competent models + portable brains beat retraining weights across coding, everyday AI, and science.
> - **[Train Brains, Not Models (Full Research Paper)](./docs/TRAIN_BRAINS_NOT_MODELS.md)** — Complete thesis, math framing, empirical benchmarks, cross-harness transplants, and honest limits.
> - **[Locira Technical Paper](./docs/TECHNICAL_PAPER.md)** — Full architecture, scoring equations, database schema, Dream Lab guardrails, and benchmark scorecards.

> **Heads Up:**
> - **Active development:** Locira is rapidly evolving, so UI layouts and CLI commands may keep improving.
> - **Hardware & models:** Works with any cloud or local LLM (`Switchgear`, `llama-server`, `Ollama`, OpenAI, Anthropic, Gemini, OpenRouter) and any coding agent, while keeping search, embeddings, reranking, and safety scrubbing `100%` local on your CPU (`Inkling-2-Mini-IQ4R` and `Qwen4-35B` + `Hermes` are our primary test setups). Everything is configurable in **Settings** (`~/.locira/config.toml`).

---

## Why Locira Exists

Every fresh AI chat normally starts with amnesia. Tools that bolt on basic vector search dump every note into one flat pile — which causes three classic failures:
1. **Stale rules stick around:** Old decisions compete equally with current architecture.
2. **One-off bad guesses harden into "facts":** A lucky or broken hack gets saved and repeated forever.
3. **Contradictions stay hidden:** Two conflicting notes sit side by side without warning smaller local models not to mix them.

**Locira replaces flat vector search with an anatomical cognitive memory engine** — tracking bi-temporal truth, gating habits through repeated proof, auditing memory clusters for hidden conflicts, and visualizing live recall inside a **3D Living Brain Viewer**.

---

## How Locira Works

### 1. Multiple Brains, Cleanly Separated (Permanent + Projects + Profiles)
- **Permanent Brain (`~/.locira/permanent/`):** Universal skills, workflows, warnings, and preferences that apply everywhere.
- **Project & Domain Brains (`<project>/.locira/` or isolated `.locira-<slug>/` profiles):** Notes, files, decisions, and domain packs scoped to one codebase or field (e.g., coding, physics, cooking, finance).
- **Live Layer Control & Lifecycle Management:** Flip **Active Brains** ON/OFF to control which brains Dreaming and Auto-Sleep touch, toggle Permanent and Project layers in the viewer (`X-Locira-Layers`), rename brains inline, **merge multiple brains** into one, **delete** brains cleanly (unregister keeping files or permanently delete on disk), keep domain brains free of unrelated harness/system chatter via the **Contamination Guard + Noise Cleaner**, and launch **direct in-place retraining** on any real brain without creating disconnected sandbox copies.

### 2. Seven Brain Regions Instead of One Big Pile
Locira routes memories by cognitive role into 7 regions inspired by human neuroanatomy:

| Brain Area | Cognitive Role | What Locira Stores Here |
| :--- | :--- | :--- |
| **Prefrontal Cortex** *(front)* | Focus & rules | Pinned rules, preferences, active goals, and time-bound reminders |
| **Hippocampus** *(center)* | Episodic recall | Recent sessions, work logs, study episodes, and associative context |
| **Neocortex** *(outer shell)* | Long-term facts | Consolidated permanent knowledge and cross-project links |
| **Basal Ganglia** *(muscle memory)* | Proven habits | Verified multi-step playbooks that cleared the Mastery Gate |
| **Occipital Lobe** *(back)* | Visual memory | Images, screenshots, diagrams, and video (`512`-d visual embeddings + `dHash`) |
| **Temporal Lobe** *(sides)* | Language & docs | Audio transcripts, papers, equations, and `file_anchors` |
| **Amygdala** *(inner alarm)* | Safety & warnings | Quarantined anti-patterns, `Do NOT do` rules, and failure warnings |

### 3. Seven Parallel CPU Helpers & Conflict Co-Packing
When a query arrives (`locira recall` or MCP), Locira's sub-millisecond router dispatches **7 specialized CPU retrievers in parallel**, spreads activation along verified graph links, reranks top candidates on CPU, and packs a token-budgeted brief without repeating unchanged context across turns (`--delta`):

```mermaid
flowchart LR
    Q["Query / Prompt"] --> R["Intent Router (<1ms)"]
    R --> H{"7 Parallel CPU Retrievers"}
    H --> H1["Permanent Skills"]
    H --> H2["Visual & Media"]
    H --> H3["Exact Words (FTS5)"]
    H --> H4["Semantic Vectors (int8)"]
    H --> H5["Graph Neighbors"]
    H --> H6["Deadlines & History"]
    H --> H7["Safety Warnings"]
    H1 & H2 & H3 & H4 & H5 & H6 & H7 --> B["MaxP Reranker + Co-Packed Caveats -> Brief + 3D Bolt"]
```

Whenever a recalled memory carries structured constraints or active conflict links, `LeadResearcher` automatically co-packs `[Schema Constraints]` and `[Active Cross-Memory Collisions]` directly beneath it (stripping internal `#ID`s so small local models don't leak or parrot opaque identifiers).

### 4. The Mastery Gate ("3-Win Rule") & Quarantine
Locira refuses to turn a one-time guess into a permanent habit:
1. **Candidate (`1/3`):** First time a lesson helps, it stays project-local.
2. **Probationary (`2/3`):** Second win promotes it for closer testing.
3. **Graduated (`3+` wins across `2+` distinct sessions):** Locks into **Basal Ganglia** muscle memory and can promote to your Permanent Brain.
4. **Quarantined:** Repeated failures or invalidations drop trust and move the pattern to the **Amygdala** as an explicit warning so the AI stops repeating it.

### 5. Bi-Temporal Truth & Time Travel (`--as-of`)
When facts, APIs, or configs evolve (`v1 -> v2 -> v3`), Locira closes older `belief_triples` (`valid_until = now`) and links `supersedes` edges rather than deleting history. Current recall always gets the latest truth (`v3`), while `locira recall --as-of <date>` lets you inspect what was true on any past date.

### 6. Overnight Sleep, Ephemeral Dream Lab & Collision Engine
- **Sleep Consolidation & Active-Brains-Only Dreaming (`locira sleep`):** Deduplicates near-identical memories, distills atomic facts and lessons, advances the **revolving cross-chunk collision audit** (`meta.collision_audit_cursor`), and maintains clean link thresholds. Automated Dreaming and Auto-Sleep run **only on Active Brains** (with a built-in Dream Explainer card and active-targets badge in the UI).
- **Revolving Cross-Chunk Collision Audit:** Inspects topic clusters and singleton pools to surface 4 typed conflict relationships (`Contradicts`, `Edge-Case Clash`, `Apples vs Oranges`, `Important Catch`) plus structured `model_schema` constraints, while strictly reserving `demote_playbook` proposals for genuine factual/behavioral contradictions.
- **OS-Isolated Ephemeral Dream Lab (`dream_sandbox.rs`, `dream.rs`):** Dreaming sessions run experiments and tests inside an isolated sandbox (`bwrap` + `overlayfs` on Linux, `git clone --shared` fallback) where live repos and `.locira/` databases are read-only and credential directories (`~/.ssh`, `~/.aws`, `.env*`) are masked.
- **Rust-Enforced Safety Guardrails & Instant Rollback:** `pinned`, `rule`/`preference`/`decision`, `file_anchors`, and `Graduated` playbooks are automatically diverted into `dream_proposals` for human approval (`Approve` / `Reject` / `Reject All` / `Apply Patch`). Unpinned auto-tidying is atomic and reversible via `locira dream rollback <run_id>`, which restores archived parents and rejects that run's pending proposals in one transaction.

### 7. Proactive Curiosity & Overnight Brain Trainer
- **Proactive Curiosity:** When enabled, Locira scans idle knowledge gaps, researches answers, pops live **draggable & expandable worker cards** onto the viewer with one-click **⤢ Bigger Terminal** and **↗ Pop Out** window buttons for live research logs (vanishing automatically when done or canceled), and self-verifies or debunks resulting discoveries.
- **Autonomous Brain Trainer (`trainer/`):** Build standalone portable `.ctxpack` domain brains (with Phase-0 web surveys, arXiv MathML verification, and multimodal media staging) or **retrain any existing brain directly in-place** — keeping every existing memory and neural link intact instead of training against a stale copy.

---

## Watch It Think in 3D (Desktop & Meta Quest 3 VR/MR)

<p align="center">
  <img src="./docs/assets/locira-brain-viewer-v1.1.png" alt="Locira 3D Living Brain Visualizer — Hero Overview with Left Legend Rail & 12-Icon Dock" width="100%" />
</p>

<p align="center"><em>3D Living Brain Viewer (<code>./scripts/open-viewer.sh</code>): information-only top status bar, pinned left Legend rail with plain-English Connection Strings, and 12-icon bottom quick-access dock.</em></p>

<p align="center">
  <img src="./docs/assets/locira-memory-firing.gif" alt="Locira 3D Memory Firing — 2s electric bolt, 2s fade, 5s auto-reset" width="88%" />
</p>

<p align="center">
  <em>Live 3D memory firing on the v2 UI: 2s electric bolt + <code>Returned to LLM</code> brief card → 2s fade → automatic calm idle reset at 5s (<a href="./docs/assets/locira-memory-firing.mp4">watch full MP4</a>).</em>
</p>

<table>
  <tr>
    <td width="50%" align="center">
      <img src="./docs/assets/locira-ui-advanced-dreamlab.png" alt="Right Slide-Out 2-Layer Drawer — Review, Dream Lab, Settings, Trainer, Retrace, Manage" width="100%" /><br/>
      <sub><strong>Right Slide-Out 2-Layer Drawer:</strong> clean primary + secondary tabs, click-outside auto-close &amp; bulk Reject All</sub>
    </td>
    <td width="50%" align="center">
      <img src="./docs/assets/locira-node-inspector-schema.png" alt="Returned LLM Brief Card, Expanded Node Inspector & Playbook Graduated Notification" width="100%" /><br/>
      <sub><strong>Live Brief + Inspector:</strong> <code>10s</code> returned LLM brief, expanded <code>Model Schema</code>/collisions &amp; <code>30s</code> notifications</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="./docs/assets/locira-dock-curiosity.png" alt="Floating Movable Curiosity Worker Card & Bottom Dock Popover" width="82%" /><br/>
      <sub><strong>Curiosity Dock &amp; Floating Workers:</strong> 12-icon quick-access dock popovers paired with movable, expandable active Curiosity task cards</sub>
    </td>
  </tr>
</table>

### Viewer Highlights
- **Information-Only Top Bar + Target-Brain Telemetry + `10s` Returned LLM Brief:** Shows connection status, active brain/layer summary, and real-time firing state (including the target brain name when new memories arrive). Whenever a recall runs, a **Returned to LLM** brief card slides down for **10 seconds** (pinnable & copyable) showing the exact context sent to the model.
- **Auto Local Model Detection, API Fingerprinting & Live Testing:** Click **⚡ Detect Local** anywhere you change a model (Quick Dock Settings, Settings → Sleep LLM, Harnesses, System Embeddings/Reranker, and Brain Trainer) to scan local ports (`Switchgear`, `Ollama`, `llama.cpp`, `vLLM`, `LM Studio`, `Jan`, `SGLang`, `Infinity`), fingerprint API types accurately, filter dropdowns by role (`chat`/`embed`/`rerank`), **Probe** custom URLs, and run live connection tests.
- **Persistent Save-as-Default (`~/.locira/defaults/`):** Click **✓ Save as Default** to snapshot your full config to `~/.locira/defaults/config.toml` (with keys scrubbed to `0600` `defaults/secrets.toml`) and Trainer settings to `defaults/trainer.json`. New brains inherit your template automatically, and it survives **↺ Factory Reset** — restore anytime via **↺ Load Saved Default**.
- **Per-Memory Delete (Undoable) & Permanent Erase:** Every memory surface (Node Inspector, Recall hits, Retrace stops, Discoveries, and event toasts) offers undoable multi-layer **Delete** (with instant Undo toast), plus **✕ Erase Permanently** in the expanded Node Inspector.
- **Clarified Sleep vs. Dream Lab:** **Sleep** cleans only the currently viewed brain; **Dream Lab** runs a clear 3-step pipeline (**1. Sleep → 2. Conflict Check → 3. Review & Rollback**) across all **Active Brains**, with a Pending Proposals banner, readable run status pills/summaries, and helpful Live Sleep Log quick actions.
- **12-Icon Bottom Quick-Access Dock (4 Workflow Groups: Brains & Data · Explore & View · Sleep, Dream & Learning · System):** Instant click-outside popovers with hover tooltips across controls for **Brains**, **Backup**, **Recall**, **Retrace**, **Filter**, **View**, **Sleep**, **Dream**, **Curiosity**, **Trainer**, **Settings**, and **Panel**.
- **Hover / Pin Left Legend Rail (Normie-Friendly Connection Strings):** Click any item to toggle visibility of the **Brain Shell**, **7 Interns**, **Boss**, **7 Brain Regions**, **Solid** tubes, **Collisions** isolation, or any of the **7 plain-English Connection Strings**:
  - `Contradicts` (Red) · `Edge-Case Clash` (Orange) · `Apples vs Oranges` (Pink) · `Important Catch` (Purple) · `Backs It Up` (Green) · `Cause & Updates` (Blue) · `Related Ideas` (Gray).
- **Right-Edge Slide-Out Drawer (Single-Row 2-Layer Tabs, Dark Scrollbars, Click-Outside Close):** Organized into **Review**, **Dream Lab**, **Settings** (balanced 2-row footer) plus Advanced **Trainer**, **Retrace**, and **Manage** (`Brains & Projects` with streamlined collapsible `More tools ▾`, **Merge**, `.ctxpack Plugins`, `Create Brain`, `Help Guide`).
- **Compact `30s` Cards & Movable Curiosity Workers:** Clicked neurons and live event notifications (*★ Playbook Graduated*, *✦ Discovery Ready*, *⚠ Memory Quarantined*, plus incoming memory brain badges) appear as compact `30s` cards that expand on click; running **Curiosity** workers pop out as draggable, expandable cards with live logs plus **⤢ Bigger Terminal** and **↗ Pop Out** buttons that vanish when completed or canceled.
- **Non-Freezing `5s` Synapse Firing & Meta Quest 3 VR/MR:** Recalls fire `2s` electric bolts + `2s` fade and return to calm idle by `5s` without locking the camera. Enter WebXR **VR** or passthrough **Mixed Reality** on Quest 3 via `./scripts/start-vr-https.sh`.

---

## Measured Benchmarks (100% Local Models)

<p align="center">
  <img src="./docs/assets/locira-arena-dashboard.png" alt="Locira Sandboxed Self-Improvement Arena Dashboard" width="100%" />
</p>

<p align="center"><em>Sandboxed Arena dashboard (<code>./lab/ui.sh</code>) tracking pass rates, turns, tokens, and learned playbooks across practice runs.</em></p>

All tests below ran locally with **zero cloud API calls** — see the **[Technical Paper](./docs/TECHNICAL_PAPER.md)** and [Public Benchmarks](./benchmarks/PUBLIC_BENCHMARK_RESULTS.md):

| Benchmark | What It Measured | Without Locira | **With Locira** |
| :--- | :--- | :---: | :---: |
| **Lean 4 Proof Arena (`5` exams)** | Solving 12 formal proofs in Docker (`Inkling-2-Mini-IQ4R`) | `12/12` (`16.7` turns, `197` tools) | **`58/60` (`96.7%`) · `19.6%` fewer turns & `22.5%` fewer tool calls** |
| **Stochastic Calculus A/B (`60` cycles)** | Novel Itô–Stratonovich SDEs & limit caveats (`Qwen4-35B-A3B-Unbound`) | `68.3%` baseline | **`78.3%` (`+10.0 pp`) · `1,886` collision edges & `660` schemas** |
| **`LoCoMo` Memory (`1,986` Qs)** | Multi-week conversational memory (`Qwen4-35B`) | `60.7%` | **`71.5%`** (`+10.8` points, `36.5 ms` CPU) |
| **`LongMemEval-S` (`500` Qs)** | Multi-session timeline reasoning (`Qwen4-35B`) | `66.0%` | **`76.4%`** (`+10.4` points, wins all 6 categories) |
| **3-Era Changing APIs (`36` Python tests)** | Tracking breaking API changes (`v1 -> v2 -> v3`) | `30.6%` (`11/36`) | **`100.0%` (`36/36`)** — even on a 3B CPU model! |
| **Multi-Turn Token Diet (`10` turns)** | Avoiding re-sending repeated context (`--delta`) | `2,240` tokens | **`527–556` tokens (`-75%+` reduction)** |
| **Raw CPU Latency (`500`–`1,000` items)** | End-to-end local CPU retrieval speed | — | **`11.01 ms` (warm neural) · `1.24 ms` (FTS5 keyword)** |

---

## Safe Out of the Box

By default on install, **Locira stays 100% offline, passive, and local**:
- Search, embeddings (`bge-small`), and reranking (`ms-marco-MiniLM`) run locally on CPU (`cpu_builtin`), with `sleep.provider = "cpu_default"` and no cloud keys required.
- Background Curiosity, passive session watching, and auto-weight tuning start **disabled** until you opt in via **Settings** or `~/.locira/config.toml`.
- `scrubber.rs` redacts API keys, JWTs, PEM blocks, and high-entropy secrets before text is written to disk or indexed, and `locira-server` enforces loopback `Origin` checks and `X-Locira-Dream-Token` scoping.
- **Contamination Guard:** Blocks unrelated system/harness/probe chatter from polluting isolated domain brains on ingest (with one-click **Clean Noise** scanning and soft-delete cleanup in the UI/API).

---

## Quick Start

```bash
# 1. Build/install Locira + default local CPU ONNX models
#    (Optional flags: --no-onnx, --from-source, --with-autostart, --with-setup)
./scripts/install.sh

# 2. Initialize a project brain, store a decision, and recall it on CPU
locira init --name my-project --summary "Core workspace"
locira remember --kind decision --title "API format" --content "All endpoints use snake_case JSON."
locira recall "API format" --json

# 3. Launch the 3D Living Brain Viewer in your browser
./scripts/open-viewer.sh
```

**Everyday commands & helpers:**
- **Wire up AI coding tools:** `./scripts/setup-locira.sh` (auto-configures Hermes, Claude Code, Codex, Gemini CLI, OpenCode, Pi, Cursor, and more)
- **Link memories explicitly & target specific brain homes:** `locira link <src_id> <dst_id> [--rel <rel>] [--weight <w>] [--permanent]`, `--home <dir>` / `LOCIRA_HOME_OVERRIDE`
- **Run Sleep consolidation & collision audit:** `locira sleep`
- **Inspect & manage Dream Lab proposals / rollbacks:**
  `locira dream status`, `locira dream proposals`, `locira dream approve <id|--all>`, `locira dream reject <id|--all>`, `locira dream apply-patch <id>`, `locira dream rollback <run_id>`
- **Back up & restore whole brains (`.tar.gz`):** `locira backup` / `locira restore <archive>`
- **Auto-start UI service on login:** `./scripts/install-autostart.sh`
- **Open in Meta Quest 3 VR/MR:** `./scripts/start-vr-https.sh`

---

## Documentation & Further Reading

- **[Visual UI & Help Guide](./docs/HELP_GUIDE.md)** — Screenshot-illustrated walkthrough of every button, dock icon, drawer tab, Dream Lab vs. Sleep, model auto-detection, Save-as-Default, and deleting memories
- **[Train Brains, Not Models — Plain English](./docs/TRAIN_BRAINS_NOT_MODELS_SIMPLE.md)** — Accessible introduction to portable brains vs. weight tuning
- **[Train Brains, Not Models (Research Paper)](./docs/TRAIN_BRAINS_NOT_MODELS.md)** — Full thesis, empirical results, and limits
- **[Technical Paper](./docs/TECHNICAL_PAPER.md)** — Complete architecture, equations, SQLite schema, and benchmark tables
- **[Why Locira?](./docs/WHY_LOCIRA.md)** — Feature comparison and `0.8B–35B` model scaling ladder
- **[Brain Trainer User Guide](./docs/BRAIN_TRAINER_GUIDE.md)** — `.ctxpack` curriculum training, arXiv verification, and in-place retraining
- **[v2.0.0 Engineering Spec](./docs/LOCIRA_V2_0_0_SPEC.md)** — Complete `v2.0.0` Dream Lab, collision engine, security, plugin, and UI spec
- **[Operator & Architecture Guide](./docs/GUIDE.md)** — CLI/MCP reference, Mastery Gate rules, and setup guide
- **[Architecture & Design Philosophy](./docs/ARCHITECTURE.md)** — Multimodal memory, 7-intern pipeline, and sleep internals
- **[Sandboxed Self-Improvement Arena](./lab/README.md)** — Docker evaluation lab ([Lean 4 Arena Results](./benchmarks/LEAN4_ARENA_RESULTS.md))
- **[All Benchmark Reports](./benchmarks/README.md)** — Raw scorecards (`LoCoMo`, `LongMemEval-S`, `Hard Multi-Model`, `Warm ONNX`, `11-Harness Install`)
- **Versioning:** Tracked in [`Cargo.toml`](./Cargo.toml) (`2.0.0`) and [`CHANGELOG.md`](./CHANGELOG.md).
