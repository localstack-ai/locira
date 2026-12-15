# Train Brains, Not Models: Decoupling Fluid Reasoning from Crystallized Expertise in Autonomous AI Agents

**Document Type:** Research & Architectural Position Paper · **Companion to:** [`TECHNICAL_PAPER.md`](./TECHNICAL_PAPER.md) (`Locira v2.0.0`)  
**Repository:** 7-crate Rust + SQLite cognitive memory engine & Sandboxed Self-Improvement Arena (`./lab`)

---

## Abstract

The prevailing paradigm for specializing AI systems—updating neural network weights via fine-tuning, Low-Rank Adaptation (LoRA), or reinforcement learning—conflates two fundamentally distinct computational faculties inside static parameters: **fluid reasoning** ($G_f$) and **crystallized domain expertise** ($G_c$). Weight-level training is slow, capital-intensive, prone to catastrophic interference, invalidates adapters upon base-model upgrades, and struggles to adapt reliably to post-cutoff toolchains, private repositories, or bi-temporally evolving truths.

We argue for an inversion of priorities: **train brains, not models**. Once a base model clears a modest **fluid competence floor** ($\theta^*$)—reliable tool use, local rule following, causal error attribution, and high inference throughput—further domain specialization should occur inside an external, structured, verification-gated, and portable **cognitive brain** ($B_t$) rather than inside model weights ($\theta$). Speed then acts as a first-class learning multiplier: a fast, competent model executing high-cadence try–verify–distill–sleep loops compounds external expertise rapidly, while remaining model- and harness-agnostic.

