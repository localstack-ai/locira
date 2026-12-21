# Hard Multi-Model Benchmark (Lexical CPU)

Tested `Inkling-2-Mini-IQ4R` and `Qwen4-35B-A3B-Unbound` without ONNX downloads (`2026-12-10`).

| Model | No Memory | Naive RAG | **Locira** | CRSI (Suite 5) | CPU Recall `p50 / p95` |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini` | `15/44 (34.1%)` | `58/60 (96.7%)` | **`59/60 (98.3%, +1.6 pp)`** | **`6/6`** (`5.78 ms` rollback) | `1.51 / 2.06 ms` |
| `Qwen4-35B` | `15/44 (34.1%)` | `56/60 (93.3%)` | **`59/60 (98.3%, +5.0 pp)`** | **`6/6`** (`5.59 ms` rollback) | `1.54 / 2.09 ms` |

- Both hit `12/12` `LoCoMo-Hard`, `16/16` `LongMemEval-Hard`, and `4/4` Amygdala Quarantine (vs. `3/4` and `2/4` Naive).
- Single miss each: `r4_vesper` (`Inkling`), `u2_idem` (`Qwen4`).
