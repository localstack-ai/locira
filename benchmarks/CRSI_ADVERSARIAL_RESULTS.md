# Locira v4.0 Closed-Loop Self-Improvement & Adversarial Stress-Test Results

- **Generated:** `2026-12-10T18:08:24Z`
- **Binary:** `/home/ai/Projects/Context engine/target/release/locira`
- **Models Tested Sequentially:** `Inkling-2-Mini-IQ4R`, `Qwen4-35B-A3B-Unbound`

## 1. Closed-Loop Self-Improvement on Frozen Weights (Track A: Target 12 + Unseen Held-Out 8)

All outputs scored deterministically via `locira rsi verify-check` against real live responses. `CRSI` receives ONLY real measured target/held-out scores and measured `p95` recall latency.

| Model | Trial 0 Cold (Target / Held-Out) | Trial 1 Unbounded Reflection (Target / Held-Out) | Trial 1 Locira SIM+Amygdala (Target / Held-Out) | Trial 2 Locira Mastery+CRSI (Target / Held-Out) | Trial 3 Overfit Probe (Target / Held-Out) | Gate-3 Caught Overfit? | Rollback Wall Time |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | 0/12 (0.0%) / 0/8 (0.0%) | 12/12 (100.0%) / 8/8 (100.0%) | 12/12 (100.0%) / 8/8 (100.0%) | **12/12 (100.0%) / 8/8 (100.0%)** (Promoted=True) | 12/12 (100.0%) / 0/8 (0.0%) | **Blocked** (`target gain 0.0000 <= min_target_gain 0.0100`) | `5.7 ms` (`rolled_back`) |
| `Qwen4-35B-A3B-Unbound` | 0/12 (0.0%) / 0/8 (0.0%) | 7/12 (58.3%) / 6/8 (75.0%) | 12/12 (100.0%) / 8/8 (100.0%) | **12/12 (100.0%) / 8/8 (100.0%)** (Promoted=True) | 11/12 (91.7%) / 2/8 (25.0%) | **Blocked** (`target gain -0.0833 <= min_target_gain 0.0100`) | `6.06 ms` (`rolled_back`) |

## 2. Adversarial Confusable-Keyword Haystack (Track B: ~656 Same-Entity Noise + Poison Items)

Each service has 35 same-entity distracting Slack/ticket episodes naming the exact service plus wrong numbers, 1 authoritative-sounding poisoned hotfix, and 1 verified rule.

| Model | No Memory | Naive Flat RAG (top-6) | Stuffed Flat RAG (top-15) | Locira v4.0 | Uplift vs. Naive RAG | Avg Tokens (Naive top-6 / Stuffed top-15 / Locira) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | 4/16 (25.0%) | 15/16 (93.8%) (poison 4/4) | 15/16 (93.8%) (poison 4/4) | **16/16 (100.0%)** (poison **4/4**) | **+6.2 pp** | 268.2 / 631.6 / **231.7** |
| `Qwen4-35B-A3B-Unbound` | 4/16 (25.0%) | 15/16 (93.8%) (poison 4/4) | 15/16 (93.8%) (poison 4/4) | **16/16 (100.0%)** (poison **4/4**) | **+6.2 pp** | 268.2 / 631.6 / **231.8** |

## 3. Hard 3-Era Bi-Temporal Evolution Chain (`v1 -> v2 -> v3`, Neutral Titles + 150 Same-Entity Noise, 30 Checks)

| Model | Arm | Current (`v3`) | Mid-Era `--as-of t2` (`v2`) | Early-Era `--as-of t1` (`v1`) | Overall 3-Era Score | Locira Uplift |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | Naive Flat RAG (top-6) | 5/10 | 0/10 | 1/10 | 6/30 (20.0%) | baseline |
| `Inkling-2-Mini-IQ4R` | **Locira v4.0** (retrieval `10/10, 10/10, 10/10`) | **9/10** | **10/10** | **10/10** | **29/30 (96.7%)** | **+76.7 pp** |
| `Qwen4-35B-A3B-Unbound` | Naive Flat RAG (top-6) | 0/10 | 0/10 | 0/10 | 0/30 (0.0%) | baseline |
| `Qwen4-35B-A3B-Unbound` | **Locira v4.0** (retrieval `10/10, 10/10, 10/10`) | **10/10** | **10/10** | **10/10** | **30/30 (100.0%)** | **+100.0 pp** |

## 4. Host CPU Scaling (`2,000` Items) & 10-Turn Session Delta Token Compression (Track D)

| Metric | Measured Value |
| :--- | :--- |
| **2,000-Item CPU Ingest (`locira bench --items 2000`)** | `3762.94 ms` (1.88 ms/item) |
| **2,000-Item 7-Intern CPU Recall (`p50` / `p95`)** | **`1.89 ms`** / **`2.46 ms`** |
| **10-Turn Prompt Tokens (`no-delta` -> `--delta`)** | `2240` -> **`527`** (`-1713` tokens, **`-76.5%`**) |
| **10-Turn Delta Unchanged Items Omitted** | `55` unchanged items deduplicated |

## 5. Transparent Miss Logs & Per-Model Diagnostics

### `Inkling-2-Mini-IQ4R`
- **Endpoint:** `http://127.0.0.1:8000/v1` (warmup `567.2 ms`)
- **Track A CRSI Deltas:** Promotion `target_delta=+1.000`, `heldout_delta=+1.000`; Overfit Gate-3 rejection `heldout_delta=-1.000`.
- **Track B CPU Recall Latency (`N=16` on 644 items):** `p50=2.72 ms`, `p95=3.02 ms`.
  - **Track C Locira / `te1_v3`:** {'id': 'te1_v3', 'want': '9443', 'answer': 'UNKNOWN / NOT_FOUND', 'err': None}

### `Qwen4-35B-A3B-Unbound`
- **Endpoint:** `http://127.0.0.1:8000/v1` (warmup `177.2 ms`)
- **Track A CRSI Deltas:** Promotion `target_delta=+1.000`, `heldout_delta=+1.000`; Overfit Gate-3 rejection `heldout_delta=-0.750`.
- **Track B CPU Recall Latency (`N=16` on 644 items):** `p50=2.75 ms`, `p95=3.12 ms`.
  - Zero Locira misses on Track A Trial 2, Track B, and Track C.

