# Small / Edge CPU Model Ladder (`0.8B`–`3B`)

Pure CPU (`llama-server -ngl 0`, `--reasoning off`) across 4 tests: executable Python coding, CRSI anti-poisoning, `644`-item haystack, and 3-era bi-temporal queries.

| Model | Coding (Cold / Naive / **Locira**) | CRSI Target / Held-Out | `644`-Item Haystack (Naive → **Locira**) | 3-Era Chain (Naive → **Locira**) |
| :--- | :---: | :---: | :---: | :---: |
| `Qwen3.5-0.8B` (`508 MB`) | `0/10` / `9/10` / `6/10` *(note: `--small-model` lifts to `7/10`)* | `9/12`, `7/8` *(blocked)* | `10/16` → **`15/16`** | `36.7%` → **`96.7%`** |
| `Qwen3.5-2B` (`1.2 GB`) | `0/10` / `10/10` / **`10/10`** | **`12/12`, `7/8`** | `13/16` → **`15/16`** | `0.0%` → **`73.3%`** |
| `Gemma-4-E2B` (`2.9 GB`) | `0/10` / `10/10` / `9/10` | **`12/12`, `8/8`** | `15/16` → **`16/16`** | `23.3%` → **`100.0%`** |
| `Granite-4.2-3B` (`2.1 GB`) | `0/10` / `7/10` / **`10/10` (`+30 pp`)** | `10/12`, `6/8` *(blocked)* | `15/16` → **`15/16`** | `43.3%` → **`100.0%`** |

- Overfitted probes were blocked on all 4 models with **`5.89–6.33 ms`** rollback.
- Sub-1B models are sensitive to verbatim `DO NOT DO` snippets — use `--small-model`.
