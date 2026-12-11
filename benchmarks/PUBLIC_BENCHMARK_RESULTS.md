# Locira v4.0 Official Public Benchmark Results (`LoCoMo` & `LongMemEval-S`)

- **Generated:** `2026-12-10T22:32:20Z`
- **Model & Judge:** `Qwen4-35B-A3B-Unbound` (`http://127.0.0.1:8000/v1`)
- **Thinking / Decoding:** Thinking **OFF** (`chat_template_kwargs: {"enable_thinking": false}`, `temperature: 0.0`) across QA, Judge, and `locira sleep`
- **Integrity Note:** Unmodified public questions and ground-truth references from `snap-research/locomo` and `xiaowu0162/longmemeval-cleaned`. Locira ran on host CPU (`BAAI/bge-small-en-v1.5-int8` + `cross-encoder/ms-marco-MiniLM-L-6-v2-int8` ONNX + FTS5 + graph + historian) with `0` cloud calls.

## 1. Official Public `LoCoMo` (`N=1986` Full Dataset Across All 10 Conversations & 5 Categories)

- **Locira Host CPU Deep-Recall Latency:** `p50=36.46 ms`, `p95=46.66 ms`

| Arm | Judge Accuracy | Avg Normalized Token-F1 | Single-Hop (Cat 1) | Temporal (Cat 2) | Open-Domain (Cat 3) | Multi-Hop (Cat 4) | Adversarial Abstention (Cat 5) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| No Memory | **446/1986 (22.5%)** | `0.225` | 0/282 (0.0%) | 0/321 (0.0%) | 0/96 (0.0%) | 0/841 (0.0%) | 446/446 (100.0%) |
| Naive Flat RAG (top-6) | **1205/1986 (60.7%)** | `0.294` | 61/282 (21.6%) | 184/321 (57.3%) | 24/96 (25.0%) | 553/841 (65.8%) | 383/446 (85.9%) |
| **Locira v4.0 (Neural ONNX CPU)** | **1420/1986 (71.5%)** | `0.299` | 104/282 (36.9%) | 237/321 (73.8%) | 33/96 (34.4%) | 682/841 (81.1%) | 364/446 (81.6%) |

## 2. Official Public `LongMemEval-S` (`N=500` Full Dataset Across All 6 Question Categories)

- **Locira Host CPU Deep-Recall Latency:** `p50=223.6 ms`, `p95=280.85 ms`

| Arm | Judge Accuracy | Avg Token-F1 | single-session-user | single-session-assistant | single-session-preference | multi-session | temporal-reasoning | knowledge-update |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| Naive Flat RAG (top-6) | **330/500 (66.0%)** | `0.153` | 62/70 (88.6%) | 44/56 (78.6%) | 20/30 (66.7%) | 60/133 (45.1%) | 75/133 (56.4%) | 69/78 (88.5%) |
| **Locira v4.0 (Neural ONNX CPU)** | **382/500 (76.4%)** | `0.159` | 66/70 (94.3%) | 44/56 (78.6%) | 23/30 (76.7%) | 86/133 (64.7%) | 94/133 (70.7%) | 69/78 (88.5%) |

## 3. `LongMemEval-S` `multi-session` With vs. Without `locira sleep` (`N=30`)

- **Atomic Facts Extracted by Sleep:** `3610` (plus `0` semantic/playbook clusters)
- **CPU Recall Latency:** `p50=217.56 ms` before sleep -> `p50=130.32 ms` after sleep

| Arm | `multi-session` Judge Accuracy | Avg Token-F1 |
| :--- | :---: | :---: |
| Naive Flat RAG (top-6) | **5/30 (16.7%)** | `0.052` |
| Locira ONNX (Before Sleep) | **11/30 (36.7%)** | `0.060` |
| **Locira ONNX + `locira sleep` Atomic Facts** | **14/30 (46.7%)** | `0.064` |

*(Note: 29/30 consolidation runs completed with zero parse warnings; 1 task `dd2973ad` logged 1 batch JSON syntax warning while extracting `135` facts across its remaining batches.)*

## 4. Zero-Download Lexical CPU Reference (Prior Stratified Slice Without ONNX)

Evaluated cleanly with `LOCIRA_DISABLE_ONNX` semantics (zero model downloads; `FTS5 + int8 + graph + historian` only) on the stratified slices (`2026-12-10T19:19:36Z`):

| Benchmark Slice | Naive Flat RAG (top-6) | Locira v4.0 *(Lexical CPU)* | Host CPU `p50` / `p95` |
| :--- | :---: | :---: | :---: |
| `LoCoMo` (`N=97`) | `39/97 (40.2%)` (`0.157` F1) | `37/97 (38.1%)` (`0.144` F1) | `2.51 ms` / `2.84 ms` |
| `LongMemEval-S` (`N=60`) | `35/60 (58.3%)` (`0.148` F1) | `34/60 (56.7%)` (`0.134` F1) | `3.10 ms` / `4.02 ms` |

To enable Neural ONNX CPU locally:
```bash
locira models pull --role text_embed && locira models pull --role reranker
```


