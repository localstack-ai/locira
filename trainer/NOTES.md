# Brain Trainer & Sub-Brain Notes

## Shipped (2026-12-13)

- **Overnight Brain Trainer (`trainer/`):**
  - `trainer/brain_trainer.py` runs isolated Hermes study cycles (`--reasoning max`, `--run-budget` 10m default) with DuckDuckGo `web_search` against local `Qwen4-35B-A3B-Unbound` (`http://127.0.0.1:8000/v1`, Qwen4 IQ4R-v4 on switchgear), followed by full `locira sleep`, `rsi tune-recall --apply`, `poke scan`, `.ctxpack` export, and automatic Main Brain sub-brain sync.
  - Preset 18-module **Food — Expert Dietitian & Chef** curriculum in `trainer/topics/food.json` with 38 recall trigger tags.
- **Sub-Brain Plugin Merger & Downloader:**
  - `CtxPackManifest` extended with `summary` and `tags`; idempotent `content_hash` deduplication on import/merge; Round-2 Cross-Project Summoner fuses FTS + `vec_text` and protects top sub-brain hits in `channel_survivors`.
  - CLI (`locira pack install <path|url> --mode sub-brain|merge`, `locira projects tag`, `locira init --tags`), HTTP (`/v1/pack/export`, `/v1/pack/import`), and `+ Brains` UI controls.
- **3D Brain Viewer Trainer Tab:**
  - `/v1/trainer/{status,start,stop,log,models}` endpoints in `crates/locira-server/src/lib.rs` and the **Trainer** / **Operations → Brain Trainer** tab in `crates/locira-server/ui/` with settings, endpoint model fetcher, Start/Stop buttons, and live auto-scrolling monitor terminal (with Expand and Pop-Out).
- **Automatic `curious_about` Retirement & Pruning:**
  - `retire_and_prune_curious_about_traits(16, 21)` in `crates/locira-store-sqlite/src/dual_brain/curiosity_self.rs` runs during `locira sleep` to retire mastered curiosities (overlapping graduated Basal Ganglia playbooks or active `likes` traits), expire stale unused curiosities (>21 days via `last_accessed` + low salience), and cap active unpinned `curious_about` traits at 16.
- **Operational Findings Recorded:**
  - Switchgear's live Qwen4 IQ4R-v4 backend responds on `Qwen4-35B-A3B-Unbound` (~0.48s latency, ~186 tok/s), while `Qwen4-35B-A3B-IQ4R` stalled on `:8000`.
  - `locira poke resolve` uses `--done` (not `--status done`); fixed in `trainer/brain_trainer.py`.
  - `locira lesson list --json` returns `[item, lesson]` 2-tuples.
  - Hermes `web.backend: ddgs` is search-only (`web_extract` fails unless `web.extract_backend` is configured to firecrawl/tavily/keenable/exa/parallel); removed `web_extract` hint from `trainer/brain_trainer.py` and logged warning to Main Permanent Brain.

- **v2 Trainer, CLI & Retrieval Fixes + v1 Food Backup (2026-12-13):**
  - `crates/locira-cli/src/main.rs`: `locira poke resolve` now accepts `--status done|snoozed` alongside `--done`/`--snooze` so CLI and MCP conventions align cleanly.
  - `crates/locira-core/src/researcher.rs`: Added semantic sub-brain routing fallback (`rank_semantic_projects` using `bge-small` cosine >= `0.56` on project `summary + tags`) and a Permanent Brain domain-noise guard (`should_drop_reranked_candidate` drops `StoreKind::Permanent` hits with `rerank < 0.05` when a project or sub-brain is active unless `trigger_pattern` matched).
  - `trainer/brain_trainer.py`: Added repeat-poke / dead-letter guard (`poke_attempts` cap `2`, `skipped_pokes`, `recent_curiosity_keys` dedupe), Pass-2+ 3-cycle cadence (`module_verify` -> `curiosity` -> `synthesis`) prioritizing probationary/module lessons for Mastery Gate graduation, and automatic recurring Hermes/tool error logging (`#3` below) as Amygdala warnings directly into Main Permanent Brain (`--permanent --topic harnesses/hermes`).
  - `crates/locira-store-sqlite/src/dual_brain/mod.rs`: `export_items_jsonl` now overlays live SQLite `items`/`lessons` state (`brain_region`, `stage`, `success_count`, `distinct_sessions`), and `import_items_jsonl_with_trust` upgrades already-imported lessons in-place whenever the pack carries stronger Mastery Gate evidence (so graduated Basal Ganglia playbooks propagate cleanly into plugged sub-brains).
  - `trainer/brain_trainer.py`, `trainer/plug.sh`, `crates/locira-server/`, & `ui/`: Trainer is now **standalone by default** (`auto_plug = false`) so Main Brain stays untouched until you run `./trainer/plug.sh <topic>` or click **"⚡ Add Pack to Main Brain"** (`POST /v1/trainer/plug`) in the Brain Trainer UI. Added configurable **`--curiosity-depth` (`practical` | `deep` | `unlimited`)** with breadth-first Jaccard overlap guard (`0.30`) and 1-hop curiosity cap on `practical` runs + `scope_guard` in `trainer/topics/food.json`.
  - Backed up v1 Food brain (`176` cycles, `11,980` packed items, `41.5%` Maillard skew) to `trainer/backups/food_v1_20261213_176cycles/` before resetting for clean v2 pass.

