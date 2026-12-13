# Sandboxed Lean 4 Self-Improvement Arena Results (Runs #9–#12)

- **Generated:** `2026-12-13T02:20:00Z`
- **Track & Compiler:** `lean4` — Lean `4.36.0` (core `Nat` / `List` / dependent `Vect` / inductive proofs, zero Mathlib)
- **Model & Reasoning:** `Inkling-2-Mini-IQ4R` (`http://host.docker.internal:8000/v1`, `reasoning_effort = "max"`)
- **Exam Mode:** Open-book (`exam_web = "on"`), `600s` wall limit per task, `40` max turns, containerized `--cap-drop=ALL`, `hermes_yolo = true` inside sandbox
- **Retrieval Engine:** Host CPU ONNX (`BAAI/bge-small-en-v1.5-int8` + `cross-encoder/ms-marco-MiniLM-L-6-v2-int8`), 7 parallel interns, `max_playbooks_packed = 4`, Hermes prefetch budget `1,400` tokens
- **Scorecard JSON:** [lean4_arena_scorecard.json](./lean4_arena_scorecard.json)

---

## 1. Held-Out Exam Progression (`12` Theorems per Exam)

Every exam scores **12 deterministic Lean 4 proof tasks** (`lt1`–`lt12`) verified strictly by the Lean 4.36.0 proof kernel (`reference_check.py`). Study cycles run on separate practice problems (`lp1`–`lp9`) and curiosity seeds between exams, followed by `locira sleep` + dreaming + CRSI between runs.

| Exam | Brain / Mode | Pass Rate | Avg Turns | Total Tool Calls | Avg Time / Task | Total Tokens | Output tok/s | Failures |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **Run #9 C0** *(Stock Baseline)* | `Hermes Stock Brain` (`control`) | **12/12 (`100.0%`)** | `16.67` | `197` | `171.1s` | `1,017,907` | `130.8` | None |
| **Run #9 C0** *(Cold Locira)* | `lean4-v2` (cold start) | `11/12` (`91.7%`) | `15.75` | `184` | `215.0s` | `1,147,400` | `129.0` | `lt11_bst_insert_correct` |
| **Run #10 C0** *(Pre-fix Brain)* | `lean4-v2` (pre-container YOLO fix) | `10/12` (`83.3%`) | `29.08` | `369` | `203.1s` | `2,031,187` | `126.0` | `lt10_fib_add`, `lt11` |
| **Run #11 C0** | `lean4-v2` (post-fix, trained) | **12/12 (`100.0%`)** | **`12.92`** | **`146`** | `133.5s` | **`796,970`** | `127.1` | None |
| **Run #11 C2** | `lean4-v2` (after 2 study cycles + sleep) | **12/12 (`100.0%`)** | `13.08` | `148` | `178.5s` | `982,595` | `126.7` | None |
| **Run #11 C4** | `lean4-v2` (after 4 study cycles + sleep) | `11/12` (`91.7%`) | `13.25` | `152` | **`129.9s`** | `813,138` | `108.6` | `lt11` *(630s timeout)* |
| **Run #12 C0** | `lean4-v2` (after end-of-run deep sleep + dream) | `11/12` (`91.7%`) | `13.75` | `157` | `162.0s` | `869,082` | `106.3` | `lt11` *(630s timeout)* |
| **Run #12 C2** | `lean4-v2` (after 6 total study cycles + sleep) | **12/12 (`100.0%`)** | `14.00` | `160` | `151.8s` | `975,364` | `126.2` | None |
| **Locira R11–R12 Avg** (`5` exams, `60` runs) | Trained `lean4-v2` | **58/60 (`96.7%`, `3×` `12/12`)** | **`13.40` (`-19.6%`)** | **`152.6` (`-22.5%`)** | **`151.1s` (`-11.7%`)** | **`887,430` (`-12.8%`)** | `123.0` | `lt11` (`2/5` timeouts); **55/55 (`100%`)** on `lt1`–`lt10`, `lt12` |

- **Best single exam (`Run #11 C0` vs. Stock):** `-22.5%` fewer turns (`12.92` vs. `16.67`), `-25.9%` fewer tool calls (`146` vs. `197`), and `-21.7%` fewer tokens (`796,970` vs. `1,017,907`) at `100.0%` (`12/12`) pass rate.
- **Fastest full exam (`Run #11 C4`):** `1,559.3s` total wall time vs. `2,053.2s` Stock (`129.9s` vs. `171.1s` avg per task, `-24.1%` faster).

---

## 2. Per-Task Comparison (Stock `R9 C0` vs. Locira `R11–R12` Avg)

