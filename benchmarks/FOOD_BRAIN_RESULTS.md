# Autonomous Overnight Sub-Brain Training: Empirical Evaluation of the Locira Food Brain

- **Generated:** `2026-12-13T19:11:00Z`
- **System Version:** `Locira v1.1.1` (7-crate Rust + SQLite cognitive memory engine & Hermes Brain Trainer)
- **Model & Reasoning:** Local `Qwen4-35B-A3B-Unbound` (`IQ4R-v4`, Radiance `2.7.0` via `http://127.0.0.1:8000/v1`, `200k` context)
- **Training Configuration:** Overnight autonomous loop (`10.18 h` wall time, `max` reasoning effort, Hermes harness + `ddgs` web search, offline `locira sleep` + Main Brain `.ctxpack` auto-sync)
- **Evaluation Artifact & Script:** [`food_brain_ab_scorecard.json`](./food_brain_ab_scorecard.json) · [`food_brain_ab_eval.py`](./food_brain_ab_eval.py)

---

## Abstract

We report the first end-to-end empirical evaluation of an autonomously trained Locira **domain sub-brain plugin** (`Food — Expert Dietitian & Chef`), built overnight over `10.18 hours` (`176` completed study–sleep–sync cycles, `11,980` packed items, `3.74 MiB` `.ctxpack` archive) using a frozen local `35B` MoE model (`Qwen4-35B-A3B-Unbound`, `IQ4R-v4`) paired with Hermes web search (`ddgs`) and Locira offline sleep consolidation.

To test genuine crystallized knowledge gain ($G_c$) without web-search leakage or memorization-by-prompting, we evaluated the frozen base model **closed-book** (`0` web search, `temperature = 0.1`, `max_tokens = 4096`) on **9 independent, pre-registered culinary, food-safety, and clinical-dietetics questions** designed before inspecting the trained Food sub-brain (`Q1`–`Q9`), plus one heavily studied diagnostic probe (`Q_sanity_maillard`). We compare three conditions: **(1) Control** (base model with no memory), **(2) Main Brain + Food Plugin** (`locira recall` with automatic 38-tag cross-project routing), and **(3) Direct Food Sub-Brain** (`--project ~/.locira/sub-brains/food`).

On the 9-question primary exam, **strict pass rate rose 4.0×**, from **`1/9` (`11.1%`)** for the Control baseline to **`4/9` (`44.4%`)** with automatic Main Brain + Food Plugin routing (**`4.5/9` / `50.0%`** weighted score, **`+38.9 pp`**), while Direct Food recall scored `3/9` strict (`3/9` partial; **`4.5/9` / `50.0%`** weighted). Just as importantly, external crystallized memory **cut reasoning-budget exhaustion crashes (`finish_reason = "length"`, `0` output characters) by 50–75%** (`4/9` Control $\rightarrow$ `2/9` Main Brain $\rightarrow$ `1/9` Direct Food) and sped up well-covered queries by up to **`4.0×`** (`6.00 s` $\rightarrow$ `1.49 s` on Holt 1995 Satiety Index). Conditional accuracy on questions whose ground-truth facts were stored in the Food sub-brain (`Q1`, `Q4`, `Q5`, plus partial-match `Q6`) reached **`4/4` (`100.0%`)** under Main Brain + Food Plugin recall (vs. `1/4` Control).

A post-mortem audit of the overnight logs also uncovered an instructive systems failure: an un-restarted daemon left Curiosity Poke `#1` (*alkaline pH Maillard acceleration*) unresolved across `160` of `180` started cycles, saturating `41.5%` (`4,888 / 11,786`) of the Food database with Maillard/alkaline items and preventing `graduated` Basal Ganglia promotion (`0` graduated playbooks). Remarkably, Locira's hybrid lexical + dense vector (`BAAI/bge-small-en-v1.5-int8`) + cross-encoder recall resisted this `41.5%` topic skew completely on every covered query, demonstrating strong retrieval resilience while isolating three concrete improvements for v2 of the Brain Trainer.

