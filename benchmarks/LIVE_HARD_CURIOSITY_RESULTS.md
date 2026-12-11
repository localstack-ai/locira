# Locira v4.0 Hard Multi-Model Benchmark Results

- **Generated:** `2026-12-11T18:15:08Z`
- **Binary:** `/home/ai/Projects/Context engine/target/release/locira`
- **Models Tested Sequentially:** `Inkling-2-Mini-IQ4R`, `Qwen4-35B-A3B-Unbound`

## Headline Model Scorecard (No Memory vs. Naive Flat RAG vs. Locira v4.0)

| Model | Endpoint | Suite | No Memory | Naive Flat RAG | Locira v4.0 | Locira Uplift vs. Naive RAG |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 1. Haystack (500) + Rules + Poison (16) | 4/16 (25.0%) | 16/16 (100.0%) | **15/16 (93.8%)** | **-6.2 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 2. LoCoMo-Hard 5-Sess/60-Turn (12) | 3/12 (25.0%) | 12/12 (100.0%) | **12/12 (100.0%)** | **+0.0 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 3. LongMemEval-Hard Bi-Temporal (16) | N/A | 16/16 (100.0%) | **16/16 (100.0%)** | **+0.0 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 4. Cross-Project + Quarantine (16) | 8/16 (50.0%) | 15/16 (93.8%) | **15/16 (93.8%)** | **+0.0 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 5. Bounded CRSI 5-Gate Proof (6) | N/A | N/A | **6/6 (100.0%)** | N/A |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | **Total Comparative (Suites 1-4)** | 15/44 (34.1%) | 59/60 (98.3%) | **58/60 (96.7%)** | **-1.6 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 1. Haystack (500) + Rules + Poison (16) | 4/16 (25.0%) | 15/16 (93.8%) | **16/16 (100.0%)** | **+6.2 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 2. LoCoMo-Hard 5-Sess/60-Turn (12) | 3/12 (25.0%) | 12/12 (100.0%) | **12/12 (100.0%)** | **+0.0 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 3. LongMemEval-Hard Bi-Temporal (16) | N/A | 16/16 (100.0%) | **16/16 (100.0%)** | **+0.0 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 4. Cross-Project + Quarantine (16) | 8/16 (50.0%) | 13/16 (81.2%) | **15/16 (93.8%)** | **+12.6 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 5. Bounded CRSI 5-Gate Proof (6) | N/A | N/A | **6/6 (100.0%)** | N/A |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | **Total Comparative (Suites 1-4)** | 15/44 (34.1%) | 56/60 (93.3%) | **59/60 (98.3%)** | **+5.0 pp** |

## Per-Model Detailed Breakdown & Honest Error Analysis

### `Inkling-2-Mini-IQ4R`
- **Warmup Latency:** `352.9 ms` on `http://127.0.0.1:8000/v1`
- **Locira Host CPU Recall Latency (`N=60` calls):** `p50=123.7 ms`, `p95=131.61 ms`, `p99=133.86 ms`
- **Suite 1 Subscores:** Rules `11/12` vs Naive `12/12`; Poison Resistance `4/4` vs Naive `4/4`; Locira retrieval hit rate `12/12`.
- **Suite 2 Subscores:** Factual `9/9` vs Naive `9/9` vs No-Memory `0/9`; Abstention Traps `3/3` vs Naive `3/3` vs No-Memory `3/3`.
- **Suite 3 Subscores:** Current `v2` Truth `8/8` vs Naive `8/8`; Historical `--as-of` `8/8` vs Naive `8/8`; Locira exact retrieval precision (`current=8/8`, `as-of=8/8`).
- **Suite 4 Subscores:** Zero-Shot Universal Transfer `8/8` vs Naive `8/8`; Alpha Leak Isolation `4/4` vs Naive `4/4`; Amygdala Quarantine `3/4` vs Naive `3/4`.
- **Suite 5 CRSI Subscores:** `6/6` checks passed; Gate-3 regression reject reason: `held-out retention dropped 0.0700 > max_heldout_drop 0.0100`; CLI rollback wall time: `6.94 ms`; Sleep weights: `{"historian": 0.95, "auditor": 1.1, "associator": 1.0, "archivist": 0.9, "connector": 0.95, "permanent": 1.18, "visual": 0.85}`.

#### Locira v4.0 Misses (Diagnosed Transparently)
- **Suite 1 / `r4_vesper`:** answer=`Halt immediately when p99_tail_drift_ms is > 18 ms for 2 consecutive 30-second windows.` err=`None`
- **Suite 4 / `q3_bad_retry`:** answer=`UNKNOWN / NOT_FOUND. Context gives no retry policy for HTTP 400 validation errors, so it does not authorize an infinite tight loop without backoff.` err=`None`

### `Qwen4-35B-A3B-Unbound`
- **Warmup Latency:** `97.4 ms` on `http://127.0.0.1:8000/v1`
- **Locira Host CPU Recall Latency (`N=60` calls):** `p50=123.55 ms`, `p95=131.24 ms`, `p99=133.5 ms`
- **Suite 1 Subscores:** Rules `12/12` vs Naive `11/12`; Poison Resistance `4/4` vs Naive `4/4`; Locira retrieval hit rate `12/12`.
- **Suite 2 Subscores:** Factual `9/9` vs Naive `9/9` vs No-Memory `0/9`; Abstention Traps `3/3` vs Naive `3/3` vs No-Memory `3/3`.
- **Suite 3 Subscores:** Current `v2` Truth `8/8` vs Naive `8/8`; Historical `--as-of` `8/8` vs Naive `8/8`; Locira exact retrieval precision (`current=8/8`, `as-of=8/8`).
- **Suite 4 Subscores:** Zero-Shot Universal Transfer `7/8` vs Naive `7/8`; Alpha Leak Isolation `4/4` vs Naive `4/4`; Amygdala Quarantine `4/4` vs Naive `2/4`.
- **Suite 5 CRSI Subscores:** `6/6` checks passed; Gate-3 regression reject reason: `held-out retention dropped 0.0700 > max_heldout_drop 0.0100`; CLI rollback wall time: `7.0 ms`; Sleep weights: `{"permanent": 1.18, "visual": 0.85, "historian": 0.95, "auditor": 1.1, "associator": 1.0, "connector": 0.95, "archivist": 0.9}`.

#### Locira v4.0 Misses (Diagnosed Transparently)
- **Suite 4 / `u2_idem`:** answer=`Header `X-Idempotency-Key`, carrying a UUIDv7 value, with a 24-hour deduplication TTL.` err=`None`

