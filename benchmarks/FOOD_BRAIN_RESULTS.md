# Food Brain Overnight Training Results

Closed-book test (`0` web search, `Qwen4-35B-A3B-Unbound`) on `9` independent food-safety, cooking, and nutrition questions after `10.18 h` overnight training (`176` cycles, `11,786` active items).

## Main Results (`Q1–Q9`)

| Mode | Strict Pass | Weighted | `length` Timeouts | Mean Latency | Food Routed |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Control (no memory)** | `1/9 (11.1%)` | `11.1%` | `4/9` | `11.03 s` | — |
| **Main Brain + Food Plugin** | **`4/9 (44.4%)`** | **`50.0%`** | `2/9` | `9.67 s` | `7/9` |
| **Direct Food Sub-Brain** | `3/9 (33.3%)` | **`50.0%`** | **`1/9`** | **`9.18 s`** | `9/9` |

- **When covered and routed (`Q1`, `Q4`, `Q5`, `Q6`):** **`4/4 (100%)`** vs. `1/4 (25%)` Control.
- **Speedup:** `Q5` (Holt 1995 Satiety Index) went `FAIL → PASS` in **`1.49 s`** (`4×` faster; `12.4×` fewer thinking chars).
- **Honesty:** On unstudied `Q7`, Control hallucinated fake numbers while memory runs refused to guess.

## Key Lesson Found
A stale daemon kept Poke `#1` (alkaline Maillard) stuck open across `160` cycles (`41.5%` of items, `0` graduated playbooks). Even with `41.5%` skew, hybrid recall still answered every covered question cleanly. Fixes shipped in v2: 2-attempt poke cap, semantic sub-brain routing, and `module_verify` rotation.

Re-run: `python3 benchmarks/food_brain_ab_eval.py` · Data: [food_brain_ab_scorecard.json](./food_brain_ab_scorecard.json).
