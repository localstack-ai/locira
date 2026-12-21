# Executable Python Coding Results

Verified via isolated `python3 -I` unit tests (`10` tasks: `6` adapt + `4` held-out).

| Model | Cold Start | Confusable Naive RAG | **Locira** |
| :--- | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | `0/10` | `10/10` (`6/6, 4/4`) | **`10/10` (`6/6, 4/4`)** |
| `Qwen4-35B-A3B-Unbound` | `0/10` | `10/10` (`6/6, 4/4`) | **`10/10` (`6/6, 4/4`)** |

Zero Locira misses across both models.
