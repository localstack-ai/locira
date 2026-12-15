# Locira SOTA v4.0 Reproducible Benchmark Suite

Run all 4 benchmark tracks inside isolated temporary `HOME`/`LOCIRA_HOME` workspaces (your live `~/.locira/` brain is never touched). All benchmark harnesses auto-enable quantized CPU ONNX (`bge-small-en-v1.5-int8` + `ms-marco-MiniLM-L-6-v2-int8`) via `LOCIRA_MODELS_DIR=~/.locira/models` by default; pass `--no-onnx` for lexical-only runs:

```bash
# Offline zero-dependency benchmark verification
python3 benchmarks/run_benchmarks.py --mode mock \
  --bin target/release/locira \
  --out benchmarks/latest_scorecard.json \
  --md-out benchmarks/LATEST_RESULTS.md

# Live endpoint benchmark (Local OpenAI-compatible / Ollama / llama-server)
python3 benchmarks/run_benchmarks.py --mode live \
  --api-base http://127.0.0.1:8000/v1 \
  --model Qwen4-35B-A3B-Unbound \
  --bin target/release/locira
```

## Tracks Covered
1. **LoCoMo-Micro:** Single-hop, multi-hop, temporal, and adversarial abstention comparing `no_memory` vs `locira_v4`.
2. **LongMemEval-Micro (Bi-Temporal):** Knowledge supersession (`auth_v1` $\rightarrow$ `auth_v2`) verifying current recall suppresses outdated facts while `--as-of` recovers historical ground truth.
3. **4-Pillar Small-Model Learning v2:** Zero-surface-word paraphrase retrieval, 120-distractor haystack isolation, Amygdala quarantine, and Sleep consolidation populating `proposed_weights`.
4. **Bounded CRSI 5-Gate Proof:** Proves rejection of `P8`-style zero-fix candidates and held-out forgetting (`>1%`), deterministic `verification_check` contracts, `< 5 ms` CPU weight tuning, and instant rollback.
5. **Counterfactual Flip & Decoy Stress (`benchmarks/counterfactual_flip_decoy_benchmark.py`):** Seeds synthetic load-bearing facts (`v1`), supersedes them (`v2`), checks OOD paraphrased flip sensitivity (`0%` stale echo), `--as-of` time-machine recovery, invariant control integrity, and resilience against `120` near-miss lexical decoys + unrelated sub-brains (`--mode mock` or `--mode live`).

## Preserved Data Artifacts (2026-12-11 – 2026-12-12 SOTA, Curiosity & Arena Verification)
- **Sandboxed Lean 4 Self-Improvement Arena (`Inkling-2-Mini-IQ4R`, `max` reasoning, Runs #9–#12):** [`LEAN4_ARENA_RESULTS.md`](./LEAN4_ARENA_RESULTS.md) / [`lean4_arena_scorecard.json`](./lean4_arena_scorecard.json) (`58/60` (`96.7%`, `3× 12/12`) across 5 trained exams, **`-19.6%` turns**, **`-22.5%` tool calls**, **`-12.8%` tokens** vs. stock `12/12` baseline, **`8` autonomously graduated playbooks**, and **`20` auto-verified / `1` auto-debunked discoveries**)
- **Unattended Autonomous Poke E2E (`Qwen4-35B-A3B-Unbound`, ONNX default):** `UNATTENDED_POKE_E2E_RESULTS.md` / `unattended_poke_e2e_scorecard.json` (run via `benchmarks/unattended_poke_e2e.py`, `6/6` non-dry-run dispatch -> MCP recall -> live synthesis -> `self_researched` discovery -> `done` resolution)
- **Real Hermes CLI Autonomous Poke E2E (`hermes chat -Q --oneshot`, ONNX default):** `HERMES_LIVE_POKE_RESULTS.md` / `hermes_live_poke_scorecard.json` (run via `benchmarks/hermes_live_poke_e2e.py`, verifies live `hermes` launch, `locira mcp` wiring, `3` `self_researched` discoveries + queued `discovery_share`, `4/7` checks with `max_turns=20` turn limit reached before `locira_poke_resolve`)
- **Warm Persistent ONNX vs. Cold CLI Latency (`500` items):** `warm_onnx_latency.json` (run via `benchmarks/warm_onnx_bench.py`, `11.01 ms` p50 / `13.27 ms` p95 warm HTTP vs `150.97 ms` p50 cold CLI)
- **Live Proactive Curiosity, Sleep Dreaming & Emergent Self-Model (`Inkling-2-Mini-IQ4R` & `Qwen4-35B-A3B-Unbound`, ONNX default):** `PROACTIVE_CURIOSITY_RESULTS.md` / `proactive_curiosity_scorecard.json` (run via `benchmarks/proactive_curiosity_benchmark.py`, `12/12` on both)
- **Live Hard Benchmark (`Qwen4-35B-A3B-Unbound` `59/60` & `Inkling-2-Mini-IQ4R` `58/60`, ONNX default):** `LIVE_HARD_CURIOSITY_RESULTS.md` / `live_hard_curiosity_scorecard.json`
- **Live v4 Benchmark (`Qwen4-35B-A3B-Unbound`, `4/4` tracks, `100%` LoCoMo-Micro, ONNX default):** `LIVE_V4_CURIOSITY_RESULTS.md` / `live_v4_curiosity_scorecard.json`
- **Fresh 11-Harness Container Install & Discovery Verification (Hermes `v1.0.2`, OpenCode `1.19.6`, Pi `0.73.1`, Codex `0.177.1`, Claude Code `2.1.341`, Gemini CLI `0.73.0`, + 5 IDE/Desktop configs):** `HARNESS_INSTALL_RESULTS.md` / `harness_install_scorecard.json`
