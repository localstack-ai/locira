# Locira Launch Posts & Demo Shot List

Ready-to-paste announcement copy populated strictly with verified full-dataset public benchmark results (`LoCoMo N=1,986`, `LongMemEval-S N=500`, `locira sleep N=30` A/B) and the 6-model local scaling ladder.

---

## 1. Show HN

**Title:** Show HN: Locira – CPU-native Rust cognitive memory engine with 3D brain visualizer (71.5% LoCoMo, 76.4% LongMemEval-S)

**Body:**
Hi HN, I built **Locira**, a single-binary, Apache-2.0 licensed, CPU-native Rust memory engine designed for coding agents and local models (`~/.locira/permanent/` global brain + `<project>/.locira/` per-project brain).

Instead of flat chunk RAG or prompt-editing reflection loops, Locira separates recall, verification, and consolidation:

- **7 Parallel CPU Specialist Interns + Local Quantized ONNX:** Combines SQLite `FTS5`, `int8`/1-bit vector shortlist, graph traversal, episode timeline, and trust/quarantine checks with in-process CPU `bge-small-en-v1.5-int8` + `ms-marco-MiniLM-L-6-v2-int8` MaxP sliding-window reranking (`0` cloud calls).
- **Mastery Gate & Amygdala Quarantine:** Agent-discovered rules start as `candidate` (`1/3`) -> `probationary` (`2/3`) -> `graduated` only after `>=3` verified successes across `>=2` distinct sessions. Repeated failures auto-quarantine into Amygdala warnings.
- **3-Era Bi-Temporal `belief_triples` & `--as-of` Time Travel:** Tracks evolving decisions chronologically (`v1 -> v2 -> v3`) without synthetic update hints.
- **`locira sleep` Atomic-Fact Extraction:** Consolidates raw dialogue sessions into crisp embedded atomic facts linked via `part_of` graph edges.
- **3D WebGL2/WebXR Brain Atlas, MCP (16 tools) & 10-Agent Installer:** Ships a real-time 3D visualizer showing synaptic firing paths across brain lobes during live recall (`locira ui`).

**Measured Results (No Cloud Calls):**
- **Full Official `LoCoMo` (`N=1,986` questions across 10 conversations, `Qwen4-35B-A3B-Unbound`):** `71.5%` (`1420/1986`) vs `60.7%` Naive Flat RAG (`+10.8 pp`), `36.46 ms` host CPU `p50` recall (`81.1%` Multi-Hop, `73.8%` Temporal, `81.6%` Adversarial abstention).
- **Full Official `LongMemEval-S` (`N=500` tasks across 6 categories):** `76.4%` (`382/500`) vs `66.0%` Naive Flat RAG (`+10.4 pp`, ties or leads all 6 types; `64.7%` vs `45.1%` multi-session), `223.60 ms` CPU `p50`.
- **`locira sleep` Multi-Session A/B (`N=30`):** Extracting `3,610` atomic facts lifted `multi-session` accuracy from `36.7%` (`11/30`) -> `46.7%` (`14/30`, vs `16.7%` Naive RAG) while cutting host CPU `p50` recall latency by `-40%` (`217.56 ms -> 130.32 ms`).
- **Evolving-API Python Coding (`v1->v2->v3`, isolated `python3 -I` tests):** `36/36 (100.0%)` across `Granite-4.2-3B`, `Inkling-2-Mini`, and `Qwen4-35B` vs `11/36 (30.6%)` Naive Flat RAG.

Happy to answer questions about the Rust `ort` ONNX pipeline, SQLite dual-brain locking, or the benchmark methodology!

---

## 2. X / Twitter Thread

**1/5**
Built **Locira** (Rust, Apache-2.0): a local, CPU-native cognitive memory engine for AI agents that stops stuffing flat RAG chunks and starts verifying lessons across sessions.

- Global Permanent Brain + `<project>/.locira/` Per-Project Brain
- In-process CPU ONNX (`bge-small` + `MiniLM` MaxP) — 0 cloud calls
- Live 3D WebGL2 Brain Atlas watching memory traces fire across brain lobes

**2/5**
Tested on the FULL official public memory benchmarks with `Qwen4-35B-A3B-Unbound` + CPU ONNX:

