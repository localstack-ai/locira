# Locira 3D Living Brain — Visual Help Guide

A plain-English walkthrough of every button, dock icon, popover, drawer tab, and workflow in Locira's **3D Living Brain Viewer** (`./scripts/open-viewer.sh` or `locira ui`).

> **Looking for CLI / MCP / Architecture docs?** See [README.md](../README.md), [GUIDE.md](./GUIDE.md), [BRAIN_TRAINER_GUIDE.md](./BRAIN_TRAINER_GUIDE.md), and [ARCHITECTURE.md](./ARCHITECTURE.md).

---

## Table of Contents
1. [Quick Tour: Top Bar, 3D Controls & Left Legend Rail](#1-quick-tour-top-bar-3d-controls--left-legend-rail)
2. [Bottom Quick-Access Dock (All 12 Buttons)](#2-bottom-quick-access-dock-all-12-buttons)
3. [Sleep vs. Dream Lab — Explained Simply](#3-sleep-vs-dream-lab--explained-simply)
4. [Review Inbox (Proposals, Attention Pokes & Discoveries)](#4-review-inbox-proposals-attention-pokes--discoveries)
5. [Auto Local Model Detection, Selection & Testing](#5-auto-local-model-detection-selection--testing)
6. [Saving Your Config as Default](#6-saving-your-config-as-default)
7. [Node Inspector & Deleting / Restoring Memories](#7-node-inspector--deleting--restoring-memories)
8. [Brain Trainer](#8-brain-trainer)
9. [Retrace & Diagnostics (Advanced)](#9-retrace--diagnostics-advanced)
10. [Manage Brains (Active Scope, Noise Guard, Merge, Packs & Create)](#10-manage-brains-active-scope-noise-guard-merge-packs--create)

---

## 1. Quick Tour: Top Bar, 3D Controls & Left Legend Rail

<p align="center">
  <img src="./assets/help/help-01-overview.png" alt="Locira 3D Living Brain Overview" width="100%" />
</p>

### Top Status Pill (Information Only)
- **Live Indicator (`Locira · Live · N`):** Shows live connection status and active neuron count in the current view.
- **Active Brain Summary:** Displays which brain and layer(s) are loaded (e.g., `Personal · Permanent (996m / 4599e)`). *(Note: the top bar shows live loaded nodes, while **Review** and **Manage** count total indexed memories including archived/hidden metadata rows.)*
- **Firing State Chip (`Brain Idle`):** Flashes live status during Recall waves, Retrace flights, Curiosity scans, incoming memory writes (showing the target brain name), and Sleep/Dream consolidation — then automatically resets back to `Brain Idle` after 5 seconds.
- **`10s` Returned to LLM Brief Card:** Whenever an AI tool or the Recall dock queries Locira, the exact brief sent to the model slides down briefly from the top so you can inspect, pin, or copy it.

### 3D Controls
- **Left-drag:** Orbit around the brain.
- **Right-drag / middle-drag:** Pan.
- **Scroll:** Zoom in/out toward cursor.
- **Click any neuron:** Opens the **Node Inspector** on the left and fires a 2-second electric bolt along its connections (fades in 2s, resets calmly at 5s without locking the camera).

### Left-Edge Legend Rail

<p align="center">
  <img src="./assets/help/help-02-legend.png" alt="Pinned Left Legend Rail" width="100%" />
</p>

Hover over the vertical **`LEGEND`** rail along the left edge (or click **`Pin`** to keep it open) to filter what appears in 3D:
- **Top Toggles:** `Solid` (thick signal tubes vs. thin lines), `All On` (restore all regions & strings), and `Collisions` (isolate warning/conflict edges only).
- **3D Scene Layers:** Toggle **Brain Shell**, **Interns** (the 7 specialist figures), and **Boss (Lead)** (Prefrontal Cortex coordinator).
- **Brain Regions:** Toggle any of the 7 anatomical regions individually with live node counts:
  - **Prefrontal Cortex** (focus, rules, preferences, goals)
  - **Hippocampus** (recent episodes & associative recall)
  - **Neocortex** (consolidated long-term facts)
  - **Basal Ganglia** (proven habits that cleared the 3-win Mastery Gate)
  - **Occipital Lobe** (images, screenshots, diagrams, video)
  - **Temporal Lobe** (audio transcripts, documents, papers, file anchors)
  - **Amygdala** (quarantined warnings & failure traps)
- **Connection Strings (Plain-English Edges):** Click any edge type to show/hide it:
  - `Contradicts` (Red) · `Edge-Case Clash` (Orange) · `Apples vs Oranges` (Pink) · `Important Catch` (Purple) · `Backs It Up` (Green) · `Cause & Updates` (Blue) · `Related Ideas` (Gray).

---

## 2. Bottom Quick-Access Dock (All 12 Buttons)

The bottom dock organizes every everyday control into **4 workflow groups**:

| Group | Button | What It Opens / Does |
| :--- | :--- | :--- |
| **Brains & Data** | **Brains** | Switch between registered brains, flip **ON/OFF** Active Dream scope, toggle Permanent/Project layers, rename, clean noise, merge, delete, or jump to Create/Manage. |
| | **Backup** | Download a verified `.tar.gz` backup, restore a backup, export a `.ctxpack`, **✓ Save as Default**, **↺ Load Saved Default**, or **↺ Factory Reset**. |
| **Explore & View** | **Recall** | Instant live search across loaded neurons (with quick delete buttons), press **Enter** / **Fire Recall to LLM** to send a query and trigger 3D synapse bolts, replay the last trace, or open the last brief. |
| | **Retrace** | Quick list of recent Recall flights — click **Ride** to fly the 3D camera node-by-node, **Bolt** to pulse connections, or open all calls. |
| | **Filter** | Filter neurons by type (`Playbooks`, `Deadlines`, `Pinned`), `Collisions Only`, privacy mode, or bi-temporal **Time Travel (`As Of` date)**. |
| | **View** | Layout switch, Reset View, Auto-Rotate, Zoom, Labels, Interns, Record video, and Meta Quest 3 **VR / Mixed Reality**. |
| **Sleep, Dream & Learning** | **Sleep** | Run consolidation on **only the currently viewed brain/layers** (or Sleep All Projects), check conflicts on Active Brains, open **Live Sleep Log** or **Dream Lab**, and toggle Auto Dreaming / Collision Audit. |
| | **Dream** | See pending Dream proposal count (amber badge), Active Dream Targets, run **✦ Dream Active Brains**, **Check Conflicts (Active)**, **Approve / Reject / Reject All** inline, or open **Full Dream Lab →**. |
| | **Curiosity** | Type an optional research question, click **✦ Run Curiosity Cycle** (launches a draggable floating worker card with live logs), browse **Discoveries**, or toggle proactive Curiosity. |
| | **Trainer** | Quick glance at standalone & in-place Brain Trainer workspaces, or jump straight into the full **Trainer** tab. |
| **System** | **Settings** | Switch **Simple** vs. **Advanced** mode, run **⚡ Detect Local**, pick a detected server & model, **Probe**, **Save Sleep**, **★ Save Default**, **Test LLM**, or open full **Settings →**. |
| | **Panel** | Toggle the right-edge slide-out Control Panel drawer (`Review`, `Dream Lab`, `Settings`, plus Advanced `Trainer`, `Retrace`, and `Manage`). Clicking outside the drawer closes it automatically. |

<p align="center">
  <img src="./assets/help/help-03-dock-brains.png" alt="Brains and Active Layers Dock Popover" width="49%" />
  <img src="./assets/help/help-04-dock-recall.png" alt="Recall Search Dock Popover" width="49%" />
</p>

<p align="center"><em>Left: <strong>Brains &amp; Active Layers</strong> popover (switch brains, flip Active Dream ON/OFF, toggle layers). Right: <strong>Recall</strong> popover showing live search hits with quick undoable trash buttons and recent recalls.</em></p>

---

## 3. Sleep vs. Dream Lab — Explained Simply

<p align="center">
  <img src="./assets/help/help-05-dock-sleep-dream.png" alt="Dream Dock Popover" width="49%" />
  <img src="./assets/help/help-07-dreamlab.png" alt="Dream Lab Drawer" width="49%" />
</p>

Users often ask: **what is the difference between Sleep and Dream?**

| Feature | **Sleep** (Bottom Dock `Sleep`) | **Dream Lab** (`Dream` Dock & `Dream Lab` Tab) |
| :--- | :--- | :--- |
| **Which brains it touches** | **Only the brain/layers you are currently viewing** (or all project layers in the current brain via `Sleep All Projects`). | **All Active Brains** (brains marked **Active** in **Manage → Brains & Projects**; inactive brains are skipped completely). |
| **What it does** | Merges near-duplicate memories, links related ideas, extracts atomic facts/lessons, and promotes 3/3 verified lessons to Basal Ganglia. | Runs the full **3-step safe maintenance pipeline**: **1. Sleep (Clean & Link) → 2. Conflict Check → 3. Review & Rollback**. |
| **Safety guardrails** | Never silently overwrites pinned rules or graduated playbooks. | Protected edits (`pinned`, `rule`, `preference`, `decision`, `file_anchors`, `Graduated` playbooks, and repo patches) are always diverted to **Review → Proposals** for your approval. |
| **Undo / History** | Logs output to **Live Sleep Log**. | Tracks every run in **Dream Runs & Rollback** with status pills (`Completed`, `Running`, `Interrupted / Stale`, `Rolled Back`), automatic edit summary, and 1-click **Rollback Run** (which restores merged parents and rejects pending proposals from that run). |

### Reading the Dream Lab Tab
1. **3-Step Explainer Card:** Visualizes `1. Sleep (Clean & Link) → 2. Conflict Check → 3. Review & Rollback` alongside the exact `Sleep vs. Dream` rule and your green **Active Dream Targets** badge (e.g., `Active Dream Targets (1): Personal · 16 inactive skipped`).
2. **Pending Proposals Banner:** Appears in warm amber whenever staged edits await your decision, with a direct **`Review Proposals →`** button.
3. **Dream Runs & Rollback:** Each run card explains what happened (`Scanned · 0 automatic edits (protected items staged as Proposals)` or `N automatic edit(s) applied`), flags any older stuck run as `Interrupted / Stale`, and asks for confirmation before executing **`Rollback Run`**.
4. **Live Sleep Log Sub-Tab:** Shows streaming output during a pass. When idle, it displays quick launch buttons (`✦ Dream Active Brains`, `🌙 Sleep Current Brain`, `↻ Check Latest Log`) so you can start or inspect the latest log from one place.

---

## 4. Review Inbox (Proposals, Attention Pokes & Discoveries)

<p align="center">
  <img src="./assets/help/help-08-review.png" alt="Review Tab — Proposals" width="100%" />
</p>

The **`Review`** tab collects everything waiting for human judgment across three sub-tabs:
- **Proposals:** Shows memory stats (`MEMORIES`, `TRACTS`, `GRADUATED`, `CANDIDATES`, `HOT / WARM / COLD` bars) and staged Dream Lab proposals (`consolidate`, `supersede`, `demote_playbook`, `repo_patch`). Click **Approve** / **Apply Patch**, **Reject**, or **Reject All**.
- **Attention Pokes:** Lists due reminders, changed file anchors, 2/3 probationary lessons, and stalled items. Each poke can be dispatched to your configured harness, snoozed, inspected with live terminal logs, or resolved.
- **Discoveries:** Shows self-researched findings from **Proactive Curiosity**. Each card renders inside a scrollable box so **✓ Verify**, **✕ Debunk**, and **🗑 Delete** stay immediately visible below the discovery text. You can also seed a new curiosity question directly at the top.

---

## 5. Auto Local Model Detection, Selection & Testing

<p align="center">
  <img src="./assets/help/help-06-dock-settings.png" alt="Quick Settings Popover with Switchgear Auto-Detection" width="49%" />
  <img src="./assets/help/help-09-settings-sleep.png" alt="Full Settings — Sleep LLM and Balanced 2-Row Footer" width="49%" />
</p>

Anywhere you can configure a model in Locira — **Quick Dock → Settings**, **Settings → Sleep LLM**, **Settings → Harnesses**, **Settings → System (Embeddings & Reranker)**, and **Brain Trainer** — you have unified auto-detection controls:

1. **⚡ Detect Local:** Concurrently scans common local ports (`Switchgear :8899`, `Ollama :11434`, `:8000`, `llama.cpp :8080/:8081`, `LM Studio :1234`, `Jan :1337`, `TabbyAPI/WebUI :5000`, `SGLang :30000`, `Infinity :7997`) plus any custom loopback endpoint you typed, skipping Locira itself and bypassing host proxies on loopback.
2. **API-Type Fingerprinting Badge:** Shows the detected server kind and wire protocol (e.g., `switchgear · openai_compatible`, `ollama · ollama_openai_compatible`, `llama.cpp`, `vllm`, `sglang`, `lmstudio`, `infinity`, `anthropic`, `gemini`).
3. **Probe:** Paste any custom local or remote URL and click **Probe** to fingerprint its API type and fetch its served model list.
4. **Role-Filtered Model Dropdowns:** Chat pickers automatically filter out embedding/reranker models when chat models are present (so `bge-m3-vllm` stays out of chat dropdowns), and Harness pickers include the full server host:port label so identical model IDs served on `:8899` vs `:8000` are clearly distinguished.
5. **Live Test (`Test LLM` / `Test Model` / `Test Embed` / `Test Rerank`):** Sends a real tiny round-trip request and reports latency + a verified sample (`Connected ✓ [switchgear · openai_compatible] ... in 12ms`).

*API keys are stored separately in `secrets.toml` (`0600`) or resolved via `env:VAR_NAME` — never leaked into `config.toml` or HTTP responses.*

---

## 6. Saving Your Config as Default

Locira supports **persistent user-default templates** stored outside any single project, so your preferred setup survives factory resets and automatically seeds new brains:

| Button | Where It Lives | What It Does |
| :--- | :--- | :--- |
| **✓ Save as Default** *(or `★ Save Default`)* | Settings footer, Settings → Sleep LLM, Quick Dock → Settings, Quick Dock → Backup | Saves your full non-identity config to **`~/.locira/defaults/config.toml`** (literal API keys go to `~/.locira/defaults/secrets.toml` at `0600`). New brains and projects inherit it automatically. |
| **↺ Load Saved Default** | Settings footer, Quick Dock → Backup *(shown when a saved template exists)* | Restores the active brain from `~/.locira/defaults/config.toml` **without** erasing the saved template. |
| **↺ Factory Reset** | Settings footer, Quick Dock → Backup | Resets the active brain and `~/.locira/config.toml` back to Locira factory defaults while **preserving** your saved template in `~/.locira/defaults/config.toml`. |
| **★ Save Trainer Config as Default** *(or `★ Save Default`)* | Brain Trainer quick bar & Advanced Settings | Saves your Trainer endpoint, model, style, sampling settings (`temperature`, `top_p`, `top_k`, `sleep_temperature`), cadence, and schedule to **`~/.locira/defaults/trainer.json`**. Also offers **↺ Load Saved Default** and **↺ Reset Trainer Defaults**. |

---

## 7. Node Inspector & Deleting / Restoring Memories

<p align="center">
  <img src="./assets/help/help-12-inspector.png" alt="Expanded Node Inspector" width="100%" />
</p>

Click any neuron in 3D (or any hit in **Recall** / **Retrace**) to open the **Node Inspector** on the left:
- **Compact Card (30s auto-hide):** Shows region, kind, title, short preview, quick trash icon (`🗑`), and close (`×`). Click the card body to expand.
- **Expanded Inspector:**
  - Displays full metadata (**Identifier**, **Brain Region**, **Trust Score**, **Mastery Gate**), **Last Recall Score Breakdown**, expandable **Model Schema**, and clickable **Cross-Memory Collisions** (with plain-English labels for every conflict relationship).
  - **Feedback buttons:** `✓ Mark Successful` / `× Mark Failed` feed the Mastery Gate; `↻ Retrace Memory` replays recall paths that included this node.
  - **Two Safe Delete Options (available across Recall hits, Retrace stops, Discoveries, toasts, and Inspector):**
    - **`🗑 Delete (Undoable)`** *(or quick trash icon when compact/in lists)*: Immediately removes the memory from recall and the 3D brain (multi-layer safe across Permanent + Project stores and closes any open Attention poke pointing to it) and pops a toast with an **Undo** button (`POST /v1/memory/{id}/restore`).
    - **`✕ Erase Permanently`**: Hard-deletes the memory row, FTS entry, vectors, edges, and thumbnail with a confirmation prompt (cannot be undone).

---

## 8. Brain Trainer

<p align="center">
  <img src="./assets/help/help-10-trainer.png" alt="Brain Trainer Tab" width="100%" />
</p>

Switch to **Advanced** mode (via Quick Dock → **Settings**) to unlock the **`Trainer`** tab:
- **Active Status Card:** Shows running/stopped state, active topic/brain, transport buttons (`▶ Start`, `■ Stop`, `👁 3D`, `⚡ Add Pack`, `↻`), and a full-width model bar (`model @ endpoint`) with **`⚡ Detect Local`**, **`Test Model`**, and **`★ Save Default`**.
- **✨ New Brain:** Give it a name (optional), describe what it should learn (a topic or open research question), pick a **Style** (`Exact`, `Balanced`, `Creative`, `Frontier`), optionally drop starter seed questions, and click **`▶ Start Training`** (or **`🌱 Seed & Plan Only`**).
- **🧠 Existing:** Monitor or switch between trainer workspaces, drop a quick curiosity seed, or **Retrain Existing Brain In-Place** without cloning.
- **⚙ Advanced Settings:** Fine-tune temperature, Top-P, Top-K, Sleep temperature, API endpoint & model (with `Detect Local` / `Probe` / `Test Model`), reasoning effort, curiosity depth, study minutes, max turns, cooldown, nightly schedule window, plug mode, and server-side defaults (`trainer.json`).

---

## 9. Retrace & Diagnostics (Advanced)

Open **`Retrace`** in Advanced mode to inspect how Locira thinks:
- **Recall Calls:** Browse the 50 most recent recall traces with exact latency in `ms`, filter by query, inspect which Brain Region signals fired, inspect Prefrontal finalists (with quick delete buttons), and replay any flight in 3D.
- **Self-Model:** View and curate Locira's emergent taste and temperament traits (`likes` / `dislikes`).
- **Failure (SIM):** Tracks root-cause failures, repair attempts, and verification rules once an agent encounters recurring bugs.
- **Optimizer (RSI):** Displays bounded 5-gate CPU recall-weight tuning runs with rollback buttons.

---

## 10. Manage Brains (Active Scope, Noise Guard, Merge, Packs & Create)

<p align="center">
  <img src="./assets/help/help-11-manage-brains.png" alt="Manage Brains and Projects Tab" width="100%" />
</p>

Open **`Manage`** in Advanced mode across 5 single-row sub-tabs:
- **Brains & Projects:** Each brain card keeps the 3 everyday actions front and center (**`View Brain` / `Viewing`**, **`Activate` / `Deactivate`** for Dreaming & Auto-Sleep scope, and **`Retrain →`**). Secondary & destructive utilities (**`Connect Agents`**, **`Rename`**, **`Noise Guard: ON/OFF`**, **`Clean Noise`**, **`Copy Folder Env`**, **`Unregister`**, and **`Delete`**) sit neatly inside **`More tools ▾`**. Below registered brains, you can manage or attach folder-scoped **Project Brains**.
- **Merge Brains:** Combine two or more brains into an existing target or a brand-new brain.
- **`.ctxpack` Plugins:** Export shareable portable knowledge packs or import `.ctxpack` archives as isolated sub-brains or merged directly into the active brain.
- **Create Brain:** Create a new isolated (`0700`) brain with automatic Hermes profile wiring, System Noise Guard enabled by default, and automatic config seeding from `~/.locira/defaults/config.toml`.
- **Help Guide:** Built-in quick-reference cards right inside the viewer summarizing Dual Brain, 3D Controls, Sleep vs. Dream Lab, Auto Local Detection, Save-as-Default, Deleting/Restoring Memories, Mastery Gate, and Backups.
