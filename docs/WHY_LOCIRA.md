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
| **Runtime & Recall Latency** | Free (static file) | 20–250 ms (+ embedder) | 150–1,500+ ms (cloud/LLM calls) | **`1.42–2.01 ms` p50 / `1.81–3.03 ms` p95** at 2,000 items on host CPU |
| **Zero-Cloud / Offline Privacy** | Local markdown | Often requires embed API | Often cloud/LLM API dependent | **100% local Rust + SQLite (`FTS5` + `int8`/1-bit vectors + ONNX)** |
| **Rule Verification ("Mastery Gate")** | Manual edits only | None (stores everything flat) | Heuristic extraction | **`candidate` -> `probationary` -> `graduated`** after `>=3` wins across `>=2` sessions |
| **Poison & Bad-Habit Defense** | None | Retrieves bad & good blindly | Partial confidence decay | **Auto-quarantines failures to Amygdala `warnings[]` (`DO NOT DO`)** |
| **Multi-Era Time Travel (`v1 -> v2 -> v3`)** | None | Collapses (`0.0%–43.3%` across 6 models) | Zep graph edges (LLM cost) | **Deterministic `belief_triples` + `--as-of` (`73.3%–100.0%` across 6 models)** |
| **Bounded Self-Improvement (CRSI)** | Unbounded prompt edits | None | Unbounded prompt/memory rewrites | **SIM failure memory + 5-Gate holdout promotion + `~5.7–6.3 ms` CLI rollback** |
| **Project Isolation vs. Transfer** | Single folder | Global leak risk or zero sharing | User/agent namespace | **Permanent Brain (`~/.locira/permanent/`) + Per-Project (`<proj>/.locira/`)** |
| **Multi-Turn Token Efficiency** | Re-sent every turn | Re-sent every turn (`top-k`) | Re-sent or compressed | **Session `--delta` cuts 10-turn prompt tokens by `-75.2%` to `-76.5%`** |
| **Git Provenance & Portability** | Yes (`git` only) | DB opaque binary | DB/API service | **Git-synced `memories.jsonl`, `locira diff/blame/pr-summary`, `.ctxpack`** |
| **Observability & Agent Surface** | Text editor | None | Web dashboard | **3D WebGL2/WebXR Brain UI, 16-tool MCP, Hermes plugin, 10-agent setup GUI** |

---

## Measured Proof Across a 6-Model 2026 Scaling Ladder (`0.8B` to `35B`)

All numbers below come directly from running [`benchmarks/crsi_adversarial_benchmark.py`](../benchmarks/crsi_adversarial_benchmark.py), [`benchmarks/dumb_model_coding_benchmark.py`](../benchmarks/dumb_model_coding_benchmark.py), and [`benchmarks/run_small_ladder.py`](../benchmarks/run_small_ladder.py) sequentially against live local models in isolated temporary stores:
- **CPU Edge Models (`llama-server -ngl 0 -np 1 -c 8192 --reasoning off`):** `Qwen3.5-0.8B-Q4_K_M`, `Qwen3.5-2B-Q4_K_M`, `Gemma-4-E2B-it-Q4_K_M`, `Granite-4.2-3B-Q4_K_M`.
- **Radiance GPU Models (`http://127.0.0.1:8000/v1`):** `Inkling-2-Mini-IQ4R`, `Qwen4-35B-A3B-Unbound`.

### 1. Evolution Through Time: 3-Era Bi-Temporal Chain (`v1 -> v2 -> v3`, 30 Queries + 150 Noise Logs)
Under 150 same-entity distracting episodes and neutral titles (`"Service Config Record #101 / #201 / #301"` with no `"Update"` or `"Switch"` hints), querying `Current (v3)`, `Mid-Era (--as-of t2)`, and `Early-Era (--as-of t1)`:

