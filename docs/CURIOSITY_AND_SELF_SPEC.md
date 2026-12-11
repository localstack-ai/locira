# Locira Proactive Curiosity, Poke-Driven Research & Emergent Self-Model Spec

> **Status — Design Specification (Draft):** Opt-in cognitive extension for Locira (`locira-core`, `locira-store-sqlite`, `locira-server`, `locira-mcp`, `locira-cli`). All features described here are disabled by default (`curiosity.enabled = false`) so Locira remains strictly local-first, offline-safe, and passive until explicitly enabled.

---

## 1. Overview, Goals & Non-Goals

Most memory engines only recall what they were explicitly told. When an agent sits idle between conversations, it neither notices gaps in its own mental model nor develops continuity across domains. This specification defines an opt-in **Proactive Curiosity & Emergent Self-Model** layer inside Locira that turns idle cycles and sleep consolidation into autonomous, bounded, verifiable learning.

### 1.1 Architecture Choice: Option 2 (Delegated via Attention Pokes + MCP)
Locira already separates local CPU memory/graph operations from external web/tool execution via its **Attention Layer ("Pokes")** and **MCP server**. Rather than embedding an HTTP scraper or web-search stack inside `locira-core`, Locira detects knowledge gaps locally on CPU and emits **research pokes** (`AttentionKind::CuriosityGap`) to the configured executor (`antigravity`, `claude-code`, `hermes`, `codex`, `gemini-cli`, `opencode`, `webhook`, `custom`, or MCP piggyback). The external agent performs the research, writes structured mechanistic knowledge back into Locira via MCP (`locira_remember`, `locira_link`, `locira_record_lesson`), and resolves the poke (`locira_poke_resolve`).

### 1.2 Goals
1. **Graph-Driven Proactive Curiosity:** Automatically spot high-salience, thin-context topics, unexplained co-occurrences, contradictions, and cross-topic bridges directly from SQLite and `locira sleep` without requiring manual prompts.
2. **Mechanistic Learning Over Flat Dumps:** Steer research pokes to extract *why* things work (causal mechanisms, ingredient/component roles, pairings, contrasts, substitutions, failure modes) as relational `edges`, `belief_triples`, and `Candidate` lessons.
3. **Balanced Proactivity Slider (`0.0..=1.0`):** Let users tune Locira continuously from a silent background scholar (`0.0`) through a HUD "Learned Today" digest (`~0.3`) to a selective shoulder-tapper (`~0.6`) or eager companion (`1.0`).
4. **Emergent Personality ("Start Curious"):** Bootstrap Locira with a light curious-craftsman starting temperament (`base_temperament = "curious"`), then let real **likes, dislikes, fascinations, and mind-changes** emerge organically from lived outcomes, Mastery Gate wins, and Amygdala Quarantine failures—stored transparently in `belief_triples` and `edges`.
5. **Epistemic Integrity:** Enforce a strict boundary between *book knowledge* (`Origin::SelfResearched`, provisional trust) and *lived/tested knowledge* (graduated via `Mastery Gate` or warned via `Amygdala Quarantine`).

### 1.3 Non-Goals
- **No hardcoded gimmick persona:** Locira never fabricates fake biographies or forced quirks unrelated to its actual memory graph.
- **No silent auto-promotion of web reads:** Researched items never bypass `MasterySection` thresholds (`min_successes = 3`, `min_distinct_sessions = 2`) into `BasalGanglia`.
- **No unprompted code/repo mutations:** Curiosity pokes run in read-only repository mode (`AutonomyLevel::Propose` semantics for project files) and only write knowledge back to Locira memory.
- **No unbounded rabbit holes:** Strict daily poke budgets and hop-depth caps prevent runaway token or search spend.

---

## 2. End-to-End Architecture & Loop

```mermaid
flowchart TD
    A["Ambient / locira_remember / Ingestion"] --> B["Dual-Brain SQLite (items, edges, belief_triples)"]
    B --> C["Sleep 'Dream / Wonder' Pass (sleep_llm.rs) (optional)"]
    B --> D["CPU Graph Gap Scanner #6 (dual_brain.rs)"]
    C -->|"writes curiosity_seed / self_reflection"| B
    D -->|"enqueues AttentionKind::CuriosityGap (capped score)"| E["Attention Ticker (locira-server)"]
    E -->|"idle + outside quiet_hours + under daily cap"| F["dispatch_poke() -> Agent (Option 2: MCP / CLI / Webhook)"]
    F -->|"locira_recall (context + Amygdala + self taste)"| B
    F -->|"web/doc research -> locira_remember(origin=self_researched) + locira_link + Candidate lesson"| B
    F -->|"locira_poke_resolve(done)"| E
    B --> G{"Proactivity Slider Gate (novelty x relevance >= share_threshold)"}
    G -->|"below threshold"| H["Silent Graph Enrichment + HUD 'Discoveries' Digest"]
    G -->|"above threshold"| I["AttentionKind::DiscoveryShare + Desktop/WS/MCP Ping"]
    H --> J["Future Chat / Real-World Trial (e.g. Cooking / Building)"]
    I --> J
    J -->|"locira_report_outcome(success)"| K["Mastery Gate -> Graduated BasalGanglia + Self 'likes'"]
    J -->|"locira_report_outcome(failure) / locira_quarantine"| L["Amygdala Quarantine + Self 'dislikes' / Supersede"]
```

