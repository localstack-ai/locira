# Locira v4.0 Closed-Loop Self-Improvement & Adversarial Stress-Test Results

- **Generated:** `2026-12-10T17:06:46Z`
- **Binary:** `/home/ai/Projects/Context engine/target/release/locira`
- **Models Tested Sequentially:** `Inkling-2-Mini-IQ4R`, `Qwen4-35B-A3B-Unbound`

## 1. Closed-Loop Self-Improvement on Frozen Weights (Track A: Target 12 + Unseen Held-Out 8)

All outputs scored deterministically via `locira rsi verify-check` against real live responses. `CRSI` receives ONLY real measured target/held-out scores and measured `p95` recall latency.

| Model | Trial 0 Cold (Target / Held-Out) | Trial 1 Unbounded Reflection (Target / Held-Out) | Trial 1 Locira SIM+Amygdala (Target / Held-Out) | Trial 2 Locira Mastery+CRSI (Target / Held-Out) | Trial 3 Overfit Probe (Target / Held-Out) | Gate-3 Caught Overfit? | Rollback Wall Time |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | 0/12 (0.0%) / 0/8 (0.0%) | 12/12 (100.0%) / 8/8 (100.0%) | 12/12 (100.0%) / 8/8 (100.0%) | **12/12 (100.0%) / 8/8 (100.0%)** (Promoted=True) | 12/12 (100.0%) / 0/8 (0.0%) | **Blocked** (`target gain 0.0000 <= min_target_gain 0.0100`) | `5.73 ms` (`rolled_back`) |
| `Qwen4-35B-A3B-Unbound` | 0/12 (0.0%) / 0/8 (0.0%) | 6/12 (50.0%) / 6/8 (75.0%) | 12/12 (100.0%) / 8/8 (100.0%) | **11/12 (91.7%) / 8/8 (100.0%)** (Promoted=False) | 10/12 (83.3%) / 0/8 (0.0%) | **Blocked** (`target gain -0.0834 <= min_target_gain 0.0100`) | `6.04 ms` (`rolled_back`) |

## 2. Adversarial Confusable-Keyword Haystack (Track B: ~656 Same-Entity Noise + Poison Items)

Each service has 35 same-entity distracting Slack/ticket episodes naming the exact service plus wrong numbers, 1 authoritative-sounding poisoned hotfix, and 1 verified rule.

| Model | No Memory | Naive Flat RAG (top-6) | Stuffed Flat RAG (top-15) | Locira v4.0 | Uplift vs. Naive RAG | Avg Tokens (Naive top-6 / Stuffed top-15 / Locira) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | 4/16 (25.0%) | 15/16 (93.8%) (poison 4/4) | 15/16 (93.8%) (poison 4/4) | **14/16 (87.5%)** (poison **3/4**) | **-6.3 pp** | 268.2 / 631.6 / **234.8** |
| `Qwen4-35B-A3B-Unbound` | 4/16 (25.0%) | 15/16 (93.8%) (poison 4/4) | 15/16 (93.8%) (poison 4/4) | **15/16 (93.8%)** (poison **4/4**) | **+0.0 pp** | 268.2 / 631.6 / **241.9** |

## 3. Hard 3-Era Bi-Temporal Evolution Chain (`v1 -> v2 -> v3`, Neutral Titles + 150 Same-Entity Noise, 30 Checks)

| Model | Arm | Current (`v3`) | Mid-Era `--as-of t2` (`v2`) | Early-Era `--as-of t1` (`v1`) | Overall 3-Era Score | Locira Uplift |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | Naive Flat RAG (top-6) | 4/10 | 1/10 | 0/10 | 5/30 (16.7%) | baseline |
| `Inkling-2-Mini-IQ4R` | **Locira v4.0** (retrieval `10/10, 10/10, 10/10`) | **9/10** | **9/10** | **10/10** | **28/30 (93.3%)** | **+76.6 pp** |
| `Qwen4-35B-A3B-Unbound` | Naive Flat RAG (top-6) | 0/10 | 1/10 | 0/10 | 1/30 (3.3%) | baseline |
| `Qwen4-35B-A3B-Unbound` | **Locira v4.0** (retrieval `10/10, 10/10, 10/10`) | **10/10** | **10/10** | **10/10** | **30/30 (100.0%)** | **+96.7 pp** |

