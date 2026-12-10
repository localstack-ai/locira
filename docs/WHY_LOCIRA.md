# Why Choose Locira Over Other Agent Memory Systems?

Most AI memory tools fall into one of four traps:
1. **Naive Vector / Chunk RAG** retrieves stale configs, conflicting drafts, and toxic mistakes alongside real rules whenever keywords overlap.
2. **Cloud / LLM-Heavy Graph Memory (Mem0, Zep/Graphiti)** adds cloud dependencies, external embedding/LLM extraction latency per turn, and API spend instead of running natively in ~1–2 ms on local CPU.
3. **Agent Prompt-Editing / Letta-Style Self-Reflection / Static `CLAUDE.md`** mixes unverified guesses directly into future system prompts without multi-session verification, quarantine, or held-out regression gates.
4. **Raw Transcript Dumping ("Stuffed RAG")** burns 3x more context tokens every turn while diluting small and large models alike.

Locira was engineered specifically to solve these failure modes with a **single CPU-native Rust binary**, **Two-Tier Dual-Brain isolation**, **Mastery-Gated learning**, **Amygdala failure quarantine**, **3-era bi-temporal belief tracking**, and **Bounded 5-Gate Continual Self-Improvement (CRSI)**.

---

## Side-by-Side Architecture Comparison

| Capability | Static `CLAUDE.md` | Naive / Stuffed Vector RAG | Mem0 / Zep / Letta-Style | **Locira v4.0** |
| :--- | :---: | :---: | :---: | :--- |
| **Runtime & Recall Latency** | Free (static file) | 20–250 ms (+ embedder) | 150–1,500+ ms (cloud/LLM calls) | **`1.42 ms` p50 / `1.81 ms` p95** at 2,000 items on host CPU |
| **Zero-Cloud / Offline Privacy** | Local markdown | Often requires embed API | Often cloud/LLM API dependent | **100% local Rust + SQLite (`FTS5` + `int8`/1-bit vectors + ONNX)** |
| **Rule Verification ("Mastery Gate")** | Manual edits only | None (stores everything flat) | Heuristic extraction | **`candidate` -> `probationary` -> `graduated`** after `>=3` wins across `>=2` sessions |
| **Poison & Bad-Habit Defense** | None | Retrieves bad & good blindly | Partial confidence decay | **Auto-quarantines failures to Amygdala `warnings[]` (`DO NOT DO`)** |
| **Multi-Era Time Travel (`v1 -> v2 -> v3`)** | None | Collapses (`3.3%–16.7%` measured) | Zep graph edges (LLM cost) | **Deterministic `belief_triples` + `--as-of` (`93.3%–100.0%` measured)** |
| **Bounded Self-Improvement (CRSI)** | Unbounded prompt edits | None | Unbounded prompt/memory rewrites | **SIM failure memory + 5-Gate holdout promotion + `~5.7–6.0 ms` CLI rollback** |
| **Project Isolation vs. Transfer** | Single folder | Global leak risk or zero sharing | User/agent namespace | **Permanent Brain (`~/.locira/permanent/`) + Per-Project (`<proj>/.locira/`)** |
| **Multi-Turn Token Efficiency** | Re-sent every turn | Re-sent every turn (`top-k`) | Re-sent or compressed | **Session `--delta` cuts 10-turn prompt tokens by `-75.2%` (`2240 -> 556`)** |
| **Git Provenance & Portability** | Yes (`git` only) | DB opaque binary | DB/API service | **Git-synced `memories.jsonl`, `locira diff/blame/pr-summary`, `.ctxpack`** |
| **Observability & Agent Surface** | Text editor | None | Web dashboard | **3D WebGL2/WebXR Brain UI, 16-tool MCP, Hermes plugin, 10-agent setup GUI** |

---

## Measured Proof on Live Local Models (Zero Fabrication)

All numbers below come directly from running [`benchmarks/crsi_adversarial_benchmark.py`](../benchmarks/crsi_adversarial_benchmark.py) and [`benchmarks/hard_benchmark.py`](../benchmarks/hard_benchmark.py) sequentially against live local Radiance models (`Inkling-2-Mini-IQ4R` and `Qwen4-35B-A3B-Unbound`) in isolated temporary stores.

### 1. Evolution Through Time: 3-Era Bi-Temporal Chain (`v1 -> v2 -> v3`)
Under 150 same-entity distracting episodes and neutral titles (`"Service Config Record #101 / #201 / #301"` with no `"Update"` or `"Switch"` hints), 30 queries across `Current (v3)`, `Mid-Era (--as-of t2)`, and `Early-Era (--as-of t1)`:

| Model | Naive Flat RAG (top-6) | **Locira v4.0** | Measured Uplift |
| :--- | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | `5/30` (`16.7%`) — `v3: 4/10, v2: 1/10, v1: 0/10` | **`28/30` (`93.3%`)** — retrieval `10/10, 10/10, 10/10` | **`+76.6 pp`** |
| `Qwen4-35B-A3B-Unbound` | `1/30` (`3.3%`) — `v3: 0/10, v2: 1/10, v1: 0/10` | **`30/30` (`100.0%`)** — retrieval `10/10, 10/10, 10/10` | **`+96.7 pp`** |