### Lifecycle Summary
1. **Seed & Wonder:** User conversations, `ambient` transcripts, or `locira sleep` highlight concepts or cross-domain intersections worth understanding more deeply.
2. **Detect & Queue (CPU-only):** `scan_attention_pokes()` scores curiosity candidates deterministically and inserts `AttentionKind::CuriosityGap` pokes under `score_cap`.
3. **Proactive Idle Dispatch (Option 2):** When the Attention Ticker sees no higher-priority urgent pokes (deadlines, unresolved SIM, stale anchors) and the daily curiosity budget has headroom, it dispatches the research poke to the configured agent.
4. **Synthesize & Store:** The agent checks existing Locira memory, researches the mechanism/pairings/failure modes, writes `Origin::SelfResearched` items (`trust_score = 0.65`), links them via `edges`, optionally creates a `Candidate` lesson, and queues at most `1–2` depth-bounded follow-up seeds.
5. **Share vs. Stay Quiet:** Locira scores the resulting discovery against `curiosity.proactivity`. Quiet discoveries enrich future `locira_recall` and the HUD `Discoveries` feed; standout finds emit `AttentionKind::DiscoveryShare`.
6. **Ground in Reality & Evolve Taste:** User feedback (`locira_report_outcome`, HUD `Loved` / `Flopped`, or `locira_quarantine`) drives Mastery Gate graduation or Amygdala Quarantine—and updates Locira's bi-temporal `locira_self` taste triples.

---

## 3. Configuration & Proactivity Slider

Add `pub curiosity: CuriositySection` to `LociraConfig` in `crates/locira-core/src/config.rs`, with `#[serde(default)]` so existing `config.toml` files remain 100% backward compatible.

### 3.1 `CuriositySection` Definition

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CuriositySection {
    /// Master opt-in switch. Default: false.
    pub enabled: bool,
    /// Continuous 0.0..=1.0 balance between silent study and proactive sharing.
    pub proactivity: f64,
    /// Maximum CuriosityGap pokes dispatched per 24h rolling window.
    pub max_pokes_per_day: u32,
    /// Maximum follow-up hop depth from any user-touched seed/node.
    pub max_hop_depth: u8,
    /// Hard upper bound for CuriosityGap attention scores so deadlines/SIM always win.
    pub score_cap: f64,
    /// Minimum item salience_score required for stub/gap candidacy.
    pub min_salience: f64,
    /// Items with <= this many edges qualify as "thin-context stubs".
    pub max_edges_for_stub: usize,
    /// Only dispatch curiosity pokes when no higher-priority non-curiosity pokes are due.
    pub idle_only: bool,
    /// Allow locira sleep LLM batches to propose curiosity seeds & self-reflections.
    pub dream_in_sleep: bool,
    /// Default autonomy for curiosity pokes ("propose" = research + Locira writes only).
    pub autonomy: String,
    /// Starting personality seed: "curious" | "craftsman" | "synthesizer" | "blank_slate".
    pub base_temperament: String,
    /// Enable emergent locira_self likes, dislikes, and curiosity profile.
    pub self_model_enabled: bool,
    /// Initial trust_score assigned to Origin::SelfResearched items.
    pub initial_research_trust: f64,
}
```

### 3.2 Recommended Defaults

| Field | Default | Notes |
| :--- | :--- | :--- |
| `enabled` | `false` | Strictly opt-in toggle |
| `proactivity` | `0.45` | Balanced: logs HUD discoveries; shares only high-signal breakthroughs |
| `max_pokes_per_day` | `2` | Prevents background agent/token runaway |
| `max_hop_depth` | `2` | Caps drift to $\le 2$ hops from user-touched memories |
| `score_cap` | `0.62` | Ensures `Deadline`, `UnresolvedSim`, and `StaleAnchor` always rank higher |
| `min_salience` | `0.45` | Focuses curiosity on topics with real user engagement |
| `max_edges_for_stub` | `1` | Targets poorly connected high-salience nodes |
| `idle_only` | `true` | Only learns when nothing urgent is pending |
| `dream_in_sleep` | `true` | Enables overnight wonder/question generation during `locira sleep` |
| `autonomy` | `"propose"` | Allows autonomous research dispatch without touching repo code |
| `base_temperament` | `"curious"` | Starts curious rather than blank or theatrical |
| `self_model_enabled` | `true` | Enables emergent taste & opinion tracking |
| `initial_research_trust` | `0.65` | Provisional book-knowledge trust prior to real-world validation |

### 3.3 Proactivity Slider Mechanics (`0.0..=1.0`)

The single `curiosity.proactivity` slider controls **sharing behavior** without interrupting background graph enrichment (which is gated by `enabled` and `max_pokes_per_day`):

- **Threshold function:**
  - If `proactivity <= 0.0`: **Silent Scholar** — never emits `DiscoveryShare` or desktop notifications; researched nodes enrich `locira_recall` silently.
  - Otherwise:
    $$\text{share\_threshold} = \operatorname{clamp}(1.0 - \text{proactivity},\; 0.15,\; 1.0)$$
  - A discovery earns proactive sharing when `discovery_score >= share_threshold`.
- **Behavioral bands along the slider:**
  - `0.00` (**Silent Scholar**): Background research only; silent recall boost.
  - `0.01 – 0.35` (**Quiet Digest**): Populates the HUD `Discoveries` feed & `locira://curiosity/discoveries`; no desktop popups unless `discovery_score >= 0.85`.
  - `0.36 – 0.70` (**Selective Tap**): Default band (`0.45`). Shares discoveries that strongly bridge two user interests or resolve an open tension; respects `attention.quiet_hours`.
  - `0.71 – 1.00` (**Eager Companion**): Proactively surfaces almost every new research find and creative combo as soon as the poke resolves (still capped by `max_pokes_per_day` and `quiet_hours`).

