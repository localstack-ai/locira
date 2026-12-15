# Standalone Brain Trainer & Sub-Brain Plugins

Train specialized, portable **Locira Sub-Brain Plugins (`.ctxpack`)** completely separately from your Main Brain using **`Qwen4-35B-A3B-Unbound`** + **`Hermes`** (`ddgs` web search, `max` reasoning), then add them to `~/.locira` whenever you're ready.

**Full Handbook:** Read [`docs/BRAIN_TRAINER_GUIDE.md`](../docs/BRAIN_TRAINER_GUIDE.md) for complete UI walkthroughs, curiosity depth controls, custom topic JSON authoring, backups, and troubleshooting.

---

## Quick Start

```bash
# 1. Start standalone Food training (defaults to auto_plug=False, curiosity_depth=practical)
./trainer/train.sh food --daemon

# 2. Monitor status, region counts, and live log
./trainer/status.sh food

# 3. Evaluate causal lift, decoy resilience, counterfactual flips, and topic balance
./trainer/eval.sh food --mode mock        # Offline deterministic recall/flip/coverage check
./trainer/eval.sh food --mode live        # Live closed-book 4-arm LLM ablation

# 4. Plug the trained sub-brain into your Main Brain (~/.locira) anytime
./trainer/plug.sh food

# 5. Stop cleanly anytime
./trainer/stop.sh food
```

## Question-Driven Research, Sampling Profiles & Custom Topics

```bash
# Ask a freeform research question (Phase-0 live web survey -> curriculum -> auto-seed -> train)
./trainer/train.sh --question "How might emergent spacetime and quantum entanglement explain dark energy?" --research-profile frontier --daemon

# Preview the generated curriculum & initial curiosity seeds without starting the loop
./trainer/train.sh --question "Formal verification methods for distributed consensus" --research-profile exact --plan-only

# Explicit sampling overrides (Hermes extra_body + Locira [sleep].temperature)
./trainer/train.sh world --research-profile creative --temperature 0.75 --top-p 0.95 --top-k 60 --sleep-temperature 0.25 --daemon

# Applied skill / domain (1-hop breadth-first, prevents physics rabbit holes)
./trainer/train.sh food --curiosity-depth practical --daemon

# Open-ended foundational science (deepest recursive curiosity allowed)
./trainer/train.sh "cosmology and quantum gravity" --curiosity-depth unlimited --daemon

# Only train overnight between 22:00 and 07:00 local time
./trainer/train.sh food --schedule 22:00-07:00 --daemon

# Short 1-cycle foreground test
./trainer/train.sh food --study-minutes 4 --max-cycles 1
```

## Plug & Manage Packs

- **UI (`http://127.0.0.1:8777`):** Open the **`Brain Trainer`** tab to configure model/endpoint/depth, watch the live terminal, and click **`⚡ Add Pack to Main Brain`** (`sub-brain` or `merge`).
- **CLI:**

```bash
./trainer/plug.sh food              # Install/upgrade as tag-routed sub-brain (--trust-pack)
./trainer/plug.sh food merge        # Merge directly into active brain
locira pack inspect trainer/packs/food.ctxpack
locira projects tag food food cooking recipe dietitian nutrition chicken pasteurization "weight loss"
```

## Primary-Source Verification & Hygiene (`v1.1.2`)

- **Verify Full Papers & Equations (`trainer/arxiv_reader.py`):** Fetch verified arXiv authors, abstracts (`export.arxiv.org` + `arxiv.org/abs` fallback), and `arxiv.org/html` / `ar5iv` MathML equations + conclusions instead of relying on short search snippets:
  ```bash
  python3 trainer/arxiv_reader.py hep-th/0701199
  ```
- **Study-Loop & Consolidation Safeguards:** `brain_trainer.py` and `sleep_llm.rs` enforce **Contradiction-Driven Playbook Supersession**, **Anti-Scalar-Flattening** (preserving governing equations and `(w_0, w_a)` derivative tuples), and **Domain Namespace Isolation** (`researcher.rs` + Hermes `<locira_output_rules>`).
