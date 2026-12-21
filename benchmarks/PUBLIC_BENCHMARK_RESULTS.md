# Public Benchmarks (`LoCoMo` & `LongMemEval-S`)

Local `Qwen4-35B-A3B-Unbound` (`thinking OFF`, `temp=0.0`, **`0` cloud calls**), CPU ONNX (`bge-small` + `MiniLM`).

## 1. Full Datasets

| Benchmark | No Memory | Naive RAG (top-6) | **Locira (ONNX CPU)** | CPU Recall `p50 / p95` |
| :--- | :---: | :---: | :---: | :---: |
| **`LoCoMo` (`N=1,986`)** | `22.5%` (`446`) | `60.7%` (`1,205`) | **`71.5%` (`1,420`, `+10.8 pp`)** | `36.46 / 46.66 ms` |
| **`LongMemEval-S` (`N=500`)** | — | `66.0%` (`330`) | **`76.4%` (`382`, `+10.4 pp`)** | `223.60 / 280.85 ms` |

- **`LoCoMo` gains:** Single-Hop `21.6% → 36.9%`, Temporal `57.3% → 73.8%`, Open-Domain `25.0% → 34.4%`, Multi-Hop `65.8% → 81.1%`, Adversarial `85.9% → 81.6%`.
- **`LongMemEval-S` gains:** Multi-Session `45.1% → 64.7%` (`+19.6 pp`), Temporal `56.4% → 70.7%` (`+14.3 pp`), Preference `66.7% → 76.7%`, User `88.6% → 94.3%`.

## 2. Effect of Offline `locira sleep` (`LongMemEval-S` multi-session, `N=30`)

| Arm | Accuracy | CPU `p50` |
| :--- | :---: | :---: |
| Naive Flat RAG | `16.7%` (`5/30`) | — |
| Locira (before sleep) | `36.7%` (`11/30`) | `217.56 ms` |
| **Locira + `locira sleep`** (`3,610` facts) | **`46.7%` (`14/30`)** | **`130.32 ms` (`−40%`)** |

## 3. Lexical-Only CPU Reference (No ONNX Downloads)

- `LoCoMo` (`N=97`): `38.1%` vs. `40.2%` Naive (`2.51 ms` `p50`).
- `LongMemEval-S` (`N=60`): `56.7%` vs. `58.3%` Naive (`3.10 ms` `p50`).

Enable ONNX: `locira models pull --role text_embed && locira models pull --role reranker`.