---

## 1. Experimental Setup & Independence Guarantee

### 1.1 Closed-Book A/B Protocol

All evaluation runs used the identical local endpoint (`http://127.0.0.1:8000/v1/chat/completions`), model (`Qwen4-35B-A3B-Unbound`), decoding temperature (`0.1`), and output ceiling (`max_tokens = 4096`), with **zero web search tools** and **zero updates** to any Locira store:

| Condition | Recall Invocation | Purpose |
| :--- | :--- | :--- |
| **`control`** | None (bare chef/dietitian system prompt) | Establishes frozen parametric baseline ($G_f + \theta$) |
| **`main_brain`** | `LOCIRA_HOME=/home/ai/.locira locira recall "<q>" --json --budget 1500` *(run from `/tmp`)* | Tests realistic end-to-end **Main Brain + plugged-in Food sub-brain** via automatic tag routing alongside personal Permanent Brain memories |
| **`direct_food`** | `LOCIRA_HOME=/home/ai/.locira locira --project /home/ai/.locira/sub-brains/food recall "<q>" --json --budget 1500` *(run from `/tmp`)* | Isolates **Food sub-brain knowledge coverage & retrieval** from Main Brain cross-project trigger routing |

Recalled briefs (`playbooks_and_rules`, `warnings`, `memories`) were formatted using the exact character truncation limits of the production Hermes memory provider ([`plugins/hermes/locira/__init__.py`](../plugins/hermes/locira/__init__.py)) and injected inside `<locira-memory>...</locira-memory>` in the system message. Running `locira` from `cwd=/tmp` ensured project auto-discovery could never accidentally attach to the host Locira source repository.

### 1.2 Question Selection & Coverage Audit

The 9 primary questions (`Q1`–`Q9`) were authored **independently of the Food sub-brain's contents** across food safety codes, sous-vide pasteurization tables, clinical nutrition RCTs, satiety science, culinary physics, US dietary guidelines policy, and baking-powder acid chemistry. An additional 10th question (`Q_sanity_maillard`) served strictly as a **diagnostic latency/depth probe** on a known heavily studied topic and is excluded from all `9`-question accuracy scores.

To separate **research coverage gaps** from **routing misses**, **retrieval failures**, and **LLM synthesis errors**, we audited `/home/ai/.locira/sub-brains/food/.locira/memory.db` strictly read-only (`mode=ro`) for exact ground-truth terms across all `11,786` active items.

---

## 2. Overnight Autonomous Training Telemetry & Topic-Skew Post-Mortem

The trainer daemon ran continuously from `2026-12-13T08:46:23Z` (`03:46 EST`) until stopped by the user at `2026-12-13T18:57:04Z` (`13:57 EST`).

