# Locira Technical Paper (Summary)

**Version:** `v2.0.0` · **License:** Apache-2.0 · 7-crate Rust workspace (`Cargo.toml`).

## Summary
**Locira** stores portable, verified memory outside model weights — combining a **Permanent Brain** (`~/.locira/permanent/`), **Project Brains** (`<project>/.locira/`), **7 neuroanatomical regions**, a **7-intern parallel CPU recall pipeline**, a **3-win Mastery Gate** with **Amygdala Quarantine**, bi-temporal `belief_triples` (`--as-of`), **Sleep / Dream Lab**, **Proactive Curiosity**, **SIM + 5-gate CRSI**, and a **3D WebGL2/WebXR viewer**.

## Architecture Comparison

| Feature | Static `CLAUDE.md` | Naive RAG | **Locira `v2.0.0`** |
| :--- | :---: | :---: | :--- |
| **CPU recall speed** | — | `20–250 ms` | **`1.24 ms`** lexical · **`11.01 ms`** warm ONNX |
| **Cloud needed** | Local | Often embed API | **None (100% local CPU)** |
| **Skill gate** | Manual | None | **`>= 3` wins across `>= 2` sessions** |
| **Version changes** | Manual | Collides | **Bi-temporal `--as-of` (`73%–100%`)** |
| **Turn token cost** | Re-sent | Re-sent | **`−75.2%` to `−76.5%`** with `--delta` |

## Key Measured Results (`0` Cloud Calls)

| Benchmark | Baseline / Naive | **Locira** |
| :--- | :---: | :---: |
| **`LoCoMo` (`N=1,986`, `Qwen4-35B`)** | `60.7%` (no mem: `22.5%`) | **`71.5%` (`+10.8 pp`)**, `36.46 ms` CPU `p50` |
| **`LongMemEval-S` (`N=500`, `Qwen4-35B`)** | `66.0%` | **`76.4%` (`+10.4 pp`)**, `223.60 ms` CPU `p50` |
| **`LongMemEval-S` multi-session (`N=30`)** | `16.7%` (pre-sleep `36.7%`) | **`46.7%`** after `locira sleep` (**`−40%` latency**) |
| **3-Era Bi-Temporal (`0.8B`–`35B`, `30` Qs)** | `0.0%–43.3%` | **`73.3%–100.0%`** |
| **Breaking APIs (`36` Python tests)** | `30.6%` (`11/36`) | **`100.0%` (`36/36`)** |
| **Lean 4 Arena (`5` exams, `Inkling-2-Mini`)** | `12/12` (`16.7` turns) | **`58/60` (`96.7%`)**, **`−19.6%` turns, `−22.5%` tools, `−12.8%` tokens** |
| **Stochastic Calculus A/B (`60` cycles)** | `68.3%` | **`78.3%` (`+10.0 pp`)**, `1,886` collision edges |
| **11-Harness Container Install** | — | **`11/11` passed** |

## Key Settings & Formulas (Short)
- **7 interns:** `permanent`, `visual`, `archivist` (FTS5), `associator` (`int8`/1-bit + optional `bge-small`), `connector` (graph), `historian` (timelines), `auditor` (warnings).
- **Fusion:** Weighted RRF (`K = 60`) + spreading activation (`0.15`) + convergence (`0.25`) + optional CPU MiniLM reranker (`0.78` rerank / `0.22` Stage-1 blend).
- **Mastery Gate:** `>= 3` wins, `>= 2` sessions, `trust >= 0.75`, `fail_ratio <= 0.20`. Trust `< 0.35` quarantines to `amygdala`.
- **5-Gate CRSI:** target gain `> 0.01`, predicted fix match, held-out drop `>= -0.01`, `p95 <= 25 ms`, `>= 2` seeds; rollback in `~5.7–6.3 ms`.
- **Scrubber:** redacts keys, tokens, JWTs, PEM blocks, and high-entropy secrets before writing to disk.

## Honest Limits
- Sub-1B models (`0.8B`) can be confused by negative `DO NOT DO` snippets; enable `--small-model`.
- Neural vectors score `81.6%` on `LoCoMo` Cat-5 abstention vs. `85.9%` strict lexical TF-IDF.
- Turn-1 novel problems with zero prior memory still rely on strong base-model reasoning.

See [../benchmarks/README.md](../benchmarks/README.md) for raw scorecards.