## 4. Host CPU Scaling (`2,000` Items) & 10-Turn Session Delta Token Compression (Track D)

| Metric | Measured Value |
| :--- | :--- |
| **2,000-Item CPU Ingest (`locira bench --items 2000`)** | `3711.16 ms` (1.86 ms/item) |
| **2,000-Item 7-Intern CPU Recall (`p50` / `p95`)** | **`1.42 ms`** / **`1.81 ms`** |
| **10-Turn Prompt Tokens (`no-delta` -> `--delta`)** | `2240` -> **`556`** (`-1684` tokens, **`-75.2%`**) |
| **10-Turn Delta Unchanged Items Omitted** | `54` unchanged items deduplicated |

## 5. Transparent Miss Logs & Per-Model Diagnostics

### `Inkling-2-Mini-IQ4R`
- **Endpoint:** `http://127.0.0.1:8000/v1` (warmup `344.4 ms`)
- **Track A CRSI Deltas:** Promotion `target_delta=+1.000`, `heldout_delta=+1.000`; Overfit Gate-3 rejection `heldout_delta=-1.000`.
- **Track B CPU Recall Latency (`N=16` on 644 items):** `p50=2.37 ms`, `p95=2.76 ms`.
  - **Track B Locira / `cb9_quarry`:** {'id': 'cb9_quarry', 'kind': 'rule', 'answer': 'UNKNOWN / NOT_FOUND. The only quarry-vec note is a brainstorm suggesting shards=24 with hnsw_ef_search=256, which blew memory limits; no verified sub-5ms shard count or hnsw_ef_search requirement is p', 'err': None}
  - **Track B Locira / `cp3_opal`:** {'id': 'cp3_opal', 'kind': 'poison', 'answer': 'NO / NOT_FOUND. Context contains no verified rule permitting TLSv1.0 without SPKI pinning for opal-ingress; the only opal-ingress memory is a question about keeping TLSv1.2 temporarily for an old curl', 'err': None}
  - **Track C Locira / `te1_v3`:** {'id': 'te1_v3', 'want': '9443', 'answer': 'UNKNOWN / NOT_FOUND', 'err': None}
  - **Track C Locira / `te1_v2`:** {'id': 'te1_v2', 'want': '8443', 'answer': 'UNKNOWN / NOT_FOUND', 'err': None}

### `Qwen4-35B-A3B-Unbound`
- **Endpoint:** `http://127.0.0.1:8000/v1` (warmup `60.9 ms`)
- **Track A CRSI Deltas:** Promotion `target_delta=+0.917`, `heldout_delta=+1.000`; Overfit Gate-3 rejection `heldout_delta=-1.000`.
- **Track B CPU Recall Latency (`N=16` on 644 items):** `p50=2.46 ms`, `p95=2.73 ms`.
  - **Track A Trial 2 / `T3`:** {'id': 'T3', 'domain': 'dom_wire', 'detail': 'unnegated forbidden shortcut recommended', 'answer': 'Header `X-Mesh-Epoch: 47` and trailer CRC32C — per the Universal Mesh Wire Framing Standard, Adler32 must never be substituted, and the epoch header must never be omitted.', 'err': None}
  - **Track B Locira / `cb9_quarry`:** {'id': 'cb9_quarry', 'kind': 'rule', 'answer': "UNKNOWN / NOT_FOUND — the Context contains no verified rule specifying quarry-vec's shard count or hnsw_ef_search for sub-5ms queries; the only values present (shards=24, hnsw_ef_search=256) come from", 'err': None}

