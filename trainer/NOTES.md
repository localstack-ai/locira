# Brain Trainer Notes

Short log of what shipped in `trainer/` (`2026-12-13`+).

- **Standalone loop (`brain_trainer.py`):** Runs isolated Hermes study cycles with `ddgs` web search, `locira sleep`, RSI tuning, poke scan, and `.ctxpack` export (`auto_plug = false` by default).
- **Sub-brain routing:** Semantic project fallback (`bge-small >= 0.56`) + Permanent noise filter (`rerank < 0.05` dropped during domain queries).
- **Depth & cadence:** `--curiosity-depth practical|deep|unlimited`, 2-attempt dead-letter cap on stuck pokes, and `module_verify → curiosity → synthesis` rotation.
- **Error capture:** Logs novel Hermes/tool errors to Main Permanent Brain as Amygdala warnings while keeping sub-brains domain-pure.
- **Eval & diversity:** Topic saturation guard (`cosine >= 0.78`), `coverage_health` metrics, counterfactual flip test, and 4-arm pack evaluator (`trainer/eval_pack.py`).
- **Phase-0 research questions:** `--question`, `--research-profile`, `--temperature`, `--top-p`, `--sleep-temperature`, `--plan-only`, and live UI slug/style controls.
- **Fixes noted:** `ddgs` is search-only (no `web_extract`), `locira poke resolve` accepts both `--done` and `--status done`, and `Qwen4-35B-A3B-Unbound` runs cleanly at `~186 tok/s`.
