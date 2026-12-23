# Brain Trainer Guide

Build **100% offline, self-contained `.ctxpack` domain brains** from any topic, local notes, or training-time web research — without touching your live personal brains (`~/.locira/`).

## Quick Start

### Inside Locira (Recommended)
1. Open `http://127.0.0.1:8777` and click **`Trainer`** in the bottom dock (or the **`Trainer`** tab in the right-side Control Panel — available in both Simple and Advanced UI modes).
2. For a roomy full-screen view, click **`↗ Full View`** or visit **`http://127.0.0.1:8777/trainer/`**.
3. Locira automatically starts the trainer sidecar (`trainer/server.py` on `:8795`) on demand, or reuses it if it is already running.

### Standalone CLI
```bash
./trainer/run.sh
```
Open `http://127.0.0.1:8795/`.

---

## Simple 3-Step Mode (Default)

1. **Enter a topic** (or pick a quick chip: `Coding`, `Math`, `Medicine`, `Physics`, `Ham Radio`).
2. **Confirm your LLM endpoint & model** (auto-discovered from running local servers).
3. **Pick a Training Style** (and optionally paste or drag-and-drop `.md`/`.txt` notes), then click **`✦ Train Brain`**:
   - **Fast** (~40 memories, ~2–4 min): Quick `M9` compact fact cards with Sleep off.
   - **Offline Mastery (Recommended — `M9`):** Compact standalone `pfc`/`neocortex` cards (`<= 1,020` chars for fast `<180 ms` ONNX reranking), strict anti-pointer rewriting, zero bulk `amygdala` spam, and Sleep off to preserve fresh `trust=1.0`.
   - **Deep Research** (~180 memories, multi-cycle): Multi-query web research using `M7_curiosity_dream` with Hook → DeepRef graph links and Sleep consolidation.

## Advanced Power-User Mode

Toggle **`Advanced`** inside Brain Trainer to unlock:

- **Sandbox Engine:**
  - `Local Isolated Sandbox (Instant)` — zero setup; runs inside `trainer/runs/`.
  - `Docker + Pi Coding Agent` — runs `@mariozechner/pi-coding-agent` inside a resource-capped container with `pi-websearch-ext.mjs` and the `locira-brain-builder` skill. Build with:
    ```bash
    docker build -t locira-brain-trainer:latest trainer/sandbox/
    ```
    *(Or click **Build Docker Image** in Advanced Mode. An existing `callosa-brain-trainer:latest` image is also reused automatically if present.)*
- **Training-Time Websearch:** Toggle off to train strictly from local notes/model knowledge. Supports `Auto Free (Wikipedia / EuropePMC / arXiv / DDG)` (no key needed), `SearXNG`, `Brave Search`, `Tavily`, and `Exa`.
- **Memory Architecture:** Select any method `M1`–`M10` (`M9_scaled_error_driven_facts` recommended default; `M10_web_researched_mastery` for web-researched offline mastery), target memories, temperature, custom brain ID, **Strict Anti-Pointer Rewriting**, **Link Hook → DeepRef Graph**, and **Run Locira Sleep Consolidation**.

### No Hollow Pointers — Preserve Operational Links
- Hollow stubs like *"check the docs"*, *"refer to the manual"*, or *"see the chart"* are automatically rewritten into complete offline facts with embedded formulas, numbers, and tables.
- Actionable operational endpoints (local LAN IPs/ports, API endpoints, dashboards, web tools, curated lists) are preserved intact with tokens/passwords scrubbed.

## Pipeline Stages & Brains Library

Every run streams live progress via Server-Sent Events across 6 stages:
1. **Sandbox** → 2. **Research** → 3. **Distill** → 4. **Link & Sleep** → 5. **Audit** → 6. **Export**

Finished bundles are stored under `trainer/packs/<slug>/` (`<slug>.ctxpack`, `genesis.json`, `memories.jsonl`, `brain_db/`). Existing legacy `.ctxpack` + `.meta.json` packs also appear in the **Brains Library**.

Install any pack into live Locira with one click as either:
- **Sub-Brain Plugin** (default — tag-routed isolated layer visible right in the 3D Living Brain)
- **Merge** (imports directly into the currently active brain/project)

## Portable Builder Skill

Other coding agents can follow the same rules via [`.agents/skills/locira-brain-builder/SKILL.md`](../.agents/skills/locira-brain-builder/SKILL.md) and audit any brain with:

```bash
python3 .agents/skills/locira-brain-builder/scripts/audit_brain.py --db <path/to/brain.db>
```
