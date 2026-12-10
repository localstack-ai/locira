# Locira — Cognitive Multimodal Memory System Specification (`v3.0-detailed`)

> **Locira** (from *Method of Loci* + neural recall) is a **local-first, CPU-native Rust cognitive memory engine** engineered for **sub-100 ms recall**, minimal RAM/disk footprint, and human-like experiential learning across **all media types**. It eliminates raw codebase crawling and instead runs a **Two-Tier Brain Topology**: an always-on **Permanent Brain (`~/.locira/permanent/`)** holding universal playbooks, rules, and cross-project references, paired with a self-contained **Per-Project Brain (`<project>/.locira/`)** inside each project folder. Recall executes via a **Lead Researcher + 7 Parallel Specialist Interns**, governed by a **Mastery Gate** that promotes AI-learned procedures to permanent memory only after repeated proven success, and visualized live inside a **60/90 FPS 3D Living Brain Atlas & Tuning GUI** (WebGL2 + Meta Quest WebXR VR).

---

## 1. Executive Overview, Cognitive Thesis & Non-Goals

### 1.1 Cognitive Thesis
Modern AI coding/assistant loops waste huge token budgets and fail on weak/small models because they lack structured experiential memory:
- **Episodic Memory:** What happened, what broke, what worked, screenshots, diagrams, voice notes, and recordings.
- **Semantic Memory:** Facts, architectural decisions, user preferences, people, project summaries, and attached reference documents.
- **Procedural Memory (Playbooks & Lessons):** *How to do something* and *universal rules*, gated by proven repeated success (**Mastery Gate**).
- **Prospective Memory (Comets):** Time-bound deadlines and milestones that rise in salience as `event_time` approaches and decay afterward.

### 1.2 How Locira Makes Small / Cheap ("Dumb") Models Smart Over Time
Small/local LLMs rarely fail from missing syntax; they fail because they **repeat solved mistakes**, **ignore hidden constraints**, and **lose focus inside 30k-token context dumps**. Locira solves all three on host CPU without modifying model weights:
1. **CPU Cognitive Offloading:** Parallel Interns + INT8 Cross-Encoder Reranker absorb search/filtering latency on CPU (`< 100 ms`), returning a focused **500–1,500 token Research Brief** instead of noisy dumps.
2. **Failure-First Procedural Playbooks:** Proven lessons pair `trigger_pattern` + `procedure_text` + `anti_pattern` + `verification_check`, injected *before* the model acts.
3. **Mastery Gate + Trust/Quarantine:** Lucky one-off guesses stay local candidates; only repeatedly proven procedures graduate to Permanent Memory, while harmful memories lose trust and quarantine automatically.

### 1.3 Explicit Non-Goals
- **No Raw Codebase / AST Crawling:** Locira does not parse repositories with `tree-sitter` or maintain symbol call graphs. File changes are tracked only via lightweight optional `file_anchors` (`file_path`, `sha256`) on memories that explicitly cite a file.
- **No Mandatory Cloud or Background Daemons:** Works offline out of the box via a single native Rust binary; zero Node.js or Python runtime required.
- **No Unverified Permanent Pollution:** AI-discovered procedures cannot write directly to Permanent Memory without passing the Mastery Gate (unless explicitly commanded by the human user).

### 1.4 Comparison vs. Existing Tools

| Dimension | Typical Memory / RAG | Locira (`v3.0`) |
| :--- | :--- | :--- |
| **Brain Topology** | Single flat DB or cloud SaaS | **Two-Tier Brain**: Always-on **Permanent Brain (`~/.locira/permanent/`)** with cross-project refs + **Per-Project Brain (`<project>/.locira/`)**. |
| **Skill Learning** | Saves every note permanently | **Mastery Gate**: `candidate` (1 win) → `probationary` (2 wins) → **`graduated`** (`>= 3` wins across `>= 2` sessions). |
| **Recall Pipeline** | Single-stage vector or basic RRF | **Lead Researcher + 7 Parallel CPU Interns** + Spreading-Activation Convergence + Round-2 Cross-Project Summoner + INT8 Cross-Encoder + Session Delta. |
| **Media Support** | Text-only | **All Media Types on CPU**: Images (MobileCLIP/SigLIP INT8 + PP-OCRv4 + pHash), Audio (VAD + Whisper Q5), Video (I-frame keyframes + audio), Docs. |
| **3D Observability** | Headless black box | **3D Living Brain Atlas (`UniverseViewer` WebGL2/WebXR)**: `InstancedMesh` + GLSL synaptic pulse shaders, live cross-process firing, Hippocampus→Neocortex migration. |

---

## 2. CPU Performance & Efficiency Engineering Architecture

Efficiency is a core architectural invariant in Locira—every subsystem is engineered to minimize allocations, avoid thread thrashing, and maximize CPU cache locality.

### 2.1 Lazy Subsystem Boot (`< 15 ms` Cold Start, `0 MB` Idle)
CLI commands initialize only the subsystems required for the operation:

| Command / Mode | SQLite Store | Text ONNX | Reranker ONNX | Visual / OCR / Whisper | Peak RSS |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `locira init`, `remember`, `lesson outcome` | Yes (RW) | Optional async/sync | No | No | `~12 MB` |
| `locira recall --depth fast` (exact match) | Yes (RO pool) | Lazy (if non-exact) | Conditional | No | `~18–190 MB` |
| `locira recall` (full hybrid + rerank) | Yes (RO pool) | Yes (INT8, ~65 MB) | Yes (INT8, ~45 MB) | Only if `--image` or `visual_media` | `~190–290 MB` |
| `locira ingest <video/image>` | Yes (RW) | Yes | No | Yes (phased worker) | `~260–420 MB` |
| `locira ui` / `locira serve` (Warm Resident) | Yes (1W + N RO) | Warm `Arc<Session>` | Warm `Arc<Session>` | Lazy-loaded, LRU-evicted after idle TTL | `~160–340 MB` |

**Warm Resident Option:** When `locira ui` or `locira mcp --transport http` is running, ONNX sessions stay warm in memory (`Arc<OrtSession>`), reducing cold recall latency by eliminating model `mmap` + session warm-up (`~35–60 ms` saved per call).

### 2.2 Zero Thread Oversubscription Policy
Running 7 parallel Rayon tasks that each invoke multi-threaded ONNX Runtime sessions causes severe CPU contention. Locira enforces a strict **Hardware Concurrency Budget** (`C = num_cpus::get_physical()`):
- **Tokio Async Runtime (`tokio`):** `worker_threads = min(4, max(2, C / 2))` — strictly handles HTTP/WS, stdio MCP, filesystem I/O, and orchestration.
- **SQLite / Graph Intern Pool (`rayon`):** `num_threads = min(8, C)` — executes non-ONNX Interns (`archivist`, `connector`, `historian`, `auditor`, `permanent`) concurrently.
- **ONNX Runtime (`ort`):**
  - `GraphOptimizationLevel::Level3`, CPU memory arena enabled, `inter_op_num_threads = 1`.
  - `intra_op_num_threads = clamp(C / 2, 2, 4)` during single-session reranking; `1`–`2` when Text and Visual encoders run concurrently.
- **Background Media Worker:** Single low-priority thread/semaphore (`nice` / bounded channel capacity `32`) for OCR, Whisper, and keyframe extraction so recall queries never stall behind media imports.

