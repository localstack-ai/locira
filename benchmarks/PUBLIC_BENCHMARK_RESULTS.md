# Locira v4.0 Official Public Benchmark Results (`LoCoMo` & `LongMemEval-S`)

- **Generated:** `2026-12-10T19:19:36Z`
- **Model & Judge:** `Qwen4-35B-A3B-Unbound` (`http://127.0.0.1:8000/v1`)
- **Integrity Note:** Unmodified public questions and ground-truth references from `snap-research/locomo` and `xiaowu0162/longmemeval-cleaned`. Locira ran on host CPU (`FTS5 + int8 + graph + historian`) with `0` cloud calls.

## 1. Official Public `LoCoMo` (`N=97` Stratified Questions Across All 5 Categories)

- **Locira Host CPU Deep-Recall Latency:** `p50=2.51 ms`, `p95=2.84 ms`

| Arm | Judge Accuracy | Avg Normalized Token-F1 | Single-Hop (Cat 1) | Temporal (Cat 2) | Open-Domain (Cat 3) | Multi-Hop (Cat 4) | Adversarial Abstention (Cat 5) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| No Memory | **8/97 (8.2%)** | `0.082` | 0/20 (0.0%) | 0/20 (0.0%) | 0/13 (0.0%) | 0/24 (0.0%) | 8/20 (40.0%) |
| Naive Flat RAG (top-6) | **39/97 (40.2%)** | `0.157` | 2/20 (10.0%) | 13/20 (65.0%) | 0/13 (0.0%) | 17/24 (70.8%) | 7/20 (35.0%) |
| **Locira v4.0** | **37/97 (38.1%)** | `0.144` | 2/20 (10.0%) | 12/20 (60.0%) | 2/13 (15.4%) | 15/24 (62.5%) | 6/20 (30.0%) |

## 2. Official Public `LongMemEval-S` (`N=60` Stratified Questions Across All 6 Categories)

- **Locira Host CPU Deep-Recall Latency:** `p50=3.1 ms`, `p95=4.02 ms`

| Arm | Judge Accuracy | Avg Token-F1 | single-session-user | single-session-assistant | single-session-preference | multi-session | temporal-reasoning | knowledge-update |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| Naive Flat RAG (top-6) | **35/60 (58.3%)** | `0.148` | 8/10 (80.0%) | 9/10 (90.0%) | 0/10 (0.0%) | 3/10 (30.0%) | 8/10 (80.0%) | 7/10 (70.0%) |
| **Locira v4.0** | **34/60 (56.7%)** | `0.134` | 8/10 (80.0%) | 9/10 (90.0%) | 0/10 (0.0%) | 2/10 (20.0%) | 9/10 (90.0%) | 6/10 (60.0%) |

