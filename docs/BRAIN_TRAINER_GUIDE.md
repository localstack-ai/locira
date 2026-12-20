# Locira Brain Trainer User Guide

Train specialized, portable **Locira Sub-Brain Plugins (`.ctxpack`)** completely separately from your Main Brain, then plug them into **`~/.locira`** whenever you want them active.

Each training cycle runs inside an isolated workspace (`trainer/brains/<topic>/`), uses **Hermes Agent** + **DuckDuckGo (`ddgs`) web search** + your local model (**`Qwen4-35B-A3B-Unbound`** at `max` reasoning by default), consolidates via full **`locira sleep`**, and exports an installable `.ctxpack` archive (`trainer/packs/<topic>.ctxpack`).

---

## Table of Contents
1. [How Standalone Training Works](#1-how-standalone-training-works)
2. [Quick Start: 3D Brain Viewer UI](#2-quick-start-3d-brain-viewer-ui)
3. [Quick Start: Command Line](#3-quick-start-command-line)
4. [Question-Driven Research & Research Styles (`exact` · `balanced` · `creative` · `frontier`)](#4-question-driven-research--research-styles-exact--balanced--creative--frontier)
5. [Curiosity Depth Modes (`practical` · `deep` · `unlimited`)](#5-curiosity-depth-modes-practical--deep--unlimited)
6. [Training Cadence & Playbook Graduation](#6-training-cadence--playbook-graduation)
7. [Pausing, Resuming & Changing Settings](#7-pausing-resuming--changing-settings)
8. [Adding a Trained Pack to Your Main Brain](#8-adding-a-trained-pack-to-your-main-brain)
9. [Creating Custom Topics & Curricula](#9-creating-custom-topics--curricula)
10. [Full CLI Reference](#10-full-cli-reference)
11. [Backups, Resets & Benchmarking](#11-backups-resets--benchmarking)
12. [Primary-Source Verification, Contradiction Supersession & Memory Hygiene (`v2.0.0`)](#12-primary-source-verification-contradiction-supersession--memory-hygiene-v200)
13. [Troubleshooting](#13-troubleshooting)

---

## 1. How Standalone Training Works

By default (**`auto_plug = false`**), the Brain Trainer runs **100% standalone**. While training runs overnight or in the background, your live Main Brain (`~/.locira`) is **never modified**—even harness errors are logged locally to `trainer/brains/<topic>/harness_errors.log`.

```mermaid
flowchart LR
    T["Curriculum or Curiosity Focus"] --> S["Hermes Study Cycle (Web Search + Max Reasoning)"]
    S --> SL["Locira Sleep + RSI Tuning + Poke Scan"]
    SL --> EX["Export Portable Pack (trainer/packs/topic.ctxpack)"]
    EX -. "Standalone Default (No Main Brain Writes)" .-> EX
    EX -->|"Optional: Click Add Pack or ./trainer/plug.sh"| MB["Main Brain (~/.locira/sub-brains/topic)"]
```

### Direct In-Place Retraining of Existing Brains
To expand or refine an **existing** brain (without spinning up an isolated empty copy under `trainer/brains/<topic>/`), attach the trainer directly to that brain via the **Brains** dock → **Retrain**, or pass `--target-locira-home <dir>` (and optional `--target-workspace <dir>`) on the CLI. All existing memories, playbooks, and graph links stay live in place so new study cycles verify against and build directly on top of what the brain already knows.

### Directory Layout

| Path | Role |
| :--- | :--- |
| [`trainer/brain_trainer.py`](../trainer/brain_trainer.py) | Main standalone orchestrator (curriculum scheduling, Hermes runner, sleep, export, plug-in) |
| [`trainer/arxiv_reader.py`](../trainer/arxiv_reader.py) | Primary-source arXiv Atom metadata, `/abs` fallback, and HTML/ar5iv equation & conclusion verifier |
| [`trainer/patch_emergent_spacetime_dbs.py`](../trainer/patch_emergent_spacetime_dbs.py) | Reference SQLite memory-audit & `items_fts` supersession patcher (`--trust-pack` workflow) |
| [`trainer/topics/`](../trainer/topics/) | Topic curriculum JSON presets (e.g., [`food.json`](../trainer/topics/food.json)) |
| `trainer/brains/<topic>/` | Isolated `locira_home`, `workspace/`, `hermes_home/`, `state.json`, `trainer.log`, `trainer.pid` |
| `trainer/packs/<topic>.ctxpack` | Portable compressed sub-brain plugin archive + `<topic>.meta.json` |
| `trainer/backups/` | Local snapshots/archives of prior trained brains |

---

## 2. Quick Start: 3D Brain Viewer UI

Open the **3D Living Brain Viewer** at **`http://127.0.0.1:8777`**:

1. Click **`Trainer`** in the bottom quick-access dock (or click **`Brains`** in the bottom dock → **`Retrain`** next to any existing brain for direct in-place retraining, or open the right slide-out drawer in **Advanced** mode → **`Trainer`**).
2. **Choose Mode / Topic:**
   - Pick **`✨ Ask a Research Question (Auto-Curriculum)…`**, enter your freeform research question (watch the auto-derived slug hint), and let the trainer survey the web, author its own curriculum, seed curiosity questions, and begin studying.
   - Or pick an existing preset (e.g., `food`, `world`), select an existing brain to retrain in place, or choose **`Custom Topic…`**.
3. **Select Research Style & Sampling:** Pick **`Research Style`** (`Auto`, `Exact`, `Balanced`, `Creative`, or `Frontier`)—or override **Temp**, **Top-P**, and **Sleep Temp** manually.
4. **Select Model:** Keep `Qwen4-35B-A3B-Unbound` (`http://127.0.0.1:8000/v1`) or click **`Fetch`** to load models served by your endpoint.
5. **Pick Curiosity Depth:** Leave on `Auto (Match Style / Topic)` or force `Practical`, `Deep`, or `Unlimited`.
6. **Configure Cadence:** Set **Study Minutes / Cycle** (`10`), **Max Turns** (`40`), **Cooldown** (`15s`), **Max Cycles** (`0` = run until stopped), and optional **Nightly Schedule** (e.g., `22:00-07:00`).
7. Keep **`Auto-Plug Every Cycle`** **unchecked** (default) to train completely separately (unless retraining an existing brain in place).
8. Click **`▶ Start Trainer`** and watch Phase-0 web scoping + study cycles live in the **Trainer Monitor** (`⤢ Expand`, `↗ Pop Out`, or `Copy`).
9. Click **`👁 View Live in 3D`** (or open **`Brains`** in the bottom dock and pick `🧪 <topic> (Training Live)`) to explore the trainer's live memories, regions, and connections in 3D while it trains without touching your Main Brain.
10. When satisfied, click **`⚡ Add Pack to Main Brain`** (`Sub-Brain Plugin` or `Merge Directly`)—no need to stop training first.

---

## 3. Quick Start: Command Line

```bash
# Start standalone Food training in the background (uses food.json's practical depth)
./trainer/train.sh food --daemon

# Check status, memory region counts, and recent log lines
./trainer/status.sh food

# Plug the trained sub-brain into your Main Brain (~/.locira) anytime
./trainer/plug.sh food

# Stop cleanly when done (finishes current step and saves state)
./trainer/stop.sh food
```

### Common Launch Examples

```bash
# Ask a freeform research question (Phase-0 web survey -> self-authored curriculum -> auto-seed -> train)
./trainer/train.sh --question "How might emergent spacetime and quantum entanglement explain dark energy?" --research-profile frontier --daemon

# Exact math/code research with tight sampling
./trainer/train.sh --question "Formal verification methods for distributed consensus" --research-profile exact --daemon

# Preview curriculum & plant initial seeds without starting the study loop yet
./trainer/train.sh --question "Why do biological and urban scaling laws differ?" --plan-only

# Nightly-only schedule (22:00 to 07:00 local time)
./trainer/train.sh food --schedule 22:00-07:00 --daemon

# Open-ended deep theory topic with unlimited curiosity depth
./trainer/train.sh "cosmology and quantum gravity" --curiosity-depth unlimited --daemon

# Short foreground test run (1 cycle, 4 minutes)
./trainer/train.sh food --study-minutes 4 --max-cycles 1
```

---

## 4. Question-Driven Research & Research Styles (`exact` · `balanced` · `creative` · `frontier`)

Instead of writing a curriculum JSON by hand, pass **`--question "..."`** (or select **`✨ Ask a Research Question`** in the UI):

1. **Phase 0 Live Web Survey:** Runs a focused `ddgs` web search pass (`run_phase0_web_survey`) to map core subfields, consensus anchors, active debates, and the best sampling regime.
2. **Self-Authored Curriculum:** Prompts your local LLM to write `trainer/topics/<slug>.json` with `8–14` structured modules, `15–30` recall tags, sampling settings, and `3–5` `initial_seeds`.
3. **Pinned Goal & Auto-Seeding:** Anchors the question as a pinned PFC goal (`locira remember --kind goal --pin`) and plants every `initial_seeds` item via `locira curiosity seed` + `locira poke scan` once per brain before Cycle #1 begins.

### Sampling Profiles (`hermes` + `locira sleep`)

Different domains benefit from different exploration temperatures (`custom_providers[].extra_body` in Hermes `config.yaml`, and `[sleep].temperature` in `locira_home/config.toml`):

| Style (`--research-profile`) | Study `temperature` | Study `top_p` | Study `top_k` | Sleep `temperature` | Default Depth | Best For |
| :--- | :---: | :---: | :---: | :---: | :--- | :--- |
| **`exact`** | `0.15` | `0.85` | `20` | `0.10` | `practical` | Math proofs, formal verification, safety rules, tight code/specs |
| **`balanced`** | `0.35` | `0.90` | `40` | `0.15` | `practical` | Applied crafts, cooking/dietetics, engineering playbooks |
| **`creative`** | `0.70` | `0.95` | `60` | `0.25` | `deep` | Cross-domain synthesis ("How the World Works"), design, systems thinking |
| **`frontier`** | `0.90` | `0.95` | `80` | `0.35` | `unlimited` | Cutting-edge theory, competing cosmological/physics hypotheses |
| **`auto`** *(default)* | *(from question/topic)* | *(from question/topic)* | *(from question/topic)* | *(from question/topic)* | *(from question/topic)* | Lets Phase-0 or topic JSON choose automatically |

Any explicit override (`--temperature`, `--top-p`, `--top-k`, `--sleep-temperature`, `--curiosity-depth`) always wins over presets.

---

## 5. Curiosity Depth Modes (`practical` · `deep` · `unlimited`)

Without a depth guard, autonomous curiosity can keep planting child questions down one microscopic tangent indefinitely (e.g., diving from searing a steak into polymer sorption isotherms). Choose the depth mode that matches your domain:

| Mode | Curiosity Selection | Topic-Overlap Guard | Prompt Seed Limit | Best For |
| :--- | :--- | :--- | :--- | :--- |
| **`practical`** *(default)* | Breadth-first (lowest overlap with last 8 cycles, oldest open ID first) | Skips any poke with `>= 0.30` token overlap against the last 3 curiosity cycles | **0 new seeds** on curiosity cycles (`1`-hop cap); practitioner-level seeds on module cycles; enforces `scope_guard` | Cooking, dietetics, fitness, business workflows, practical trades |
| **`deep`** | Breadth-first across last 8 curiosity cycles | Soft breadth preference (no hard `0.30` cutoff) | Up to **1** focused mechanistic follow-up inside `scope_guard` | Software systems, electronics/PCB, clinical medicine, applied ML |
| **`unlimited`** | Priority order (`pokes[0]`) | None | **1–2** recursive follow-up seeds per cycle, no scope ceiling | Physics, cosmology, pure mathematics, theoretical modeling |

---

## 6. Training Cadence & Playbook Graduation

1. **Pass 1 (Initial Coverage):** Alternates uncovered curriculum modules (odd cycles) with breadth-first curiosity gaps (even cycles) until every module in `trainer/topics/<slug>.json` is studied.
2. **Pass 2+ (Verification & Graduation Cadence):** Once all modules are covered, the trainer rotates in a `3`-cycle loop:
   - **`module_verify` (`cycle % 3 == 1`):** Revisits the least-verified module to fill missing tables/edge cases and cross-verifies existing `candidate` and `probationary` lessons (`memory_lesson_outcome`).
   - **`curiosity` (`cycle % 3 == 2`):** Researches the broadest eligible curiosity gap (falling back to `module_verify` if `practical` filtering finds nothing non-redundant).
   - **`synthesis` (`cycle % 3 == 0`):** Reviews weak spots and promotes proven multi-session playbooks through Locira's **Mastery Gate** into the **Basal Ganglia**.
3. **Stuck-Poke Protection:** Each curiosity poke is capped at `2` attempts (`poke_attempts` + `skipped_pokes` in `state.json`). Any poke that errors on resolve or hits `2` attempts is dead-lettered automatically so the trainer never stalls on one question.

---

## 7. Pausing, Resuming & Changing Settings

Stopping a trainer (`./trainer/stop.sh <topic>` or **■ Stop Trainer** in the UI) and starting it again later **always resumes right where you left off**.

### What Persists Automatically Across Restarts
Everything lives inside `trainer/brains/<topic>/`:
- **Memory & Playbook Stores (`workspace/.locira/` and `locira_home/`):** Every fact, warning, candidate/probationary lesson, graduated Basal Ganglia playbook, and associative graph link.
- **Scheduler State (`state.json`):** Completed cycle count (`cycle`), `covered_modules`, `module_pass_counts`, `poke_attempts`, `skipped_pokes`, `recent_curiosity_texts`, and cycle history.

### Stopping Mid-Cycle vs. Between Cycles
- **Graceful stop (`SIGTERM`):** `stop.sh` and **■ Stop Trainer** send `SIGTERM`. If Hermes is in the middle of studying, it terminates cleanly, runs one final `locira sleep` + `.ctxpack` export if appropriate, or exits safely.
- **No lost research:** Any `memory_remember` or `memory_lesson_add` call Hermes already executed before stopping is written immediately to SQLite/JSONL. On the next start, the trainer picks up cleanly with the next cycle number without repeating already-covered curriculum modules.

### Changing Settings Between Runs
You can stop at any point, adjust settings—such as `--model`, `--reasoning`, `--curiosity-depth`, `--study-minutes`, `--schedule`, or edits to `trainer/topics/<slug>.json` (`curiosity_depth`, `scope_guard`, new modules, or extra trigger `tags`)—and start again. All accumulated memories and module counts stay intact.

> [!NOTE]
> The only way training starts fresh from Cycle #1 is if you explicitly delete `trainer/brains/<topic>/` (see [Resets](#reset-a-topic-for-a-clean-pass)).

---

## 8. Adding a Trained Pack to Your Main Brain

When your standalone trainer has built a `.ctxpack` you want to use:

| Action | Sub-Brain Plugin (`sub-brain`, recommended) | Direct Merge (`merge`) |
| :--- | :--- | :--- |
| **CLI** | `./trainer/plug.sh food` | `./trainer/plug.sh food merge` |
| **Raw `locira`** | `locira pack install trainer/packs/food.ctxpack --mode sub-brain --trust-pack` | `locira pack install trainer/packs/food.ctxpack --mode merge --trust-pack` |
| **UI** | Select `Sub-Brain Plugin` → **⚡ Add Pack to Main Brain** | Select `Merge Directly` → **⚡ Add Pack to Main Brain** |

- **`sub-brain`:** Installs into `~/.locira/sub-brains/<slug>` and registers summary + trigger tags in Main Brain. Recalls summon it automatically via **lexical tag matching** *or* **`bge-small` semantic similarity** (`>= 0.56`), and unrelated Permanent Brain items (`rerank < 0.05`) are suppressed during domain queries.
- **Upgrades on re-plug:** Exporting overlays live SQLite `brain_region` and `lessons` state (`graduated`, `success_count`, `distinct_sessions`), and re-installing with `--trust-pack` upgrades previously imported `candidate` playbooks in place into **`basal_ganglia` (`graduated`)** without creating duplicates.
- **Inspect or retune tags anytime:**

```bash
locira pack inspect trainer/packs/food.ctxpack
locira projects tag food food cooking nutrition protein "weight loss" chicken poultry pasteurization
```

---

## 9. Creating Custom Topics & Curricula

### Option A: Auto-Generate with Your Local Model
Pass any new topic name to `train.sh` or pick **`Custom Topic…`** in the UI:

```bash
./trainer/train.sh "sourdough baking" --curiosity-depth practical --daemon
```

On first run, Qwen4 automatically generates `trainer/topics/sourdough-baking.json` with a persona, tags, and structured modules.

### Option B: Hand-Author `trainer/topics/<slug>.json`
For full control over `curiosity_depth`, `scope_guard`, tags, and module goals:

```json
{
  "slug": "cosmology",
  "name": "Cosmology & Fundamental Physics",
  "persona": "Theoretical physicist and astrophysicist synthesizing empirical observations and mathematical models.",
  "summary": "Cosmology, general relativity, dark matter/energy, and quantum field foundations.",
  "curiosity_depth": "unlimited",
  "scope_guard": "",
  "tags": ["cosmology", "physics", "relativity", "quantum", "universe", "astrophysics"],
  "modules": [
    {
      "id": "m01_gr_flrw",
      "title": "General Relativity & FLRW Metric Foundations",
      "topic": "cosmology/relativity",
      "goal": "Research Friedmann equations, curvature parameters, cosmological constant, and observational constraints."
    }
  ]
}
```

> [!TIP]
> You can edit `curiosity_depth`, `scope_guard`, `tags`, or add modules in `trainer/topics/<slug>.json`, then stop and restart the daemon—your `state.json` and already-trained brain stay intact.

---

## 10. Full CLI Reference

Run via `./trainer/train.sh [TOPIC] [OPTIONS]` (or `python3 trainer/brain_trainer.py ...`):

| Flag | Default | Description |
| :--- | :--- | :--- |
| `topic` / `--topic` | `food` *(or derived from `--question`)* | Topic slug, preset name, or path to a custom `.json` topic file |
| `--question` | *(blank)* | Freeform research question: runs Phase-0 web survey, writes curriculum JSON, seeds initial curiosity, and trains |
| `--research-profile` | `auto` | Sampling/rigor preset: `auto`, `exact`, `balanced`, `creative`, or `frontier` |
| `--temperature` | *(from profile/topic)* | Override study LLM `temperature` (`0.0–2.0`) |
| `--top-p` | *(from profile/topic)* | Override study LLM `top_p` (`0.05–1.0`) |
| `--top-k` | *(from profile/topic)* | Override study LLM `top_k` token cap (`0` = server default, `1–500`) |
| `--sleep-temperature` | *(from profile/topic)* | Override Locira Sleep LLM `temperature` (`0.0–1.5`) |
| `--rebuild-curriculum` | `False` | Force Phase-0 to regenerate `trainer/topics/<slug>.json` even if it already exists |
| `--plan-only` | `False` | Run Phase-0 curriculum authoring + initial seeding and exit without studying |
| `--model` | `Qwen4-35B-A3B-Unbound` | Local OpenAI-compatible model ID |
| `--endpoint` | `http://127.0.0.1:8000/v1` | OpenAI-compatible inference server URL |
| `--reasoning` | `max` | Hermes reasoning effort (`max`, `xhigh`, `high`, `medium`, `low`, `minimal`, `none`) |
| `--curiosity-depth` | Topic JSON or `practical` | `practical`, `deep`, or `unlimited` |
| `--study-minutes` | `10` | Study budget per cycle in minutes before `locira sleep` |
| `--max-turns` | `40` | Maximum Hermes turns per study cycle |
| `--cooldown-secs` | `15` | Pause in seconds after Sleep + Export before next cycle |
| `--max-cycles` | `0` | Stop after N cycles (`0` = run until stopped) |
| `--schedule` | *(blank)* | Optional local `HH:MM-HH:MM` window (e.g., `22:00-07:00`) |
| `--plug-mode` | `sub-brain` | Main Brain integration mode (`sub-brain` or `merge`) |
| `--auto-plug` | `False` | Also sync `.ctxpack` into Main Brain after every sleep cycle |
| `--no-auto-plug` | `True` (default) | Explicitly train standalone without modifying Main Brain |
| `--plug-only` | `False` | Install already-trained `trainer/packs/<topic>.ctxpack` into Main Brain and exit |
| `--main-locira-home` | `~/.locira` | Target Main Brain directory for `--plug-only` / `--auto-plug` |
| `--target-locira-home` | *(blank)* | Attach in-place retraining directly to an existing brain's `LOCIRA_HOME` directory |
| `--target-workspace` | *(blank)* | Optional workspace root for in-place retraining (omit for standalone/profile brains) |
| `--daemon` | `False` | Detach in background and write `trainer.pid` |

---

## 11. Backups, Resets & Benchmarking

### Back Up a Trained Brain
Always archive both the portable pack and the working trainer state before resetting:

```bash
mkdir -p trainer/backups/food_snapshot
cp trainer/packs/food.ctxpack trainer/packs/food.meta.json trainer/backups/food_snapshot/
tar -czf trainer/backups/food_snapshot/trainer_brain_food.tar.gz -C trainer/brains food
```

### Reset a Topic for a Clean Pass
```bash
./trainer/stop.sh food
rm -rf trainer/brains/food trainer/packs/food.ctxpack trainer/packs/food.meta.json
# Also remove installed Main Brain copy if you previously plugged it in:
rm -rf ~/.locira/sub-brains/food
# If locira-ui is running and had the old DB open, restart it to clear cached file handles:
systemctl --user restart locira-ui.service
```

### Closed-Book A/B Evaluation
To measure whether your trained sub-brain genuinely beats the bare base model on independent closed-book questions, inspect and run the reproducible harness in [`benchmarks/food_brain_ab_eval.py`](../benchmarks/food_brain_ab_eval.py) (see [`benchmarks/FOOD_BRAIN_RESULTS.md`](../benchmarks/FOOD_BRAIN_RESULTS.md)).

---

## 12. Primary-Source Verification, Contradiction Supersession & Memory Hygiene (`v2.0.0`)

- **Primary-Source arXiv Verification (`trainer/arxiv_reader.py`):** Beyond 200-char web snippets, frontier/scientific training runs can verify full author lists, abstracts, MathML governing equations, and conclusion sections directly via `export.arxiv.org` Atom XML (with automatic `https://arxiv.org/abs/<id>` fallback) plus `arxiv.org/html/<id>` / `ar5iv`:
  ```bash
  python3 trainer/arxiv_reader.py hep-th/0701199
  python3 trainer/arxiv_reader.py 2509.02945 --json
  ```
- **Contradiction-Driven Playbook Supersession, Anti-Scalar-Flattening & Sleep Collision Auditing:** Both `build_study_prompt` (`trainer/brain_trainer.py`) and `sleep_llm.rs` enforce safeguards against stale Basal Ganglia ossification:
  1. When primary sources refute a Candidate, Probationary, or Graduated playbook's attribution, cutoff/equation, derivative sign, or paper verdict, agents report `memory_lesson_outcome(..., outcome="failure")` (`--failure`) and save a corrected replacement rather than appending caveats beneath a stale pinned rule.
  2. Evolving physical or mathematical laws must preserve `{primary_citation, attribution_scope, ir_cutoff_or_domain_assumptions, uv_cutoff_or_free_parameters, governing_equation, parameterization, snapshot_and_derivative_tuple, dimensionality_caveat, limiting_cases, taxonomy_class}` inside `model_schema` rather than flattening dynamics into a bare constant scalar.
  3. Every sleep cycle runs Locira's **revolving cross-chunk collision audit** automatically (`meta.collision_audit_cursor` + cross-topic singleton pooling) to link conflicting assumptions via `contradicts`, `collides_at_limit`, `incompatible_parameterization`, and `caveat_for` edges while staging protected-node mutations safely in `dream_proposals`.
- **Multimodal Study Media Ingestion:** During study cycles, when authoritative diagrams, figures, PDFs, audio, or videos add concrete value, the trainer prompt guides agents to stage them under `.locira/media_staging/` and index them into the brain (`locira ingest <path> --topic "<slug>"` captures images, documents, audio, and video locally via `locira-media`).
- **Active Items vs. Exported `.ctxpack` Count:** Why can `Active items` (e.g., `755`) exceed exported `.ctxpack` items (`664`)? `export_items_jsonl` intentionally exports portable live knowledge (`memories.jsonl` + `permanent.jsonl` merged) while excluding rows marked `deleted_at IS NOT NULL`, `freshness = 'superseded'`, `valid_until IS NOT NULL`, `tier = 'archived'`, or `tier = 'decaying'`.
- **Domain Namespace Isolation & Output Sanitization:** Both `researcher.rs` and the Hermes plugin (`<locira_output_rules>`) prevent unrelated Permanent Brain formatting/branding `Preference` items from leaking into scientific domain queries and strip internal `#<digits>` memory/poke/lesson IDs from co-packed `[Schema Constraints]` / `[Active Cross-Memory Collisions]` and user-facing synthesis.
- **Direct SQLite Audit Patching:** Because `items_fts` is a standalone FTS5 virtual table and Locira uses `tier IN ('core', 'active', 'decaying', 'archived')`, `compression IN ('L0', 'L1', 'L2')`, and `decay_score = 0.0` (fresh) to `1.0` (decayed), always checkpoint WAL + back up `.db` files first, update `items_fts` explicitly when patching offline DBs, and finish with `locira reindex` and `locira pack export`.

- **Saving Trainer Defaults (`~/.locira/defaults/trainer.json`):** Inside the 3D Viewer's **Trainer** tab, click **★ Save Default** (or **★ Save Trainer Config as Default** under **Advanced Settings**) to persist your endpoint, model, research style, sampling settings (`temperature`, `top_p`, `top_k`, `sleep_temperature`), cadence, and schedule server-side via `POST /v1/trainer/defaults`. Use **↺ Load Saved Default** (`GET /v1/trainer/defaults`) or **↺ Reset Trainer Defaults** (`DELETE /v1/trainer/defaults`) anytime. If no `trainer.json` exists yet, `endpoint` and `model` automatically pre-populate from your saved loopback Sleep LLM config.
- **Auto Local Model Detection:** Click **⚡ Detect Local**, **Probe**, or **Test Model** directly inside Brain Trainer to scan local LLM servers (`Switchgear`, `Ollama`, `llama.cpp`, `vLLM`, `LM Studio`, `SGLang`, etc.), auto-fill served chat models, and run a live connectivity test before starting a study run.

---

## 13. Troubleshooting

- **3D Viewer shows old item counts after resetting `~/.locira/sub-brains/<topic>`:** The running `locira-ui` process holds the unlinked SQLite inode open. Run `systemctl --user restart locira-ui.service` (then refresh the browser).
- **Local model hangs during study:** Verify your `--model` ID matches the active route on your local gateway (for example, `Qwen4-35B-A3B-Unbound` at `http://127.0.0.1:8000/v1`, rather than a stalled alias).
- **Where did Hermes tool errors go in standalone mode?** Check `trainer/brains/<topic>/harness_errors.log`. Novel non-transient failures are logged locally there while standalone, and only written to Main Permanent Brain if `--auto-plug` is active.
- **`0` graduated playbooks in Main Brain after plugging in:** Ensure you installed with `--trust-pack` (default for `./trainer/plug.sh` and the UI button). Untrusted third-party packs intentionally cap `graduated` lessons at `probationary`.
