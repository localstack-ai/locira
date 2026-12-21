# Evolving-API Coding Benchmark (`v1 → v2 → v3`)

`4` breaking Python APIs across `3` eras (`12` isolated `python3 -I` unit tests/model, `120` distracting PR logs).

| Model | Naive RAG (`v3 / v2 / v1`) | **Locira (`v3 / v2 / v1`)** | Uplift |
| :--- | :---: | :---: | :---: |
| `Granite-4.2-3B` | `3/12` (`25.0%`) | **`12/12` (`100.0%`)** | **`+75.0 pp`** |
| `Inkling-2-Mini` | `2/12` (`16.7%`) | **`12/12` (`100.0%`)** | **`+83.3 pp`** |
| `Qwen4-35B` | `6/12` (`50.0%`) | **`12/12` (`100.0%`)** | **`+50.0 pp`** |

Aggregate: **`36/36 (100%)`** vs. `11/36 (30.6%)` Naive RAG (`0` Locira misses).