- **Full `LoCoMo` (`N=1,986`):** `71.5%` vs `60.7%` Naive RAG (`+10.8 pp`), `36.46 ms p50`
- **Full `LongMemEval-S` (`N=500`):** `76.4%` vs `66.0%` Naive RAG (`+10.4 pp`), `223.6 ms p50` (beats/ties Naive across ALL 6 question types)

**3/5**
What happens when you let the engine "sleep"?
Running `locira sleep` consolidated long multi-session transcripts into `3,610` atomic facts (`N=30` `LongMemEval-S` multi-session A/B):
- Accuracy jumped: `16.7%` (Naive) -> `36.7%` (ONNX) -> **`46.7%` (+Sleep)**
- Host CPU `p50` recall latency dropped **-40%** (`217.56 ms -> 130.32 ms`)

**4/5**
Why flat RAG breaks on evolving codebases:
On 3-era evolving Python APIs (`v1 -> v2 -> v3`, tested with real `python3 -I` unit tests), Naive Flat RAG scored **`11/36 (30.6%)`**.
Locira's deterministic bi-temporal `belief_triples` + `--as-of` scored **`36/36 (100.0%)`** across `Granite-4.2-3B` (CPU), `Inkling-2-Mini`, and `Qwen4-35B`.

**5/5**
Includes:
- 16-tool MCP server + interactive installer for 10 agents (Claude Code, Cursor, Codex, Gemini CLI, Hermes, Windsurf, Antigravity, etc.)
- 5-Gate CRSI with `~6 ms` rollback against overfit reflections
- Lexical-only mode (`2.51-3.10 ms p50`) when you want zero downloads

---

## 3. `r/LocalLLaMA` Post

**Title:** [Release] Locira: CPU-native Rust cognitive memory engine for local LLMs — 71.5% full LoCoMo (`N=1986`), 76.4% full LongMemEval-S (`N=500`), 100% 3-era evolving APIs

**Body:**
Sharing **Locira** (Apache-2.0), a single-binary local memory system built in Rust for local LLMs (`llama-server`, Switchyard, OpenAI-compatible endpoints) where cloud graph/LLM memory APIs add too much latency and cost.

**How it differs from standard local RAG:**
1. **CPU-Native Hybrid Retrieval:** Zero GPU VRAM taken away from your LLM. Runs SQLite `FTS5`, `int8` + 1-bit binary quantization, graph hops, bi-temporal `belief_triples`, and quantized local ONNX (`bge-small-en-v1.5-int8` 34 MB + `ms-marco-MiniLM-L-6-v2-int8` 23 MB with MaxP sliding windows). Runs Lexical-only at `~2.5-3.1 ms p50` if you prefer zero model downloads.
2. **Mastery Gate + Amygdala Quarantine:** Rules must earn `>=3` wins across `>=2` distinct sessions before entering global Permanent Memory. Failed attempts quarantine to `warnings[]`.
3. **Sleep Consolidation (`locira sleep`):** Background consolidation refines regions, links edges, and extracts embedded atomic facts from multi-hundred-turn transcripts.
4. **3D Brain Visualizer + 10-Agent Installer:** Interactive WebGL2 brain atlas (`locira ui`) + `./scripts/install.sh --with-onnx` + MCP setup for Claude Code, Cursor, Codex, Gemini CLI, Hermes, etc.

**Verified Local Benchmarks (Reproducible scripts in `benchmarks/`):**
- **Full `LoCoMo` (`N=1,986`):** `71.5%` (`1420/1986`) vs `60.7%` Naive RAG (`+10.8 pp`), `36.46 ms p50` CPU recall (`Qwen4-35B-A3B-Unbound`).
- **Full `LongMemEval-S` (`N=500`):** `76.4%` (`382/500`) vs `66.0%` Naive RAG (`+10.4 pp`; `64.7%` vs `45.1%` on `multi-session`), `223.60 ms p50`.
- **`locira sleep` Multi-Session A/B (`N=30`):** `3,610` atomic facts -> `46.7%` (`14/30`) vs `36.7%` pre-sleep vs `16.7%` Naive RAG, cutting `p50` CPU recall latency from `217.56 ms -> 130.32 ms`.
- **3-Era Evolving-API Python Coding (`v1->v2->v3`, `python3 -I`):** `36/36 (100%)` across `Granite-4.2-3B` (CPU), `Inkling-2-Mini`, and `Qwen4-35B` vs `11/36 (30.6%)` Naive RAG.
- **6-Model Scaling Ladder (`0.8B -> 35B`):** Full numbers and honest boundaries (like `-small-model` mode for sub-1B models) in `docs/WHY_LOCIRA.md`.