### 2.3 SQLite High-Speed Concurrency & PRAGMA Profile
Every SQLite store (`brain.db` and `memory.db`) opens **1 serialized Writer connection** (behind an async channel/mutex) and a **pool of `N` Read-Only connections** (`SQLITE_OPEN_READ_ONLY`, `N = min(8, C)`), allowing all 7 Interns to run concurrent SQL + `sqlite-vec` + `FTS5` reads with zero lock contention.

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;       -- Safe with WAL; 3-5x faster commits than FULL
PRAGMA temp_store = MEMORY;        -- Keep FTS/CTE temp tables in RAM
PRAGMA mmap_size = 268435456;      -- 256 MB memory-mapped I/O (zero-copy page reads)
PRAGMA cache_size = -32000;        -- 32 MB page cache per connection
PRAGMA busy_timeout = 3000;
PRAGMA foreign_keys = ON;
```
All hot-path statements use `rusqlite::Connection::prepare_cached` and zero-copy column borrowing.

### 2.4 Zero-Allocation Stage-1 & Two-Level Vector Search
- **Compact Stage-1 Candidate Struct:** Interns **never** load `content`, `metadata_json`, or `ocr_text` during Stage 1. They emit only:
  ```rust
  #[repr(C)]
  pub struct CandidateHit {
      pub item_id: i64,      // 8 B
      pub store: StoreKind,  // 1 B (Permanent | Project | CrossProject(u16))
      pub intern_mask: u8,   // 1 B bitmask of which interns found it
      pub hop_depth: u8,     // 1 B (0 = direct, 1..2 = graph hop)
      pub score: f32,        // 4 B normalized intern score
  } // Total: 16 bytes, stack/Vec-packed, cache-line friendly
  ```
- **Single Bulk Hydration:** Full text (`title`, `summary_l1`, `content`) is fetched in **one `WHERE id IN (...)` batch query** only for the top `K_rerank` (default `25–30`) candidates after RRF + Convergence.
- **INT8 Quantization + 1-Bit Binary Shortlist (`> 50k` items):**
  - Default vectors use scalar INT8 (`int8[384]` = 384 B/item, `int8[512]` = 512 B/item) — 4× smaller RAM/disk than `float32` and 3–4× faster SIMD cosine scan.
  - When a store exceeds `50,000` items, Locira automatically activates `vec_text_bin` (**1-bit Hamming binary vectors**, 48 bytes/item) to shortlist the top `200` candidates in `< 2 ms`, then rescores only those `200` with `int8[384]`.

### 2.5 ONNX Micro-Batching, Input Caps & Graceful Degradation
- **Length-Sorted Micro-Batching:** Ingestion and query embedding sort inputs by token length and batch in groups of `16–32` to eliminate wasted padding compute on CPU.
- **SHA-256 Embed Cache:** Before calling ONNX, Locira checks `items.content_hash`; unchanged text/media skips embedding completely.
- **Cross-Encoder Token Cap:** Reranker pairs `(query, title + summary_l1 + best_snippet)` are strictly truncated to **`256` tokens** (`max_rerank_tokens = 256`), keeping CPU reranking over 25 candidates under `~25–55 ms`.
- **Zero-Model Fallback:** If `~/.locira/models/` has not been downloaded yet, Locira operates seamlessly at `< 10 ms` using **Archivist (FTS5) + Connector (Graph) + Historian + Permanent + Mastery Gate** without failing.

---

## 3. Two-Tier Brain Topology & Bidirectional JSONL Sync

Locira separates **human-readable, git-diffable memory** (`memories.jsonl`, `permanent.jsonl`, `config.toml`) from **derived binary indexes** (`memory.db`, `brain.db`, `thumbs/`).

### 3.1 Directory Layouts

```text
~/.locira/                                    # User-global root
├── config.toml                               # Global defaults, Mastery Gate policy, model manifest, optional cloud token
├── models/                                   # Shared ONNX/Whisper/OCR weights (downloaded once, verified by SHA-256)
│   ├── manifest.json
│   ├── bge-small-en-v1.5-int8/
│   ├── jina-reranker-v1-tiny-en-int8/
│   ├── mobileclip-s1-int8/
│   ├── ppocrv4-mobile-int8/
│   └── whisper-tiny.en-q5/
└── permanent/                                # Always-on Permanent Brain
    ├── permanent.jsonl                       # Rules, preferences, graduated universal skills, & project_ref records
    ├── brain.db                              # Derived SQLite WAL DB (with projects registry & graduated evidence)
    ├── assets/                               # Permanent user media
    └── thumbs/                               # WebP thumbnails (gitignored)

<project>/
└── .locira/                                  # Per-Project Brain (travels with project folder)
    ├── .gitignore                            # Ignores memory.db*, thumbs/, *.lock, *.tmp
    ├── config.toml                           # Project overrides (Intern weights, Mastery settings)
    ├── memories.jsonl                        # Git-tracked project memories, candidate/probationary lessons, pins
    ├── assets/                               # Optional imported media (in-repo media stays in-place)
    ├── thumbs/                               # Gitignored WebP thumbnails
    └── memory.db                             # Gitignored derived SQLite WAL DB
```

### 3.2 Atomic JSONL Sync & Deterministic Merge Semantics
1. **Atomic Append/Rewrite:** Updates to `memories.jsonl` and `permanent.jsonl` write to `<file>.tmp` → `fsync()` → atomic `rename()`.
2. **Bidirectional Sync Trigger:** On startup or `locira sync`, Locira computes `mtime + size + SHA-256` of `memories.jsonl` / `permanent.jsonl`. If changed externally (e.g., `git pull` or branch checkout):
   - Records are matched by immutable UUIDv7 `uid`.
   - **Metadata conflict resolution:** Latest `updated_at` timestamp wins (Last-Write-Wins).
   - **Evidence & Edges:** `evidence_log` and curated `edges` merge additively as set unions by `(lesson_id, session_id, created_at)` / `(src_uid, dst_uid, rel)` so evidence from multiple teammates is never lost.
   - **Tombstones:** Deleted memories set `"deleted_at": <unix_ts>` rather than silent omission so deletions propagate cleanly across machines.
   - **Dirty Re-embedding:** Only records whose `content_hash` changed are re-embedded into `vec_text`.
3. **Full Rebuild:** Deleting `memory.db` and running `locira rebuild` deterministically reconstructs the entire SQLite index, FTS5, vectors, and topics from `memories.jsonl` + local media paths.

### 3.3 Cross-Project References (`projects` + `project_ref`)
Every `locira init` registers `(uid, name, root_path, summary, tags_json, last_active)` in `~/.locira/permanent/brain.db`. Memories in Permanent Memory (or any project) can carry `kind = 'project_ref'` or `references_project` edges pointing to a registered `project_uid`—enabling Round-2 read-only cross-project recall when relevant.

---

## 4. Deterministic Brain Region Mapping & Mastery Gate State Machine

### 4.1 Deterministic `brain_region` Assignment Rules
Every item is deterministically placed into its neuroanatomical region in priority order (explicit overrides allowed via `metadata_json.region_override`):

| Priority | Condition | Assigned `brain_region` | Rationale |
| :---: | :--- | :--- | :--- |
| **1** | `quarantined == 1` OR `(kind == 'lesson' AND trust_score < 0.50)` OR `kind == 'warning'` | **`amygdala`** | Threat/failure-first alarms & untrusted memory quarantine |
| **2** | `modality IN ('image','video')` OR `kind IN ('image','video','keyframe')` | **`occipital`** | Visual cortex (images, screenshots, diagrams, keyframes) |
| **3** | `modality IN ('audio','document')` OR `kind IN ('audio','document')` | **`temporal`** | Auditory & language cortex (Whisper audio, transcripts, docs) |
| **4** | `kind IN ('lesson','playbook')` AND `stage == 'graduated'` | **`basal_ganglia`** | Habit/procedural motor memory (`3/3+` proven how-to skills) |
| **5** | `ephemeral == 1` OR `kind IN ('preference','rule')` OR (`pinned == 1` AND `store == 'permanent'`) | **`pfc`** | Executive control, active goals, deadlines (`comet`), core rules |
| **6** | `store == 'permanent'` (`kind IN ('fact','decision','project_ref','person')` OR graduated non-procedural rule) | **`neocortex`** | Long-term permanent semantic knowledge & project portals |
| **7** | Default (Active project items, episodes, `candidate`/`probationary` lessons) | **`hippocampus`** | Short/mid-term active project consolidation hub |

### 4.2 Mastery Gate State Machine
AI-inferred procedural lessons and universal rules **must** pass repeated verification before entering `~/.locira/permanent/`:

```mermaid
stateDiagram-v2
    [*] --> candidate: "AI records new lesson (1st success)"
    candidate --> probationary: "2nd success in distinct session"
    candidate --> quarantined: "failure drops trust < 0.35"
    probationary --> graduated: "successes >= 3 AND sessions >= 2 AND trust >= 0.75 AND fail_ratio <= 0.20"
    probationary --> quarantined: "failure drops trust < 0.35"
    graduated --> quarantined: "subsequent failures drop trust < 0.35"
    quarantined --> candidate: "manual restore or human edit"
