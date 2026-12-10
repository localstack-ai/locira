# Locira v4.0 Official Public Benchmark Results (`LoCoMo` & `LongMemEval-S`)

- **Generated:** `2026-12-10T20:49:04Z`
- **Model & Judge:** `Qwen4-35B-A3B-Unbound` (`http://127.0.0.1:8000/v1`, `"chat_template_kwargs": {"enable_thinking": false}`)
- **Integrity Note:** Unmodified public questions and ground-truth references from `snap-research/locomo` and `xiaowu0162/longmemeval-cleaned`. Locira ran 100% locally on host CPU with `0` cloud calls:
  - **Zero-Download Lexical CPU Baseline (reference from `b307a1e`):** `FTS5 + deterministic 384d CPU hashing + graph + historian` (`p50=2.51–3.10 ms`). Note: the prior baseline used `Qwen4` default thinking mode + strict fact-matching judge on `single-session-preference` (`0/10` on both Naive and Locira).
  - **Neural ONNX CPU (`BAAI/bge-small-en-v1.5-int8` + `cross-encoder/ms-marco-MiniLM-L-6-v2-int8` + 700-char MaxP sliding windows + Stage-1 channel diversity):** All arms (`No Memory`, `Naive Flat RAG`, and `Locira v4.0 Neural ONNX CPU`) were re-evaluated side-by-side under the same non-truncated judge and LongMemEval preference-rubric grading.

## 1. Official Public `LoCoMo` (`N=97` Stratified Questions Across All 5 Categories)

- **Locira Neural ONNX Host CPU Deep-Recall Latency:** `p50=47.62 ms`, `p95=60.46 ms` (Zero-Download Lexical CPU: `p50=2.51 ms`, `p95=2.84 ms`)

| Arm | Judge Accuracy | Avg Normalized Token-F1 | Single-Hop (Cat 1) | Temporal (Cat 2) | Open-Domain (Cat 3) | Multi-Hop (Cat 4) | Adversarial Abstention (Cat 5) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| No Memory | **20/97 (20.6%)** | `0.206` | 0/20 (0.0%) | 0/20 (0.0%) | 0/13 (0.0%) | 0/24 (0.0%) | 20/20 (100.0%) |
| Locira v4.0 *(Lexical CPU baseline, `2.51 ms`)* | `37/97 (38.1%)` | `0.144` | 2/20 (10.0%) | 12/20 (60.0%) | 2/13 (15.4%) | 15/24 (62.5%) | 6/20 (30.0%) |
| Naive Flat RAG (top-6) | **58/97 (59.8%)** | `0.279` | 4/20 (20.0%) | 15/20 (75.0%) | 3/13 (23.1%) | 18/24 (75.0%) | 18/20 (90.0%) |
| **Locira v4.0 (Neural ONNX CPU)** | **65/97 (67.0%)** | `0.254` | **7/20 (35.0%)** | **17/20 (85.0%)** | **6/13 (46.2%)** | **21/24 (87.5%)** | 14/20 (70.0%) |

## 2. Official Public `LongMemEval-S` (`N=60` Stratified Questions Across All 6 Categories)

- **Locira Neural ONNX Host CPU Deep-Recall Latency:** `p50=268.36 ms`, `p95=357.88 ms` (Zero-Download Lexical CPU: `p50=3.10 ms`, `p95=4.02 ms`)

| Arm | Judge Accuracy | Avg Token-F1 | single-session-user | single-session-assistant | single-session-preference | multi-session | temporal-reasoning | knowledge-update |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| Locira v4.0 *(Lexical CPU baseline, `3.10 ms`)* | `34/60 (56.7%)` | `0.134` | 8/10 (80.0%) | 9/10 (90.0%) | 0/10 (0.0%) | 2/10 (20.0%) | 9/10 (90.0%) | 6/10 (60.0%) |
| Naive Flat RAG (top-6) | **44/60 (73.3%)** | `0.126` | 9/10 (90.0%) | 9/10 (90.0%) | 7/10 (70.0%) | 3/10 (30.0%) | 8/10 (80.0%) | 8/10 (80.0%) |
| **Locira v4.0 (Neural ONNX CPU)** | **46/60 (76.7%)** | `0.122` | **9/10 (90.0%)** | **9/10 (90.0%)** | **7/10 (70.0%)** | **4/10 (40.0%)** | 7/10 (70.0%) | **10/10 (100.0%)** |

### Key Neural ONNX Highlights
- **`LoCoMo` (`+7.2 pp` over Naive Flat RAG, `+28.9 pp` over Lexical CPU):** Single-Hop jumped to `35.0%` vs `20.0%` Naive, Open-Domain doubled to `46.2%` vs `23.1%`, Temporal hit `85.0%` vs `75.0%`, and Multi-Hop hit `87.5%` vs `75.0%`, all at `47.62 ms p50` on host CPU.
- **`LongMemEval-S` (`+3.4 pp` over Naive Flat RAG, `+20.0 pp` over Lexical CPU):** Knowledge-Update achieved **`10/10 (100.0%)`** vs Naive `80.0%` and Multi-Session hit `40.0%` vs `30.0%`, powered by `700`-char overlapping MaxP sliding-window ONNX reranking and Stage-1 channel diversity survival into Stage-2.