---

## 4. `r/rust` Post

**Title:** Locira: A local-first CPU cognitive memory engine in Rust (SQLite WAL + FTS5 + `ort` ONNX + `axum` 3D WebGL2 brain UI)

**Body:**
Built **Locira** (Apache-2.0) — a multi-crate Rust workspace (`locira-core`, `locira-store-sqlite`, `locira-infer-onnx`, `locira-media`, `locira-server`, `locira-mcp`, `locira-cli`) compiling to a single native binary with an embedded UI and MCP server.

**Interesting Rust engineering pieces:**
- **Single-Writer / N-Reader WAL SQLite (`rusqlite`) Dual-Brain:** Separate `<project>/.locira/memory.db` + `~/.locira/permanent/brain.db` queried concurrently across 7 specialist async tasks (`tokio`) using `FTS5`, quantized `int8`/1-bit POPCNT shortlists, weighted graph expansion, and deterministic `belief_triples` bi-temporal state.
- **Pure-Rust Tokenization + Quantized ONNX CPU (`ort` + `tokenizers`):** Parallel 384-d embeddings (`bge-small-en-v1.5-int8`) and MaxP chunked cross-encoder reranking (`ms-marco-MiniLM-L-6-v2-int8`) with deterministic lexical fallback (`~2.5 ms p50`) when models aren't pulled.
- **Bounded Concurrent Sleep Consolidation:** `Semaphore` + `JoinSet` parallelizes OpenAI/Anthropic/Gemini/local OpenAI-compatible batch consolidation and embeds atomic extracted facts in one pass (`3,610` facts extracted across 30 LongMemEval tasks, dropping recall `p50` `-40%`).
- **Embedded `axum` + WebSocket Telemetry + MCP:** Real-time firing events streamed to a zero-build Three.js WebGL2/WebXR brain visualizer, plus stdio & HTTP MCP servers (`16` tools).

Benchmarked at `71.5%` on full `LoCoMo` (`N=1,986`, `36.46 ms p50` CPU recall) and `76.4%` on full `LongMemEval-S` (`N=500`). Feedback on the crate layout and benchmarks welcome!

---

## 5. 45-Second 3D Brain Demo Video Shot List

- **0:00–0:06 — Cold Open:** Terminal runs `locira recall "auth token rotation v2 --as-of t2"` returning in `2 ms` side-by-side with `locira ui` centered on the orbiting translucent 3D Brain (`Prefrontal`, `Hippocampus`, `Neocortex`, `Basal Ganglia`, `Amygdala`, `Temporal`, `Occipital`).
- **0:06–0:15 — Live 7-Intern Synaptic Firing:** Trigger a multi-hop recall in the search bar; camera freezes inactive nodes, zooms gently as colored fiber pulses race from all 7 surrounding specialist intern cards through translucent white-matter tracts into matching lobes.
- **0:15–0:24 — Mastery Gate & Amygdala Quarantine:** Hover a `graduated (3/3)` golden Basal Ganglia node vs a red `quarantined` Amygdala warning card showing how toxic mistakes get blocked while proven habits promote automatically.
- **0:24–0:34 — `locira sleep` Consolidation Wave:** Click **Sleep**; golden replay beams pulse across `Hippocampus -> Neocortex` as raw transcript turns compress into atomic facts (`217 ms -> 130 ms` latency drop + `+10 pp` multi-session boost overlay).
- **0:34–0:45 — Proof Card & Install CTA:** Overlay full-dataset scorecard (`71.5% LoCoMo N=1,986` / `76.4% LongMemEval-S N=500` / `100% 3-Era Evolving Coding`) + bottom command bar: `./scripts/install.sh --with-onnx && locira ui`.
