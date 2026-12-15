# Counterfactual Flip & Decoy-Injection Benchmark Results

- **Mode:** `mock` (`deterministic_brief_eval`)
- **ONNX CPU Embeddings:** `disabled (lexical)`
- **Adversarial Noise:** `120` near-miss lexical decoys + `2` unrelated sub-brains

| Metric | Naive Flat RAG (Clean) | Naive Flat RAG (+Decoys) | **Locira (Clean)** | **Locira (+Decoys)** |
| :--- | :---: | :---: | :---: | :---: |
| **Clean Counterfactual Flip (v2, 0% stale v1)** | 0.0% | 0.0% | **100.0%** | **100.0%** |
| **Raw v2 Recall (ignoring stale leaks)** | 100.0% | 83.3% | **100.0%** | **100.0%** |
| **Time-Machine Recovery (`--as-of t_v1`)** | — | — | **100.0%** | **100.0%** |
| **Invariant Control Integrity** | 100.0% | 100.0% | **100.0%** | **100.0%** |
| **False-Flip Rate** | — | — | **0.0%** | **0.0%** |

**Decoy Drop (`Clean -> +120 Decoys`):** Locira **`+0.0 pp`** vs. Naive Flat RAG **`+0.0 pp`**.
