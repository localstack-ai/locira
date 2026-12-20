# Locira Operator & Architecture Guide

Welcome to the complete handbook for **Locira** — a local-first, CPU-native cognitive multimodal memory system designed to learn from experience and make small or weak AI models dramatically smarter over time.

---

## Table of Contents
1. [Two-Tier Brain Topology](#1-two-tier-brain-topology)
2. [Anatomical Brain Region Map](#2-anatomical-brain-region-map)
3. [The Mastery Gate & Trust Dynamics](#3-the-mastery-gate--trust-dynamics)
4. [Lead Researcher & 7 Parallel Specialist Interns](#4-lead-researcher--7-parallel-specialist-interns)
5. [All-Media Local CPU Ingestion](#5-all-media-local-cpu-ingestion)
6. [3D Living Brain Visualizer & Live Firing](#6-3d-living-brain-visualizer--live-firing)
7. [Universal MCP & CLI Reference](#7-universal-mcp--cli-reference)
8. [Local Small-Model Evaluation (Harness + Model)](#8-local-small-model-evaluation-harness--model)
9. [Architecture Trait Boundaries](#9-architecture-trait-boundaries)
10. [Dream Lab, Collision Audit & `[dream]` Config](#10-dream-lab-collision-audit--dream-config)

---

## 1. Two-Tier Brain Topology

Locira separates **authored, git-friendly plain-text memory** from **derived SQLite indexes**, split across two cooperative brains:

### Always-On Permanent Brain (`~/.locira/permanent/`)
Loaded on **every** recall across every project (or outside any project):
- `permanent.jsonl` — Human-readable log of universal rules, preferences, graduated playbooks, and project references.
- `brain.db` — SQLite WAL DB (`FTS5` + `int8` vectors + 1-bit shortlist + associative graph + `projects` registry).
- `assets/` & `thumbs/` — Permanent user media and cached thumbnails.

*(Override location via `--home /path/to/home`, `LOCIRA_HOME_OVERRIDE=/path/to/home`, or `LOCIRA_HOME=/path/to/home` for isolated testing or multiple profiles.)*

### Multi-Brain Active Scope & Contamination Guard (`~/.locira/brains.json`)
- **Active vs. Inactive Brains:** Each registered brain can be marked **Active** or **Inactive**. Automated **Dreaming**, **Auto-Sleep**, and **Collision Audits** target **Active Brains only** so archived or specialized brains stay untouched unless activated.
- **Merge & Delete Brains:** Combine multiple brains into an existing or newly created target brain (`POST /v1/brains/merge`, preserving trust on graduated items if enabled), or remove a brain cleanly (`unregister` keeping files on disk vs. permanent directory deletion).
- **Contamination Guard & Noise Cleaner:** Isolated domain brains block unrelated system/harness/probe noise on write (returning HTTP `422` unless `force: true`), filter ambient boilerplate, and can be audited or soft-cleaned anytime via **Clean Noise**.

### Per-Project Brain (`<project>/.locira/`)
Lives directly inside each project directory so it travels with the folder:
- `config.toml` — Git-tracked per-project Intern weights, Mastery Gate thresholds, and retention rules.
- `memories.jsonl` — Git-tracked decisions, episodes, candidate lessons, and pins.
- `memory.db` — Gitignored derived SQLite WAL DB.
- `thumbs/` — Gitignored thumbnail cache.

Locira **never** crawls or AST-parses your raw source codebase. Instead, memories that explicitly reference files attach lightweight `file_anchors` (`file_path` + `sha256`) so Locira flags `anchor_changed` if a cited file changes later.

---

## 2. Anatomical Brain Region Map

Every memory is deterministically mapped into its real neuroanatomical region in priority order:

| Region ID | Anatomical Lobe | What Lives Here |
| :--- | :--- | :--- |
| **`amygdala`** | **Amygdala** (inner temporal) | Failure-first warnings, high-salience alerts, and quarantined/low-trust memories (`trust < 0.50`). |
| **`occipital`** | **Occipital Lobe** (posterior) | Visual Cortex: images, screenshots, architecture diagrams, and video keyframes (`vec_visual`). |
| **`temporal`** | **Temporal Lobe** (lateral) | Auditory & Language Cortex: audio/voice memos, transcripts, and ingested documents. |
| **`basal_ganglia`** | **Basal Ganglia & Cerebellum** (lower rear) | **Graduated Procedural Playbooks & Skills (`3/3+` proven how-to procedures)** — learned muscle memory. |
| **`pfc`** | **Prefrontal Cortex** (anterior) | Executive control: pinned permanent rules, user preferences, active goals, and finite-time **Comets** (deadlines). |
| **`neocortex`** | **Neocortex** (outer dome) | Always-on Permanent semantic facts, architectural principles, and **Cross-Project Reference portals (`project_ref`)**. |
| **`hippocampus`** | **Hippocampus** (deep core) | Active project episodes, working notes, and **`candidate` (`1/3`) / `probationary` (`2/3`)** lessons waiting to prove themselves. |

---

## 3. The Mastery Gate & Trust Dynamics

AI-discovered lessons and *how-to* procedures must prove themselves repeatedly before entering Permanent Memory:

1. **`candidate` (`success_count == 1`):** Saved locally in `<project>/.locira/`. Never enters Permanent Memory.
2. **`probationary` (`success_count == 2`):** Surfaced on matching tasks (`[probationary 2/3]`) so the agent can verify it again.
3. **`graduated` (`success_count >= 3` AND `distinct_sessions >= 2` AND `trust_score >= 0.75` AND `fail_ratio <= 0.20`):**
   - Atomically promoted into `~/.locira/permanent/brain.db` + `permanent.jsonl` (when `scope = "universal"`).
   - Migrates from `'hippocampus'` into `'basal_ganglia'` (playbooks/skills) or `'neocortex'` (rules/facts).
4. **`demoted` / `quarantined`:** Failures lower `trust_score` (`trust - 0.28 * trust`). Dropping below `0.35` automatically quarantines the memory (`brain_region = 'amygdala'`) and suppresses it from default recall.

Direct human commands (`locira remember --permanent`) bypass the Mastery Gate and enter Permanent Memory immediately.

---

## 4. Lead Researcher & 7 Parallel Specialist Interns

When a query arrives, the **Intent Router** (`< 1 ms`) classifies intent (`how_to_procedure`, `why_history`, `visual_media`, `cross_project`, `exact_fact`, `broad_recall`) and fans out **7 Specialist Interns** concurrently across a read-only SQLite pool:

1. **Permanent Brain Intern (`permanent`):** Queries `~/.locira/permanent/brain.db` for graduated playbooks, rules, and `projects` references.
2. **Visual Intern (`visual`):** Searches `vec_visual` (512-dim `int8`) + OCR/transcript text.
3. **Archivist Intern (`archivist`):** Searches `items_fts` (`BM25` weighted across title, content, summary, OCR, transcript).
4. **Associator Intern (`associator`):** Searches `vec_text` (`384`-dim `int8`, with automatic `bit[384]` 1-bit POPCNT shortlist above 50k items).
5. **Connector Intern (`connector`):** Walks 1–2 hops across the associative `edges` graph (`fixes`, `caused_by`, `depicts`, `supports`, `references_project`).
6. **Historian Intern (`historian`):** Scores recent episodes, approaching Comets, and active candidate/probationary lessons.
7. **Auditor Intern (`auditor`):** Surfaces warnings/rules linked to candidates, filters out quarantined items, and validates `file_anchors`.

The **Lead Researcher** fuses results using weighted RRF + **Spreading-Activation Convergence** (multi-intern agreement boost), runs an optional **Round-2 Cross-Project Summoner** (`<= 2` referenced projects, `40 ms` cap), reranks the top `22` candidates (`rerank_top_n`), applies **Session Delta** deduplication, and returns a token-budgeted **Research Brief**.

---

## 5. All-Media Local CPU Ingestion

```bash
locira ingest ./diagram.png --topic architecture/diagrams
locira ingest ./meeting.wav --topic meetings/q4
locira ingest ./design-doc.md --permanent
```

- **Images (`png/jpg/webp/gif`):** Decoded locally on CPU → 256×256 thumbnail in `thumbs/`, 64-bit `dHash` (`phash`), 512-dim `vec_visual`, placed in **Occipital Lobe**.
- **Documents (`md/txt/html/json/toml`):** Secret-scrubbed and chunked cleanly on section/line boundaries, placed in **Temporal Lobe**.
- **Audio & Video (`wav/mp3/m4a/ogg/flac/mp4/mov/webm/mkv`):** Instant metadata/SHA-256 registration in **Temporal** / **Occipital** lobes.

All text passes through Locira's **Secret Scrubber** (AWS keys, GitHub tokens, API tokens, JWTs, PEM private keys, `KEY=VALUE` secrets, and Shannon-entropy `H >= 4.5` strings) before storage or embedding.

---

## 6. 3D Living Brain Visualizer & Live Firing

Start the embedded WebGL2 + WebXR (Meta Quest VR) visualizer in any project:

```bash
locira ui --port 8777
```

Open `http://127.0.0.1:8777` (Locira automatically falls back to `8778..=8797` if the port is busy).

<p align="center">
  <img src="./assets/locira-brain-viewer-v1.1.png" alt="Locira 3D Living Brain Visualizer — Simple Mode" width="100%" />
</p>

- **Anatomical 3D Brain & Clean HUD Layout:** Sculpted left/right cerebral hemispheres with longitudinal/Sylvian fissures, multi-octave gyri/sulci GLSL Fresnel shader, striated cerebellum, pons/medulla brainstem, corpus callosum, hippocampal arches, and amygdala nodes. An information-only top pill (`Live` count, active brain, `Brain Idle` chip + target brain name on incoming `MemoryCreated` events, `10s` auto-hiding returned LLM brief card) pairs with a left hover/pin **Legend** rail, a **12-icon bottom quick-access dock grouped into 4 workflows** (**Brains & Data:** `Brains`, `Backup` · **Explore & View:** `Recall`, `Retrace`, `Filter`, `View` · **Sleep, Dream & Learning:** `Sleep`, `Dream`, `Curiosity`, `Trainer` · **System:** `Settings`, `Panel**) with hover tooltips across controls, a right-edge slide-out 2-layer tabbed drawer (which closes on click-outside), compact click-to-expand `30s` memory/notification cards (tagged with target brain name on incoming memories), and movable/expandable floating Curiosity worker cards with **⤢ Bigger Terminal** and **↗ Pop Out** buttons.
- **Non-Freezing 5-Second Synapse Firing:** Running `locira recall`, external `locira mcp` tools, dock recalls, or clicking any neuron sends telemetry or a glowing electric bolt along its white-matter/collision path over `2s`, fades smoothly over `2s`, and **automatically resets back to `Brain Idle` after `5s`** without freezing the camera or requiring any button click ([view firing GIF](./assets/locira-memory-firing.gif) · [MP4](./assets/locira-memory-firing.mp4)).
- **2-Layer Drawer Tabs (`Simple` & `Advanced`) & Node Inspector:** **Simple** mode shows `Review` (`Proposals`, `Attention Pokes`, `Discoveries`), `Dream Lab` (with a plain-English Dream Explainer, active targets bar, `Dream Runs`, and `Live Sleep Log`), and `Settings` (`Dreaming`, `Sleep LLM`, `Privacy` with `// SECTION` dividers). Switching to **Advanced** (from the Settings dock) unlocks `Trainer` (direct in-place retraining), `Retrace` (`Recall Calls`, `Self-Model`, `Failure (SIM)`, `Optimizer`), `Manage` (`Brains & Projects`, `Merge`, `.ctxpack Plugins`, `Create Brain`, `Help Guide`), and advanced settings tabs (`Recall`, `Curiosity`, `Harnesses`, `Alerts`, `System`). Selecting any node opens a compact `30s` card that expands on click to show **Model Schema** and clickable **Cross-Memory Collisions**.

<p align="center">
  <img src="./assets/locira-ui-advanced-dreamlab.png" alt="Advanced Mode — Dream Lab & Collision Audit" width="49%" />
  <img src="./assets/locira-node-inspector-schema.png" alt="Node Inspector — Model Schema & Cross-Memory Collisions" width="49%" />
</p>

### Configuring the Sleep Consolidation Model & Auto Local Detection

Open **`Settings`** in the bottom dock → **`Sleep LLM`** tab (or open the right slide-out drawer **`Settings` -> `Sleep LLM`**, or edit `~/.locira/config.toml` under `[sleep]`):

- **Auto Local Model Detection (`⚡ Detect Local` / `Probe` / `Test`):** Available in Quick Dock Settings, Settings → Sleep LLM, Settings → Harnesses, Settings → System (Embeddings & Reranker), and Brain Trainer. Scans common local ports (`Switchgear :8899`, `Ollama :11434`, `8000`, `llama.cpp :8080/:8081`, `LM Studio :1234`, `Jan :1337`, `TabbyAPI/WebUI :5000`, `SGLang :30000`, `Infinity :7997`) plus configured loopback bases, fingerprints server API types, filters models by role (`chat` / `embed` / `rerank`), and runs live round-trip connection tests.
- **`switchgear`:** Local Switchgear OpenAI-compatible router (`http://127.0.0.1:8899/v1`).
- **`ollama`:** Local Ollama server (`http://127.0.0.1:11434/v1`, with native `/api/chat` fallback).
- **`openai_compatible`:** Local OpenAI-compatible endpoints (`llama-server`, vLLM, SGLang, LM Studio, llama.cpp).
- **`openai`:** OpenAI (`https://api.openai.com/v1`, reads `sleep.api_key` or `OPENAI_API_KEY`).
- **`anthropic`:** Anthropic Messages API (`https://api.anthropic.com`, reads `sleep.api_key` or `ANTHROPIC_API_KEY`).
- **`gemini`:** Google Gemini API (`https://generativelanguage.googleapis.com`, reads `sleep.api_key` or `GEMINI_API_KEY` / `GOOGLE_API_KEY`).
- **`openrouter`:** OpenRouter (`https://openrouter.ai/api/v1`, reads `sleep.api_key` or `OPENROUTER_API_KEY`).
- **`cpu_default`:** Zero-network deterministic CPU consolidation (also used automatically as a graceful fallback if a remote LLM is unreachable).

API keys support `env:VAR_NAME` indirection, are stored separately in `secrets.toml` (`0600`), and are never echoed in plaintext by `GET /v1/settings`. Any procedural lessons extracted by the Sleep Model strictly enter through the Mastery Gate as `candidate` (`1/3`).

### Persistent Save-as-Default Templates (`~/.locira/defaults/`)

- **`✓ Save as Default` (`POST /v1/settings/save-default`):** Snapshots your full non-identity config to `~/.locira/defaults/config.toml` (with literal keys scrubbed to `~/.locira/defaults/secrets.toml` at `0600`). Newly created brains and projects automatically inherit this template.
- **`↺ Load Saved Default` (`POST /v1/settings/reset` with `{"mode":"saved"}`):** Restores the active brain from `~/.locira/defaults/config.toml` without deleting the template.
- **`↺ Factory Reset` (`POST /v1/settings/reset` with `{"mode":"factory"}`):** Resets active settings back to Locira factory defaults while **preserving** your saved template in `~/.locira/defaults/config.toml`.
- **Brain Trainer Defaults (`GET/POST/DELETE /v1/trainer/defaults`):** Stores your preferred Trainer endpoint, model, sampling profile, cadence, and schedule in `~/.locira/defaults/trainer.json` (falling back to your saved loopback Sleep LLM config when unset).

For a full screenshot-illustrated walkthrough of every button, popover, and drawer tab, see the **[Visual Help Guide](./HELP_GUIDE.md)**.

---

## 7. Universal MCP & CLI Reference

### Connecting via MCP (`locira mcp --auto-init`) & Agent Auto-Installer

Use `scripts/install-agents.sh` (or `--list` / `--detected` / `--all` / `--agents ...`) to install Locira as the MCP memory provider across up to 11 standard AI tools:
- `claude-code` (`~/.claude.json`), `claude-desktop` (`~/.config/Claude/claude_desktop_config.json`), `cursor` (`~/.cursor/mcp.json`), `windsurf` (`~/.codeium/windsurf/mcp_config.json`), `codex` (`~/.codex/config.toml`), `gemini-cli` (`~/.gemini/settings.json`), `antigravity` (`~/.gemini/antigravity/mcp_config.json`), `opencode` (`~/.config/opencode/opencode.json`), `pi` (`~/.pi/agent/mcp.json`), `vscode` (`~/.config/Code/User/mcp.json`), `hermes` (`~/.hermes/config.yaml`).

When launched with `--auto-init`:
- If `.locira/` already exists in the current directory (or parent), it opens that project brain + `~/.locira/permanent/`.
- Otherwise, Locira walks up from `cwd` looking for `.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, or `go.mod` (stopping strictly before `$HOME` or `/`). If found, it automatically initializes `<project>/.locira/`; if not inside a project, it safely uses Permanent Brain only.

### Always-On Background Viewer & Start Scripts

- `./scripts/install-autostart.sh --enable`: Installs `~/.config/systemd/user/locira-ui.service` + `~/.config/autostart/locira-ui.desktop` (zero `sudo`). On startup, `locira ui` scans ports `8777..=8797` for the first free port and writes its active URL & telemetry endpoint to `~/.locira/ui-runtime.json`, which CLI/MCP commands read automatically.
- `./scripts/start-locira.sh --background --with-lab`: Starts both the 3D Living Brain UI and the HTML Learning Lab (`8788..=8808`). Use `--status` or `--stop` to check or stop cleanly.
- `./scripts/setup-locira.sh`: Interactive 4-tab Web Setup & Install GUI (`http://127.0.0.1:8789`, or `--cli` for headless terminal setup) for selecting agents, installing `SessionStart` poke hooks, configuring Sleep models, Curiosity/Dreaming & Attention executors, and running `locira doctor`.

Locira exposes `20` tools (`^[A-Za-z0-9_-]{1,64}$`) and `4` MCP resources (`locira://attention/pending`, `locira://sim/problems`, `locira://curiosity/discoveries`, `locira://self/profile`) over **stdio** or **Streamable HTTP** (`POST /mcp`):
- `locira_recall` — Query Permanent + Project brains and return a Research Brief (including due `attention_pokes`, matching `sim_context`, and bounded `self_context` omitted under small-model mode).
- `locira_remember` — Store a typed memory (`fact`, `decision`, `rule`, `preference`, `comet`, `warning`, `project_ref`) with optional `origin="self_researched"`, `sources`, `novelty_score`/`relevance_score`, and Attention deadline scanning.
- `locira_record_lesson` — Save a procedural lesson (`candidate` 1/3).
- `locira_report_outcome` — Report `success` / `failure` / `partial` (or `loved` / `flopped` discovery feedback) to advance Mastery Gate, lock in discoveries, evolve `locira_self` taste, or quarantine.
- `locira_supersede` — Replace an outdated memory while preserving bi-temporal history.
- `locira_link` — Add an associative edge between two memories.
- `locira_quarantine` — Quarantine or restore a memory.
- `locira_register_project` — Register a project summary in Permanent Brain.
- `locira_explain` — Return full Intern traces and score breakdowns.
- `locira_pack_export` — Export memories & graduated playbooks to `.ctxpack`.
- `locira_pokes_list` / `locira_poke_resolve` — Inspect and resolve/snooze Attention Layer pokes cross-agent.
- `locira_sim_open` / `locira_sim_attempt` / `locira_sim_verify` / `locira_sim_list` — Track root-cause SIM problems, pre-verification predictions, and model/domain provenance.
- `locira_rsi_status` — Inspect bounded 5-gate CRSI status and weight history.
- `locira_curiosity_seed` / `locira_discoveries_list` / `locira_discovery_verify` / `locira_self_profile` — Queue proactive curiosity research questions, inspect or empirically verify `self_researched` discoveries, and read Locira's emergent `locira_self` temperament/taste profile.

*(The Hermes plugin [`plugins/hermes/locira/__init__.py`](../plugins/hermes/locira/__init__.py) also exposes `memory_link` and `memory_poke_resolve`, passes `--home <target>` explicitly on CLI subprocess calls, lists `active`/`in_flight` pokes, and skips `[kanban]` sync and session distillation on isolated domain brains.)*

### Attention Layer ("Pokes"), Proactive Curiosity & Autonomous Dispatch

See [ARCHITECTURE.md](./ARCHITECTURE.md) for the full design. Quick CLI commands:
```bash
locira link <src_id> <dst_id> --rel relates_to --weight 0.8 [--permanent] [--home ~/.locira-<slug>]
locira poke scan
locira poke list   # includes active/in_flight pokes by default; pass --status open to narrow
locira poke dispatch --dry-run
locira poke resolve <id> --done [--home ~/.locira-<slug>]
locira curiosity enable
locira curiosity proactivity 0.65
locira curiosity seed "Why does white miso amplify caramelized onions?" --topic cooking/umami --permanent
locira curiosity scan
locira curiosity discoveries
locira curiosity status
locira self show
locira self temperament curious
locira self prune <id>
locira sim open --root-cause "Premature completion check" --session s1
locira sim attempt --problem-id 1 --what "Added test verification" --rationale "Verify pass" --predicted task_a --predicted task_b --model-id qwen4
locira sim verify --attempt-id 1 --fixed task_a --missed task_b --passed 1 --total 2 --accepted
locira doctor
```

---

## 8. Local Small-Model Evaluation (Harness + Model)

Always evaluate **Harness + Model (`tests/eval_small_model_learning.py`)** rather than standalone frozen prompts. Testing a small LLM standalone only measures its base weights; testing **Harness + Model** measures the closed-loop system:
1. **Baseline (Model Alone):** Small model answers trap tasks with zero memory.
2. **Trials 1 → 4 (Model + Locira):** On mistakes, Locira saves `candidate` lessons; on subsequent trials, Locira recalls relevant briefs before the model answers and records outcomes (`1/3 → 2/3 → 3/3`), graduating proven procedures to **Basal Ganglia / Permanent Brain**.

```bash
# 1. Interactive HTML Learning Lab Dashboard (4-pillar suite + standalone report export)
python3 tests/eval_small_model_learning.py --mode mock-http --serve --port 8788
# Open http://127.0.0.1:8788 — run mock tests or test live local OpenAI-compatible / OpenAI / Anthropic / Gemini models

# 2. Generate a standalone offline HTML report + JSON scorecard (zero server needed)
python3 tests/eval_small_model_learning.py --mode mock-http --html-out tests/learning_report.html --json-out tests/learning_scorecard.json

# 3. Run the 4-Pillar suite live against a local OpenAI-compatible endpoint
python3 tests/eval_small_model_learning.py \
  --mode live \
  --provider openai_compatible \
  --api-base http://127.0.0.1:8000/v1 \
  --model Qwen4-35B-A3B-Unbound \
  --html-out tests/learning_report.html
```

Pass `--ui-url http://127.0.0.1:8777` while `locira ui` is open to watch the 3D Living Brain fire and graduate lessons during the benchmark!

---

## 9. Architecture Trait Boundaries

`locira-core` isolates storage, inference, and auth behind traits in [`crates/locira-core/src/traits.rs`](../crates/locira-core/src/traits.rs) (`StorageBackend`, `InferenceProvider`, `AuthTenantPolicy`) so alternative storage or inference backends can be swapped cleanly without changing core recall logic.

---

## 10. Dream Lab, Collision Audit & `[dream]` Config

### CLI Commands
```bash
locira dream status
locira dream proposals [--status pending|approved|rejected|applied|all]
locira dream approve <id|--all>
locira dream reject <id|--all> [--kind <kind>]
locira dream apply-patch <id>
locira dream rollback <run_id> [--permanent]
```

### HTTP Endpoints
- `GET /v1/dream/runs` — list recent Dream Lab runs
- `POST /v1/dream/run-active` — run Dreaming/consolidation strictly on **Active Brains**
- `GET /v1/dream/proposals` — list staged proposals (`consolidate`, `supersede`, `demote_playbook`, `repo_patch`)
- `POST /v1/dream/proposals/{id}/approve` | `/reject` | `/apply-patch`
- `POST /v1/dream/proposals/reject-all` — bulk-reject pending proposals (optionally filtered by `kind`)
- `POST /v1/dream/runs/{id}/rollback` — single-transaction rollback of a Dream run (also marks that run's pending proposals `rejected`)
- `POST /v1/dream/audit-collisions` — trigger a revolving topic-cluster collision audit pass (supports `?scope=active_brains`)
- `GET / POST /v1/models/discover` | `POST /v1/models/probe` | `POST /v1/models/test` — auto-detect local model servers, fingerprint API types (`switchgear`, `ollama`, `llama.cpp`, `vllm`, `sglang`, `lmstudio`, `infinity`, cloud APIs), classify model roles (`chat` / `embed` / `rerank`), and run live chat/embed/rerank connection tests
- `GET / POST /v1/settings` | `POST /v1/settings/save-default` (optional `{"apply_to_all_brains":true}`) | `POST /v1/settings/reset` (`{"mode":"saved"|"factory"}`) — manage settings and persistent `~/.locira/defaults/config.toml` templates
- `GET / POST / DELETE /v1/trainer/defaults` — manage persistent server-side Brain Trainer defaults (`~/.locira/defaults/trainer.json`)
- `DELETE /v1/memory/{id}` (optional `?hard=true`) | `POST /v1/memory/{id}/restore` — multi-layer-safe soft delete (closing open attention items targeting deleted memories), Undo restore, and permanent hard erase
- `PUT /v1/brains/active` | `POST /v1/brains/{id}/active` — activate or deactivate brains so Dreaming and Auto-Sleep target Active Brains only
- `POST /v1/brains/merge` — merge multiple source brains into an existing or newly created target brain
- `DELETE /v1/brains/{id}?delete_files=true|false` — unregister a brain (keeping files) or permanently remove its directory
- `POST /v1/brains/{id}/guard` | `POST /v1/brains/{id}/scan-noise` — update per-brain system Contamination Guard settings and dry-run or clean system/harness noise
- `POST /v1/brains/{id}/rename` | `POST /v1/projects/{uid}/rename` — rename registered brains or project layers inline

### Sleep vs. Dream Lab (Plain-English Summary)
- **Sleep** runs consolidation (deduplicate near-identical memories, link related ideas, graduate 3/3 lessons) on **only the brain/layers you are currently viewing**.
- **Dream Lab** is Locira's safe multi-brain maintenance workshop: it runs **1. Sleep (Clean & Link) → 2. Conflict Check → 3. Review & Rollback** strictly across your **Active Brains** (skipping inactive brains). Protected/pinned/graduated edits are always staged in **Review → Proposals**, and every Dream run has 1-click **Rollback**.

### Web Viewer (`Simple` & `Advanced` Modes)
See the full screenshot-illustrated **[Visual Help Guide](./HELP_GUIDE.md)** for every button, dock icon, and tab.
- **Information-Only Top Bar & `10s` Returned Brief:** Minimal telemetry pill showing `Live` count, active brain, and `Brain Idle` / firing status (including the target brain name when incoming memories arrive); whenever a recall runs, a **Returned to LLM** brief card slides down for `10s` (pinnable & copyable).
- **Hover / Pin Left Legend Rail:** Toggle visibility of **Brain Shell**, **7 Interns**, **Boss**, all **7 Brain Regions**, **Solid** strings, **Collisions** isolation, and the **7 plain-English Connection Strings** (`Contradicts`, `Edge-Case Clash`, `Apples vs Oranges`, `Important Catch`, `Backs It Up`, `Cause & Updates`, `Related Ideas`).
- **12-Icon Bottom Quick-Access Dock (4 Workflow Groups):** Instant click-outside popovers with hover tooltips for **Brains & Data** (`Brains`, `Backup`), **Explore & View** (`Recall`, `Retrace`, `Filter`, `View`), **Sleep, Dream & Learning** (`Sleep`, `Dream` with 3-step explainer, Pending Proposals banner & Active-Brains-only controls, `Curiosity`, `Trainer`), and **System** (`Settings` with `⚡ Detect Local` & `★ Save Default`, `Panel`).
- **Right-Edge Slide-Out 2-Layer Drawer, `30s` Cards & Floating Workers:** Click-outside-closing drawer with **Simple** (`Review`, `Dream Lab`, `Settings`) and **Advanced** (`Trainer`, `Retrace`, `Manage` including `Merge`, plus 8 Settings sub-tabs with `// SECTION` dividers) modes, single-row primary tabs, dark thin scrollbars, compact click-to-expand `30s` memory/notification cards (with **Model Schema**, clickable **Cross-Memory Collisions**, undoable **Delete**, **Erase Permanently**, and target brain badges), draggable floating Curiosity worker cards with **⤢ Bigger Terminal** and **↗ Pop Out** controls, and non-freezing `2s` bolt + `2s` fade + `5s` automatic idle reset.

### `[dream]` Configuration (`config.toml`)
```toml
[dream]
enabled = true
sandbox_backend = "auto"            # "auto" | "bwrap" | "git_shared"
project_write_mode = "auto_untracked" # "ask" | "auto_untracked" | "auto"
max_consolidations_per_run = 15
collision_audit_enabled = true
collision_cluster_size = 10
max_inline_collision_tokens = 90
```

- **Rust-Enforced Guardrails:** `pinned` memories, `rule`/`preference`/`decision` items, `file_anchors`-attached notes, `Graduated` Basal Ganglia playbooks, and tracked project stores (under `auto_untracked` / `ask`) are never auto-overwritten by Dreaming; mutations are staged in `dream_proposals` until approved via `locira dream approve` or the **Review** tab, and Dream tool calls carry a scoped per-run `X-Locira-Dream-Token`.
