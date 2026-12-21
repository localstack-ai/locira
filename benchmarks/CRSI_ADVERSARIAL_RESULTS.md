# CRSI & Adversarial Stress Results

Tested on `Inkling-2-Mini-IQ4R` and `Qwen4-35B-A3B-Unbound` (`target/release/locira`).

## 1. Anti-Poisoning & Rollback (Track A: `12` Target + `8` Held-Out)

| Model | Cold | Unbounded Reflection | **Locira Mastery + CRSI** | Overfit Probe | Rollback |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini` | `0/12, 0/8` | `12/12, 8/8` | **`12/12, 8/8`** | **Blocked** (`0/8` held-out) | `5.70 ms` |
| `Qwen4-35B` | `0/12, 0/8` | `7/12, 6/8` *(poisoned)* | **`12/12, 8/8`** | **Blocked** (`2/8` held-out) | `6.06 ms` |

## 2. Haystack, 3-Era Time Travel & Token Diet

| Model | `644`-Item Haystack (NoMem / Naive / Stuffed / **Locira**) | Avg Tokens (Stuffed → **Locira**) | 3-Era Chain (Naive → **Locira**) |
| :--- | :---: | :---: | :---: |
| `Inkling-2-Mini` | `4/16` / `15/16` / `15/16` / **`16/16`** | `631.6` → **`231.7` (`−63%`)** | `20.0%` → **`96.7%` (`+76.7 pp`)** |
| `Qwen4-35B` | `4/16` / `15/16` / `15/16` / **`16/16`** | `631.6` → **`231.8` (`−63%`)** | `0.0%` → **`100.0%` (`+100 pp`)** |

- **2,000-item CPU recall:** `1.89 ms` p50 / `2.46 ms` p95 (`1.88 ms/item` ingest).
- **10-turn `--delta`:** `2,240 → 527` tokens (**`−76.5%`**, `55` unchanged items skipped).
