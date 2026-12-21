# Locira Benchmarks

All suites run inside isolated temporary `HOME`/`LOCIRA_HOME` folders (your live `~/.locira/` is never touched).

```bash
# Offline check
python3 benchmarks/run_benchmarks.py --mode mock --bin target/release/locira

# Live local model
python3 benchmarks/run_benchmarks.py --mode live \
  --api-base http://127.0.0.1:8000/v1 --model Qwen4-35B-A3B-Unbound --bin target/release/locira
```

## Key Scorecards

| Report | Headline Result |
| :--- | :--- |
| [PUBLIC_BENCHMARK_RESULTS.md](./PUBLIC_BENCHMARK_RESULTS.md) | `LoCoMo` `71.5%` (`+10.8 pp`), `LongMemEval-S` `76.4%` (`+10.4 pp`), `sleep` `46.7%` (`−40%` latency) |
| [LEAN4_ARENA_RESULTS.md](./LEAN4_ARENA_RESULTS.md) | `58/60` (`96.7%`), `−19.6%` turns, `−22.5%` tools, `−12.8%` tokens |
| [FOOD_BRAIN_RESULTS.md](./FOOD_BRAIN_RESULTS.md) | `1/9 → 4/9` strict (`4/4` on covered + routed Qs), `4×` faster on `Q5` |
| [SMALL_MODEL_LADDER_RESULTS.md](./SMALL_MODEL_LADDER_RESULTS.md) | `0.8B–3B` CPU: `73.3%–100%` 3-era, `10/10` Python on `2B` & `3B` |
| [EVOLVING_API_CODING_RESULTS.md](./EVOLVING_API_CODING_RESULTS.md) | `36/36 (100%)` vs. `11/36 (30.6%)` Naive RAG |
| [CRSI_ADVERSARIAL_RESULTS.md](./CRSI_ADVERSARIAL_RESULTS.md) | `16/16` haystack (`−63%` tokens), `−76.5%` `--delta`, `~6 ms` rollback |
| [LIVE_HARD_CURIOSITY_RESULTS.md](./LIVE_HARD_CURIOSITY_RESULTS.md) | `59/60` (`Qwen4-35B`), `58/60` (`Inkling`), `6/6` CRSI |
| [HARNESS_INSTALL_RESULTS.md](./HARNESS_INSTALL_RESULTS.md) | `11/11` fresh container installs passed |
| [PROACTIVE_CURIOSITY_RESULTS.md](./PROACTIVE_CURIOSITY_RESULTS.md) | `12/12` on both `Qwen4-35B` and `Inkling` |
| [UNATTENDED_POKE_E2E_RESULTS.md](./UNATTENDED_POKE_E2E_RESULTS.md) | `6/6` autonomous poke dispatch (`2.69 s`) |
| [COUNTERFACTUAL_FLIP_RESULTS.md](./COUNTERFACTUAL_FLIP_RESULTS.md) | `100%` `v1 → v2` flip, `0%` stale echo, `100%` `--as-of` |
| [warm_onnx_latency.json](./warm_onnx_latency.json) | `11.01 ms` p50 / `13.27 ms` p95 warm HTTP ONNX (`500` items) |