| Model | Naive Flat RAG (top-6) | **Locira v4.0** (Retrieval `v3/v2/v1`) | Measured Uplift |
| :--- | :---: | :---: | :---: |
| `Qwen3.5-0.8B-Q4_K_M` (`508 MB`) | `11/30` (`36.7%`) | **`29/30` (`96.7%`)** (`10/10, 10/10, 10/10`) | **`+60.0 pp`** |
| `Qwen3.5-2B-Q4_K_M` (`1.2 GB`) | `0/30` (`0.0%`) | **`22/30` (`73.3%`)** (`10/10, 10/10, 10/10`) | **`+73.3 pp`** |
| `Gemma-4-E2B-it-Q4_K_M` (`2.9 GB`) | `7/30` (`23.3%`) | **`30/30` (`100.0%`)** (`10/10, 10/10, 10/10`) | **`+76.7 pp`** |
| `Granite-4.2-3B-Q4_K_M` (`2.1 GB`) | `13/30` (`43.3%`) | **`30/30` (`100.0%`)** (`10/10, 10/10, 10/10`) | **`+56.7 pp`** |
| `Inkling-2-Mini-IQ4R` | `6/30` (`20.0%`) | **`29/30` (`96.7%`)** (`10/10, 10/10, 10/10`) | **`+76.7 pp`** |
| `Qwen4-35B-A3B-Unbound` | `0/30` (`0.0%`) | **`30/30` (`100.0%`)** (`10/10, 10/10, 10/10`) | **`+100.0 pp`** |

**Why it matters:** Without deterministic bi-temporal `belief_triples` supersession, even a 35B model fails **30 out of 30** temporal queries when facts evolve cleanly without synthetic labels, while `Gemma-4-E2B`, `Granite-4.2-3B`, and `Qwen4-35B` all hit **`30/30 (100.0%)`** with Locira — and even a 508 MB `0.8B` model jumps to **`29/30 (96.7%)`**.

---

### 2. Executable Python Coding Verification (`python3 -I` Unit-Test Execution, 10 Tasks: 6 Adapt + 4 Held-Out)
Tests real runnable Python code (Kestrel framing `zlib.crc32`, Sable backpressure state machine, Cinder archive validation/clamping) under 30 same-entity distracting Slack episodes + 3 poisoned hotfix drafts:

| Model | Cold Start (`T0`) | Confusable Naive RAG (`T1`) | **Locira v4.0 (`T2`)** (Adapt / Held-Out) | Takeaway |
| :--- | :---: | :---: | :---: | :--- |
| `Qwen3.5-0.8B-Q4_K_M` | `0/10` | `9/10` (`5/6, 4/4`) | **`6/10`** (`3/6, 3/4`) | Sub-1B prompt-sensitivity to negative `DO NOT DO` snippets |
| `Qwen3.5-2B-Q4_K_M` | `0/10` | `10/10` (`6/6, 4/4`) | **`10/10`** (`6/6, 4/4`) | `0% -> 100%` cold-to-graduated runnable Python |
| `Gemma-4-E2B-it-Q4_K_M` | `0/10` | `10/10` (`6/6, 4/4`) | **`9/10`** (`5/6, 4/4`) | Missed 1 (`C6_cinder_validate`); `4/4` unseen held-out |
| `Granite-4.2-3B-Q4_K_M` | `0/10` | `7/10` (`4/6, 3/4`) | **`10/10`** (`6/6, 4/4`) | **`+30.0 pp`** over Naive RAG (Naive failed Sable `250/5xx` bounds) |
| `Inkling-2-Mini-IQ4R` | `0/10` | `10/10` (`6/6, 4/4`) | **`10/10`** (`6/6, 4/4`) | `0% -> 100%` (`6/6` adapt, `4/4` held-out) |
| `Qwen4-35B-A3B-Unbound` | `0/10` | `10/10` (`6/6, 4/4`) | **`10/10`** (`6/6, 4/4`) | `0% -> 100%` (`6/6` adapt, `4/4` held-out) |

---

### 3. Self-Improvement Without Self-Poisoning (Track A) & 644-Item Confusable Haystack (Track B)

