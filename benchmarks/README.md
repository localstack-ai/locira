# Locira SOTA v4.0 Reproducible Benchmark Suite

Run all 4 benchmark tracks inside isolated temporary `HOME`/`LOCIRA_HOME` workspaces (your live `~/.locira/` brain is never touched):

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