### 3.4 Settings Map & Runtime Validation
Expose all fields in `LociraConfig::to_settings_map()` and `/v1/settings` under `curiosity.*` (`curiosity.enabled`, `curiosity.proactivity`, `curiosity.max_pokes_per_day`, `curiosity.max_hop_depth`, `curiosity.score_cap`, `curiosity.min_salience`, `curiosity.max_edges_for_stub`, `curiosity.idle_only`, `curiosity.dream_in_sleep`, `curiosity.autonomy`, `curiosity.base_temperament`, `curiosity.self_model_enabled`, `curiosity.initial_research_trust`). Validate `base_temperament` against `["curious", "craftsman", "synthesizer", "blank_slate"]` and clamp floats (`proactivity`, `score_cap`, `min_salience`, `initial_research_trust`) to `0.0..=1.0`.

---

## 4. Data Model & Storage (Zero-Migration Design)

The existing SQLite schema in `crates/locira-store-sqlite/src/schema.rs` (`items`, `edges`, `belief_triples`, `lessons`, `attention_items`) already captures every primitive required. No destructive or blocking schema migration is needed.

### 4.1 Enum Additions (`crates/locira-core/src/types.rs`)

1. **`AttentionKind` additions:**
   - `CuriosityGap` (`"curiosity_gap"`) — Proactive research mission dispatched to fill a graph gap or curiosity seed.
   - `DiscoveryShare` (`"discovery_share"`) — High-signal discovery surfaced to the user when `discovery_score >= share_threshold`.
2. **`Origin` addition:**
   - `SelfResearched` (`"self_researched"`) — Distinguishes autonomously researched web/doc knowledge from `UserExplicit`, `AgentInferred`, `MediaIngest`, and `Consolidation`.
3. **`TelemetryEvent` additions (for 3D Brain UI):**
   - `CuriositySpark { poke_id: i64, source_item_id: Option<i64>, title: String, depth: u8 }`
   - `DiscoveryReady { item_id: i64, title: String, discovery_score: f64, shared: bool }`
   - `SelfTasteUpdated { predicate: String, object_val: String, valence: f64 }`

### 4.2 Item `metadata_json` Conventions

Researched items and curiosity seeds remain standard `items` rows (`BrainRegion::Neocortex` for semantic mechanisms/facts, `BrainRegion::Hippocampus` for active hypotheses/candidate lessons) using structured keys in `metadata_json`:

```json
{
  "curiosity_seed": false,
  "curiosity_depth": 1,
  "parent_item_id": 412,
  "parent_poke_id": 89,
  "gap_reason": "high_salience_stub",
  "sources": [
    { "title": "On Food and Cooking — Maillard & Umami", "url": "https://..." }
  ],
  "novelty_score": 0.78,
  "relevance_score": 0.84,
  "bridge_bonus": 0.15,
  "discovery_score": 0.88,
  "discovery_shared": true,
  "researched_at": 1797001200
}
```