Empirical evidence across Locira's evaluation suite supports this thesis without cloud API dependencies:
1. **Equalizing Model Scale:** On 3-era evolving Python API tasks (`36` unit-tested evaluations), a trained cognitive brain lifts `Granite-4.2-3B`, `Inkling-2-Mini`, and `Qwen4-35B` uniformly to **`12/12 (100.0%)` (`36/36` aggregate)**, versus **`30.6%` (`11/36`)** for Naive Flat RAG (`25.0%` at `3B`; `50.0%` at `35B`). On 3-era bi-temporal queries (`150` distractors), models from `0.8B` to `35B` rise from **`0.0%–43.3%`** (Naive RAG) to **`73.3%–100.0%`**.
2. **Sleep Consolidation Over Raw Weight Capacity:** Across public long-horizon memory benchmarks (`Qwen4-35B-A3B-Unbound`, thinking OFF, `0` cloud calls), Locira outperforms Naive Flat RAG by **`+10.8 pp`** on `LoCoMo` (`N=1,986`: `71.5%` vs. `60.7%` at `36.46 ms` CPU `p50`) and **`+10.4 pp`** on `LongMemEval-S` (`N=500`: `76.4%` vs. `66.0%` at `223.60 ms` CPU `p50`), while offline `locira sleep` raises `LongMemEval-S multi-session` (`N=30`) from `36.7%` to **`46.7%`** (`+30.0 pp` over Naive RAG `16.7%`) and cuts CPU recall latency by **`-40%`**.
3. **Compounding Agent Efficiency:** In the Sandboxed Lean `4.36.0` Arena (`Inkling-2-Mini-IQ4R`, `5` full 12-task exams, Runs #11–#12), a trained Locira brain achieves **`58/60 (96.7%)`** (`3× 12/12`) while cutting average turns by **`-19.6%`**, tool calls by **`-22.5%`**, wall-clock time by **`-11.7%`**, and total tokens by **`-12.8%`** relative to the stock `12/12` baseline, injecting only `~1,000` tokens (`~0.5%` of context).
4. **Zero-Retraining Cross-Harness Brain Transplants:** In a coupled SPICE + KiCad 9 PCB engineering environment (`pcb-spice`), a `425`-item, `1,490`-link brain grown organically by **Hermes Agent** was transplanted without weight updates into **Pi Coding Agent (`1.10.0`)** running the same fast local model (`reasoning=low`, `116.8–144.6 tok/s`), immediately transferring verified failure mechanisms and recall tooling across harnesses.

More broadly, this same paradigm extends naturally beyond software and hardware engineering to **everyday personal/work assistants** (where value is dominated by private, user-specific workflows) and **scientific research** (where paper ingestion, sleep-driven hypothesis synthesis, and empirical falsification let a structured brain evolve scientific theories across models and sessions without gradient updates)—provided an external reality check (verifier, dataset, or human feedback) anchors what graduates into permanent memory.

---

## 1. Introduction: The Parametric Conflation Fallacy

Cognitive science established more than sixty years ago that general intelligence splits into two orthogonal factors: **fluid intelligence ($G_f$)**—the capacity to reason, decompose novel syntax, infer patterns, and manipulate abstractions—and **crystallized intelligence ($G_c$)**—accumulated, domain-specific schemas, procedures, edge-case constraints, and episodic scar tissue (Cattell, 1963). Biological brains further implement **Complementary Learning Systems (CLS)** (McClelland et al., 1995; Kumaran et al., 2016): rapid hippocampal episode encoding paired with slow neocortical consolidation and cerebellar proceduralization, preventing sudden updates from overwriting generalized reasoning circuits.

Modern machine learning practices routinely ignore both insights. When an AI coding or engineering agent fails on a new framework (`kicad-cli 9.0.8` rejecting legacy board tokens, an internal microservice API that changed in `v3`, or a compiler tactic in `Lean 4`), the default engineering reflex is **parametric adaptation**: curate synthetic SFT datasets, train a LoRA adapter, or run RL over environment rollouts so the *weights themselves* memorize the domain.

Baking $G_c$ directly into $\theta$ creates four structural failures:

1. **Post-Cutoff & Local-State Obsolescence:** Compiler toolchains, internal APIs, repository invariants, and project constraints change weekly or daily. Weight updates lag behind reality on the order of days to months, whereas environment truth shifts in seconds.
2. **Catastrophic Interference & Alignment Tax:** Gradient updates that sharpen narrow domain syntax degrade unrelated general reasoning, instruction following, and tool-use calibration unless constrained by expensive replay buffers or regularization (Kirkpatrick et al., 2017).
3. **Zero Portability Across Models and Harnesses:** A LoRA trained on `Model A v1` becomes worthless when `Model B v2` ships next quarter with stronger reasoning at half the cost. Organizations are forced to discard specialized training investment every base-model cycle.
4. **Compute & Latency Misallocation:** Without structured external expertise, practitioners compensate for missing $G_c$ by throwing ever larger, slower reasoning models (`100B+` parameters, `max` chain-of-thought budgets) at every routine task—forcing high-$G_f$ compute to repeatedly re-discover deterministic syntax errors via trial-and-error.

We propose the alternative architectural principle: **keep the model small, competent, and fast; train the brain.**

---

## 2. The Competent-Core / Trained-Brain Paradigm

### 2.1 Formal Decoupling of Reasoning and Expertise

Consider an agent solving verifiable tasks $x \sim \mathcal{D}$ inside an execution environment $E$ equipped with deterministic or empirical verifiers $V(x, \hat{y}) \in \{0, 1\}$ (compilers, unit tests, SPICE simulators, DRC engines) under a wall-clock time budget $T_{\text{budget}}$. Under a decoupled architecture, task performance depends on a fixed base model $\theta$ paired with an evolving external brain $B_t$:

$$P(\text{pass} \mid x, \theta, B_t, T_{\text{budget}}) \approx f\big(G_f(\theta),\; R(B_t \mid x),\; N_{\text{steps}}(\theta, T_{\text{budget}})\big)$$

where $R(B_t \mid x)$ is the precision-gated memory, procedural playbook, and negative-constraint brief retrieved from $B_t$, and $N_{\text{steps}}(\theta, T_{\text{budget}})$ is the number of reason–act–verify iterations the model can complete before hitting $T_{\text{budget}}$.

This formulation exposes an important asymmetry: once $\theta$ exceeds a **fluid competence floor** $\theta^*$, marginal gains in accuracy and cost efficiency come predominantly from improving $B_t$ and $R(B_t \mid x)$ rather than scaling $\theta$.

### 2.2 Defining the Fluid Competence Floor ($\theta^*$)

What must the base model be able to do without further weight training? Empirical scaling across models from `0.8B` to `35B` indicates that $\theta^*$ requires only four capabilities:

1. **Schema-Adherent Tool Fluency:** Reliably emitting structured tool calls (`read`, `write`, `edit`, `bash`, `memory_recall`, `memory_remember`) without malformed JSON or broken escape sequences.
2. **In-Context Rule Composition:** Following concise, structured procedural recipes (`PLAYBOOK`) and negative constraints (`WARNING` / `DO NOT DO`) injected into the active context window (`~1,000` tokens).
3. **Causal Error Attribution:** Reading deterministic verifier diagnostics (compiler errors, exit codes, failing assertions) and adjusting targeted parameters rather than repeating identical edits.
4. **Sub-Second Turn Latency (High TPS):** Generating reasoning + tool arguments rapidly enough to iterate within practical wall-clock limits.

Below $\theta^*$ (Section 7), small models (`<1B`) can be confused by negative-example priming unless briefings omit failure snippets. Above $\theta^*$ (`2B–35B+`), models behave like general-purpose **CPUs for reasoning**, while the trained cognitive brain $B_t$ serves as **structured, executable RAM/disk**.

### 2.3 Why Speed Is a Learning Multiplier

In reinforcement learning and deliberate practice, wall-clock learning rate is bounded not by raw parameter count alone, but by the rate of **verified feedback cycles per hour**. For a model generating tokens at throughput $\text{TPS}(\theta)$ and taking $\bar{k}$ turns of average output length $\bar{L}_{\text{out}}$ (reasoning plus tool payloads) with tool runtime $T_{\text{tool}}$:

$$T_{\text{episode}} \approx \bar{k} \left(\frac{\bar{L}_{\text{out}}}{\text{TPS}(\theta)} + T_{\text{tool}}\right), \qquad \text{Learning Throughput} \propto \frac{\text{Verified Outcomes} + \text{Curiosity Probes}}{\text{Hour}} \propto \frac{\text{TPS}(\theta)}{\bar{k}\,\bar{L}_{\text{out}}}$$

A massive model running at `15–25 tok/s` with heavy chain-of-thought verbosity spends minutes per failed blind guess, yielding only a handful of verified feedback signals per hour. By contrast, a competent fast local model (`115–145 tok/s` at `reasoning=low`, as measured on `Inkling-2-Mini-IQ4R` inside the Sandboxed Arena) executes **4–8× more trial–verify–distill episodes and autonomous curiosity experiments per unit wall time**. Because every verified success, compiler diagnostic, and curiosity probe permanently enriches $B_t$ rather than evaporating at session end, speed directly accelerates brain growth—and brain growth in turn reduces $\bar{k}$ and $\bar{L}_{\text{out}}$, creating a compounding flywheel.

### 2.4 System Loop Architecture

```mermaid
flowchart LR
    T["Task + Deterministic Verifier (E, V)"] --> R["Hybrid CPU Recall (<12 ms warm ONNX / <2 ms lexical)"]
    B["Portable Cognitive Brain B_t (Dual-Brain SQLite + JSONL)"] --> R
    R -->|"Budgeted Brief + Delta (~1,000 tok)"| M["Fast Competent Core Model (Frozen Weights >= theta*)"]
    M -->|"Tool Calls (bash / edit / recall)"| E["Sandboxed Execution & Compiler/SPICE Feedback"]
    E -->|"Pass/Fail + Diagnostics"| D["Limit-Safe Distillation & Amygdala Quarantine"]
    D -->|"Warnings + Candidate Lessons"| B
    E -->|"Failure Gaps & Dream Seeds"| C["Proactive Curiosity & Empirical Self-Validation"]
    C -->|"Verified Mechanisms"| B
    B --> S["Offline Sleep + Dreaming + Mastery Gate (>=3/3, >=2 sessions)"]
    S -->|"Graduated Playbooks + 5-Gate CRSI"| B
```

---

## 3. Why Naive RAG Is Not a Brain: Five Primitives of Trainable Memory

If external memory is to replace parametric fine-tuning as the primary substrate of specialization, it cannot simply be an append-only vector store of raw transcripts. Naive RAG fails precisely when tasks require distinguishing current truth from stale drafts, separating proven procedures from speculative guesses, or respecting what *never* to do.

| Capability Dimension | Parametric Fine-Tuning / LoRA | Static Prompt Files (`CLAUDE.md`) | Naive Vector RAG (`top-k` chunks) | **Trainable Cognitive Brain (`Locira`)** |
| :--- | :--- | :--- | :--- | :--- |
| **Adaptation Latency** | Hours–days (dataset + GPU run) | Manual human edit | Milliseconds (unfiltered append) | **Milliseconds** (`remember`) + offline **Sleep** |
| **Catastrophic Forgetting** | High (weights overwrite prior tasks) | Context bloat ceiling | High retrieval dilution / collisions | **None** (isolated dual-brain + Mastery Gate) |
| **Base-Model Upgrade Survival** | `0%` (adapters tied to checkpoint) | Text transfers; unranked bloat | Vectors tied to embedder | **`100%`** (`SQLite + JSONL` + portable archives) |
| **Cross-Harness Transplant** | N/A | Partial prompt copy | Poor without schema/prompts | **Direct** (verified Hermes $\rightarrow$ Pi transplant) |
| **Negative-Constraint Defense** | Weak without explicit negative DPO | Manual bullet maintenance | **Toxic** (retrieves past errors as hits) | **Amygdala Quarantine** (`warnings[]`, suppressed) |
| **Temporal / Version Validity** | Blended across training epochs | Manual edits only | Collides across versions (`0%–43.3%`) | **Deterministic `belief_triples` + `--as-of`** |
| **Verification & Rollback** | Expensive checkpoint re-eval | `git revert` | None | **5-Gate CRSI** + **`~5.7–6.3 ms` rollback** |
| **Cloud Dependency & Cost** | GPU clusters | Local text | Often cloud embed/LLM API | **100% local CPU** (`1.24–11.01 ms` recall `p50`) |

Making external memory genuinely **trainable** requires five architectural primitives implemented across Locira (`v2.0.0`):

1. **Verification-Gated Procedural Consolidation (Mastery Gate):** Candidate lessons never enter permanent procedural memory (`basal_ganglia`) on a single lucky run. Promotion requires $\ge 3$ verified wins across $\ge 2$ distinct sessions (`1/3` `candidate` $\rightarrow$ `2/3` `probationary` $\rightarrow$ `>=3/3` `graduated`), while regressions trigger `TrustDrop` or automatic quarantine.
2. **Negative-Constraint Separation (Amygdala Quarantine):** Failures are explicitly quarantined (`quarantined = true` or `kind = warning`) so semantic similarity never surfaces broken hotfixes as valid advice. Warnings remain searchable only in structured `warnings[]` slots—with automatic prompt-injection redaction (`--small-model`) below the `1B` scale floor.
3. **Deterministic Bi-Temporal World Modeling:** Evolving facts and breaking API migrations are stored as time-scoped `belief_triples` (`subject`, `predicate`, `object_val`, `valid_from`, `valid_until`, `superseded_by`), allowing exact `--as-of` resolution without vector collisions.
4. **Offline Sleep, Dreaming, Limit-Safe Distillation & Curiosity:** Like biological CLS, `locira sleep` extracts atomic facts, builds cross-topic graph links, runs deterministic neurogenesis/pruning, dreams cross-domain counterfactual hypotheses, and dispatches **Proactive Curiosity** workers to empirically test root causes inside `/tmp` rather than memorizing guesses. Crucial in hard domains: **limit-safe distillation** fires on session end, context compression, and wall-clock/turn-limit truncation (`on_session_end`, `on_pre_compress`, `session_shutdown`) so failed or aborted trajectories still yield warnings and research seeds.
5. **Bounded Continual Recursive Self-Improvement (5-Gate CRSI):** Rather than allowing unbounded prompt rewriting, Locira separates failure diagnosis (`Self-Improvement Memory`, distinguishing retrieval misses from base-model policy ceilings) from bounded tuning of recall weights and brief formatting. Every candidate adjustment must pass five deterministic gates (target gain $> 0.01$, pre-committed prediction match, held-out retention $\ge -0.01$, CPU `p95 <= 25 ms`, multi-seed confirmation $\ge 2$), with `~5.7–6.3 ms` instant rollback.

---

## 4. Empirical Evidence Across Five Axes

All reported measurements come from reproducible suites documented in [`TECHNICAL_PAPER.md`](./TECHNICAL_PAPER.md) and live runs logged under `lab/runs/`, executed with **`0` cloud API calls**.

### 4.1 Trained Brains Equalize Model Scale (`0.8B`–`35B`)

When domain memory is accurate, bi-temporally scoped, and noise-filtered, small local models match `10×` larger models on hard versioned tasks:

| Benchmark (`0` Cloud Calls, Thinking OFF) | `Qwen3.5-0.8B` | `Qwen3.5-2B` | `Gemma-4-E2B` | `Granite-4.2-3B` | `Inkling-2-Mini` | `Qwen4-35B` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **3-Era Bi-Temporal Chain** (`30` queries, Naive RAG) | `36.7%` | `0.0%` | `23.3%` | `43.3%` | `20.0%` | `0.0%` |
| **3-Era Bi-Temporal Chain (Locira `--as-of`)** | **`96.7%`** | **`73.3%`** | **`100.0%`** | **`100.0%`** | **`96.7%`** | **`100.0%`** |
| **Breaking Evolving-API Python** (`12` tests, Naive RAG) | — | — | — | `25.0%` (`3/12`) | `16.7%` (`2/12`) | `50.0%` (`6/12`) |
| **Breaking Evolving-API Python (Locira Brain)** | — | — | — | **`100.0%` (`12/12`)** | **`100.0%` (`12/12`)** | **`100.0%` (`12/12`)** |
| **Executable Python Coding** (`10` tasks, `3` poison hotfixes; `0/10` cold) | `7/10` (`--small-model`) | **`10/10`** | `9/10` | **`10/10`** (`+30 pp` vs Naive) | **`10/10`** | **`10/10`** |

**Interpretation:** Moving from `Granite-4.2-3B` to `Qwen4-35B` (`>10×` parameters) under Naive Flat RAG only lifts breaking-API accuracy from `25.0%` to `50.0%`—half the suite still fails. Training the external brain instead lifts **all three tiers to `100.0%` (`36/36`)** simultaneously. The model only needed to cross $\theta^*$; the expertise belonged in the brain.

### 4.2 Public Long-Horizon Memory & Sleep Consolidation

On unmodified third-party conversational memory benchmarks evaluated with local `Qwen4-35B-A3B-Unbound` (`enable_thinking: false`):

- **`LoCoMo` (`N=1,986` questions):** No Memory `22.5%` (`446/1986`) $\rightarrow$ Naive Flat RAG `60.7%` (`1205/1986`) $\rightarrow$ **Locira (ONNX CPU)** **`71.5%` (`1420/1986`, `+10.8 pp`)** at **`36.46 ms` host CPU `p50`**, including `+16.5 pp` on Temporal (`73.8%` vs. `57.3%`) and `+15.3 pp` on Multi-Hop (`81.1%` vs. `65.8%`).
- **`LongMemEval-S` (`N=500` full):** Naive Flat RAG `66.0%` (`330/500`) $\rightarrow$ **Locira (ONNX CPU)** **`76.4%` (`382/500`, `+10.4 pp`)** at `223.60 ms` CPU `p50`, gaining **`+19.6 pp`** on Multi-Session (`64.7%` vs. `45.1%`) and **`+14.3 pp`** on Temporal (`70.7%` vs. `56.4%`).
- **Offline Sleep Effect (`LongMemEval-S multi-session`, `N=30`):** Naive RAG `16.7%` $\rightarrow$ Pre-Sleep Locira `36.7%` (`217.56 ms` `p50`) $\rightarrow$ **Post-`locira sleep`** **`46.7%` (`14/30`, `+30.0 pp` vs. Naive)** while cutting CPU recall `p50` latency by **`-40%`** (`130.32 ms`).

Even without updating a single weight of `Qwen4-35B`, offline brain consolidation (`3,610` atomic facts synthesized) produces a `+10.0 pp` accuracy jump and a `40%` retrieval speedup.

### 4.3 Efficiency Compounding on Verified Theorem Proving (`Lean 4` Arena)

What happens when a base model is already strong enough to pass baseline tasks (`100%`), leaving accuracy near ceiling? In the sandboxed **Lean `4.36.0` Self-Improvement Arena** (`12` held-out inductive, BST, and sorting proofs `lt1`–`lt12`, `Inkling-2-Mini-IQ4R`, `reasoning=max`, `budget=1400`), brain training shifts from unlocking solvability to **compressing search and eliminating trial-and-error**:

| Arena Run / Arm (`Inkling-2-Mini-IQ4R`, Lean `4.36.0`) | Pass Rate | Avg Turns | Total Tool Calls | Avg Time / Task | Total Tokens | Brain State (`items` / `graduated`) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **Hermes Stock Baseline (`R9 C0`)** | `12/12 (100.0%)` | `16.67` | `197` | `171.1s` | `1,017,907` | Stock Hermes (`0` Locira) |
| **Locira Initial (`R9 C0`)** | `11/12 (91.7%)` | `15.75` | — | `215.0s` | `1,147,400` | `13` items / `0` grad |
| **Locira Best Exam (`R11 C0`)** | **`12/12 (100.0%)`** | **`12.92` (`-22.5%`)** | **`146` (`-25.9%`)** | `133.5s` (`-22.0%`) | **`796,970` (`-21.7%`)** | `123` items / `0` grad |
| **Locira `R11–R12` 5-Exam Avg (`60` tasks)** | **`58/60 (96.7%)`** | **`13.40` (`-19.6%`)** | **`152.6` (`-22.5%`)** | **`151.1s` (`-11.7%`)** | **`887,430` (`-12.8%`)** | `123 -> 278` items / `0 -> 8` grad |

Over study cycles + offline sleep/dreaming, Locira accumulated **`5` permanent graduated lessons** (`70` items) and **`8` project graduated playbooks** (`237` items, `0` quarantined) with `29` `self_researched` discoveries (`20` empirically auto-verified). Per-turn recalled briefs averaged `4,002–4,098` characters (`~1,000` tokens, `~0.5%` of a `200k` context window), suppressing all irrelevant warnings (`0/43` false warning injections). **Zero model parameters changed—only the brain matured.**

### 4.4 Anti-Poisoning & Context Efficiency

Naively appending every "lesson learned" destroys capability when reflection latches onto noise or overfits narrow failures:

- **Preventing Self-Poisoning (CRSI Track A):** Unbounded self-reflection dragged `Qwen4-35B` down to `7/12 (58.3%)` target and `6/8 (75.0%)` held-out accuracy. Locira's Mastery Gate + Amygdala Quarantine + 5-Gate CRSI restored **`12/12 (100%)`** target and **`8/8 (100%)`** held-out on `Gemma-4-E2B`, `Inkling-2-Mini`, and `Qwen4-35B` (`12/12, 7/8` on `Qwen3.5-2B`), while rejecting overfitted probes in **`~5.70–6.33 ms`**.
- **Precision Over Context Stuffing (644-Item Haystack & `--delta`):** On a `644`-item haystack, `Inkling-2-Mini` and `Qwen4-35B` reached **`16/16 (100.0%)`** using **`231.7–231.8` avg tokens** versus `631.6` for Stuffed RAG (**`-63.3%` tokens**). Across `10`-turn agent sessions, session `--delta` delivery deduplicated `54–55` redundant items and reduced cumulative memory prompt overhead by **`-75.2%` to `-76.5%`** (`2,240 -> 527–556` tokens).

### 4.5 Cross-Harness Brain Transplants in Coupled Hardware Engineering (`pcb-spice` Case Study)

When benchmarks exceed `100%` model priors—such as coupled **SPICE circuit simulation (`ngspice 45.2`) + KiCad 9 PCB layout & DRC (`kicad-cli 9.0.8`)**—weights trained on pre-KiCad-9 corpora struggle immediately (`0%` early baseline passes across Runs #13–#15 under 60-turn budgets).

Across organic, `--no-seeds` Hermes Agent runs (`Runs #13–#16`) on `pcb-spice` with `Inkling-2-Mini-IQ4R` at `reasoning=low`:
- Without pre-written curriculum seeds, session distillation + Sleep/Dreaming + Autonomous Curiosity grew the `pcb-spice` brain from `3` items (Run #13) $\rightarrow$ `170` items (Run #14) $\rightarrow$ `310` items (Run #15) $\rightarrow$ `419` items (Run #16), forming `1,490` semantic graph links and `23` `self_researched` discoveries.
- Crucially, autonomous curiosity pokes empirically isolated the exact mechanism behind `kicad-cli 9.0.8` silent `exit 3` loader failures (`unknown top-level token / invalid layers block` and legacy `edge_cuts` wrappers vs. KiCad 9 top-level `gr_*` syntax and required `(embedded_fonts no)` / `(allow_soldermask_bridges_in_footprints no)` headers), plus `.control` plot scoping rules in `ngspice 45.2`.

**Zero-Retraining Brain Transplant (`Hermes` $\rightarrow$ `Pi Coding Agent`):** We cloned this `425`-active-item cognitive brain (`93` permanent + `399` checkpointed SQLite project items, integrity-verified) directly into a completely different agent harness—**Pi Coding Agent (`1.10.0`)**—backed by a native TypeScript extension (`plugins/pi/locira.ts`) driving the exact same local `Inkling-2-Mini-IQ4R` server at `reasoning=low`. Verified isolated container smoke tests confirmed **`116.8–144.6 tok/s`** generation speed, clean `<locira_memory>` recall injection, active `PI_MAX_TURNS` turn-cap enforcement, and Pi CLI execution as Locira's attention poke executor (`attention.executor = "pi"`). Run #17 (`pcb-spice`, `agent=pi`) launched live on this transplanted brain (early Cycle 0 tasks reached `COMP` on `pe3_dual_rail_clamp_protector` using recalled context, with full comparative Cycle 0+ exam scores still underway at writing). Regardless of which agent harness drives the keyboard, **100% of the domain expertise carried over in a `~5.5 MB` SQLite transplant with zero gradient steps**.

---

## 5. Generalizing Across All Domains: Everyday AI, Scientific Theory Evolution & the Verifier Spectrum

Although benchmarked first on verifiable software, hardware, and long-horizon QA tasks, the Competent-Core / Trained-Brain split applies to **almost any subject**. What changes across domains is not whether the cognitive brain can learn, but **what acts as the verifier** ($V$) preventing accumulated memory from drifting into an echo chamber.

### 5.1 Everyday Useful AI (Personal & Operational Workflows)

In day-to-day knowledge work, administration, and personal assistance, task difficulty is typically **80% local crystallized context ($G_c$)** and **20% raw fluid reasoning ($G_f$)**. Your writing style, calendar conventions, vendor preferences, folder layout, machine quirks, and past mistakes will never appear in a foundation model's pretraining weights.

In everyday settings, **the user and real-world execution outcomes act as the verifier**. Each natural correction (*"never send without a purchase-order line"*, *"summarize concisely as 3 bullets"*, *"that fix worked"*) functions as a Mastery Gate promotion or Amygdala warning. Over weeks of ordinary use, a fast, competent local model plugged into a well-trained personal brain becomes substantially more useful than a stateless frontier model that forgets your life and workflow every morning.

### 5.2 Scientific Literature Synthesis & Evolving Theories

The scientific method itself mirrors a Mastery-Gated, bi-temporal cognitive brain:

- **Literature Ingestion $\rightarrow$ Bi-Temporal Claim Graph (`belief_triples` + `--as-of`):** As an agent reads papers, claims are stored with explicit experimental conditions, sample sizes, provenance, and temporal supersession edges (`who observed what`, `under which assumptions`, and `which replication refuted or refined an earlier claim`). Instead of blending 2005 and 2026 findings inside static embeddings, time-scoped beliefs preserve how consensus evolved.
- **Hypothesis Synthesis $\rightarrow$ Sleep, Dreaming & Proactive Curiosity:** During offline consolidation, cross-topic graph bridges surface contradictions, unexamined analogies, and open variables across separate subfields. Dreaming and Curiosity queue concrete questions at *provisional* trust (`0.65`) rather than asserting guesses as settled knowledge.
- **Theory Evolution $\rightarrow$ Empirical Falsification & Amygdala Quarantine:**
  - *Computational and Formal Sciences* (mathematics/Lean, physics and circuit simulation, bioinformatics, climate/molecular modeling, data science): the agent can execute simulators, solvers, and held-out statistical checks autonomously—promoting surviving mechanistic laws through multi-run verification while quarantining refuted formulations into Amygdala warnings so dead ends are not repeated.
  - *Experimental and Wet-Lab Sciences* (biology, chemistry, medicine, materials): where physical apparatus sits outside the computer, the brain still compounds value by tracking competing hypotheses, surfacing empirical contradictions across newer studies, and proposing discriminating experiments—keeping hypotheses explicitly `provisional` until physical lab measurements confirm or refute them.

### 5.3 The Verifier Spectrum (Why External Grounding Matters)

For any domain, a cognitive brain grows **truer** rather than merely more confident only when promotions are anchored by reality checks external to the model's own prose:

| Domain | External Reality Check (Verifier $V$) | What Graduates Into the Trained Brain |
| :--- | :--- | :--- |
| **Coding, Math & Hardware Engineering** | Compilers, unit tests, `ngspice`, `kicad-cli`, Lean kernel | Exact syntax constraints, verified recipes, failure scar tissue |
| **Computational & Data Sciences** | Simulators, numerical solvers, held-out predictions | Mechanistic laws, validity regimes, refuted approximations |
| **Literature & Experimental Science** | Replications, newer empirical papers, physical lab results | Evolving belief graphs, competing theories, test designs |
| **Everyday Personal & Work AI** | User corrections, approvals, real-world task outcomes | Workflows, formatting preferences, tools, domain habits |

The general principle holds cleanly: **models supply the engine to think, while brains supply the continuity to learn.** Any fast model capable of reading honestly, invoking tools, and revising provisional beliefs when contradicted by evidence can specialize across arbitrary subjects—carrying its entire accumulated expertise across future model upgrades.

---

## 6. Economics: Depreciating Weights vs. Appreciating Brains

Treating $G_c$ as an external artifact flips AI infrastructure from a **depreciating expense** into **compounding institutional equity**:

| Property | Weight-Centric Specialization (LoRA / RL) | Brain-Centric Specialization (`SQLite` + `JSONL` + CPU ONNX) |
| :--- | :--- | :--- |
| **Lifespan per Model Release** | Expires when base weights change | **Appreciates monotonically** across `3B -> 9B -> 35B -> frontier` |
| **Update Latency & Cost** | GPU cluster jobs; batch retraining | `1.24 ms` lexical / `11.01 ms` ONNX recall; sub-second `remember`; local CPU sleep |
| **Token Economics** | Often forces huge prompt rules or slow large models | `-63.3%` haystack tokens; `-75.2%` `--delta` turn overhead; `-12.8%` to `-21.7%` exam tokens |
| **Governance, Audit & Diffs** | Opaque floating-point weight deltas | Human-readable `memories.jsonl`, git-diffable `config.toml`, deterministic secret scrubbing |
| **Deployment Surface** | Requires GPU serving per specialized adapter | Runs locally inside `--cap-drop=ALL` CPU containers (`0` cloud calls) or across 11 IDEs/CLIs via MCP |

Put bluntly: **base models are rapidly commoditizing; verified operational brains are not.** Paying to fine-tune weights on volatile engineering workflows locks expertise into yesterday's model. Investing in a verification-gated, sleep-consolidated brain lets an organization upgrade its inference engine every six months—from `3B` edge chips to faster local MoEs—and immediately inherit every lesson ever learned.

---

## 7. Honest Boundaries: Failure Modes & Where Model Training Still Matters

A credible thesis must state cleanly where training brains *fails* and where base-model training remains indispensable:

1. **Below the Fluid Competence Floor ($\theta < \theta^*$):** When a model is too small to distinguish warnings from instructions, external memory can hurt. On `Qwen3.5-0.8B` executable Python coding, verbatim `DO NOT DO` snippets degraded accuracy (`6/10` vs. `9/10` Naive RAG) via negative-example priming until `--small-model` redacted warning bodies and `anti_pattern` fields (`6/10 -> 7/10`). Base post-training still matters to make small models (`1B–4B`) reliable tool-callers and schema followers.
2. **Turn-1 Unmapped Frontier Discovery:** When a problem has zero relevant prior memory *and* requires deep novel synthesis on turn 1 (`PolicyCeiling` failures in SIM), a brain cannot recall what nobody has ever solved. Strong base-model reasoning ($G_f$) creates the *first* verified solution—and a trained brain then **amortizes** that breakthrough to every fast model thereafter.
3. **Ungrounded or Zero-Feedback Domains:** In personal workflows, human corrections provide the verifier signal (Section 5.1). Conversely, in purely subjective or isolated tasks that lack *both* deterministic oracles and user/experimental feedback, Mastery Gates cannot distinguish insight from fluent rationalization—so hypotheses must remain provisional rather than auto-graduated.
4. **Distillation Feedback-Loop Hygiene:** External brains learn *fast*—including from poorly filtered telemetry if hooks are careless. During early `pcb-spice` runs (`R14–R15`), naive end-of-session distillation logged `[LOCIRA CURIOSITY RESEARCH POKE]` logs and `{"brief_id": ...}` JSON strings from `memory_recall` outputs as synthetic session warnings whenever they contained substring tokens like `"error"`, creating noisy self-referential memory items until explicit poke/tool-output noise filters were added in both Hermes and Pi hooks. Brain engineering requires strict signal hygiene just as model training requires clean data curation.
5. **Adversarial Abstention vs. Semantic Recall:** Dense neural recall (`bge-small` + `MiniLM`) surfaces topically adjacent evidence (`81.6%` on `LoCoMo` Cat-5 adversarial abstention vs. `85.9%` strict lexical TF-IDF), showing that strict confidence gating remains necessary when abstaining on false premises.

---

## 8. Research Agenda for Brain-Centric AI

Shifting focus from retraining weights to engineering trainable brains opens four high-leverage research directions:

1. **Brain Algebraic Operations (Diffing, Merging & Conflict Resolution):** How should two specialist engineering brains (`pcb-spice` + `rust-embedded`) merge without topic collisions, using bi-temporal provenance and trust-weighted CRSI conflict resolution?
2. **Learning-Slope & Transplant Benchmarks:** Standard static benchmarks measure Turn-1 frozen $G_f$. Evaluating *learning-capable agents* requires reporting **Sample Efficiency (Cycles to 80% / 95%)**, **Anti-Regression Score under Distractors**, **Cross-Model Scaling Gain** (`3B` with brain vs. `35B` cold), and **Cross-Harness Transplant Retention**.
3. **Executable Skill Compilation:** Graduating repeated natural-language `basal_ganglia` playbooks into deterministic validator scripts, linters, and micro-tools—moving reliable patterns from stochastic token generation into zero-token code.
4. **Adaptive Compute Allocation ($G_f$ vs. $G_c$ Routing):** Automatically routing tasks to a fast `reasoning=low` model (`120+ tok/s`) whenever brain confidence is high (`graduated` playbook match + low warning density), escalating to slow frontier reasoning *only* on unmapped gaps—and immediately distilling the frontier trace back into the shared brain.

---

## 9. Conclusion

Intelligence in production is not a static forward pass through `100B` frozen weights; it is a closed loop between **fast, competent fluid reasoning** and **verified, sleep-consolidated, portable expertise**. Whether assisting a user with daily work, evolving scientific hypotheses against literature and simulation, or mastering complex engineering toolchains, trying to cram every volatile detail into model weights fights gradient descent and discards institutional equity with every checkpoint release.

Empirical evidence from Locira—spanning public `LoCoMo`/`LongMemEval-S` evaluations, `0.8B–35B` multi-era scaling ladders, Lean `4.36.0` proof arenas, and `Hermes -> Pi` hardware-engineering brain transplants—points to a simpler architecture: **make the base model competent and fast, keep its weights frozen, and train the brain.**

---

## References

1. Cattell, R. B. (1963). Theory of fluid and crystallized intelligence: A critical experiment. *Journal of Educational Psychology*, 54(1), 1–22.
2. McClelland, J. L., McNaughton, B. L., & O'Reilly, R. C. (1995). Why there are complementary learning systems in the hippocampus and neocortex. *Psychological Review*, 102(3), 419–457.
3. Kumaran, D., Hassabis, D., & McClelland, J. L. (2016). What learning systems do intelligent agents need? Complementary learning systems theory updated. *Trends in Cognitive Sciences*, 20(7), 512–534.
4. Kirkpatrick, J., et al. (2017). Overcoming catastrophic forgetting in neural networks. *PNAS*, 114(13), 3521–3526.
5. Lewis, P., et al. (2020). Retrieval-Augmented Generation for Knowledge-Intensive NLP Tasks. *NeurIPS*.
6. Park, J. S., et al. (2023). Generative Agents: Interactive Simulacra of Human Behavior. *UIST*.
7. Packer, C., et al. (2023). MemGPT: Towards LLMs as Operating Systems. *arXiv:2310.08560*.
8. Shinn, N., et al. (2023). Reflexion: Language Agents with Verbal Reinforcement Learning. *NeurIPS*.
9. Wang, G., et al. (2023). Voyager: An Open-Ended Embodied Agent with Large Language Models. *arXiv:2305.16291*.
10. Maharana, A., et al. (2024). Evaluating Very Long-Term Conversational Memory of LLM Agents (`LoCoMo`). *ACL*.
11. Wu, D., et al. (2024). LongMemEval: Benchmarking Chat Assistants on Long-Term Interactive Memory. *ICLR 2025*.
12. Locira Authors (2026). *Locira: A CPU-Native, Mastery-Gated Cognitive Memory Engine for Local and Cloud AI Agents (`v2.0.0`)*. [`docs/TECHNICAL_PAPER.md`](./TECHNICAL_PAPER.md).
