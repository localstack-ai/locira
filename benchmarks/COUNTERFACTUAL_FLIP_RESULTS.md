# Counterfactual Flip & Decoy Results

Mock lexical check with `120` near-miss decoys + `2` unrelated sub-brains.

| Metric | Naive RAG (Clean / +Decoys) | **Locira (Clean / +Decoys)** |
| :--- | :---: | :---: |
| **Clean `v1 → v2` flip (`0%` stale `v1`)** | `0.0%` / `0.0%` | **`100.0%` / `100.0%`** |
| **Raw `v2` recall** | `100.0%` / `83.3%` | **`100.0%` / `100.0%`** |
| **Time-machine `--as-of t_v1`** | — | **`100.0%` / `100.0%`** |
| **Invariant controls / False-flip rate** | `100.0%` / — | **`100.0%` / `0.0%`** |
