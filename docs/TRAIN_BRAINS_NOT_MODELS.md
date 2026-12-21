# Train Brains, Not Models (Summary)

**Core idea:** Keep the AI model small, fast, and frozen — put domain expertise in a portable, verification-gated **Locira brain** instead of retraining weights.

## Why Weights Alone Fail
1. **Goes stale fast:** APIs, repos, and rules change daily; retraining lags behind.
2. **Forgetting:** Fine-tuning narrow skills can hurt general reasoning.
3. **Locked to one model:** A LoRA adapter breaks when you upgrade models or switch apps.
4. **Slow & expensive:** Big reasoning models burn compute rediscovering simple errors.

## Why Fast + Competent Model + Trained Brain Wins
- **Speed multiplies learning:** A fast local model (`115–145 tok/s`) runs `4–8×` more try–verify–sleep loops per hour.
- **100% portable:** Switch models or coding harnesses with zero retraining (verified **Hermes → Pi** `~5.5 MB` SQLite brain transplant).
- **5 primitives that make memory trainable:**
  1. **Mastery Gate:** `>= 3` wins across `>= 2` sessions before promoting to `basal_ganglia`.
  2. **Amygdala Quarantine:** Locks bad patterns in `warnings[]`, never mixed into good advice.
  3. **Bi-Temporal Truth:** `--as-of` separates `v1 → v2 → v3` without collisions.
  4. **Sleep, Dream Lab & Curiosity:** Distills facts, flags conflicts, and tests hypotheses inside isolated sandboxes.
  5. **5-Gate CRSI:** Blocks overfitted tuning with `~6 ms` rollback.

## Proof Points (`0` Cloud Calls)

| Test | Baseline / Naive RAG | **With Trained Brain** |
| :--- | :---: | :---: |
| **3-Era Bi-Temporal (`0.8B`–`35B`)** | `0.0%–43.3%` | **`73.3%–100.0%`** |
| **Breaking APIs (`3B`, `Inkling`, `35B`)** | `30.6%` (`11/36`) | **`100.0%` (`36/36`)** |
| **`LoCoMo` (`1,986` Qs) / `LongMemEval-S` (`500` Qs)** | `60.7%` / `66.0%` | **`71.5%`** / **`76.4%`** |
| **Offline `locira sleep` (`N=30` multi-session)** | `16.7%` (pre: `36.7%`) | **`46.7%`** (**`−40%` latency**) |
| **Lean 4 Arena (`5` exams)** | `12/12` (`16.7` turns) | **`58/60`**, `−19.6%` turns, `−22.5%` tools, `−12.8%` tokens |
| **10-Turn Token Overhead (`--delta`)** | `2,240` tokens | **`527–556` tokens (`−75%+`)** |

## Honest Limits
- Sub-1B models need `--small-model` to avoid negative-example confusion.
- A brain cannot replace strong reasoning on completely novel turn-1 problems.
- Every domain needs a reality check (tests, simulators, papers, or user corrections) so bad guesses don't graduate.

See [TRAIN_BRAINS_NOT_MODELS_SIMPLE.md](./TRAIN_BRAINS_NOT_MODELS_SIMPLE.md) and [TECHNICAL_PAPER.md](./TECHNICAL_PAPER.md).