```

### 4.3 Trust, Mastery & Salience Math
- **Bayesian / EMA Trust Update on `evidence_log` (`locira_report_outcome`):**
  Let initial `trust_score = 0.65` for `agent_inferred` (`1.0` for `user_explicit`). On each outcome:
  - `success`: $\text{trust}_{t+1} = \text{clamp}(\text{trust}_t + 0.14 \cdot (1.0 - \text{trust}_t),\ 0.0,\ 1.0)$
  - `partial`: $\text{trust}_{t+1} = \text{clamp}(\text{trust}_t + 0.03 \cdot (0.7 - \text{trust}_t),\ 0.0,\ 1.0)$
  - `failure`: $\text{trust}_{t+1} = \text{clamp}(\text{trust}_t - 0.28 \cdot \text{trust}_t,\ 0.0,\ 1.0)$
  - If `trust_{t+1} < mastery.quarantine_threshold` (`0.35`), set `quarantined = 1`, `lessons.stage = 'demoted'`, `brain_region = 'amygdala'`.
- **Atomic Graduation Transaction (`probationary` → `graduated`):**
  When `success_count >= mastery.min_successes` (`3`), `distinct_sessions >= mastery.min_distinct_sessions` (`2`), `trust_score >= mastery.min_trust` (`0.75`), and `failure_count / (success_count + failure_count) <= 0.20`:
  1. If `scope == 'universal'`, copy item + lesson + `evidence_log` summary into `~/.locira/permanent/brain.db` and atomically append to `permanent.jsonl` with `graduated_from` edge referencing source `project_uid`.
  2. Update `brain_region` from `'hippocampus'` → `'basal_ganglia'` (for `playbook`/`lesson`) or `'neocortex'` (for `rule`/`fact`).
  3. Emit `consolidation_migrate` telemetry event for live 3D animation.
- **Cognitive Salience & Comet Urgency:**
  $$\text{Salience}(i) = \text{clamp}\!\left(0.5 + 0.12 \ln(1 + \text{access\_count}),\ 0.5,\ 1.5\right) \cdot e^{-\frac{\Delta t_{\text{days}}}{69.0}} + \text{PinBoost}(i) + \text{CometUrgency}(i)$$
  where $\text{PinBoost}(i) = 0.35 \cdot \text{pinned}$ and for finite-time Comets (`ephemeral = 1`), $\text{CometUrgency}(i) = 0.60 \cdot \exp\!\left(-\frac{(t - \text{event\_time})^2}{2 \sigma^2}\right)$ ($\sigma = 3\text{ days}$), peaking on the event date and fading cleanly afterward.

---

## 5. Complete SQLite Schema Specification (`brain.db` & `memory.db`)

Both Permanent `brain.db` and Per-Project `memory.db` use identical DDL (`PRAGMA user_version = 1`):

```sql
-- ============================================================================
-- 1. Metadata & Versioning
-- ============================================================================
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
-- Keys: schema_version, role ('permanent'|'project'), project_uid,
--       text_embed_model, text_embed_dim, visual_embed_model, visual_embed_dim, reranker_model

-- ============================================================================
-- 2. Cross-Project Registry (Populated in Permanent brain.db)
-- ============================================================================
CREATE TABLE projects (
    uid          TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    root_path    TEXT NOT NULL UNIQUE,
    summary      TEXT,
    tags_json    TEXT NOT NULL DEFAULT '[]',
    created_at   INTEGER NOT NULL,
    last_active  INTEGER NOT NULL
);