**Why it matters:** Without deterministic bi-temporal `belief_triples` supersession, even a 35B model fails **29 out of 30** temporal queries when facts evolve cleanly without synthetic labels.

---

### 2. Self-Improvement Without Self-Poisoning (Track A: Frozen Weights, `verify-check` Scored)
On 20 brand-new unseen protocol tasks (**12 Target** + **8 Held-Out** generalization tasks using unseen service names):

- **Cold Start (`Trial 0`):** Both models scored **`0/12 (0.0%)` Target / `0/8 (0.0%)` Held-Out**.
- **Noisy Reflection (`Trial 1` — Good Insights + Broken Shortcuts):**
  - When broken shortcuts (`Adler32`, `LOCK_QUORUM=0`, `HTTP 503`, `aes-ecb`) were mixed directly into context as **Unbounded Self-Reflection** (simulating naive reflection loops), `Qwen4-35B-A3B-Unbound` dropped to **`6/12 (50.0%)` Target / `6/8 (75.0%)` Held-Out**.
  - **Locira `SIM + Amygdala Quarantine`** quarantined the broken shortcuts into `DO NOT DO` warnings and SIM attempt history, raising `Qwen4` to **`12/12 (100.0%)` Target / `8/8 (100.0%)` Held-Out** (`Inkling` also scored **`12/12` / `8/8`**).
- **Mastery Graduation + CRSI 5-Gate Promotion (`Trial 2`) & Overfit Blocking (`Trial 3`):**
  - `Inkling-2-Mini-IQ4R` graduated rules cleanly and passed all 5 CRSI gates (`Promoted=True`, `target_delta=+1.000`, `heldout_delta=+1.000`).
  - Notice Gate 4's strictness on `Qwen4` (`Promoted=False`): `Qwen4` solved 12/12 semantically, but `T3`'s passive-voice warning (`"Adler32 must never be substituted"`) triggered the strict prefix negation check (`11/12`), so Gate 4 refused promotion automatically rather than letting an unverified metric slip through.
  - When an adversarial **overfitting candidate** (`Trial 3`) tried to hack Target tasks (`12/12` Inkling, `10/12` Qwen4) while collapsing Held-Out generalization to **`0/8 (0.0%, -1.000 delta)`**, CRSI Gate checks **blocked both promotions** and rolled back cleanly in **`5.73 ms` (`Inkling`) / `6.04 ms` (`Qwen4`)** CLI wall time.

---

### 3. Poison Quarantine, Cross-Project Isolation, and Context Token Budget
- **Cross-Project Quarantine (`Suite 4` in `HARD_BENCHMARK_RESULTS.md`):** Across 4 toxic anti-patterns tested in a clean Project Beta workspace, Locira achieved **`8/8 (100%)`** combined poison quarantine across both models, while `Naive Flat RAG` fell for un-quarantined bad advice (`3/4` on `Inkling`, `2/4` on `Qwen4`).
- **Same-Entity Noise Token Efficiency (`Track B` in `CRSI_ADVERSARIAL_RESULTS.md`):** On `Qwen4-35B-A3B-Unbound` under 644 confusable items (35 noisy logs sharing each service name + poisoned hotfixes), Locira matched `Stuffed Flat RAG top-15` accuracy (`15/16 = 93.8%`, `4/4` poison resistance) while using **`241.9` tokens/query vs `631.6`** (`-61.7%` tokens). *(Honest caveat: when 35 noisy logs repeatedly mirrored exact HNSW query keywords `shards` and `hnsw_ef_search`, `cb9_quarry` dropped out of top results across Naive RAG, Stuffed RAG, and Locira alike — an open target for local ONNX semantic boost.)*
- **10-Turn Session Delta Compression (`Track D`):** Over a 10-turn multi-topic coding session, `--delta` deduplicated `54` already-delivered items and cut cumulative prompt tokens from **`2,240` -> `556` (`-1,684` tokens, `-75.2%`)**.

---

## When Should You NOT Pick Locira?

For full transparency:
- If you only need a **10-line static style guide** for one repository, a plain checked-in `CLAUDE.md` is simpler.
- If you specifically want **hosted SaaS multi-tenant memory** managed completely off-device with zero local binary footprint, a managed cloud API fits until Locira's hosted server mode is deployed for your org.
- If your corpus consists purely of **10+ MB raw prose books/PDFs requiring full-document page retrieval** rather than operational memories, lessons, timelines, and decisions, pair Locira with a dedicated document index.

For **coding agents, local/hybrid LLMs, long-horizon engineering workflows, and autonomous tool pipelines** that need **sub-2ms CPU recall, proven rule graduation, failure quarantine, bi-temporal accuracy, and verified self-improvement**, Locira provides capabilities flat RAG and naive reflection loops simply do not have.
