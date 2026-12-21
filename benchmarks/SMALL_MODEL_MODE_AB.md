# `--small-model` Mode A/B (`Qwen3.5-0.8B`)

Isolated `python3 -I` unit tests (`10` tasks: `6` adapt + `4` held-out) comparing `0.8B` with `--small-model` enabled (`anti_pattern` and warning bodies stripped).

| Model | Cold | Naive RAG | Locira (`--small-model`) |
| :--- | :---: | :---: | :---: |
| `Qwen3.5-0.8B-Q4_K_M` | `0/10` | `9/10` (`5/6, 4/4`) | **`7/10` (`4/6, 3/4`)** *(up from `6/10` default)* |

Use `--small-model` when running sub-1B models to reduce negative-example confusion.