| Task | Stock Baseline (`R9 C0`) | Locira `R11–R12` (5-exam avg) | Turn / Speed Delta |
| :--- | :--- | :--- | :--- |
| `lt1_rev_acc` | `PASS` · `11t` · `55.1s` · `36,118 tok` | **`5/5 PASS`** · **`8.0t`** · **`37.7s`** · `31,787 tok` | `-27%` turns, **`-32%` time** |
| `lt2_tree_inorder_mirror` | `PASS` · `11t` · `28.9s` · `36,508 tok` | **`5/5 PASS`** · **`8.8t`** · `30.1s` · `31,870 tok` | `-20%` turns, `-13%` tokens |
| `lt3_sum_squares` | `PASS` · `16t` · `90.8s` · `77,487 tok` | **`5/5 PASS`** · **`6.8t`** · **`22.5s`** · **`22,844 tok`** | **`-58%` turns, `4.0×` faster, `-71%` tokens** |
| `lt4_filter_length` | `PASS` · `13t` · `48.7s` · `43,042 tok` | **`5/5 PASS`** · **`7.6t`** · **`19.6s`** · **`27,766 tok`** | **`-42%` turns, `2.5×` faster** |
| `lt5_cantor` | `PASS` · `5t` · `19.8s` · `17,120 tok` | `5/5 PASS` · `9.2t` · `40.1s` · `39,874 tok` | `+4.2t` slower vs. lucky Stock 5t |
| `lt6_insertion_sort_sorted` | `PASS` · `17t` · `452.0s` · `163,343 tok` | **`5/5 PASS`** · `17.2t` · **`349.8s`** · `133,173 tok` | **`-102.2s` faster, `-18%` tokens** |
| `lt7_insertion_sort_count` | `PASS` · `8t` · `61.7s` · `36,419 tok` | `5/5 PASS` · `10.2t` · `77.2s` · `52,634 tok` | `+2.2t` |
| `lt8_vect_append_toList` | `PASS` · `6t` · `68.8s` · `30,932 tok` | `5/5 PASS` · `13.6t` · `115.2s` · `64,977 tok` | `+7.6t` |
| `lt9_expr_compiler_correct` | `PASS` · `30t` · `235.8s` · `134,063 tok` | **`5/5 PASS`** · **`14.0t`** · **`148.1s`** · **`79,835 tok`** | **`-53%` turns, `-37%` time, `-40%` tokens** |
| `lt10_fib_add` | `PASS` · `6t` · `79.5s` · `37,975 tok` | `5/5 PASS` · `14.8t` · `182.9s` · `91,510 tok` | `+8.8t` vs. Stock |
| `lt11_bst_insert_correct` | `PASS` · `46t` · `630.0s` · `257,755 tok` | `3/5 PASS` · **`33.0t`** · **`529.6s`** · `214,926 tok` | `-13t` avg when passing, `2/5` timed out at `630s` |
| `lt12_gcd_dvd` | `PASS` · `31t` · `282.0s` · `147,145 tok` | **`5/5 PASS`** · **`17.6t`** · `260.8s` · **`96,234 tok`** | **`-43%` turns, `-35%` tokens** |

---

## 3. Autonomous Learning & Recall Footprint (`lean4-v2`)

Across Study Cycles `1`–`9` (`lp1`–`lp9` practice tasks) and Sleep/Dream cycles in Runs #9–#12:

- **Permanent Brain (`lean4-v2/locira_home`):** `70` items, `70` graph links, **`5` graduated lessons** (promoted to Basal Ganglia), `1` probationary lesson.
- **Project Brain (`lean4-v2/projects/lean4`):** `237` items, `360` graph links, **`8` graduated playbooks**, `3` probationary, `128` candidates, **`0` quarantined** — plus `6/6` study practice passes across Runs #11–#12.
- **Autonomous Discovery Self-Validation:** `29` `self_researched` discoveries (`20` auto-verified, `1` auto-debunked, `8` `PARTIAL`/pending).
- **Graduated Playbooks Reused Across Exams:**
  - *Lean 4 boolean-list-filter length induction* (`169` permanent recalls)
  - *Accumulator-generalized induction in Lean 4 (List)* (`197` permanent / `90` project recalls)
  - *Sorted-list insertion proofs in plain Lean 4 core* (`136` project recalls)
  - *Lean 4 BST insertion invariant proofs* (`113` permanent recalls)
  - *Count-invariance of insertionSort via fixed-head insertNat helper* (`108` permanent / `54` project recalls)
  - *Well-founded Nat recursion (`termination_by`) proofs in plain Lean 4 core*
  - *Tree inorder/mirror identity proofs (Lean 4 core)*
  - *Insertion-sort count/invariant preservation in Lean 4 core*
- **Measured Per-Turn Recall Footprint:** Measured directly with `locira recall ... --budget 1400` on `lean4-v2` across 3 Lean 4 theorem queries (`fib addition`, `BST insert`, `insertion sort`), the Hermes plugin injected **`4,002`–`4,098` characters (~`1,000`–`1,024` tokens, `5`–`6` items)** per turn (~`0.5%` of a `200k` context window), packed **`4`** playbooks (`max_playbooks_packed = 4`, prioritizing `graduated` over `candidate`), and injected **`0` of `43` warnings** unless specifically relevant.

---

## 4. Honest Boundaries & Next Benchmark Steps

- **Suite ceiling:** Because Stock `Inkling-2-Mini-IQ4R` + `max` reasoning already reaches `12/12` (`100%`) on this core Lean 4 exam suite, these runs measure **efficiency, token/turn reduction, and autonomous skill graduation**, rather than raw pass-rate separation.
- **Next step:** Introduce a harder benchmark track (e.g., Mathlib-scale API migration or deeper formal synthesis tasks where cold Stock falls well below `50%`) to test whether graduated playbooks also unlock wide pass-rate separation.
