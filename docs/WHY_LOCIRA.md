# Why Locira?

Plain comparison of **Locira** vs. static prompts (`CLAUDE.md`), naive vector RAG, and cloud/LLM memory tools.

## Side-by-Side

| Feature | Static `CLAUDE.md` | Naive RAG | Cloud / LLM Memory | **Locira `v2.0.0`** |
| :--- | :---: | :---: | :---: | :--- |
| **Recall speed** | Static | `20–250 ms` | `150–1,500+ ms` | **`1.4–2.0 ms`** lexical · **`11 ms`** warm ONNX |
| **Runs offline on CPU** | Yes | Usually no | Usually no | **Yes (100% local Rust + SQLite)** |
| **3-win skill gate** | Manual | No | Heuristic | **Yes (`>= 3` wins, `>= 2` sessions)** |
| **Quarantines bad hacks** | No | No | Partial | **Yes (Amygdala `warnings[]`)** |
| **Tracks changing facts** | Manual | Collides | LLM graph | **Yes (deterministic `--as-of`)** |
| **Multi-turn token savings** | Re-sent | Re-sent | Re-sent | **`−75%+` with `--delta`** |

## 6-Model Scaling Results (`0.8B`–`35B`)

| Model | 3-Era Chain (Naive → **Locira**) | Python Coding (`0/10` cold) | Breaking APIs (Naive → **Locira**) |
| :--- | :---: | :---: | :---: |
| `Qwen3.5-0.8B` | `36.7%` → **`96.7%`** | `6/10` (`7/10` `--small-model`) | — |
| `Qwen3.5-2B` | `0.0%` → **`73.3%`** | **`10/10`** | — |
| `Gemma-4-E2B` | `23.3%` → **`100.0%`** | `9/10` | — |
| `Granite-4.2-3B` | `43.3%` → **`100.0%`** | **`10/10`** (`+30 pp` vs Naive) | `25.0%` → **`100.0%`** |
| `Inkling-2-Mini` | `20.0%` → **`96.7%`** | **`10/10`** | `16.7%` → **`100.0%`** |
| `Qwen4-35B` | `0.0%` → **`100.0%`** | **`10/10`** | `50.0%` → **`100.0%`** |

- **Public benchmarks (`Qwen4-35B`, thinking off):** `LoCoMo` `60.7%` → **`71.5%`** (`36.5 ms` CPU) · `LongMemEval-S` `66.0%` → **`76.4%`** · `locira sleep` multi-session `16.7%` → **`46.7%`** (`−40%` latency).
- **Anti-poisoning (CRSI):** Blocked overfitted probes across all 6 models with `5.7–6.3 ms` rollback.
- **644-item haystack:** `16/16 (100%)` on `Inkling-2-Mini` & `Qwen4-35B` with **`−63.3%` tokens** vs. Stuffed RAG.

## When NOT to Pick Locira
- You only need a 10-line static style guide (`CLAUDE.md` is simpler).
- You are searching giant prose books/PDFs (pair Locira with a page index).
- Sub-1B models without `--small-model`.
