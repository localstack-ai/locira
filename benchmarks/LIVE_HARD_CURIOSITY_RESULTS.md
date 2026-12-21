# Live Hard Multi-Model Benchmark (ONNX CPU)

Tested `Inkling-2-Mini-IQ4R` and `Qwen4-35B-A3B-Unbound` with local CPU ONNX enabled (`2026-12-11`).

| Model | No Memory | Naive RAG | **Locira** | CRSI (Suite 5) | CPU Recall `p50 / p95` |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini` | `15/44 (34.1%)` | `59/60 (98.3%)` | **`58/60 (96.7%)`** | **`6/6`** (`6.94 ms` rollback) | `123.7 / 131.6 ms` |
| `Qwen4-35B` | `15/44 (34.1%)` | `56/60 (93.3%)` | **`59/60 (98.3%, +5.0 pp)`** | **`6/6`** (`7.00 ms` rollback) | `123.6 / 131.2 ms` |

- `Qwen4-35B` scored `16/16` on Haystack+Poison, `12/12` `LoCoMo-Hard`, `16/16` `LongMemEval-Hard`, and `15/16` Cross-Project+Quarantine (`4/4` quarantine vs. `2/4` Naive).
- Misses: `r4_vesper` & `q3_bad_retry` on `Inkling`; `u2_idem` on `Qwen4`.
