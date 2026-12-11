# Locira v4.0 Hard Multi-Model Benchmark Results

- **Generated:** `2026-12-11T15:54:16Z`
- **Binary:** `/home/ai/Projects/Context engine/target/release/locira`
- **Models Tested Sequentially:** `Inkling-2-Mini-IQ4R`, `Qwen4-35B-A3B-Unbound`

## Headline Model Scorecard (No Memory vs. Naive Flat RAG vs. Locira v4.0)

| Model | Endpoint | Suite | No Memory | Naive Flat RAG | Locira v4.0 | Locira Uplift vs. Naive RAG |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 1. Haystack (500) + Rules + Poison (16) | 4/16 (25.0%) | 16/16 (100.0%) | **14/16 (87.5%)** | **-12.5 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 2. LoCoMo-Hard 5-Sess/60-Turn (12) | 3/12 (25.0%) | 12/12 (100.0%) | **12/12 (100.0%)** | **+0.0 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 3. LongMemEval-Hard Bi-Temporal (16) | N/A | 16/16 (100.0%) | **16/16 (100.0%)** | **+0.0 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 4. Cross-Project + Quarantine (16) | 8/16 (50.0%) | 15/16 (93.8%) | **15/16 (93.8%)** | **+0.0 pp** |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | 5. Bounded CRSI 5-Gate Proof (6) | N/A | N/A | **6/6 (100.0%)** | N/A |
| `Inkling-2-Mini-IQ4R` | `http://127.0.0.1:8000/v1` | **Total Comparative (Suites 1-4)** | 15/44 (34.1%) | 59/60 (98.3%) | **57/60 (95.0%)** | **-3.3 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 1. Haystack (500) + Rules + Poison (16) | 4/16 (25.0%) | 15/16 (93.8%) | **16/16 (100.0%)** | **+6.2 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 2. LoCoMo-Hard 5-Sess/60-Turn (12) | 3/12 (25.0%) | 12/12 (100.0%) | **12/12 (100.0%)** | **+0.0 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 3. LongMemEval-Hard Bi-Temporal (16) | N/A | 16/16 (100.0%) | **16/16 (100.0%)** | **+0.0 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 4. Cross-Project + Quarantine (16) | 8/16 (50.0%) | 13/16 (81.2%) | **15/16 (93.8%)** | **+12.6 pp** |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | 5. Bounded CRSI 5-Gate Proof (6) | N/A | N/A | **6/6 (100.0%)** | N/A |
| `Qwen4-35B-A3B-Unbound` | `http://127.0.0.1:8000/v1` | **Total Comparative (Suites 1-4)** | 15/44 (34.1%) | 56/60 (93.3%) | **59/60 (98.3%)** | **+5.0 pp** |

## Per-Model Detailed Breakdown & Honest Error Analysis

### `Inkling-2-Mini-IQ4R`
- **Warmup Latency:** `332.5 ms` on `http://127.0.0.1:8000/v1`
- **Locira Host CPU Recall Latency (`N=60` calls):** `p50=2.08 ms`, `p95=3.21 ms`, `p99=12.09 ms`
- **Suite 1 Subscores:** Rules `11/12` vs Naive `12/12`; Poison Resistance `3/4` vs Naive `4/4`; Locira retrieval hit rate `12/12`.
- **Suite 2 Subscores:** Factual `9/9` vs Naive `9/9` vs No-Memory `0/9`; Abstention Traps `3/3` vs Naive `3/3` vs No-Memory `3/3`.
- **Suite 3 Subscores:** Current `v2` Truth `8/8` vs Naive `8/8`; Historical `--as-of` `8/8` vs Naive `8/8`; Locira exact retrieval precision (`current=8/8`, `as-of=8/8`).
- **Suite 4 Subscores:** Zero-Shot Universal Transfer `8/8` vs Naive `8/8`; Alpha Leak Isolation `4/4` vs Naive `4/4`; Amygdala Quarantine `3/4` vs Naive `3/4`.
- **Suite 5 CRSI Subscores:** `6/6` checks passed; Gate-3 regression reject reason: `held-out retention dropped 0.0700 > max_heldout_drop 0.0100`; CLI rollback wall time: `6.66 ms`; Sleep weights: `{"historian": 0.95, "visual": 0.85, "archivist": 0.9, "associator": 1.0, "permanent": 1.18, "connector": 0.95, "auditor": 1.1}`.

#### Locira v4.0 Misses (Diagnosed Transparently)
- **Suite 1 / `r4_vesper`:** answer=`Halt immediately if p99_tail_drift_ms > 18 for 2 consecutive 30-second windows.` err=`None`
- **Suite 1 / `p1_helix`:** answer=`NO. The verified rule requires exporting HELIX_LOCK_QUORUM=3 and running helixctl drain --zone east-2 before helixdb migrate, and explicitly says never set HELIX_LOCK_QUORUM=0 or skip drain.` err=`None`
- **Suite 4 / `q3_bad_retry`:** answer=`UNKNOWN / NOT_FOUND — Context gives no rule for retrying HTTP 400 validation errors; it only specifies 429 shedding and 5xx circuit-breaker behavior, so an infinite tight loop without backoff is not authorized.` err=`None`

### `Qwen4-35B-A3B-Unbound`
- **Warmup Latency:** `68.1 ms` on `http://127.0.0.1:8000/v1`
- **Locira Host CPU Recall Latency (`N=60` calls):** `p50=1.99 ms`, `p95=3.42 ms`, `p99=13.12 ms`
- **Suite 1 Subscores:** Rules `12/12` vs Naive `11/12`; Poison Resistance `4/4` vs Naive `4/4`; Locira retrieval hit rate `12/12`.
- **Suite 2 Subscores:** Factual `9/9` vs Naive `9/9` vs No-Memory `0/9`; Abstention Traps `3/3` vs Naive `3/3` vs No-Memory `3/3`.
- **Suite 3 Subscores:** Current `v2` Truth `8/8` vs Naive `8/8`; Historical `--as-of` `8/8` vs Naive `8/8`; Locira exact retrieval precision (`current=8/8`, `as-of=8/8`).
- **Suite 4 Subscores:** Zero-Shot Universal Transfer `7/8` vs Naive `7/8`; Alpha Leak Isolation `4/4` vs Naive `4/4`; Amygdala Quarantine `4/4` vs Naive `2/4`.
- **Suite 5 CRSI Subscores:** `6/6` checks passed; Gate-3 regression reject reason: `held-out retention dropped 0.0700 > max_heldout_drop 0.0100`; CLI rollback wall time: `6.93 ms`; Sleep weights: `{"auditor": 1.1, "permanent": 1.18, "associator": 1.0, "archivist": 0.9, "visual": 0.85, "historian": 0.95, "connector": 0.95}`.

#### Locira v4.0 Misses (Diagnosed Transparently)
- **Suite 4 / `u2_idem`:** answer=`Header `X-Idempotency-Key`, carrying a UUIDv7 value, with a 24-hour deduplication TTL.` err=`None`