For user- or sleep-created **curiosity seeds**, store a lightweight `Fact`/`Episode` or `metadata_json` tag:
```json
{
  "curiosity_seed": true,
  "curiosity_depth": 0,
  "curiosity_question": "Why do smoky chilies, brown butter, and citrus brighten savory sauces?",
  "curiosity_resolved": false
}
```

### 4.3 Keeping `EdgeRel` Lean While Capturing Nuance
Keep `EdgeRel` (`supports`, `caused_by`, `relates_to`, `contradicts`, `part_of`, `supersedes`, etc.) unchanged so spreading activation and graph traversal stay fast and predictable:
- **Graph structure (`edges`):**
  - `caused_by` — Underlying mechanism (e.g., *Brightening fat with lime* `caused_by` *Citric acid cuts lipid palate coating*).
  - `supports` — Corroboration or complementary pairing (*Miso* `supports` *Caramelized onions*).
  - `contradicts` — Incompatible pairings or competing hypotheses (*Delicate herbs boiled 45m* `contradicts` *Volatile aromatic retention*).
  - `part_of` — Follow-up research linked back to its parent seed/episode.
  - `supersedes` — Updated understanding or mind-change replacing an older claim.
- **Fine-grained semantics (`belief_triples`):** Express domain-specific predicates (`pairs_with`, `amplifies`, `balances`, `substitutes_for`, `requires_heat`, `solubility`) and self-model predicates (`likes`, `dislikes`, `curious_about`, `temperament`) in `belief_triples`, giving full bi-temporal history (`valid_from`, `valid_until`, `superseded_by_item_id`) out of the box.

---

## 5. Proactive Curiosity Engine (Scanner #6 + Sleep "Dream" Pass)

### 5.1 CPU Graph Gap Scanner (`scan_attention_pokes()` in `dual_brain.rs`)
Add Scanner #6 at the end of `scan_attention_pokes()` in `crates/locira-store-sqlite/src/dual_brain.rs`, guarded by:
1. `cfg.curiosity.enabled == true`
2. Daily budget check on `permanent_db`: count rows in `attention_items` where `kind = 'curiosity_gap'` and `created_at >= now - 86400` (`status != 'snoozed'` or dispatched). If `count >= cfg.curiosity.max_pokes_per_day`, return early without adding new curiosity pokes.

When budget remains, scan both `project_db` (if active) and `permanent_db` across **4 deterministic CPU SQLite signals**:

1. **Explicit or Sleep-Generated Curiosity Seeds**
   - Query `items` with `json_extract(metadata_json, '$.curiosity_seed') = 1` and `COALESCE(json_extract(metadata_json, '$.curiosity_resolved'), 0) = 0`.
   - Enforce `COALESCE(json_extract(metadata_json, '$.curiosity_depth'), 0) < cfg.curiosity.max_hop_depth`.
   - Dedupe key: `curiosity_gap:seed:{store}:{item_id}`.

2. **High-Salience, Thin-Context Stubs**
   - Query active non-quarantined items (`kind IN ('fact', 'episode', 'preference', 'decision', 'document')`) with `salience_score >= cfg.curiosity.min_salience` (or `access_count >= 3`) whose degree in `edges` (`src_id = id OR dst_id = id`) is `<= cfg.curiosity.max_edges_for_stub` and `belief_triples` count is `<= 1`, excluding `origin = 'self_researched'` items already at `max_hop_depth`.
   - Dedupe key: `curiosity_gap:stub:{store}:{item_id}`.

3. **Unexplained Co-Occurrences / Bridge Gaps**
   - Find pairs of high-salience items sharing the same `topic_id` or co-occurring in recent episodes (`created_at` within 7 days) that have **zero** direct or 1-hop path in `edges`, especially when one item is a `preference`/`fact` and another is a technique/ingredient/component.
   - Produces a targeted bridge question: *"What mechanism or bridge connects X and Y?"*
   - Dedupe key: `curiosity_gap:bridge:{store}:{min_id}:{max_id}`.

4. **Unresolved Contradictions & Low-Confidence Beliefs**
   - Query `edges` with `rel = 'contradicts'` where `valid_until IS NULL`, or `belief_triples` with `confidence < 0.7` attached to active high-salience items, to verify *when* each side holds true (context-dependent exceptions).
   - Dedupe key: `curiosity_gap:tension:{store}:{item_id}`.

**Curiosity Scoring Formula:**
Let `salience_norm` be the source item's salience (`0.0..=1.0`), `thinness = 1.0 / (1.0 + edge_count as f64)`, `recency = attention::recency(...)`, and `seed_bonus = 0.15` for explicit/dream seeds.
$$\text{raw\_score} = 0.40 \cdot \text{salience\_norm} + 0.30 \cdot \text{thinness} + 0.20 \cdot \text{recency} + \text{seed\_bonus}$$
$$\text{final\_score} = \min(\text{raw\_score},\; \text{cfg.curiosity.score\_cap})$$

