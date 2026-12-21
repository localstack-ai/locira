# Sandboxed Lean 4 Arena Results (Runs #9–#12)

`12` held-out Lean `4.36.0` proofs (`lt1–lt12`) verified by the Lean kernel inside `--cap-drop=ALL` Docker (`Inkling-2-Mini-IQ4R`, `reasoning = max`).

## Exam Summary

| Arm | Pass Rate | Avg Turns | Tool Calls | Avg Time | Total Tokens |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Stock Baseline (`R9 C0`)** | `12/12 (100%)` | `16.67` | `197` | `171.1 s` | `1,017,907` |
| **Best Single Exam (`R11 C0`)** | **`12/12 (100%)`** | **`12.92` (`−22.5%`)** | **`146` (`−25.9%`)** | `133.5 s` | **`796,970` (`−21.7%`)** |
| **Fastest Exam (`R11 C4`)** | `11/12 (91.7%)` | `13.25` | `152` | **`129.9 s` (`−24.1%`)** | `813,138` |
| **5-Exam Avg (`R11–R12`, `60` runs)** | **`58/60 (96.7%)`** | **`13.40` (`−19.6%`)** | **`152.6` (`−22.5%`)** | **`151.1 s` (`−11.7%`)** | **`887,430` (`−12.8%`)** |

- **Biggest per-task wins:** `lt3_sum_squares` (`−58%` turns, **`4.0×` faster**, `−71%` tokens), `lt9_expr_compiler_correct` (`−53%` turns, `−40%` tokens), `lt12_gcd_dvd` (`−43%` turns, `−35%` tokens).
- **Brain learned:** `5` permanent + `8` project graduated playbooks (`0` quarantined), `20` auto-verified discoveries, `~1,000` tokens injected per turn (`~0.5%` of `200k`).
- **Note:** Because Stock already scores `12/12` here, these runs measure efficiency gains rather than pass-rate lift.

Data: [lean4_arena_scorecard.json](./lean4_arena_scorecard.json).
