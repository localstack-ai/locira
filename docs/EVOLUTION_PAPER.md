# Evolving Locira In Place: An Engineering Audit & Incremental Refactoring Roadmap for the Original Codebase

**Target Codebase:** `/home/ai/Projects/Context engine` (Locira v2.0.0)  
**Comparison Context:** `/home/ai/Projects/locira-next` (clean-room rebuild)  
**Date:** December 17, 2026

---

## Executive Summary

The clean-room rewrite in `/home/ai/Projects/locira-next` demonstrated why rewriting a mature, domain-rich system from scratch is almost always the wrong trade. Built rapidly across five phase commits, `locira-next` replaced deep, battle-tested implementations with thin structural shells:

- **3D Living Brain & HUD:** Replaced the 2,352-line custom-GLSL [`brain-atlas.js`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/brain-atlas.js) and 1,796-line [`universe-hud.css`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/css/universe-hud.css) with a 293-line `brain.js` and 248-line `hud.css`, losing Retrace Cinema Flight, sculpted brain anatomy, and visual polish.
- **Inference & Training:** Replaced the 1,348-line [`locira-infer-onnx/src/lib.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs) and 2,481-line [`brain_trainer.py`](file:///home/ai/Projects/Context%20engine/trainer/brain_trainer.py) with 236-line `onnx.rs` and 235-line `trainer.rs` stubs.
- **Verification & Ecosystem:** Discarded ~118 inline `#[test]` / `#[tokio::test]` tests, 15+ empirical benchmark suites in `benchmarks/`, the Arena Lab in `lab/`, and deep native agent integrations like [`plugins/hermes/locira/__init__.py`](file:///home/ai/Projects/Context%20engine/plugins/hermes/locira/__init__.py) (1,208 LOC) and [`plugins/pi/locira.ts`](file:///home/ai/Projects/Context%20engine/plugins/pi/locira.ts).

**Core Recommendation:** Keep `/home/ai/Projects/Context engine` as the authoritative codebase. Do **not** rewrite it. Instead, execute **14 surgical, reversible, benchmark-gated improvements** across four priority tiers—fixing real security leaks, performance cliffs, and silent data-corruption bugs first, then mechanically splitting the four oversized monoliths without changing behavior.

```mermaid
flowchart LR
    P0["Phase 1: P0 Security\n(CORS/LAN Auth, Secrets, Sandbox, Model SHA-256 & Licenses)"] --> P1["Phase 2: P1 Performance & Correctness\n(Kill JSONL Rewrites, VectorSlab, Visual/Model Versioning, Media, Forget/Purge)"]
    P1 --> P2["Phase 3: P2 Architecture & Runtime\n(Daemon-First Proxy, user_version Migrations, Conditional MCP, Idle GPU)"]
    P2 --> P3["Phase 4: P3 Structure & Onboarding\n(Mechanical 4-Monolith Split, Unified locira setup + GUI Onboarding)"]
```

---

## 1. What to Preserve ("Do Not Rewrite" List)

Before changing anything, establish an explicit boundary around the parts of `/home/ai/Projects/Context engine` that already deliver high value and should **not** be rewritten from scratch:

1. **3D Living Brain & WebXR Frontend**
   - [`crates/locira-server/ui/js/brain-atlas.js`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/brain-atlas.js) (2,352 LOC), [`retrace.js`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/retrace.js) (1,589 LOC), [`vr-quest.js`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/vr-quest.js) (618 LOC), [`synapse-fx.js`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/synapse-fx.js) (288 LOC), and [`universe-hud.css`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/css/universe-hud.css) (1,796 LOC).
   - **Why keep it:** It already uses `InstancedMesh` for both neurons ([L1514](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/brain-atlas.js#L1514)) and selection/firing halos ([L1525](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/brain-atlas.js#L1525)), custom GLSL `ShaderMaterial` sculpted cerebrum, cerebellum, brainstem, corpus callosum, hippocampus, and amygdala geometry, dendritic neuron meshes, Retrace Cinema Flight with WebAudio chimes, and Quest 3 VR/MR Passthrough. Only targeted improvements (adaptive idle throttling and de-monolithing `hud.js`) are needed.

2. **Cognitive Engine Core (`crates/locira-core/src/`)**
   - [`researcher.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/researcher.rs), [`sleep_llm.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/sleep_llm.rs), [`attention.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/attention.rs), [`rsi.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/rsi.rs), [`mastery.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/mastery.rs), [`contamination.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/contamination.rs), and [`belief.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/belief.rs).
   - **Why keep it:** These modules encode empirical retrieval, collision-audit, mastery-gate, and CRSI logic backed by real scorecards in `benchmarks/`.

3. **Backup & Live-Reload Engine**
   - [`crates/locira-store-sqlite/src/backup.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/backup.rs) (904 LOC) and [`SqliteDb::snapshot_to` / `replace_from_snapshot`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/pool.rs#L78-L175).
   - **Why keep it:** Already implements `PRAGMA wal_checkpoint(TRUNCATE)` + `VACUUM INTO`, SHA-256 verified POSIX USTAR `.tar.gz` archives, `PRAGMA integrity_check`, pre-restore safety backups, and lock-synchronized hot-swap database replacement. It only needs secret exclusion (P0.2).

4. **Overnight Domain Trainer & arXiv Reader**
   - [`trainer/brain_trainer.py`](file:///home/ai/Projects/Context%20engine/trainer/brain_trainer.py) (2,481 LOC) and [`trainer/arxiv_reader.py`](file:///home/ai/Projects/Context%20engine/trainer/arxiv_reader.py) (211 LOC).
   - **Why keep it:** Offline overnight curriculum loops and HTML/ar5iv equation scraping gain nothing from a rushed Rust port and are far easier to iterate on in Python.

5. **Native Agent Plugins**
   - [`plugins/hermes/locira/__init__.py`](file:///home/ai/Projects/Context%20engine/plugins/hermes/locira/__init__.py) (1,208 LOC) and [`plugins/pi/locira.ts`](file:///home/ai/Projects/Context%20engine/plugins/pi/locira.ts).
   - **Why keep it:** Deep harness-specific integration (Kanban sync, isolated-domain guards, poke dispatch, `--delta` turn tracking) provides tighter integration than generic MCP-only wrappers.

6. **Benchmarks, Arena Lab & Inline Unit Tests**
   - Keep `benchmarks/`, `lab/`, `tests/`, and the ~118 inline `#[test]` / `#[tokio::test]` tests inside `crates/`. Do **not** impose an artificial `crates/` vs. `dev/` split or a 12–16k LOC diet. Use the existing benchmark suites as mandatory regression gates after every refactoring PR.

---

## 2. Priority 0 — Critical Security & Data-Leak Fixes

> [!WARNING]
> Every P0 item below represents a verified vulnerability in the current codebase: browser-driven cross-origin exfiltration, unauthenticated LAN exposure under VR mode, plaintext API keys leaking into backups, predictable sandbox tokens with incomplete isolation, and unverified ONNX model downloads.

### P0.1 Lock Down CORS, Validate `Host`, and Authenticate LAN / VR Access

**Observed Evidence:**
- [`crates/locira-server/src/lib.rs:770-773`](file:///home/ai/Projects/Context%20engine/crates/locira-server/src/lib.rs#L770-L773) configures `CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any)`.
- [`loopback_origin_guard`](file:///home/ai/Projects/Context%20engine/crates/locira-server/src/lib.rs#L733-L767) only inspects `Origin` on `POST`, `PUT`, `PATCH`, and `DELETE`. Any third-party website open in the user's browser can execute `fetch("http://127.0.0.1:8777/v1/viewer/items")`, `/v1/beliefs`, `/v1/viewer/traces`, or `/v1/pack/export` and exfiltrate private memories via `GET`.
- Missing `Host` header validation leaves the loopback server vulnerable to DNS-rebinding attacks.
- Setting `LOCIRA_ALLOW_LAN_MUTATIONS=1` ([`lib.rs:760`](file:///home/ai/Projects/Context%20engine/crates/locira-server/src/lib.rs#L760)) disables the origin check completely.
- [`scripts/start-vr-https.sh:94,112-120`](file:///home/ai/Projects/Context%20engine/scripts/start-vr-https.sh#L94-L120) starts `locira` on `0.0.0.0:8777` behind an unauthenticated `caddy` proxy on `:8778` (requiring external `caddy`, `openssl`, and `python3`). Anyone on the same Wi-Fi/LAN can invoke destructive routes such as `/v1/dream/proposals/{id}/apply-patch`, `/v1/trainer/start`, or `DELETE /v1/brains/{id}`.

**Recommended Changes:**
1. **Restrict `CorsLayer`:** Allow only loopback origins (`http://127.0.0.1:*`, `http://localhost:*`, `https://localhost:*`) plus the explicit active LAN origin when LAN/TLS mode is enabled.
2. **Validate `Host` on every request:** Reject requests whose `Host` header does not match loopback or the server's bound LAN IP/port.
3. **Device Pairing for LAN / VR:** Keep default bind strictly `127.0.0.1:8777`. When `--lan` or `--tls` is passed, require a paired device token (`Authorization: Bearer <token>` or `HttpOnly; Secure; SameSite=Strict` session cookie) obtained via a 6-digit pairing code / QR code with rate limiting (e.g., 5 attempts per 15 minutes).
4. **Native `--tls` + `adb reverse`:** Embed `rustls` TLS directly in `locira-server` so `caddy` is no longer needed for wireless Quest 3 WebXR, and document `adb reverse tcp:8777 tcp:8777` (Quest opening `http://localhost:8777`) as the zero-certificate, zero-LAN-exposure USB path.

### P0.2 Separate API Keys from `config.toml` and Exclude Secrets from Backups

**Observed Evidence:**
- [`crates/locira-core/src/config.rs:123,304`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/config.rs#L123) stores `sleep.api_key` and `inference.api_key` inside `LociraConfig` (`~/.locira/config.toml`). While `GET /v1/settings` properly masks these ([`config.rs:787-792,1035-1036`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/config.rs#L787-L792)), the raw keys remain in `config.toml` on disk.
- [`crates/locira-store-sqlite/src/backup.rs:376-385`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/backup.rs#L376-L385) reads `~/.locira/config.toml` and archives it verbatim into `.tar.gz` backups. Sharing a backup unintentionally shares live OpenAI/Anthropic/Gemini keys.

**Recommended Changes:**
1. Move `sleep.api_key`, `inference.api_key`, and any future secret keys into `~/.locira/secrets.toml` created with `0o600` permissions (or resolve from environment variables).
2. Strip/omit any legacy `api_key` values before saving `config.toml` and before packing `config.toml` in `backup.rs`. Never include `secrets.toml` in `.tar.gz` backups or `.ctxpack` bundles.

### P0.3 Harden the Dream Lab Sandbox

**Observed Evidence in [`crates/locira-core/src/dream_sandbox.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/dream_sandbox.rs):**
1. **Predictable token ([L54-62](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/dream_sandbox.rs#L54-L62)):** `dream_token` is generated with `std::collections::hash_map::DefaultHasher` (SipHash with zero key) over `run_id`, timestamp, and `pid`—all predictable values.
2. **Shallow `bwrap` check ([L41-45](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/dream_sandbox.rs#L41-L45)):** Only executes `bwrap --version`. On Ubuntu 23.10+ (`kernel.apparmor_restrict_unprivileged_userns=1`) or hardened containers, `bwrap --version` exits `0` while actual namespacing fails at `run_in_sandbox` time.
3. **Incomplete isolation & broken overlay diff ([L108-141, L179-189](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/dream_sandbox.rs#L108-L141)):** `run_in_sandbox` lacks `--unshare-net`, `--unshare-pid`, `--die-with-parent`, and `--new-session`. It masks only `.ssh`, `.aws`, and `.config/gh`, leaving `~/.config/gcloud`, `~/.gnupg`, `~/.locira/config.toml` (with API keys), and workspace `.env*` files readable. Additionally, `capture_diff` in `BwrapOverlay` mode ([L179-189](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/dream_sandbox.rs#L179-L189)) returns a plain string `"Modified files in overlay: ..."` instead of a unified diff.
4. **Unbounded unsandboxed execution ([L142-166](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/dream_sandbox.rs#L142-L166)):** No timeout or memory cap exists (`command.output()` can hang forever), and `GitShared` fallback runs `sh -c cmd` with zero process isolation.

**Recommended Changes:**
- Generate `dream_token` from OS CSPRNG (`getrandom` / `Uuid::new_v4()`).
- Probe `bwrap --unshare-all --ro-bind / / true` instead of `--version`; fall back cleanly and surface AppArmor/userns diagnostics in `locira doctor`.
- Add `--unshare-all` (including network), `--die-with-parent`, `--new-session`, tmpfs-masked credential paths (`secrets.toml`, `.env*`, `.gnupg`, `.config/gcloud`), a wall-clock timeout, and memory limits (`prlimit`/`setrlimit`).
- Generate real unified diffs in `BwrapOverlay` mode (e.g., `diff -ruN` between live repo and merged/upper files).
- In `GitShared` mode, mark proposals `test_mode = approval_required` and never run LLM-proposed `test_cmd` automatically without explicit user confirmation.

### P0.4 Pin Real ONNX Model Checksums & Enforce a Commercial-Safe License Policy

**Observed Evidence in [`crates/locira-infer-onnx/src/lib.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs):**
- `default_manifest()` ([L652-709](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L652-L709)) uses placeholder hashes (`"builtin-cpu-proj-v1"`, `"builtin-cpu-rerank-v1"`, `"builtin-cpu-vis-v1"`).
- `verify_model_manifest()` ([L779](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L779)) skips checksum verification whenever `m.sha256.starts_with("builtin-")`.
- `pull_model_artifact()` ([L824-866](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L824-L866)) downloads arbitrary bytes and sets `entry.sha256 = hex::encode(h.finalize())` *after* downloading—providing zero integrity verification against tampering or MitM.
- `default_manifest()` ([L689](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L689)) specifies `MobileCLIP-S1-int8` (Apple research/non-commercial license), violating commercial-use safety.

**Recommended Changes:**
- Pin real SHA-256 checksums, SPDX license identifiers, and `LICENSE`/`NOTICE` URLs in `default_manifest()`. Reject downloads whose hash does not match the pinned manifest before writing to disk.
- Enforce a permissive commercial-safe license allowlist (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, etc.) for both crates (`cargo deny`) and model manifest entries (unit test). Replace `MobileCLIP-S1-int8` with Apache-2.0 **SigLIP 2** (see P1.3).

---

## 3. Priority 1 — Performance Cliffs & Real Correctness Bugs

### P1.1 Eliminate the $O(N \log N)$ Full-File JSONL Rewrite on Every Write

**Observed Evidence:**
- [`jsonl::append_record_atomic`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/jsonl.rs#L69-L105) reads the **entire** `memories.jsonl` file, parses every line into a `HashMap`, inserts one record, sorts all records by `uid`, serializes every line to a temp file, calls `f.sync_all()`, and renames it.
- [`dual_brain/mod.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L914) invokes `append_record_atomic` inside `remember()` ([L914](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L914)), `upsert_imported_item()` ([L1173](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L1173)), `record_lesson_with_status()` ([L1436](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L1436)), and promotion ([L3818](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L3818)).
- **Impact:** Ingesting a 100-chunk document via [`locira-media/src/lib.rs:250-284`](file:///home/ai/Projects/Context%20engine/crates/locira-media/src/lib.rs#L250-L284) re-parses, re-sorts, re-serializes, and `fsync`s the entire brain's JSONL file 100 times in a row.

**Recommended Change:**
Make SQLite WAL the sole live write path. Produce sorted `memories.jsonl` deterministically **on demand** (`locira export`, `locira backup`, or optionally once at the end of Sleep). If live append-only mirroring is needed for external git diffing, switch hot writes to a single-line `O_APPEND` write and compact/dedupe lazily during Sleep (`write_records_atomic`).

### P1.2 Replace Per-Query SQLite Vector BLOB Scans with an In-Memory `VectorSlab`

**Observed Evidence:**
- In [`dual_brain/mod.rs:6190-6288`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L6190-L6288), `query_vec_text` executes `SELECT v.item_id, v.embedding FROM vec_text v JOIN items i ...` for every recall up to 50,000 items, allocating a `Vec<u8>` + `Vec<i8>` per row ([`bytes_to_i8_vec`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/vector.rs#L104-L106)) and recomputing both `na` and `nb` vector norms inside [`cosine_i8`](file:///home/ai/Projects/Context%20engine/crates/locira-core/src/vector.rs#L53-L74) on every candidate.
- Above 50,000 items ([L6213-6252](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L6213-L6252)), it still reads all `vec_text_bin` BLOBs from SQLite and then issues 200 sequential `SELECT embedding FROM vec_text WHERE item_id = ?1` queries.

**Recommended Change:**
Attach a lazily hydrated, `RwLock`-protected packed `VectorSlab` (`item_ids`, contiguous 64-byte-aligned 1-bit `bits`, contiguous `i8_matrix`, precomputed `i8_norms`, and `id_to_slot` map) to `SqliteDb`. Hydrate once per brain on first vector query, keep it synchronized via incremental `upsert`/`remove` on writes, and invalidate via `PRAGMA data_version` if another process commits (P2.1). This keeps the exact SQLite tables unchanged while dropping warm vector shortlist latency to `<5 ms` at 10k items with zero per-row heap allocations.

### P1.3 Fix the Broken Visual Vector Space & Add Model/Dimension Versioning

**Observed Evidence:**
1. **Incompatible Visual Spaces:** [`embed_visual_text_512`](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L1073-L1086) hashes text tokens with FNV-1a into 512 buckets, whereas [`embed_rgb_512`](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L1088-L1107) builds a 512-bin `8×8×8` RGB color histogram. Comparing them via `cosine_i8` in [`query_vec_visual`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L6290-L6335) compares word hashes against RGB pixel counts—mathematically meaningless noise.
2. **Missing `model_id` & `dims` on Vectors:** [`schema.rs:161-174`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/schema.rs#L161-L174) stores `vec_text(item_id, embedding)` and `vec_visual(item_id, embedding)` without recording which model produced them. Switching from CPU fallback (`embed_text_384`) to ONNX `bge-small-en-v1.5`, or switching embedding models, silently mixes incompatible vectors until a manual `locira reindex`.
3. **Forced 384-d Projection:** [`project_to_384`](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L85-L100) hashes higher-dimensional embeddings down to 384 dimensions instead of preserving native dimensions.

**Recommended Changes:**
- **Schema:** Add `model_id TEXT NOT NULL` and `dims INTEGER NOT NULL` to `vec_text` and `vec_visual` (plus `meta.active_embed_model` and `meta.active_visual_model`). Generalize `QuantizedVec384` and `VectorSlab` to accept arbitrary `dims` (`384`, `768`, `1024`, etc.).
- **True Visual Understanding:** Keep the 512-d RGB layout vector strictly for image-to-image duplicate/color matching, and add **SigLIP 2** (`Apache-2.0`) as the optional semantic dual-encoder (`image` tower at ingest → `vec_visual`; `text` tower at recall → `query_vec_visual`), plus an opt-in background **Florence-2** (`MIT`) caption + OCR job that populates `items.summary_l1` and `media_assets.ocr_text`.
- **Commercial-Safe Hardware Profiles:** Support `inference.profile = lite | standard | max | custom`:
  - `lite` (default): `bge-small-en-v1.5` (MIT) + `ms-marco-MiniLM-L-6-v2` (Apache-2.0)
  - `standard`: `bge-base-en-v1.5` (MIT) + `bge-reranker-base` (MIT) + `siglip2-base` (Apache-2.0) + opt-in `florence-2-base` (MIT)
  - `max`: `bge-m3` (MIT, multilingual) + `bge-reranker-v2-m3` (Apache-2.0) + `siglip2-so400m` (Apache-2.0) + opt-in `florence-2-large` (MIT)
  - `custom`: vetted alternates (`snowflake-arctic-embed`, `nomic-embed-text-v1.5`, `mxbai-embed-large`, `Qwen3-Embedding` — all Apache-2.0) plus `models recommend` / `models bench` and zero-dip background re-embedding (switch active model only once 100% of items are re-embedded).

### P1.4 Fix `locira-media` Ingest Footguns

**Observed Evidence in [`crates/locira-media/src/lib.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-media/src/lib.rs):**
- **Line 45:** `let file_bytes = std::fs::read(&abs)?;` loads the entire file into RAM before checking extension or computing SHA-256. A 2 GB `.mp4` or `.mkv` causes a 2 GB allocation spike just to hash it.
- **Lines 250-284:** Document ingestion loops over chunks and calls `infer.embed_text_batch(&[chunk.as_str()]).await` **one chunk at a time**, even though `OnnxEmbedEngine::embed_batch` ([`locira-infer-onnx/src/lib.rs:201-218`](file:///home/ai/Projects/Context%20engine/crates/locira-infer-onnx/src/lib.rs#L201-L218)) specifically sorts windows by length and batches them in groups of 16 for CPU throughput.

**Recommended Changes:**
- Stream files through a `BufReader` (64 KB buffer) to compute SHA-256, enforce a configurable `ingest.max_file_mb` limit, and only read full bytes for decodeable images or bounded text documents.
- Embed all document chunks in batches (`infer.embed_text_batch(&chunk_refs)`) before writing to SQLite inside a single transaction.

### P1.5 Add User-Facing Memory Deletion, Trash & Hard Purge

**Observed Evidence:**
- `items.deleted_at` exists in [`schema.rs:59`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/schema.rs#L59), yet across `dual_brain/mod.rs` it is only ever set by noise-scan cleanup ([`L6040`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs#L6040)). There is no `locira forget` CLI command, no `DELETE /v1/memory/{id}` route, no `locira_forget` MCP tool, and no purge job to clean `items_fts`, `vec_*`, thumbnails, and WAL free pages.

**Recommended Change:**
Expose soft-delete + Trash restore + `--hard` immediate purge across CLI (`locira forget <id> [--hard]`), REST (`DELETE /v1/memory/{id}`, `POST /v1/memory/{id}/restore`, `POST /v1/memory/purge`), and MCP (`locira_forget`), ensuring hard purge deletes `items_fts`, `vec_*`, `media_assets` thumbnails, and executes `PRAGMA wal_checkpoint(TRUNCATE)`.

---

## 4. Priority 2 — Multi-Process Coherence, Migrations & Leaner Agent Surface

### P2.1 Daemon-First Proxy Mode for `locira mcp` & CLI

**Observed Evidence:**
- [`locira-mcp/src/lib.rs:1111`](file:///home/ai/Projects/Context%20engine/crates/locira-mcp/src/lib.rs#L1111) runs stdio MCP directly against its own `Arc<DualBrainStore>`, while [`locira-cli/src/main.rs:730,1620`](file:///home/ai/Projects/Context%20engine/crates/locira-cli/src/main.rs#L730) only checks `ui-runtime.json` to POST telemetry events.
- **Problem:** Once `VectorSlab` (P1.2) is introduced, writes from a standalone `locira mcp` process won't update the running `locira ui` server's in-memory slab, and separate processes continue to race on `brains.json` writes.

**Recommended Change:**
Upgrade `ui-runtime.json` with an exclusive `flock` (`server.lock`) and a random `0o600` local proxy token. When `locira ui` is running, have `locira mcp` (stdio) and mutating CLI commands forward JSON-RPC/HTTP requests to the daemon's `/mcp` and `/v1/*` endpoints. Keep direct DB open as the offline fallback when no daemon is running, guarded by `PRAGMA data_version` checks in the daemon and an advisory file lock around `brains.json` (or move `brains.json` into a shared `~/.locira/global.db` table).

### P2.2 Replace `ensure_v4_migrations` Ad-Hoc Checks with `PRAGMA user_version`

**Observed Evidence:**
- [`crates/locira-store-sqlite/src/pool.rs:36,191-257`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/pool.rs#L36) hardcodes `PRAGMA user_version = 1` on every open while `ensure_v4_migrations` queries `PRAGMA table_info(...)` across 4 tables on every database open.

**Recommended Change:**
Adopt numbered forward-only migrations keyed on `PRAGMA user_version` (`1 → 2 → 3 → ...`). Before applying any migration, automatically create a backup via the existing [`SqliteDb::snapshot_to`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/pool.rs#L78), run the DDL inside one transaction, and refuse to open a database whose `user_version` is newer than the binary understands.

### P2.3 Conditional MCP Tool Listing & Multi-Brain Agent Targeting

**Observed Evidence:**
- [`locira-mcp/src/lib.rs:35-355,1183`](file:///home/ai/Projects/Context%20engine/crates/locira-mcp/src/lib.rs#L35-L355) returns all 21 tools unconditionally on `tools/list`, spending ~2,500–3,500 context tokens on every agent turn even when SIM, Curiosity, RSI, and Attention are disabled.

**Recommended Change:**
Preserve all existing tool names for backward compatibility, but filter `tools/list` dynamically so tools for disabled subsystems (`locira_sim_*`, `locira_curiosity_*`, `locira_discoveries_*`, `locira_pokes_*`, `locira_rsi_status`) are omitted when those features are off, emitting `notifications/tools/list_changed` when toggled. Add a `locira_brains` tool (list/enable/disable) and optional `brain` targeting on `locira_recall` / `locira_remember`.

### P2.4 Adaptive Idle Rendering in `brain-atlas.js`

**Observed Evidence:**
- [`crates/locira-server/ui/js/brain-atlas.js:1808-1813,2348`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/brain-atlas.js#L1808-L1813) runs `renderer.setAnimationLoop(renderLoop)` and calls `renderer.render(scene, camera)` on every display refresh (60–120 FPS) continuously, even when the brain is idle, burning laptop GPU/battery.

**Recommended Change:**
Keep full 60+ FPS during WebXR sessions, `autoRotate`, pointer/wheel interaction, Retrace camera flights, layout transitions, and active synapse bolts; skip `renderer.render()` (or drop to ~5–10 FPS for subtle breathing) when completely idle, waking immediately on input or WebSocket events.

---

## 5. Priority 3 — Mechanical De-Monolithing & Unified Setup/Onboarding

### P3.1 Mechanically Split the 4 God-Files (Zero Feature Loss)

Four files account for **34,227 lines** of the codebase, making code review, merge conflicts, and targeted edits needlessly painful:

| Monolith | Current LOC | Proposed Mechanical Submodules (Pure Move-Only Extraction) |
| :--- | ---: | :--- |
| [`crates/locira-store-sqlite/src/dual_brain/mod.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-store-sqlite/src/dual_brain/mod.rs) | 11,512 | `store.rs` (open/pool/slab), `remember.rs` (write/lesson/supersede), `recall_queries.rs` (7-intern SQL/vector reads), `sleep.rs` (consolidation/dedup), `viewer.rs` (topics/regions/items/edges/traces), `sync_jsonl.rs` (export/import/rebuild) |
| [`crates/locira-server/src/lib.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-server/src/lib.rs) | 11,116 | `auth.rs` (CORS/Host/pairing), `ws.rs` (telemetry stream + runtime file), `routes/{brains,memory,viewer,dream,cognitive,settings,trainer,backup,mcp}.rs` |
| [`crates/locira-server/ui/js/hud.js`](file:///home/ai/Projects/Context%20engine/crates/locira-server/ui/js/hud.js) | 8,584 | `ui/{state,tooltip,topbar,legend,dock,inspector,toasts,curiosity_cards,drawer_simple,drawer_dream,drawer_brains,drawer_settings}.js` (can remain classic `<script>` modules or clean ES modules with an import map) |
| [`crates/locira-cli/src/main.rs`](file:///home/ai/Projects/Context%20engine/crates/locira-cli/src/main.rs) | 3,015 | `commands/{memory,brain,dream,cognitive,models,ops,serve_mcp}.rs` |

> [!IMPORTANT]
> Execute these splits as **pure move-only PRs**—zero behavioral changes mixed in—and verify `cargo test --workspace` plus the relevant `benchmarks/` scripts after every single file extraction.

### P3.2 Unify `install.sh`, `install-agents.py`, and `setup-gui.py` into Native `locira setup` + GUI Onboarding

**Audit of Current Install & Setup Scripts:**
- [`scripts/install.sh`](file:///home/ai/Projects/Context%20engine/scripts/install.sh) (168 LOC) downloads a GitHub release tarball ([L88](file:///home/ai/Projects/Context%20engine/scripts/install.sh#L88)) **without verifying any SHA-256 checksum**, and `--with-setup` ([L162-167](file:///home/ai/Projects/Context%20engine/scripts/install.sh#L162-L167)) only works inside a cloned repository checkout.
- [`scripts/install-agents.py`](file:///home/ai/Projects/Context%20engine/scripts/install-agents.py) (614 LOC) already supports 11 agents (`claude-code`, `claude-desktop`, `cursor`, `windsurf`, `codex`, `gemini-cli`, `antigravity`, `opencode`, `pi`, `vscode`, `hermes`) with backups, `AGENTS.md`/`CLAUDE.md` blocks, and hooks. However:
  1. `default_bin_path()` ([L42-47](file:///home/ai/Projects/Context%20engine/scripts/install-agents.py#L42-L47)) prefers `REPO_DIR/target/release/locira` over the installed `~/.local/bin/locira`.
  2. Line 112 configures `~/.pi/agent/mcp.json` for `pi`, even though `pi` ships without built-in MCP by design and you already built [`plugins/pi/locira.ts`](file:///home/ai/Projects/Context%20engine/plugins/pi/locira.ts).
  3. It duplicates detection and formatting logic separately from `scripts/setup-gui.py` (884 LOC) + `scripts/setup_gui.html` (840 LOC), which launches a separate Python HTTP server.

**Recommended Changes:**
1. **Create a shared `locira-setup` Rust crate** holding a declarative TOML client-adapter registry (supporting all 11 current agents plus `qwen`, `crush`, `goose`, `cline`/`roo`/`kilo`, `continue`, `zed`, `amp`, `kiro`, `aider`, and user overrides in `~/.locira/clients.d/*.toml`).
   - Prefer each client's native CLI where available (`claude mcp add`, `codex mcp add`, `gemini mcp add`).
   - Wire MCP-free agents (like `aider`) via CLI skills + instructions, and wire `pi` / `hermes` to their native plugins (`plugins/pi/locira.ts`, `plugins/hermes/locira/`) plus memory instructions.
   - Use format-preserving editors (`toml_edit`, comment-preserving JSONC) with pre-edit backups, diff previews, an `integrations` tracking table for `locira agents status|repair|remove` and `locira uninstall`, and live MCP/CLI self-tests.
2. **Expose through two thin front-ends:**
   - `locira setup` (interactive terminal wizard + `--non-interactive`/`--dry-run`/`--answers` for CI/dotfiles).
   - A first-run **Onboarding Stepper + Agents & Setup drawer tab** inside `locira-server`'s existing UI (loopback-only), retiring `setup-gui.py`, `setup_gui.html`, and `install-agents.py`.
3. **Harden `scripts/install.sh`:** Verify `SHA256SUMS` before installing `~/.local/bin/locira`, support `curl ... | sh` via `/dev/tty`, and hand straight off to `locira setup`.

---

## 6. Recommended Execution Order & Verification Gates

Execute these changes incrementally inside `/home/ai/Projects/Context engine`. Never combine a behavioral rewrite with a structural file split.

| Sprint | Items | Scope | Mandatory Verification Gate |
| :--- | :--- | :--- | :--- |
| **1. Security Lockdown** | P0.1, P0.2, P0.3, P0.4 | CORS/Host/LAN pairing + native `--tls`, `secrets.toml` + backup scrubbing, `dream_sandbox.rs` fixes, real model SHA-256 + commercial license check | `cargo test --workspace`; cross-origin `GET`/`POST` & unpaired LAN curl tests return `403/401`; backup tarball inspection confirms zero API keys; `bwrap` isolation & missing-checksum tests pass |
| **2. Hot-Path Speed** | P1.1, P1.2, P1.4 | Remove per-write JSONL rewrite, add `VectorSlab` to `SqliteDb`, stream SHA-256 & batch doc chunk embeddings in `locira-media` | `cargo test --workspace`; [`warm_onnx_bench.py`](file:///home/ai/Projects/Context%20engine/benchmarks/warm_onnx_bench.py) (`<5 ms` warm shortlist at 10k items); 100-chunk doc ingest benchmark; [`run_benchmarks.py`](file:///home/ai/Projects/Context%20engine/benchmarks/run_benchmarks.py) zero regression |
| **3. Correctness & Models** | P1.3, P1.5 | `model_id`+`dims` on vectors, SigLIP 2 + Florence-2 opt-in, `lite`/`standard`/`max` profiles + `models recommend`/`bench`, `locira forget` + purge | `cargo test --workspace`; model-switch re-embed test (no mixed-model scoring); hard-purge test leaves zero rows in `items_fts`/`vec_*`; [`latest_scorecard.json`](file:///home/ai/Projects/Context%20engine/benchmarks/latest_scorecard.json) baseline check |
| **4. Runtime Polish** | P2.1, P2.2, P2.3, P2.4 | Daemon-first `locira mcp`/CLI proxy + `data_version` check, `PRAGMA user_version` migrations, conditional MCP tools, idle GPU skip in `brain-atlas.js` | `cargo test --workspace`; MCP stdio→daemon proxy test (3D viewer receives writes live); [`hermes_live_poke_e2e.py`](file:///home/ai/Projects/Context%20engine/benchmarks/hermes_live_poke_e2e.py); manual idle GPU & Quest 3 `adb reverse` check |
| **5. De-Monolithing** | P3.1 | Pure move-only extraction of `dual_brain/mod.rs`, `locira-server/src/lib.rs`, `hud.js`, and `locira-cli/src/main.rs` | `cargo test --workspace` + `cargo clippy --workspace -- -D warnings` + UI smoke test after **each** split PR |
| **6. Unified Setup** | P3.2 | `locira-setup` crate, `locira setup`, GUI Onboarding + Agents tab, checksum-verified `install.sh`, retire Python setup scripts | Adapter round-trip tests (preserve comments/unrelated keys, idempotent re-add, byte-identical uninstall) + clean Ubuntu/Debian container `install.sh` smoke test |

### Summary of Expected Outcome
By evolving `/home/ai/Projects/Context engine` in place rather than replacing it, you keep 100% of the custom 3D Living Brain/WebXR UI, cognitive loops, benchmarks, and native Pi/Hermes plugins—while closing the real security holes, removing the per-write JSONL and per-query BLOB bottlenecks, fixing broken visual/multi-model vector semantics, and bringing the codebase into clean modular shape.