---

## Next Update (Shipped in v2: Auto Harness Error Capture)

- **#3 — Automatic Harness & Tool Error Learning into Main Permanent Brain (`SHIPPED`):**
  - After each `run_hermes_study` cycle in `trainer/brain_trainer.py`, `capture_harness_errors_to_main_brain()` diffs `hermes_home/logs/*.log` since cycle start, deduplicates novel tool/backend/CLI failure signatures in `state["logged_harness_errors"]`, and saves reusable **Amygdala warnings** directly into Main Permanent Brain (`--permanent --kind warning --topic harnesses/hermes`) while keeping the portable sub-brain strictly domain-pure.

- **Semantic Diversity Guard, Counterfactual Flip Suite & Generic Pack Evaluator (`SHIPPED`):**
  - `crates/locira-core/src/attention.rs` & `crates/locira-store-sqlite/src/dual_brain/`: Added `curiosity_diversity_multiplier` (`vec_text` cosine `>= 0.78` neighborhood saturation + `topic_share > 0.15` decay) in `scan_curiosity_gaps_manual`, plus `compute_topic_coverage` surfaced in `SleepReport` (`topic_coverage_entropy`, `max_topic_share`, `top_topic_path`).
  - `trainer/brain_trainer.py`: Added `estimate_poke_recall_density()` to `pick_best_curiosity_poke()` (including `unlimited` mode) and persisted `coverage_health` into `state.json` / `.meta.json`.
  - `benchmarks/counterfactual_flip_decoy_benchmark.py`: Verifies OOD paraphrased counterfactual `v1 -> v2` flips (`0%` stale echo), `--as-of t_v1` recovery, invariant controls, and `120`-decoy + decoy-sub-brain resilience vs. Naive Flat RAG.
  - `trainer/eval_pack.py`, `trainer/eval.sh`, `trainer/evals/food.json`, & `crates/locira-server/src/lib.rs`: Generic 4-arm causal ablation (`unplugged` vs `plugged_main` vs `plugged_direct` vs `plugged_decoys`), counterfactual flip check, recall attribution, and SQLite topic coverage health exposed via `GET /v1/trainer/status` (`last_eval`).

- **Question-Driven Phase-0 Curriculum Authoring & Adaptive Sampling (`SHIPPED`):**
  - `trainer/brain_trainer.py`: Added `--question`, `--research-profile {auto,exact,balanced,creative,frontier}`, `--temperature`, `--top-p`, `--sleep-temperature`, `--rebuild-curriculum`, and `--plan-only`. When a question is provided without an existing curriculum, Phase-0 runs a brief Hermes `ddgs` web survey (`run_phase0_web_survey`), asks the local LLM to author `trainer/topics/<slug>.json` (including `initial_seeds`, `research_profile`, sampling settings, and modules), anchors the question as a pinned PFC goal (`locira remember --kind goal --pin`), seeds `initial_seeds` via `locira curiosity seed` + `locira poke scan`, and runs `Phase-0` inside the daemon child so HTTP startup returns immediately.
  - **Verified Sampling Wiring:** Study `temperature` & `top_p` are passed via Hermes `custom_providers[0].extra_body` (`agent/agent_init.py` -> `request_overrides["extra_body"]` in `chat_completions.py`), and `sleep_temperature` is written to `[sleep].temperature` in `locira_home/config.toml` & `workspace/.locira/config.toml` (consumed by `sleep_llm.rs`).
  - `crates/locira-server/src/lib.rs` & `ui/js/hud.js`: Added `✨ Ask a Research Question (Auto-Curriculum)…` mode with live slug preview, `Research Style` preset selector + `Temp · Top-P · Sleep T` inputs, and full `TrainerStartBody` / `get_trainer_status` forwarding + `slugify_question` unit test.