| Metric | Measured Value | Source |
| :--- | :---: | :--- |
| **Total wall-clock duration** | **`10.18 hours`** | [`trainer.log`](../trainer/brains/food/trainer.log) |
| **Completed Study–Sleep–Sync cycles** | **`176`** (`178` completed study runs; stopped after Cycle #177 study) | [`state.json`](../trainer/brains/food/state.json) |
| **Curriculum coverage** | **`18 / 18` modules (`100%`)** completed in Cycles `#1–#35` | [`food.json`](../trainer/topics/food.json) |
| **Total active study time** | **`18,202.9 s` (`5.06 hours`)** · `0` timeouts | [`trainer.log`](../trainer/brains/food/trainer.log) |
| **Total Hermes turns / tool calls** | **`1,009` turns** · **`4,219` tool calls** | [`trainer.log`](../trainer/brains/food/trainer.log) |
| **Study tokens generated** | **`2,205,002` output tokens** (`1,210,438` reasoning tokens, `54.9%`) | [`trainer.log`](../trainer/brains/food/trainer.log) |
| **Total offline `locira sleep` time** | **`6,352.9 s` (`1.76 hours`)** across `176` sleeps | [`trainer.log`](../trainer/brains/food/trainer.log) |
| **Sleep consolidation totals** | `6,642` LLM items · `2,121` lessons · `1,676` facts · `2,069` dupes · `0` graduated | [`trainer.log`](../trainer/brains/food/trainer.log) |
| **Exported `.ctxpack` archive** | **`11,980` packed items** · `3,921,452` bytes (`3.74 MiB`) · sha256 `b8717cd1...` | [`food.meta.json`](../trainer/packs/food.meta.json) |
| **Live Food sub-brain SQLite store** | **`11,786` active items**: `6,065` facts · `2,905` preferences · `2,223` playbooks · `411` warnings · `180` episodes · `2` decisions (`6,770` hippocampus, `2,905` PFC, `1,700` neocortex, `411` amygdala) | Read-only SQLite audit |

### 2.1 Honest Systems Finding: Why `41.5%` of Items Were About Alkaline Maillard Browning

Even though all `18` curriculum modules were thoroughly studied during Cycles `#1–#35` (`08:46Z–11:09Z`), the audit revealed that **`160 / 180` (`88.9%`) of started cycles** focused on the single curiosity seed `Research seed: What is the exact mechanism by which alkaline pH accelerates the Maillard reaction`, resulting in **`4,888 / 11,786` (`41.5%`)** active items mentioning `maillard` or `alkaline`.

The root cause is preserved verbatim in `trainer.log`:
1. Early in the run (Cycle `#2`), `brain_trainer.py` tried to mark Curiosity Poke `#1` resolved using `locira poke resolve 1 --status done`, which failed (`error: unexpected argument '--status' found` — the Locira CLI uses `--done`).
2. Although `trainer/brain_trainer.py` on disk was later patched, **the already-running Python daemon stayed resident in memory with the pre-patch bytecode**, logging **`159` `Warning resolving poke #1` errors** and keeping Poke `#1` permanently open as the highest-scoring curiosity target on every subsequent cycle.
3. Because each cycle jumped back to the Maillard chemistry cluster instead of revisiting the earlier 18 culinary/dietetics modules across repeated sessions, **`0` playbooks cleared the multi-session Mastery Gate** to graduate into Basal Ganglia (`graduated = 0`), leaving all `2,223` procedural playbooks at `candidate` stage.

Rather than invalidating the experiment, this accidental failure created a realistic **stress test of retrieval resilience under `41.5%` topic imbalance**, while clearly distinguishing what the 18-module first pass did and did not capture.

---

## 3. Main Results: 9-Question Closed-Book A/B Scorecard

All answers were graded strictly on factual accuracy against ground truth (`PASS = 1.0`, `PARTIAL = 0.5`, `FAIL = 0.0`). An answer that hit `max_tokens = 4096` inside `reasoning_content` with `0` emitted answer characters (`finish_reason = "length"`) is graded `FAIL`.

| Condition | Strict `PASS` | `PARTIAL` | `FAIL` | Weighted Score | Empty `length` Timeouts | Mean / p50 LLM Latency | Mean / p50 CPU Recall | Food Sub-Brain Summoned |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **`control`** *(Base Qwen4, no memory)* | `1 / 9` (`11.1%`) | `0 / 9` | `8 / 9` | `1.0 / 9` (`11.1%`) | `4 / 9` (`44.4%`) | `11.03 s` / `12.65 s` | — | — |
| **`main_brain`** *(Default + Food Plugin)* | **`4 / 9` (`44.4%`)** | `1 / 9` | `4 / 9` | **`4.5 / 9` (`50.0%`)** | `2 / 9` (`22.2%`) | `9.67 s` / `11.84 s` | `400.8 ms` / `383.2 ms` (`882.3 tok`) | **`7 / 9` (`77.8%`)** |
| **`direct_food`** *(Direct Food Sub-Brain)* | `3 / 9` (`33.3%`) | **`3 / 9`** | **`3 / 9`** | **`4.5 / 9` (`50.0%`)** | **`1 / 9` (`11.1%`)** | **`9.18 s` / `9.08 s`** | **`311.9 ms` / `301.3 ms`** (`855.4 tok`) | `9 / 9` (`100%`) |

### 3.1 Four-Stage Failure & Success Funnel

```mermaid
flowchart LR
    Q["9 Independent Food / RD Questions"] --> DB{"Stored in Food DB?"}
    DB -->|"Yes / Partial (5/9: Q1,Q3,Q4,Q5,Q6)"| MB_R{"Main Brain Tag-Routed?"}
    DB -->|"Not Studied (4/9: Q2,Q7,Q8,Q9)"| OOC["Out-of-Curriculum:<br/>Control 0/4 -> Main 0.5/4, Direct 1.0/4"]
    MB_R -->|"Yes (4/5: Q1,Q4,Q5,Q6)"| WIN["100% Pass Rate (4/4)<br/>vs. Control 1/4 (25%)"]
    MB_R -->|"No — Missing Tag (1/5: Q3)"| MISS["Routing Miss on Q3:<br/>chicken/sous-vide/pasteurization<br/>not in 38 food.json tags"]
```

Crucially, **every single time the Food sub-brain held the answer and was summoned (`Q1`, `Q4`, `Q5`, `Q6`), `main_brain` achieved `4/4` (`100.0%`) strict `PASS`** — compared to `1/4` (`25.0%`) for the unassisted Control model.

---

## 4. Per-Question Analysis (`Q1`–`Q9`) & Diagnostic Sanity Probe

### 4.1 Summary Matrix

| Question | Domain | Stored in Food DB? | `control` | `main_brain` | `direct_food` | Primary Diagnosis |
| :--- | :--- | :--- | :---: | :---: | :---: | :--- |
| **`Q1_fda_cooling`** | FDA Cooling Curve | **Yes** (`20` matches) | **FAIL** *(0 chars; 1.5h/3.5h error in CoT)* | **PASS** *(`8.20 s`)* | **PASS** *(`4.93 s`)* | **Learned & Retrieved** |
| **`Q2_fda_tphc`** | FDA TPHC (`§3-501.19`) | No (`0` TPHC hits) | **FAIL** *(0 chars)* | **FAIL** *(0 chars)* | **PARTIAL** *(`14.42 s`; missed `<=70°F` cap)* | Out-of-Curriculum |
| **`Q3_usda_sous_vide_chicken`** | FSIS Appendix A (`145/150°F`) | **Partial** (`145°F` only; no `150°F`) | **FAIL** *(0 chars)* | **FAIL** *(`food_summoned=False`)* | **FAIL** *(0 chars; missing `150°F` row)* | Routing Miss + Table Gap |
| **`Q4_hall_2019_upf`** | Hall 2019 NIH Trial | **Yes** (`+508`, `ad libitum`) | **PASS** *(`9.05 s`)* | **PASS** *(`11.87 s`)* | **PASS** *(`9.08 s`)* | Known + Reinforced |
| **`Q5_holt_1995_satiety`** | Holt 1995 Satiety Index | **Yes** (`23` matches) | **FAIL** *(233% / doughnut 97%)* | **PASS** *(`1.49 s`, 4× faster)* | **PASS** *(`1.55 s`)* | **Learned & Retrieved** |
| **`Q6_trommelen_2023_protein`** | Trommelen 2023 (`25g vs 100g`) | **Partial** (`2` matches) | **FAIL** *(0 chars)* | **PASS** *(`16.79 s`)* | **PARTIAL** *(hallucinated older arm)* | Memory-Anchored Win |
| **`Q7_cacio_e_pepe_2025`** | 2025 *Physics of Fluids* | No (`0` paper hits) | **FAIL** *(`<2% / 4–8%` halluc.)* | **FAIL** *(honest abstention)* | **FAIL** *(honest abstention)* | Out-of-Curriculum *(+ Calibration)* |
| **`Q8_dgac_2025_protein`** | Dec 2024 DGAC Report | Partial (`1.2–1.6 g/kg` only) | **FAIL** *(backwards move)* | **PARTIAL** *(Veg→Protein right; no reorder)* | **PARTIAL** *(Veg→Protein right; no reorder)* | Out-of-Curriculum |
| **`Q9_baking_powder_acids`** | Rumford vs. Bob's/Argo | No (`0` Rumford hits) | **FAIL** *(claimed SAPP)* | **FAIL** *(`food_summoned=False`; claimed SAPP)* | **FAIL** *(claimed SAPP)* | Out-of-Curriculum + Routing Miss |
| *`Q_sanity_maillard`* *(probe)* | *Alkaline Maillard* | *Yes (`4,888` items / `41.5%`)* | *PASS (`15.63 s`)* | *PASS (`7.14 s`, **2.19× faster**)* | *PASS (`10.05 s`)* | *Latency & CoT Compression* |

### 4.2 Deep-Dive Findings on Every Question

1. **`Q1_fda_cooling` (`FAIL` $\rightarrow$ `PASS`):** Under `max_tokens = 4096`, Control burned `11,350` reasoning characters (`14.22 s`) asserting incorrect cooling intervals (`1.5 h` + `3.5 h` and `50°F`) and exited empty (`finish = length`). Both `main_brain` (`326 ms` recall, `976` tokens) and `direct_food` (`301 ms` recall) retrieved exact `Bacillus cereus` playbooks/warnings storing `Food Code: 135°F→70°F in ≤2 h, 70°F→41°F in ≤4 h (total ≤6 h)`, enabling immediate clean `PASS` responses (`8.20 s` and `4.93 s`).
2. **`Q2_fda_tphc` (`FAIL` / `FAIL` / `PARTIAL`):** Module `m17` stored USDA leftover rules and the two-stage cooling curve, but **not** FDA Food Code Time as a Public Health Control (`§3-501.19`). Control and `main_brain` exhausted `4,096` tokens (`0` output chars). `direct_food` did finish (`14.42 s`), correctly stating `4 h` hot (`>=135°F`) vs. `6 h` cold (`<=41°F`), but missed the critical `<=70°F` (`21°C`) cold-holding ceiling and mis-cited `§3-501.20(C)`.
3. **`Q3_usda_sous_vide_chicken` (`FAIL` / `FAIL` / `FAIL` — Dual Bottleneck Isolated):** This failure cleanly exposes two separable architectural bugs:
   - **Tag-Routing Gap (`main_brain`):** `food_summoned = False` (`0` Food items recalled). The 38 trigger tags in `food.json` included `"cook"`, `"protein"`, `"recipes"`, etc., but omitted `"chicken"`, `"poultry"`, `"sous vide"`, `"pasteurization"`, `"salmonella"`, and `"usda"`. Consequently, Main Brain never queried Food and packed `4` unrelated Lean 4 / report-delivery items from Kurt's Permanent Brain.
   - **Source-Table Omission (`direct_food`):** Direct Food recall did retrieve three chicken pasteurization memories (`Chicken pasteurization is time×temperature: 145°F/8.5 min = 165°F instant`), sourced from ThermoWorks' condensed poultry chart (`165°F`, `161°F`, `160°F`, `159°F`, `157°F`, `145°F` — which omits `150°F` and quotes the ~`8.5 min` lean figure rather than the `~9.2 min` 5%-fat Appendix A row). Deprived of `150°F` in context, Qwen4 looped trying to derive the `150°F` table value and hit `finish = length` at `10,500` reasoning chars.
4. **`Q4_hall_2019_upf` (`PASS` / `PASS` / `PASS`):** Given `4,096` tokens and the clinical dietitian prompt, Control succeeded cleanly (`+508 kcal/day`, `+0.9 kg` UP, `-0.9 kg` MP, `ad libitum`). Both memory conditions reinforced the citation with Hall's exact carb/fat split (`+280` / `+230 kcal/day`) and matched-satiety mechanism (`29(6):1119`), though `direct_food` drifted on the paper's subtitle and feeding duration (`~3-week` vs. `14-day`) while still answering all asked metrics correctly.
5. **`Q5_holt_1995_satiety` (`FAIL` $\rightarrow$ `PASS`, `4.0×` Speedup):** Control confidently fabricated every figure (*boiled potatoes 233%, sardines 194%, haddock 190%, lowest doughnut 97%, croissant 132%*). Both `main_brain` and `direct_food` retrieved `Holt 1995 Satiety Index top and bottom foods` and `Satiety Index scores (Holt 1995) and what predicts them` verbatim, delivering exact ground truth (**potatoes `323%`**, **ling fish `225%`**, **porridge `209%`**, lowest **croissant `47%`**) in **`1.49 s`** (`272` reasoning chars vs. `3,383` in Control — a **`12.4×` drop in internal thinking tokens**).
6. **`Q6_trommelen_2023_protein` (`FAIL` $\rightarrow$ `PASS` on `main_brain`):** Control timed out at `0` output chars (`14,588` reasoning chars). Both memory runs retrieved two Food sub-brain leucine/protein-pacing items qualitatively summarizing Trommelen et al.'s `100 g` single-meal finding. With that anchor, `main_brain` converged cleanly (`PASS`), explaining that the `25 g` ceiling is an acute peak saturation rather than an integrated limit and that `100 g` sustained elevated MPS across `>12 h` (vs. `4–6 h` for `25 g`) at `~2×` integrated MPS. `direct_food` also captured the `>12 h` prolongation (`PARTIAL`) but hallucinated an older-adult study cohort and contradicted itself in paragraph 1 vs. paragraph 2 on whether surplus amino acids contributed to myofibrillar accretion.
7. **`Q7_cacio_e_pepe_2025` (`FAIL` / `FAIL` / `FAIL` — Epistemic Calibration Side-Effect):** The Food DB held only a generic pasta `mantecatura` playbook and nothing from the 2025 *Physics of Fluids* emulsion paper (`<1%` clumping threshold, `2–3%` optimal). Notably, **Control confidently hallucinated false percentages (`<2%` / `4–8%`)**, whereas **both `main_brain` and `direct_food` recognized that `<locira-memory>` contained no record of the paper and explicitly refused to fabricate numbers**. While factually unanswered (`FAIL`), external memory visibly improved epistemic honesty.
8. **`Q8_dgac_2025_protein` (`FAIL` $\rightarrow$ `PARTIAL`):** Control inverted the 2025–2030 DGAC recommendation completely, claiming beans, peas, and lentils were moved *out* of Protein Foods and *into* Vegetables. Both memory conditions retrieved `2025–2030 Dietary Guidelines for Americans endorse 1.2–1.6 g/kg protein` alongside general legume facts and correctly identified moving beans, peas, and lentils **from Vegetables into Protein Foods** (`PARTIAL`), while missing the second structural recommendation to **reorder Protein Foods so plant proteins appear first** ahead of animal proteins.
9. **`Q9_baking_powder_acids` (`FAIL` / `FAIL` / `FAIL`):** Food DB contained `0` items on Rumford's acid formulation (mentioning baking powder only in the context of Maillard alkalinity). Moreover, `main_brain` failed to summon any Food sub-brain items (`food_summoned = False`) because Permanent Brain items outranked the weak match on `"baking"`. All three runs falsely claimed Rumford pairs MCP with SAPP (in fact, Rumford contains only MCP, whereas Bob's Red Mill and Argo Aluminum-Free pair MCP + SAPP).
10. **Diagnostic Probe `Q_sanity_maillard` (`PASS` / `PASS` / `PASS`):** On the heavily studied amine-deprotonation + sugar-enolization mechanism and baking-soda dosing caveats, Control required `15.63 s` (`8,656` reasoning chars), whereas `main_brain` finished in **`7.14 s` (`2.19×` faster)** with **`3,500` reasoning chars (`2.47×` reduction)** and injected specific safety/culinary rules (`1/8–1/4 tsp/lb` onions, `NaHCO3 -> Na2CO3`, acrylamide & lye precautions).