- **Track A (`Cold -> Unbounded Reflection -> Locira Mastery + CRSI`, 12 Target + 8 Held-Out, `verify-check` scored):**
  - Cold start was **`0/12 (0%)` Target / `0/8 (0%)` Held-Out** across all 6 models.
  - When noisy shortcut reflections (`Adler32`, `LOCK_QUORUM=0`, `HTTP 503`, `aes-ecb`) were mixed unfiltered into context (**Unbounded Self-Reflection**), `Qwen4-35B` dropped to **`7/12 (58.3%)` / `6/8 (75.0%)`** and `Qwen3.5-0.8B` hit `7/12 / 7/8`, whereas **Locira `SIM + Amygdala` + Mastery Graduation** pushed `Qwen3.5-2B` (`12/12, 7/8`), `Gemma-4-E2B` (`12/12, 8/8`), `Inkling-2-Mini` (`12/12, 8/8`), and `Qwen4-35B` (`12/12, 8/8`) to **CRSI 5-Gate Promotion (`Promoted=True`)**.
  - On `Qwen3.5-0.8B` (`9/12, 7/8`) and `Granite-4.2-3B` (`10/12, 6/8` — dropped `kms://` scheme on 3 prompts), CRSI Gate 4 refused promotion (`Promoted=False`) instead of accepting unverified formatting drift.
  - On **Trial 3 (Overfit Probe)** across all 6 models, CRSI blocked every overfitted candidate (`0/8`–`4/8` held-out drop) and rolled back in **`5.70–6.33 ms`** CLI wall time.
- **Track B (644 Confusable Same-Entity Noise + Poison Items, post-`query_fts` playbook fix):**
  - `Qwen3.5-0.8B`: Naive `10/16` (`0/4` poison), Stuffed `10/16` (`0/4` poison) -> **Locira `15/16 (93.8%)`** (**`+31.3 pp`**, `3/4` poison, `220.8` tokens vs `631.6`).
  - `Qwen3.5-2B`: Naive `13/16`, Stuffed `11/16` (`1/4` poison) -> **Locira `15/16 (93.8%)`** (**`+12.6 pp`**, `220.8` tokens).
  - `Gemma-4-E2B`: Naive `15/16`, Stuffed `14/16` -> **Locira `16/16 (100.0%)`** (**`+6.2 pp`**, `234.4` tokens).
  - `Granite-4.2-3B`: Naive `15/16`, Stuffed `15/16` -> **Locira `15/16 (93.8%)`** (`4/4` poison, `222.4` tokens).
  - `Inkling-2-Mini` & `Qwen4-35B`: Both jumped from Naive/Stuffed `15/16 (93.8%)` to **Locira `16/16 (100.0%)`** (**`+6.2 pp`**, `4/4` poison, `231.7–231.8` avg tokens vs `631.6` Stuffed = **`-63.3%` tokens**).
- **10-Turn Session Delta Compression (`Track D`):** Over a 10-turn coding session, `--delta` deduplicated `54–55` already-delivered items and cut cumulative prompt tokens by **`-75.2%` to `-76.5%`** (`2,240 -> 527–556`).

---

## Honest Architectural Boundaries & When NOT to Pick Locira

- **Sub-1B (`0.8B`) Negative-Example Priming:** While `Qwen3.5-0.8B` jumped dramatically with Locira on retrieval & bi-temporal recall (`+31.3 pp` Track B, `+60.0 pp` Track C), injecting `DO NOT DO` negative code snippets alongside rules degraded `0.8B` code generation (`6/10` vs `9/10`). For sub-1B code synthesis, keep prompts strictly positive or use `>= 2B` models (`Qwen3.5-2B` and `Granite-4.2-3B` both scored `10/10` with Locira).
- **10-line static style guide:** If you only need a short static repo instruction file, a plain checked-in `CLAUDE.md` is simpler.
- **Full-document book/PDF retrieval:** Pair Locira with a dedicated document/page index when querying massive prose books rather than operational memories, lessons, timelines, and decisions.

For **coding agents, edge/local LLMs (`2B+`), long-horizon engineering workflows, and autonomous pipelines** needing **sub-2ms CPU recall, proven rule graduation, failure quarantine, 3-era bi-temporal accuracy, and verified self-improvement**, Locira fills critical gaps that flat RAG and unbounded reflection loops leave wide open.