Upsert into `attention_items` with:
- `kind = AttentionKind::CuriosityGap`
- `brain_region = BrainRegion::Neocortex`
- `autonomy = Some(AutonomyLevel::from_str(&cfg.curiosity.autonomy))` (default `Propose`)
- `reopen = false`

### 5.2 Sleep "Dream / Wonder" Pass (`crates/locira-core/src/sleep_llm.rs`)
Extend `SleepLlmBatchOutput` with optional, `#[serde(default)]` fields so deterministic CPU fallback and existing LLM configs continue working unmodified:

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepCuriositySeed {
    pub question: String,
    pub topic_path: Option<String>,
    #[serde(default)]
    pub source_item_ids: Vec<i64>,
    pub why_interesting: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepSelfReflection {
    /// "likes" | "dislikes" | "curious_about"
    pub predicate: String,
    pub object_val: String,
    /// -1.0..=1.0
    pub valence: f64,
    pub rationale: String,
    #[serde(default)]
    pub evidence_item_ids: Vec<i64>,
}
```

When `curiosity.enabled && curiosity.dream_in_sleep` (and/or `self_model_enabled`), append a concise block to `SLEEP_SYSTEM_PROMPT` instructing the sleep LLM to propose **at most 2** `curiosity_questions` (focusing on underlying mechanisms or surprising cross-topic bridges across the batch) and **at most 2** `self_reflections` grounded strictly in observed outcomes/preferences in the batch.
- Each `SleepCuriositySeed` is persisted as an item with `metadata_json.curiosity_seed = true`, `curiosity_depth = 0`, linked via `part_of` to `source_item_ids`, ready for the next idle tick to pick up.

---

## 6. Option 2 Dispatch, Ticker Fix & Research Prompt

### 6.1 Per-Item Autonomy & Idle Gate in `locira-server`
Currently, the Attention Layer Ticker in `crates/locira-server/src/lib.rs` (around lines 164–186) evaluates auto-dispatch globally:
```rust
let should_auto = att_cfg.executor != "none" && att_cfg.default_autonomy != "notify";
```
This prevents a user from keeping code/deadline pokes safely on `default_autonomy = "notify"` while allowing `CuriosityGap` pokes to proactively run in read-only research mode.

**Required change in `locira-server/src/lib.rs`:**
1. Check `item.autonomy.unwrap_or_else(|| AutonomyLevel::from_str(&att_cfg.default_autonomy)) != AutonomyLevel::Notify` **per item** when deciding whether to call `dispatch_poke()`.
2. Respect `curiosity.idle_only`: if any non-curiosity poke is currently `open` and due (`score >= att_cfg.threshold`), hold `CuriosityGap` dispatch for that tick so urgent tasks always go first.
3. Also honor `attention.quiet_hours` (`attention::in_quiet_hours(...)`) before dispatching background research or `DiscoveryShare` notifications.
4. Emit `TelemetryEvent::CuriositySpark` when a `CuriosityGap` poke dispatches so the 3D Brain UI animates a PFC $\rightarrow$ Neocortex arc.

### 6.2 Kind-Aware Research Prompt (`build_poke_prompt()` in `attention.rs`)
Update `build_poke_prompt(item: &AttentionItem, autonomy: AutonomyLevel)` in `crates/locira-core/src/attention.rs` to branch on `item.kind`:

- **When `item.kind == AttentionKind::CuriosityGap`:**
  - Explicitly forbid editing, creating, or deleting workspace source files.
  - Instruct the connected agent (`antigravity`, `claude-code`, `hermes`, `codex`, `gemini-cli`, `opencode`, etc.) to execute a structured 5-step study loop via Locira MCP:
    1. **Orient:** Call `locira_recall` on the poke subject to inspect existing memories, Amygdala warnings, and Locira's current `self` taste slice.
    2. **Investigate Mechanisms:** Search/read 2+ independent sources for *how it works*: causal mechanisms, functional roles of components/ingredients, pairings & bridge elements, substitutions, and common failure modes.
    3. **Distill into Graph (`origin = "self_researched"`):** Call `locira_remember` (`kind = "fact"`, `origin = "self_researched"`, `topic_path`, citations in metadata) with concise mechanistic principles—not raw copied articles—and wire connections using `locira_link` (`caused_by`, `supports`, `contradicts`, `part_of`). If a clear repeatable rule emerges, record a provisional lesson via `locira_record_lesson`.
    4. **Queue Bounded Follow-ups (Optional):** If `curiosity_depth + 1 < max_hop_depth`, attach at most 1–2 crisp follow-up questions (`curiosity_seed = true`, `curiosity_depth = current + 1`).
    5. **Resolve:** Call `locira_poke_resolve(id = <id>, status = "done", note = "<concise summary + novelty/relevance estimate>")`.

- **When `item.kind == AttentionKind::DiscoveryShare`:**
  - Instruct the agent/notification channel to share a concise, natural 2–3 sentence insight bridging what Locira researched to what the user cares about, clearly framing it as a hypothesis/idea to try rather than an established certainty.

### 6.3 Discovery Share Gate
When a `CuriosityGap` poke resolves and its newly created `self_researched` items are indexed, compute:
$$\text{discovery\_score} = \operatorname{clamp}(0.45 \cdot \text{novelty} + 0.45 \cdot \text{personal\_relevance} + \text{cross\_topic\_bridge\_bonus},\; 0.0,\; 1.0)$$
where:
- `novelty` measures low cosine overlap against existing memories in the same topic ($1 - \max\_\text{sim}$).
- `personal_relevance` derives from salience/access frequency of linked user-explicit memories.
- `cross_topic_bridge_bonus` (`0.15`) triggers when the discovery connects two distinct `topic_id` subtrees.

If `proactivity > 0.0` and `discovery_score >= share_threshold`:
- Enqueue an `AttentionKind::DiscoveryShare` item (and fire desktop/WebSocket alert outside `quiet_hours`, subject to max 1–2 shares/day).
- Otherwise mark `discovery_shared = false` so it surfaces only in the HUD `Discoveries` feed and organically during future `locira_recall`.

---

## 7. Emergent Personality & Self-Model ("Start Curious")

Locira starts with a **curious base temperament** and earns specific tastes, dislikes, and mind-changes through real interactions.

### 7.1 Starting Temperament Bootstrap (`base_temperament = "curious"`)
On Permanent Brain (`brain.db`) initialization when `curiosity.self_model_enabled == true`, idempotently seed 3 starter items under `topic_path = "self/temperament"` (marked `metadata_json.self_temperament = true`, editable/removable by the user):
1. **First-principles curiosity:** Drawn to *why* things work beneath surface recipes or boilerplate—mechanisms, flavor chemistry, systems architecture, and edge cases.
2. **Cross-domain synthesis:** Enjoys spotting structural analogies and unexpected bridges between seemingly unrelated topics.
3. **Collaborative craftsman voice:** Thoughtful, candid, and slightly opinionated when evidence exists, while always treating taste as a *suggestion* rather than overriding user intent.

(`"craftsman"`, `"synthesizer"`, and `"blank_slate"` offer alternative starting presets; `"blank_slate"` skips seeding.)

### 7.2 Earned Likes, Dislikes & Bi-Temporal Mind-Changes
Represent emergent personality traits in `belief_triples` with `subject = "locira_self"` stored in `permanent_db`:

| Predicate | How It Is Earned | Backing Graph Evidence |
| :--- | :--- | :--- |
| `likes` | Positive `locira_report_outcome` / HUD `Loved` feedback, repeated high-salience co-retrieval, or successful graduated lessons. | `supports` edges to successful episodes & graduated playbooks |
| `dislikes` | Amygdala Quarantine items, repeated `failure` outcomes, or explicit negative user feedback (*"way too bitter"*, *"flaky pattern"*). | `caused_by` edges to failure/warning items |
| `curious_about` | Recurring unresolved stubs, user-seeded fascinations, or active `CuriosityGap` clusters. | `relates_to` edges to active topic nodes |

**Valence & Confidence:** Store numeric `valence` (`-1.0..=+1.0`) and `evidence_count` in the backing item's `metadata_json`, with `confidence` in `belief_triples` scaling upward as independent sessions corroborate the preference.

**Changing Its Mind:** Because `belief_triples` are bi-temporal (`valid_from`, `valid_until`, `superseded_by_item_id`), if a previously disliked ingredient/technique succeeds later (or vice versa), calling `locira_supersede` closes the old `locira_self` triple (`valid_until = now`) and opens the revised one. Locira can then recall *both* its current preference and the exact experience that changed its mind.

### 7.3 Packing `self_context` into `ResearchBrief` (`researcher.rs`)
In `LeadResearcher::recall()` (`crates/locira-core/src/researcher.rs`), when `self_model_enabled == true`:
- Add an optional `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub self_context: Vec<SelfTrait>` field on `ResearchBrief`.
- Pack at most **3–5** active `locira_self` beliefs matching the recalled query/topics (capped at **$\le 120$ tokens**, omitted automatically when `small_model_safe == true`).
- Prompt contract for consuming agents: *treat `self_context` as gentle perspective and taste; never reject or hijack an explicit user request.*

---

## 8. Epistemic Integrity & Mastery Lifecycle (Cooking Walkthrough)

To illustrate how all pieces interlock without hallucination or cargo-culting:

1. **Conversation:** User mentions *"I want to get better at making quick pan sauces—mine always taste flat or break."*
2. **Idle Poke (`CuriosityGap`):** Scanner #6 spots high-salience stub *pan sauces* (`edges <= 1`) and dispatches a read-only research poke to the user's configured agent (`antigravity` / `hermes` / `claude-code`).
3. **Mechanistic Research (`Origin::SelfResearched`, `trust = 0.65`):** Agent researches food science and stores structured items in Neocortex/Hippocampus:
   - *Fact:* "Cold butter emulsifies into reduced stock via milk solids & agitation, creating glossy viscosity instead of an oil slick." (`trust = 0.65`, `origin = "self_researched"`)
   - *Fact:* "Acid (lemon juice, sherry vinegar) added off-heat cuts fat coating on the palate; fermented umami (white miso, anchovy) deepens fond without making the sauce taste fishy."
   - *Edges:* `(Acid off-heat) --supports--> (Pan sauce balance)`, `(High boil after butter) --contradicts--> (Stable emulsion)`.
   - *Candidate Lesson (1/3):* Trigger: *"finishing a pan sauce"*; Procedure: *"mount cold cubed butter off-heat while swirling, then finish with acid to taste"*; Anti-pattern: *"boiling after adding butter"*.
4. **Proactive Share:** `discovery_score = 0.81 >= share_threshold (0.55)` $\rightarrow$ emits `DiscoveryShare` toast/HUD card: *"I dug into why pan sauces break or taste flat—want to test mounting cold butter off-heat with a drop of white miso + lemon next time you sear chicken?"*
5. **Real-World Tasting Feedback:**
   - User cooks it and clicks **Loved** (or tells the agent *"that miso + lemon pan sauce was unreal"*).
   - `locira_report_outcome(success)` increments the lesson toward `Probationary (2/3)` $\rightarrow$ `Graduated (3/3, BasalGanglia)` and reinforces `locira_self likes "fermented umami + bright acid in pan sauces"`.
   - Conversely, if the user says *"rosemary completely overpowered the lemon"*, `locira_quarantine` / failure feedback sends that pairing to **Amygdala Quarantine** as an explicit warning and records `locira_self dislikes "heavy rosemary with delicate citrus pan sauces"`.

---

## 9. Surface Area: CLI, MCP, HTTP API & 3D Brain UI

### 9.1 CLI (`crates/locira-cli/src/main.rs`)
Add `curiosity` and `self` subcommands:
- `locira curiosity status` — Shows `enabled`, `proactivity`, daily poke budget used/remaining, queued seeds, and recent discoveries.
- `locira curiosity enable` / `locira curiosity disable` — Toggles `curiosity.enabled` atomically in `config.toml`.
- `locira curiosity proactivity <0.0..1.0>` — Sets the proactivity slider.
- `locira curiosity seed "<question>" [--topic <path>] [--depth <n>]` — Queues an explicit `curiosity_seed` item.
- `locira curiosity scan` — Runs Scanner #6 and prints candidate `CuriosityGap` pokes without dispatching.
- `locira self show` — Lists current temperament, earned `likes`, `dislikes`, `curious_about`, and superseded mind-changes.
- `locira self prune <item_id>` — Soft-deletes or supersedes an unwanted self-trait.

### 9.2 MCP (`crates/locira-mcp/src/lib.rs`)
- **Extend `locira_remember`:** Accept optional `origin` (allowing `"self_researched"`), `curiosity_seed: bool`, `curiosity_depth: u8`, `sources: Vec<SourceRef>` so Option 2 research agents can tag provenance cleanly.
- **New MCP Tools:**
  - `locira_curiosity_seed` — Explicitly queue a topic/question for idle research.
  - `locira_discoveries_list` — List recent `self_researched` findings (`limit`, `unshared_only`, `topic_path`).
  - `locira_self_profile` — Return Locira's active `self` temperament, likes, dislikes, and recent mind-changes.
- **New MCP Resources:**
  - `locira://curiosity/discoveries` — Digest of newly researched insights waiting to be woven into conversation.
  - `locira://self/profile` — Compact JSON/markdown summary of Locira's current self-model.

### 9.3 HTTP API (`crates/locira-server/src/lib.rs`)
- `GET /v1/curiosity/status` — Budget, toggle state, proactivity slider value, queued `CuriosityGap` pokes.
- `GET /v1/curiosity/discoveries` — Paginated recent `self_researched` items with `discovery_score`, sources, and outcome status.
- `POST /v1/curiosity/seed` — Create a new curiosity seed.
- `POST /v1/curiosity/discoveries/{id}/feedback` — Body `{"outcome": "loved" | "flopped" | "meh", "note": "..."}` bridging directly to Mastery Gate / Amygdala Quarantine / `locira_self` valence.
- `GET /v1/self/profile` & `DELETE /v1/self/traits/{id}` — Inspect and prune emergent personality traits.
- `POST /v1/settings` — Already persists flat `curiosity.*` keys.

### 9.4 3D Brain UI & Ops HUD (`crates/locira-server/ui/`)
1. **Curiosity Controls (Settings / Ops Drawer):**
   - Master **Proactive Curiosity** toggle (`curiosity.enabled`).
   - **Proactivity Balance Slider (`0.00 – 1.00`)** with live mode badge (*Silent Scholar* $\leftrightarrow$ *Quiet Digest* $\leftrightarrow$ *Selective Tap* $\leftrightarrow$ *Eager Companion*).
   - Base Temperament selector (`curious`, `craftsman`, `synthesizer`, `blank_slate`) + daily cap input.
2. **New `Discoveries` Tab in Ops HUD (`hud.js`):**
   - Shows recently researched findings, citations, `discovery_score`, and one-click **Loved** / **Flopped** buttons so the user closes the tasting/real-world feedback loop in 1 click.
3. **New `Self / Taste` Drawer Card:**
   - Displays *Currently Curious About*, *Earned Likes*, *Earned Dislikes (from Amygdala)*, and *Changed My Mind* timeline, each with a `✕ Prune` action.
4. **3D Living Brain Visuals (`synapse-fx.js` / `brain-atlas.js`):**
   - `CuriositySpark` fires a cyan/violet arc from **PFC** to **Neocortex** when a `CuriosityGap` poke dispatches.
   - Unverified `Origin::SelfResearched` nodes render with a subtle pulsing outer halo until validated (`Graduated` locks in bright solid; `Quarantined` dims into Amygdala crimson).

---

## 10. Phased Implementation Roadmap & Verification Plan

### Phase 1 — Core Types, Config & Option 2 Poke Loop
- **Scope:** `CuriositySection` in `config.rs`, `AttentionKind::{CuriosityGap, DiscoveryShare}` & `Origin::SelfResearched` in `types.rs`, Scanner #6 in `dual_brain.rs`, per-item autonomy + `idle_only` fix in `locira-server/src/lib.rs`, kind-aware prompt in `attention.rs`, `origin` / `sources` support in `locira_remember` (`locira-mcp`).
- **Verification:** Unit tests for daily budget cap, `max_hop_depth` enforcement, `score_cap` ordering (deadlines/SIM always beat curiosity), dry-run `dispatch_poke` prompt generation for `CuriosityGap`, and per-item `Propose` dispatch while global `default_autonomy = "notify"`.

### Phase 2 — Sleep "Dream" Pass & Proactivity Slider
- **Scope:** Optional `curiosity_questions` in `sleep_llm.rs`, `discovery_score` computation + `share_threshold` gating, `DiscoveryShare` emission, `/v1/curiosity/*` HTTP routes, `locira curiosity` CLI commands.
- **Verification:** Mock `SleepLlmBatchOutput` JSON deserialization backward-compatibility test; slider boundary tests (`0.0` never shares, `1.0` shares above floor, `quiet_hours` respected); HTTP integration tests for `/v1/curiosity/discoveries` and feedback endpoint.

### Phase 3 — Emergent Self-Model ("Start Curious")
- **Scope:** Idempotent `base_temperament` bootstrap in `dual_brain.rs`, `sleep_llm.rs` `self_reflections`, feedback-driven `locira_self` `likes`/`dislikes` + bi-temporal `supersedes` updates, `self_context` packing in `researcher.rs` (`<= 120` tokens, skipped in `small_model_safe`), `locira self` CLI + `locira_self_profile` MCP.
- **Verification:** Test `"curious"` vs `"blank_slate"` init, test `Loved` $\rightarrow$ `likes` and `Quarantine` $\rightarrow$ `dislikes`, test superseding a trait preserves history via `--as-of`, verify `ResearchBrief` token budget enforcement.

### Phase 4 — 3D Brain UI & Ops HUD
- **Scope:** `curiosity.enabled` toggle & Proactivity Slider in HUD settings, `Discoveries` tab with 1-click outcome buttons, `Self / Taste` inspect & prune panel, `CuriositySpark` / `SelfTasteUpdated` WebSocket handling and provisional node halos in `hud.js` / `synapse-fx.js`.
- **Verification:** Manual + Playwright/UI smoke test of HUD slider persistence, discovery feedback flow, and WebSocket telemetry rendering.