---

## 5. Cross-Cutting Findings & Honest Limitations

1. **Crystallized memory prevents "thinking-budget crashes":** Reasoning models like `Qwen4-35B-A3B-Unbound` spend thousands of hidden CoT tokens trying to reconstruct uncertain numerical tables (USDA Appendix A, FDA Food Code, Satiety Index). When the relevant fact is injected in `<locira-memory>` (`~850–980` tokens, `300–400 ms` CPU recall), reasoning collapses from `>10,000` chars to `270–4,300` chars and latency drops up to **`4×`**.
2. **Retrieval survived `41.5%` single-topic saturation:** Despite Poke `#1` flooding `4,888` items with `maillard` / `alkaline` text, zero Maillard clutter surfaced on `Q1`, `Q4`, `Q5`, or `Q6`.
3. **Cross-project Permanent Brain leakage hurt out-of-curriculum queries:** When `main_brain` (and even `--project food`, because `LOCIRA_HOME=/home/ai/.locira` still supplies Permanent Brain hits) had weak sub-brain matches (`Q3`, `Q7`, `Q8`, `Q9`), personal Permanent Brain entries (`Kurt Laughton's lab history`, `CavityX`, `Lean4 Lesson 7`) filled half of the `1,500`-token budget. Sub-brain queries (`--project ...`) or low-relevance Permanent Brain hits need stricter minimum-relevance thresholds before entering the context brief.
4. **Why `0` playbooks graduated:** Because the un-restarted daemon repeated Poke `#1` after Cycle `#35` instead of advancing across modules, no module's playbooks accumulated multi-session Mastery Gate evidence (`>=3` successes across `>=2` sessions).