-- ============================================================================
-- 3. Hierarchical Topics (Memory Clusters Inside Brain Regions)
-- ============================================================================
CREATE TABLE topics (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id  INTEGER REFERENCES topics(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    path       TEXT NOT NULL UNIQUE,
    agent_id   TEXT DEFAULT 'shared',
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_topics_parent ON topics(parent_id);

-- ============================================================================
-- 4. Unified Cognitive Memory Items (Zero Raw Codebase Crawling)
-- ============================================================================
CREATE TABLE items (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    uid              TEXT NOT NULL UNIQUE,         -- UUIDv7
    kind             TEXT NOT NULL CHECK (kind IN (
                         'fact','episode','decision','preference',
                         'lesson','playbook','rule','person',
                         'project_ref','warning','comet',
                         'image','audio','video','keyframe','document'
                     )),
    modality         TEXT NOT NULL CHECK (modality IN (
                         'text','image','audio','video','document'
                     )),
    origin           TEXT NOT NULL DEFAULT 'agent_inferred' CHECK (origin IN (
                         'user_explicit','agent_inferred','media_ingest','consolidation'
                     )),
    title            TEXT NOT NULL,
    content          TEXT,                         -- Scrubbed of secrets; NULL in restricted exports if secret
    summary_l0       TEXT,                         -- L0: ~15 tokens
    summary_l1       TEXT,                         -- L1: ~60-100 tokens
    content_hash     TEXT NOT NULL,                -- SHA-256 of normalized content/media
    topic_id         INTEGER REFERENCES topics(id) ON DELETE SET NULL,
    brain_region     TEXT NOT NULL DEFAULT 'hippocampus' CHECK (brain_region IN (
                         'pfc','hippocampus','neocortex','basal_ganglia',
                         'occipital','temporal','amygdala'
                     )),
    project_uid      TEXT,                         -- Target project UID for project_ref or provenance
    agent_id         TEXT DEFAULT 'shared',
    branch           TEXT,                         -- Optional git branch tag
    tier             TEXT NOT NULL DEFAULT 'active' CHECK (tier IN (
                         'hot','warm','cold','core','active','decaying','archived'
                     )),
    compression      TEXT NOT NULL DEFAULT 'L2' CHECK (compression IN ('L0','L1','L2','L3')),
    pinned           INTEGER NOT NULL DEFAULT 0,
    ephemeral        INTEGER NOT NULL DEFAULT 0,   -- 1 = Comet (deadline / milestone)
    event_time       INTEGER,
    expires_at       INTEGER,
    sensitivity      TEXT NOT NULL DEFAULT 'normal' CHECK (sensitivity IN ('normal','private','secret')),
    freshness        TEXT NOT NULL DEFAULT 'fresh'  CHECK (freshness IN ('fresh','anchor_changed','stale','superseded')),
    superseded_by    INTEGER REFERENCES items(id) ON DELETE SET NULL,
    valid_from       INTEGER NOT NULL,
    valid_until      INTEGER,
    trust_score      REAL NOT NULL DEFAULT 1.0,
    quarantined      INTEGER NOT NULL DEFAULT 0,
    access_count     INTEGER NOT NULL DEFAULT 0,
    salience_score   REAL NOT NULL DEFAULT 0.5,
    decay_score      REAL NOT NULL DEFAULT 0.0,    -- 0.0 = fresh, -> 1.0 = microglia pruning threshold
    deleted_at       INTEGER,                      -- Tombstone for JSONL sync
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    last_accessed    INTEGER NOT NULL,
    metadata_json    TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX idx_items_kind      ON items(kind);
CREATE INDEX idx_items_modality  ON items(modality);
CREATE INDEX idx_items_topic     ON items(topic_id);
CREATE INDEX idx_items_region    ON items(brain_region);
CREATE INDEX idx_items_tier      ON items(tier);
CREATE INDEX idx_items_freshness ON items(freshness, quarantined, deleted_at);
CREATE INDEX idx_items_ephemeral ON items(ephemeral, event_time);
CREATE INDEX idx_items_valid     ON items(valid_from, valid_until);
CREATE INDEX idx_items_project   ON items(project_uid);
CREATE INDEX idx_items_hash      ON items(content_hash);

-- ============================================================================
-- 5. Procedural Lessons & Mastery Gate State
-- ============================================================================
CREATE TABLE lessons (
    item_id            INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    scope              TEXT NOT NULL CHECK (scope IN ('project','universal')),
    stage              TEXT NOT NULL DEFAULT 'candidate' CHECK (stage IN (
                           'candidate','probationary','graduated','demoted'
                       )),
    trigger_pattern    TEXT NOT NULL,
    procedure_text     TEXT NOT NULL,
    anti_pattern       TEXT,
    verification_check TEXT,
    success_count      INTEGER NOT NULL DEFAULT 0,
    failure_count      INTEGER NOT NULL DEFAULT 0,
    distinct_sessions  INTEGER NOT NULL DEFAULT 0,
    distinct_projects  INTEGER NOT NULL DEFAULT 0,
    graduated_at       INTEGER,
    last_verified_at   INTEGER
);
CREATE INDEX idx_lessons_stage ON lessons(stage, scope);

CREATE TABLE evidence_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    lesson_id   INTEGER NOT NULL REFERENCES lessons(item_id) ON DELETE CASCADE,
    project_uid TEXT,
    session_id  TEXT NOT NULL,
    outcome     TEXT NOT NULL CHECK (outcome IN ('success','failure','partial')),
    note        TEXT,
    created_at  INTEGER NOT NULL
);
CREATE INDEX idx_evidence_lesson ON evidence_log(lesson_id, session_id);

-- ============================================================================
-- 6. Lightweight Optional File Anchors (No Repo Crawling)
-- ============================================================================
CREATE TABLE file_anchors (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id         INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    file_path       TEXT NOT NULL,
    sha256          TEXT NOT NULL,
    last_checked_at INTEGER NOT NULL,
    status          TEXT NOT NULL DEFAULT 'fresh' CHECK (status IN ('fresh','changed','missing'))
);
CREATE INDEX idx_anchors_item ON file_anchors(item_id);

-- ============================================================================
-- 7. Multimodal Media Assets (Images, Audio, Video, Keyframes, Documents)
-- ============================================================================
CREATE TABLE media_assets (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id          INTEGER NOT NULL UNIQUE REFERENCES items(id) ON DELETE CASCADE,
    kind             TEXT NOT NULL CHECK (kind IN ('image','audio','video','keyframe','document')),
    mime             TEXT NOT NULL,
    file_path        TEXT NOT NULL,
    sha256           TEXT NOT NULL,
    phash            TEXT,
    width            INTEGER,
    height           INTEGER,
    duration_ms      INTEGER,
    thumb_path       TEXT,
    ocr_text         TEXT,
    transcript_text  TEXT,
    exif_json        TEXT NOT NULL DEFAULT '{}',
    parent_asset_id  INTEGER REFERENCES media_assets(id) ON DELETE CASCADE,
    timestamp_ms     INTEGER
);
CREATE INDEX idx_media_sha   ON media_assets(sha256);
CREATE INDEX idx_media_phash ON media_assets(phash);

-- ============================================================================
-- 8. Associative White-Matter Graph Edges
-- ============================================================================
CREATE TABLE edges (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    src_id       INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    dst_id       INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    rel          TEXT NOT NULL CHECK (rel IN (
                     'relates_to','caused_by','fixes','depicts','part_of',
                     'supports','contradicts','supersedes','same_event',
                     'similar_to','references_project','graduated_from'
                 )),
    weight       REAL NOT NULL DEFAULT 1.0,
    origin       TEXT NOT NULL CHECK (origin IN ('curated','similarity','temporal','visual','learning')),
    created_at   INTEGER NOT NULL,
    valid_until  INTEGER,
    UNIQUE(src_id, dst_id, rel)
);
CREATE INDEX idx_edges_src ON edges(src_id, rel);
CREATE INDEX idx_edges_dst ON edges(dst_id, rel);

-- ============================================================================
-- 9. Full-Text Search (FTS5 / BM25)
-- ============================================================================
CREATE VIRTUAL TABLE items_fts USING fts5(
    title,
    content,
    summary_l1,
    ocr_text,
    transcript_text,
    tokenize = 'unicode61 tokenchars "_.:/-"'
);

-- ============================================================================
-- 10. Vector Tables (sqlite-vec INT8 + Optional 1-Bit Shortlist >50k Items)
-- ============================================================================
CREATE VIRTUAL TABLE vec_text USING vec0(
    item_id INTEGER PRIMARY KEY,
    embedding int8[384] distance_metric=cosine
);

CREATE VIRTUAL TABLE vec_text_bin USING vec0(
    item_id INTEGER PRIMARY KEY,
    embedding bit[384] distance_metric=hamming   -- Activated automatically above 50,000 items
);

CREATE VIRTUAL TABLE vec_visual USING vec0(
    item_id INTEGER PRIMARY KEY,
    embedding int8[512] distance_metric=cosine
);

-- ============================================================================
-- 11. Session Delta Streaming & Closed-Loop Feedback
-- ============================================================================
CREATE TABLE sessions (
    session_id   TEXT PRIMARY KEY,
    agent_id     TEXT,
    project_uid  TEXT,
    created_at   INTEGER NOT NULL,
    last_seen    INTEGER NOT NULL
);

CREATE TABLE session_deliveries (
    session_id        TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    item_id           INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    content_hash      TEXT NOT NULL,
    compression_level TEXT NOT NULL,
    delivered_at      INTEGER NOT NULL,
    PRIMARY KEY (session_id, item_id)
);

CREATE TABLE feedback_events (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    query_hash          TEXT NOT NULL,
    intent              TEXT NOT NULL,
    item_id             INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    signal              TEXT NOT NULL CHECK (signal IN (
                            'cited','applied','pinned','dismissed','failed_fix','confirmed_fix'
                        )),
    intern_sources_json TEXT NOT NULL,
    created_at          INTEGER NOT NULL
);
CREATE INDEX idx_feedback_item ON feedback_events(item_id, signal);

-- ============================================================================
-- 12. Persisted Settings
-- ============================================================================
CREATE TABLE settings (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);
```

---

## 6. Lead Researcher + 7 Parallel Specialist Interns (Exact Recall Pipeline)

```mermaid
flowchart LR
    Q["Task / Query + Optional Reference Image"] --> IR["Intent Router (<1ms)"]
    IR -->|"Adaptive Weights & Rerank Policy"| FAN{"Parallel CPU Intern Pool"}

    FAN --> I1["Permanent Brain Intern (brain.db)"]
    FAN --> I2["Visual Intern (vec_visual + OCR + pHash)"]
    FAN --> I3["Archivist Intern (FTS5 BM25)"]
    FAN --> I4["Associator Intern (vec_text INT8/Bin)"]
    FAN --> I5["Connector Intern (1-2 Hop Graph CTE)"]
    FAN --> I6["Historian Intern (Timeline, Comets, Candidates)"]
    FAN --> I7["Auditor Intern (Mastery, File Anchors, Trust)"]

    I1 --> LR["Lead Researcher: RRF + Spreading Convergence"]
    I2 --> LR
    I3 --> LR
    I4 --> LR
    I5 --> LR
    I6 --> LR
    I7 --> LR

    LR -->|"Round 2: Cross-Project Summoner (<=2 projects, 40ms cap)"| FAN
    LR -->|"Hydrate Top 25-30 Candidates"| RR["INT8 Cross-Encoder Reranker (<=256 tokens)"]
    RR --> PACK["L0-L3 Utility/Token Packer + Session Delta"]
    PACK --> BRIEF["Structured Research Brief + Live 3D Firing Telemetry"]
```

### 6.1 Intent Router & Default Per-Intent Intern Weight Matrix (`< 1 ms`)
Zero-LLM deterministic classifier (regex + structural cues + optional image presence) picks the optimal weight profile and determines whether Stage-2 cross-encoding can be skipped for instant exact hits:

| Intent | Trigger Cues | `perm` | `vis` | `arch` | `assoc` | `conn` | `hist` | `aud` | Skip Rerank? |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **`how_to_procedure`** | `"how to"`, `"fix"`, `"deploy"`, `"setup"`, `"workflow"` | `1.35` | `0.50` | `0.85` | `0.95` | `0.90` | `1.10` | `1.20` | Never |
| **`why_history`** | `"why"`, `"when"`, `"decision"`, `"history"`, `"before"` | `0.95` | `0.40` | `0.75` | `0.90` | `1.15` | `1.35` | `0.85` | Never |
| **`visual_media`** | Input `image_path` present, `"photo"`, `"screenshot"`, `"diagram"`, `"video"` | `0.60` | `1.60` | `0.85` | `0.65` | `1.05` | `0.70` | `0.60` | If `top_vis > 0.88` |
| **`cross_project`** | Mentions registered project name or `"other project"` / `"earlier repo"` | `1.50` | `0.65` | `0.80` | `0.95` | `1.20` | `0.80` | `0.80` | Never (runs Round 2) |
| **`exact_fact`** | Quoted string, ID/port/URL, `"what port"`, `"what key"` | `1.10` | `0.30` | `1.45` | `0.55` | `0.60` | `0.60` | `0.90` | If BM25 gap `> 2.5x` |
| **`broad_recall`** | Default open-ended query | `1.00` | `0.80` | `0.90` | `1.00` | `0.95` | `0.95` | `1.00` | Never |

### 6.2 Specialist Intern Contracts & Latency Budgets

| Intern | Data Source | Execution Strategy | CPU Budget |
| :--- | :--- | :--- | :---: |
| **`permanent`** | `~/.locira/permanent/brain.db` | Parallel `FTS5` + `vec_text` over graduated universal playbooks, permanent rules/prefs, and `projects` registry (`top_k = 15`). | `<= 10 ms` |
| **`visual`** | `vec_visual` + `media_assets` | MobileCLIP/SigLIP text-tower (or image-tower) INT8 cosine scan (`top_k = 15`) + `phash` distance (`<= 6`) + OCR/transcript FTS hits. | `<= 18 ms` |
| **`archivist`** | `items_fts` (`BM25`) | Weighted column BM25 (`title*3.0`, `summary_l1*2.0`, `content*1.0`, `ocr_text*1.5`, `transcript_text*1.2`), `top_k = 25`. | `<= 5 ms` |
| **`associator`** | `vec_text` (+ `vec_text_bin` >50k) | Shared single query embedding (`bge-small` INT8) → cosine scan (`top_k = 25`). Reused across Permanent & Project DBs without re-embedding! | `<= 15 ms` |
| **`connector`** | `edges` (SQL Recursive CTE) | Starts from top 5 seed hits across other interns; runs bounded 1–2 hop traversal (`LIMIT 20`, filters `valid_until IS NULL`, attenuates `weight * 0.65^hop`). | `<= 8 ms` |
| **`historian`** | `items` + `lessons` | Fetches recent episodes (`decay_score < 0.7`), active `candidate`/`probationary` lessons matching trigger terms, and approaching Comets (`|t - event_time| <= 7d`). | `<= 6 ms` |
| **`auditor`** | `lessons` + `file_anchors` + `items` | Filters `quarantined = 0` & `deleted_at IS NULL`; verifies `file_anchors` SHA-256 on candidate items (`stat` + fast hash only on cited files); injects `warning` items linked via `caused_by`. | `<= 6 ms` |

### 6.3 Lead Researcher Fusion, Round-2 Summoner, Reranker & Greedy Packer
1. **RRF + Spreading-Activation Convergence ($K = 60$, $\alpha_{\text{conv}} = 0.25$, $\beta_{\text{spread}} = 0.15$):**
   $$S_{\text{stage1}}(i) = \left(\sum_{k \in \text{Interns}} \frac{w_k}{K + \text{rank}_k(i)}\right) \cdot \left(1 + \alpha_{\text{conv}} \cdot \max(0, m_i - 1)\right) + \beta_{\text{spread}} \sum_{j \in \mathcal{N}(i)} w_{ij} \cdot \text{base}(j)$$
2. **Round 2 Cross-Project Summoner (Bounded):** If `permanent` surfaces `project_ref` hits above threshold `0.55` (or `intent == 'cross_project'`), the Lead Researcher opens read-only pools to at most **`max_round2_projects = 2`** referenced `<other_project>/.locira/memory.db` files with a strict **`40 ms` timeout** and merges their top hits.
3. **Stage-2 INT8 Cross-Encoder Reranking:** Top `25–30` candidates are hydrated once, formatted to `<= 256` tokens, micro-batched through `jina-reranker-v1-tiny-en` INT8 ONNX, and combined:
   $$S_{\text{final}}(i) = \left(0.68 \cdot \sigma(\text{Rerank}(q, i)) + 0.32 \cdot \tilde{S}_{\text{stage1}}(i)\right) \cdot \text{Salience}(i) \cdot \text{MasteryMult}(i) \cdot \text{Trust}(i)$$
   where `MasteryMult` = `1.25` (`graduated`), `1.00` (`probationary` / standard), `0.75` (`candidate`), `0.00` (`quarantined`).
4. **L0–L3 Utility-per-Token Greedy Packer & Session Delta:**
   - Checks `session_deliveries` for `(session_id, item_id)`. Unchanged items already delivered at equal/higher compression drop into `delta_omitted_ids` (`[unchanged: #id @ L0]`), saving **40–70% of prompt tokens**.
   - Remaining items are greedily packed into `token_budget` (default `1500` tokens): top `5` items at `L2`/`L3`, remaining high-value items at `L1`/`L0`, always reserving up to `25%` of budget for matched `graduated` playbooks and `amygdala` failure warnings.

### 6.4 Research Brief JSON Output Schema (Canonical Example)
```json
{
  "brief_id": "01945a9f-1020-7000-8000-000000000042",
  "intent": "how_to_procedure",
  "timing_ms": { "router": 0.4, "interns_wall": 22.1, "round2": 0.0, "rerank": 31.8, "pack": 1.2, "total": 55.5 },
  "token_budget": { "limit": 1500, "used": 840, "delta_saved_est": 610 },
  "playbooks_and_rules": [
    {
      "uid": "01945a2c-9b10-7000-8000-000000000001",
      "stage": "graduated",
      "brain_region": "basal_ganglia",
      "title": "Verify API contract before frontend edits",
      "procedure": "Read backend route handler and JSON keys first, then patch adapter.",
      "anti_pattern": "Guessing JSON keys from memory.",
      "trust_score": 0.96,
      "evidence": "4/4 wins across 3 sessions, 2 projects"
    }
  ],
  "memories": [
    {
      "id": 104,
      "store": "project",
      "brain_region": "hippocampus",
      "kind": "decision",
      "compression": "L2",
      "content_hash": "sha256:4b81...",
      "freshness": "fresh",
      "score": 0.914,
      "interns": ["archivist", "associator", "connector"],
      "content": "UniverseViewer polls /v1/viewer/items with limit/offset and expects snake_case keys."
    }
  ],
  "warnings": [],
  "media": [
    { "id": 301, "brain_region": "occipital", "kind": "image", "file_path": ".locira/assets/arch.png", "thumb_url": "/v1/viewer/media/301?thumb=1", "ocr_excerpt": "WS /v1/recall/stream" }
  ],
  "cross_project_refs": [
    { "project_uid": "proj_univ_01", "name": "UniverseViewer", "root_path": "/home/ai/Projects/UniverseViewer" }
  ],
  "delta_omitted_ids": [101, 102]
}
```

---

## 7. All-Media Local CPU Ingestion Pipeline (Two-Phase Non-Blocking)

Ingestion uses a **Two-Phase Non-Blocking Pipeline** so user/agent workflows never freeze waiting for OCR or Whisper:
- **Phase A (Instant `< 20 ms`):** Compute `sha256`, extract file/EXIF metadata, generate `256x256` WebP thumbnail to `thumbs/`, insert into `items` (`brain_region = 'occipital'` or `'temporal'`) + `items_fts`. Immediately visible in 3D Brain and searchable by filename/metadata.
- **Phase B (Background Low-Priority Worker):**
  - **Images (`PNG/JPG/WebP/SVG/GIF`):** Compute `64-bit pHash` (skip ML if identical `sha256` already indexed) → INT8 `MobileCLIP-S1` image embedding (`vec_visual`) → `PP-OCRv4` INT8 OCR → EXIF `same_event` edge linking (`<= media.same_event_s`) → optional opt-in local face clustering (`faces.auto_link`).
  - **Audio (`WAV/MP3/M4A/OGG/FLAC`):** Run lightweight **Energy/Silero VAD** first to strip silence (**2–4× CPU speedup**) → quantized `whisper-tiny.en` / `whisper-base` Q5 → chunk into timestamped segments (`start_ms..end_ms`, `part_of` parent) → `items_fts` + `vec_text`.
  - **Video (`MP4/MOV/WebM/MKV`):** Seek **I-frames only** (skip expensive full-frame P/B decoding), compute `pHash` against previous keyframe (skip redundant static frames with Hamming distance `<= 6`, capped at `max_keyframes_per_min = 6`) → send unique keyframes through Image pipeline; extract audio stream → VAD + Whisper pipeline; link all under one parent `video` node.
  - **Attached Documents (`MD/TXT/PDF/DOCX/HTML`):** Streaming section/heading chunker (`400–600` tokens, `60`-token overlap) + CPU extractive L0/L1 summarizer → `items_fts` + `vec_text`.

### Default CPU Model Bundle (`~/.locira/models/`)

| Role | Default Model | Format / Quant | Disk Size | Active RAM | Output |
| :--- | :--- | :--- | :---: | :---: | :--- |
| **Text Embedder** | `BAAI/bge-small-en-v1.5` | INT8 ONNX | `~33 MB` | `~65 MB` | `int8[384]` |
| **Reranker** | `jinaai/jina-reranker-v1-tiny-en` | INT8 ONNX | `~28 MB` | `~50 MB` | Logit score |
| **Vision–Language** | `MobileCLIP-S1` (or `SigLIP-base`) | INT8 ONNX | `~95 MB` | `~140 MB` | `int8[512]` |
| **OCR** | `PP-OCRv4-mobile` (det + rec) | INT8 ONNX | `~12 MB` | `~45 MB` | Bounding text |
| **Speech-to-Text** | `whisper-tiny.en` (or `base`) | GGML Q5_1 | `~42 MB` | `~95 MB` | Timestamped text |

---

## 8. Sleep Consolidation, Microglia Pruning, Self-Tuning & `.ctxpack`

### 8.1 Sleep Consolidation Pipeline (`locira sleep` / `POST /v1/sleep`)
1. **Near-Duplicate Consolidation:** Clusters items with cosine `>= media.near_dup` (`0.92`) or `pHash` Hamming distance `<= 4`; merges aliases/evidence into the highest-trust survivor.
2. **Associative Auto-Linking:** Connects unlinked pairs above `link_threshold` (`0.78`) with `similar_to` edges (`origin = 'similarity'`).
3. **Mastery Gate Sweep & Brain Region Migration:** Promotes qualifying `probationary` lessons to `graduated` in `~/.locira/permanent/`, updates `brain_region` (`'hippocampus'` → `'basal_ganglia'` or `'neocortex'`), emits `consolidation_migrate` telemetry, and validates `file_anchors` hashes.
4. **Microglia Decay & Pruning:** Recomputes `decay_score` against `retention.inactive_years`, `retention.ephemeral_grace_hours`, `retention.raw_days`, and `value.min_score`. Unpinned expired/decayed noise (`decay_score >= 0.98`) is compacted out of active indexes into cold archive / tombstone.
5. **Offline CPU Coordinate-Ascent Self-Tuning:** Reads `feedback_events` (`confirmed_fix`/`cited`/`applied` = `+1`, `dismissed` = `-0.5`, `failed_fix` = `-2.0`) and runs bounded coordinate ascent (`<= 200 ms` CPU) over Intern weights `[0.2..2.0]` and `alpha_conv [0.0..0.8]` to maximize NDCG@10 on historical queries. Saves a **candidate profile** for human A/B review in the Tuning GUI.

### 8.2 Portable Context Packs (`.ctxpack`)
`locira pack export <out.ctxpack> [--topic ...] [--graduated-only]` builds a `zstd`-compressed tar archive containing `manifest.json` (SHA-256 checksums, schema version), `memories.jsonl`, `lessons.jsonl`, `edges.jsonl`, and optional `assets/`. `locira pack import` validates checksums, scrubs secrets, and imports memories as `origin = 'consolidation'` (never bypassing Mastery Gate unless explicitly flagged trusted by the user).

---

## 9. 3D Living Brain Visualizer & Live Tuning GUI (`UniverseViewer` Adaptation)

Locira embeds and adapts `/home/ai/Projects/UniverseViewer` inside `locira-server` via `rust-embed` + `axum` (zero build step, zero Node.js).

### 9.1 `UniverseViewer` File Reuse & Adaptation Map
- **Reused Directly (~80%):** `vendor/three.min.js` (WebGL2), `js/vr-quest.js` (Meta Quest WebXR), `css/universe-hud.css` (glassmorphic HUD), `#popMedia` (inline image/audio/video players), `#settingsMenu`, search/filter UX, and base glow shaders (`js/shaders.js`).
- **Replaced / Extended:** Replace orbital `physics3d.js` / `scene3d.js` with **`brain-atlas.js`** (3D translucent cortex shell + anatomical region layout + `InstancedMesh` renderer) and **`synapse-fx.js`** (GLSL white-matter pulse shaders + WebSocket firing controller + scrubber).

### 9.2 Normalized 3D Anatomical Region Coordinates (`[-1, 1]` Brain Space)

| Region ID | Anatomical Center `(x, y, z)` | Ellipsoid Radii `(rx, ry, rz)` | Region Hue | Role |
| :--- | :---: | :---: | :---: | :--- |
| **`pfc`** | `(0.00, 0.18, 0.62)` | `(0.42, 0.28, 0.28)` | `#38bdf8` (Cyan) | Executive control, goals, rules, deadlines |
| **`hippocampus`** | `(±0.22, -0.10, 0.02)` | `(0.14, 0.12, 0.22)` | `#a855f7` (Violet) | Active project memory & `1/3`, `2/3` candidates |
| **`neocortex`** | Outer cortical shell (`r ∈ [0.72, 0.95]`, upper dome) | Folded gyri shell | `#60a5fa` (Cobalt) | Permanent semantic knowledge & project portals |
| **`basal_ganglia`** | `(0.00, -0.34, -0.26)` | `(0.34, 0.20, 0.22)` | `#facc15` (Gold) | Graduated `3/3+` procedural playbooks & skills |
| **`occipital`** | `(0.00, 0.04, -0.70)` | `(0.38, 0.24, 0.22)` | `#2dd4bf` (Teal) | Visual Cortex: images, diagrams, keyframes |
| **`temporal`** | `(±0.62, -0.14, 0.05)` | `(0.18, 0.20, 0.36)` | `#fb923c` (Amber) | Auditory/Language: Whisper audio, transcripts, docs |
| **`amygdala`** | `(±0.18, -0.18, 0.24)` | `(0.10, 0.09, 0.10)` | `#f43f5e` (Crimson) | Failure-first warnings, Trust & Quarantine alarms |

### 9.3 60/90 FPS WebGL2 & Quest VR Rendering Architecture
- **1 Draw Call for All Memory Neurons:** Up to `20,000` memories render inside a single `THREE.InstancedMesh` using custom per-instance GPU attributes (`aColor`, `aFireIntensity`, `aMasteryProgress` `0.0..1.0`, `aDecay`, `aRegionId`).
- **Zero-Rebuild GLSL Synaptic Tract Shaders:** White-matter Bezier filaments merge into one `THREE.BufferGeometry` with attributes (`aProgress` `0..1`, `aPulseStart`, `aPulseColor`). `uTime` animates traveling neural action potentials purely on GPU at 90 FPS (VR-ready) with zero CPU buffer re-uploads.
- **LOD & Media Billboards:** Text labels cull outside camera frustum/distance; Occipital image nodes load cached `.locira/thumbs/` WebP textures lazily on hover/selection/focus.

### 9.4 Exact HTTP & WebSocket API Contracts

#### Drop-In Viewer Endpoints (`/v1/viewer/*`)
- `GET /v1/viewer/topics` — Hierarchical topic tree (`{ id, name, path, agent_id, children }`).
- `GET /v1/viewer/regions` — Per-lobe stats (`{ region, count, avg_trust, candidate_count, quarantined_count, active_alerts }`).
- `GET /v1/viewer/items?limit=1000&offset=0&include_private=0&region=all` — Returns `{ total, items: [{ id, uid, kind, brain_region, title, snippet, topic_id, path, tier, pinned, ephemeral, event_time, expires_at, decay, trust_score, lesson_stage, success_count, failure_count, sensitivity, media }] }`.
- `GET /v1/viewer/edges?k=6&min_strength=0.45&include_private=0`
- `GET /v1/viewer/links?min_strength=0.15&limit=5000&include_private=0`
- `GET /v1/viewer/stats` — `{ items, chunks, links, topics, by_tier, by_region }`.
- `GET /v1/viewer/media/:id?thumb=1` — Streams media with HTTP `Range` support (`206 Partial Content` for inline `<video>`/`<audio>`).
- `GET /v1/settings` & `POST /v1/settings` — Preserves all `UniverseViewer` keys (`sleep.*`, `attention.*`, `projects.stall_days`, `media.*`, `faces.*`, `retention.*`, `value.min_score`) plus `mastery.*`, `interns.*`, and `recall.*`.
- `POST /v1/sleep` — Runs Sleep Consolidation + emits migration events.

#### Live Synaptic Firing & Cross-Process Telemetry (`WS /v1/recall/stream` & `POST /v1/telemetry/event`)
External `locira mcp` and CLI processes fire-and-forget lightweight JSON pings to a local Unix socket (`~/.locira/ui.sock`) or `POST http://127.0.0.1:8777/v1/telemetry/event` (skipped instantly in `< 0.5 ms` if `locira ui` is not running). `locira-server` broadcasts them to connected WebGL2/VR clients over `WS /v1/recall/stream`:

```json
{ "type": "recall_start", "recall_id": "r_91", "query": "fix cors error", "intent": "how_to_procedure", "source": "mcp_stdio" }
{ "type": "intern_hit", "recall_id": "r_91", "intern": "basal_ganglia|permanent", "color": "#facc15", "node_ids": [12, 45], "t_offset_ms": 14 }
{ "type": "spreading_edge", "recall_id": "r_91", "edges": [[12, 301], [45, 88]] }
{ "type": "convergence", "recall_id": "r_91", "node_ids": [12], "intern_count": 3 }
{ "type": "rerank_done", "recall_id": "r_91", "selected_ids": [12, 301, 88], "scores": { "12": { "bm25": 0.72, "vec": 0.84, "convergence": 0.50, "rerank": 0.94, "trust": 0.96 } } }
{ "type": "consolidation_migrate", "item_id": 209, "from_region": "hippocampus", "to_region": "basal_ganglia", "stage": "graduated" }
```

The HUD stretches sub-100ms CPU recalls into an adjustable **1.5–2.5 s** firing wave with **Playback Speed (0.25×–4×)**, **Pause & Step-Through Scrubber**, **Last-10 Recalls Replay**, **Lobe Isolation**, **Brain Atlas ↔ 3D Semantic Space (PCA/UMAP) toggle**, and live **Mastery + Intern sliders**.

---

## 10. Universal Interfaces & Configuration Reference

### 10.1 MCP Server Tools (`locira mcp`, `^[A-Za-z0-9_-]{1,64}$`)

| Tool | Required Inputs | Optional Inputs | Returns |
| :--- | :--- | :--- | :--- |
| `locira_recall` | `query` | `image_path`, `intent`, `depth` (`fast`\|`deep`), `token_budget`, `session_id`, `delta`, `include_cross_project` | Full Research Brief JSON (`playbooks_and_rules`, `memories`, `warnings`, `media`, `cross_project_refs`, `delta_omitted_ids`) |
| `locira_remember` | `kind`, `title`, `content` | `permanent` (bool), `topic_path`, `file_anchors[]`, `media_path`, `pinned`, `event_time`, `expires_at`, `sensitivity` | `{ id, uid, brain_region, store }` |
| `locira_record_lesson` | `title`, `trigger_pattern`, `procedure_text`, `scope`, `session_id` | `anti_pattern`, `verification_check`, `topic_path` | `{ item_id, stage: "candidate", success_count: 1, required: 3 }` |
| `locira_report_outcome` | `item_id`, `outcome` (`success`\|`failure`\|`partial`), `session_id` | `note` | `{ item_id, stage, trust_score, graduated_to_permanent: bool, quarantined: bool }` |
| `locira_supersede` | `old_item_id`, `new_title`, `new_content` | `reason` | `{ old_id, new_id, valid_until }` |
| `locira_link` | `src_id`, `dst_id`, `rel` | `weight` | `{ edge_id }` |
| `locira_quarantine` | `item_id`, `quarantined` (bool) | `reason` | `{ item_id, quarantined, brain_region }` |
| `locira_register_project` | `name`, `root_path` | `summary`, `tags[]` | `{ project_uid }` |
| `locira_explain` | `query` | `intent` | Full per-Intern trace, weights, RRF, convergence & rerank scores |
| `locira_pack_export` | `out_path` | `topic_path`, `graduated_only`, `include_media` | `{ path, item_count, sha256 }` |

### 10.2 CLI (`locira`)
`init`, `ingest`, `recall`, `remember`, `lesson (list|add|outcome)`, `projects (list|link)`, `ui`, `sleep`, `explain`, `bench`, `pack (export|import)`, `rebuild`, `mcp` — every command supports `--json` and `--project <path>`.

### 10.3 Annotated `.locira/config.toml` Reference
```toml
[project]
name = "my-project"
uid = "01945a11-0000-7000-8000-000000000001"

[runtime]
max_onnx_threads = 4          # Capped to prevent Rayon x ORT oversubscription
max_intern_threads = 8
ui_telemetry_url = "http://127.0.0.1:8777/v1/telemetry/event"

[recall]
default_depth = "fast"        # "fast" | "deep"
default_token_budget = 1500
rerank_top_n = 28
max_rerank_tokens = 256
alpha_conv = 0.25             # Spreading-activation convergence bonus
beta_spread = 0.15            # 1-hop neighbor boost
max_round2_projects = 2
round2_timeout_ms = 40

[interns.weights]
permanent = 1.15
visual = 0.85
archivist = 0.90
associator = 1.00
connector = 0.95
historian = 0.95
auditor = 1.10

[mastery]
min_successes = 3             # Must succeed > a couple times before graduation
min_distinct_sessions = 2
min_trust = 0.75
max_failure_ratio = 0.20
quarantine_threshold = 0.35

[media]
near_dup = 0.92
link_threshold = 0.78
same_event_s = 3600
vad_enabled = true
video_max_keyframes_per_min = 6
video_keyframe_phash_dedup = 6
faces_auto_link = false

[retention]
inactive_years = 3
ephemeral_grace_hours = 48
raw_days = 90
min_value_score = 0.15
```

---

## 11. Rust Workspace Architecture, Core Trait Signatures & Hosted Monetization

```text
locira/
├── Cargo.toml
└── crates/
    ├── locira-core/           # Domain types, traits, Intent Router, Lead Researcher, 7 Interns, Mastery Gate, Packer
    ├── locira-store-sqlite/   # rusqlite + sqlite-vec + FTS5 + Dual-Brain RO pool / 1-Writer + JSONL sync
    ├── locira-media/          # Two-phase Image/OCR/pHash, VAD+Whisper audio, I-frame Video, PDF/DOCX/MD, Secret Scrubber
    ├── locira-infer-onnx/     # ort INT8 CPU sessions + length-sorted micro-batching + ~/.locira/models manifest
    ├── locira-server/         # axum HTTP/WS API, rust-embed Living Brain UI, telemetry bridge, Streamable HTTP MCP
    ├── locira-mcp/            # Stdio MCP transport adapter
    └── locira-cli/            # Single native binary (`locira`) with lazy subsystem boot
```

### 11.1 Core Rust Trait Boundaries (Local-First Today → Hosted Paid API Without Rewrites)
```rust
#[async_trait]
pub trait StorageBackend: Send + Sync {
    async fn query_fts(&self, store: StoreTarget, q: &str, limit: usize) -> Result<Vec<CandidateHit>>;
    async fn query_vec_text(&self, store: StoreTarget, vec_i8: &[i8], limit: usize) -> Result<Vec<CandidateHit>>;
    async fn query_vec_visual(&self, store: StoreTarget, vec_i8: &[i8], limit: usize) -> Result<Vec<CandidateHit>>;
    async fn traverse_edges(&self, store: StoreTarget, seeds: &[i64], hops: u8, limit: usize) -> Result<Vec<GraphHit>>;
    async fn hydrate_items(&self, store: StoreTarget, ids: &[i64]) -> Result<Vec<HydratedItem>>;
    async fn record_evidence(&self, req: EvidenceRequest) -> Result<MasteryTransition>;
    async fn promote_lesson(&self, lesson_uid: &str, target: BrainRegion) -> Result<()>;
}

#[async_trait]
pub trait InferenceProvider: Send + Sync {
    async fn embed_text_batch(&self, texts: &[&str]) -> Result<Vec<QuantizedVec384>>;
    async fn embed_visual_text(&self, text: &str) -> Result<QuantizedVec512>;
    async fn embed_visual_image(&self, rgb_bytes: &[u8], w: u32, h: u32) -> Result<QuantizedVec512>;
    async fn rerank_batch(&self, query: &str, docs: &[&str]) -> Result<Vec<f32>>;
}

pub trait AuthTenantPolicy: Send + Sync {
    fn authorize(&self, ctx: &RequestAuth, action: PolicyAction) -> Result<TenantScope>;
    fn max_sensitivity(&self, scope: &TenantScope) -> Sensitivity;
}
```

### 11.2 Monetization Tiers
- **Core (Free / Local-First):** Full Rust binary, Dual-Brain `.locira/` + `~/.locira/permanent/`, Mastery Gate, all-media CPU pipeline, 7 Interns, CLI + MCP + 3D Living Brain Visualizer & Tuner.
- **Pro / Team Memory Sync (Paid SaaS):** E2E-encrypted sync of `permanent.jsonl`, `memories.jsonl`, graduated team playbooks, and `.ctxpack` libraries + conflict-free evidence union merging.
- **Hosted Cognitive Memory API (Usage/SaaS):** Multi-tenant `PostgresPgvectorBackend` + `ApiKeyOAuthTenantPolicy` REST/Remote-MCP API, GPU **Cloud Boost** reranking, and managed SaaS connectors (Slack, Linear, Notion, Email, Support tickets).
- **Enterprise Self-Hosted:** `locira-server` + Postgres/`pgvector` + SSO/SAML + RBAC + audit log stream.

---

## 12. Security, Privacy, Secret Redaction & Crash Safety

1. **Pre-Store & Pre-Embed Secret Scrubber:** Deterministic regex + Shannon-entropy (`H >= 4.5` on `>= 20`-char tokens) scans text, OCR output, and Whisper transcripts for AWS/GCP/Azure keys, GitHub/Stripe/OpenAI/Anthropic tokens, JWTs, PEM private keys, and `KEY=VALUE` credentials—replacing spans with `[REDACTED_SECRET:<kind>]` before writing to SQLite, JSONL, or vectors.
2. **Sensitivity Enforcement (`normal`, `private`, `secret`):** Enforced in SQL `WHERE` predicates; `secret` content is masked as `[secret]` in `UniverseViewer` and default MCP outputs.
3. **Zero-Telemetry Default:** Zero outbound network calls after one-time model caching into `~/.locira/models/`.
4. **Crash Safety:** SQLite WAL + atomic JSONL `temp -> fsync -> rename`; `locira rebuild` recovers a corrupted DB cleanly from JSONL.

---

## 13. Evaluation Harness, Weak-Model Learning-Curve Benchmarks & CPU SLOs

### 13.1 Weak-Model Learning-Curve Eval (`locira bench --learning-curve`)
Evaluates a small/local LLM (e.g., 7B–8B model) across repeated multi-step tasks (`Trials 1 → 5`) under three modes (*No Memory*, *Naive Vector RAG*, *Locira Mastery Gate + 7 Interns*):
- **Repeat-Mistake Drop Rate:** Reduction in recurring errors from Trial 1 to Trial 5.
- **Task Pass-Rate Uplift:** Overall success gain on a small model without changing weights.
- **Mastery Gate Precision:** `%` of `graduated` lessons that generalize reliably without false positives.
- **Retrieval & Token Metrics:** Recall@5/@10, MRR, NDCG@10, and Session Delta + L0–L3 token savings.

### 13.2 Host CPU Performance SLOs (8-Core Laptop CPU, Warm Cache)

| Operation | 1k Items | 10k Items | 100k Items (w/ 1-bit shortlist) |
| :--- | :---: | :---: | :---: |
| **CLI Cold Start (no ONNX)** | `< 12 ms` | `< 15 ms` | `< 18 ms` |
| **Exact Fact Lookup (`archivist` + `perm`)** | `< 4 ms` | `< 7 ms` | `< 14 ms` |
| **Fast Recall (7 Interns + Convergence + INT8 Rerank)** | `< 35 ms` | `< 55 ms` | `< 105 ms` |
| **Visual Text→Image Recall** | `< 22 ms` | `< 32 ms` | `< 65 ms` |
| **Phase-A Media Ingest** | `< 15 ms` | `< 18 ms` | `< 20 ms` |
| **Active Recall Peak RSS** | `< 220 MB` | `< 260 MB` | `< 340 MB` |

---

## 14. Phased Implementation Roadmap & Acceptance Criteria

1. **Phase 1 — Core Dual-Brain, Performance Foundation & Mastery Gate MVP**
   - *Deliverables:* Cargo workspace (`locira-core`, `locira-store-sqlite`, `locira-infer-onnx`, `locira-mcp`, `locira-cli`); SQLite WAL + RO pool + PRAGMAs; `~/.locira/permanent/` + `<project>/.locira/` bidirectional JSONL sync; deterministic `brain_region` mapping; Mastery Gate (`candidate`→`probationary`→`graduated`→`quarantined` + `evidence_log`); lightweight `file_anchors`; secret scrubber; Intent Router + 6 text Interns (`permanent`, `archivist`, `associator`, `connector`, `historian`, `auditor`) + Lead Researcher + INT8 ONNX embedder/reranker; CLI + stdio MCP.
   - *Exit Criteria:* `locira recall` passes p95 `< 80 ms` at 10k text items; Mastery Gate promotes after `3` wins across `2` sessions into `permanent.jsonl` and blocks on `1–2` wins; secret scrubber passes unit test suite.
2. **Phase 2 — All-Media CPU Pipeline & 3D Living Brain Visualizer / Tuner**
   - *Deliverables:* `locira-media` (Two-phase Image MobileCLIP/PP-OCRv4/pHash, VAD+Whisper Audio, I-frame Video, Docs) + `Visual` Intern; `locira-server` (`axum` + `rust-embed` adapting `/home/ai/Projects/UniverseViewer` into `brain-atlas.js` + `synapse-fx.js` with `InstancedMesh` + GLSL pulse shaders); `/v1/viewer/*`, `/v1/viewer/regions`, `/v1/telemetry/event`, `WS /v1/recall/stream` + scrubber + Sleep Migration animation + Quest VR.
   - *Exit Criteria:* 60 FPS WebGL2 rendering at 10k nodes; stdio `locira mcp` calls trigger live 4-phase firing waves in the open browser; `locira sleep` animates `hippocampus`→`basal_ganglia` graduation.
3. **Phase 3 — Cross-Project Summoner, Compression, Self-Tuning & Benchmarks**
   - *Deliverables:* Round-2 Cross-Project Summoner (`<= 2` projects, `40 ms` cap); L0–L3 greedy packer + Session Delta Streaming; Sleep coordinate-ascent Self-Tuning + A/B GUI panel; 1-bit `vec_text_bin` shortlist (`> 50k` items); `.ctxpack` export/import; `locira bench --learning-curve`.
   - *Exit Criteria:* Meets all Section 13.2 SLOs up to 100k items; demonstrates measurable Trial 1→5 small-model uplift and `>= 40%` token savings in multi-turn sessions.
4. **Phase 4 — Hosted Paid Cognitive Memory API & Team Sync**
   - *Deliverables:* `PostgresPgvectorBackend` + `ApiKeyOAuthTenantPolicy`; E2E-encrypted Team Sync protocol; `HybridCloudBoostProvider` GPU reranking; external connectors (Slack, Linear, Notion, Email).
   - *Exit Criteria:* Multi-tenant isolation verified; local engines sync graduated playbooks and memories cleanly across clients.