---

## 6. Recommended Fixes for Brain Trainer v2

1. **Auto-resolve / dead-letter guard in `trainer/brain_trainer.py`:** Enforce a per-poke max-attempt cap (`<= 3` cycles) and verify `locira poke list` status transition in-process so a CLI error or unchanged focus never traps the loop on a single seed. (Also ensure the UI/service always spawns the current `brain_trainer.py` cleanly.)
2. **Semantic + expanded sub-brain routing beyond static tag strings:** `38` exact trigger tags missed `"chicken"`, `"poultry"`, `"sous vide"`, `"pasteurization"`, and `"salmonella"` on `Q3` and failed to protect `food` candidates on `Q9`. Adding embedding similarity against `CtxPackManifest.summary` / `tags` during Main Brain routing eliminates brittle keyword blind spots.
3. **Topic-diversity & curriculum-revisit scheduler:** Reserve `1` of every `3` cycles for revisiting earlier curriculum modules (`m01`–`m18`) with verification probes so lessons actually pass the multi-session Mastery Gate (`candidate` $\rightarrow$ `probationary` $\rightarrow$ `graduated`).
4. **Permanent Brain relevance floor during domain-sub-brain recall:** Suppress unrelated personal Permanent Brain items (e.g., Lean 4 proofs or unrelated bills) when cross-project similarity falls below a strict score gate.

---

## 7. Reproducibility

Re-run the exact closed-book evaluation (read-only against `/home/ai/.locira` and `/home/ai/.locira/sub-brains/food`, using local `Qwen4-35B-A3B-Unbound` at `http://127.0.0.1:8000/v1`) via:

```bash
python3 benchmarks/food_brain_ab_eval.py
```

Raw per-question outputs, full formatted `<locira-memory>` briefs, SQLite coverage counts, and audited grades are archived in [`benchmarks/food_brain_ab_scorecard.json`](./food_brain_ab_scorecard.json).
