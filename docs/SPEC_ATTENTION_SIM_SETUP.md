# Locira Extension Spec: Attention Layer (Pokes), Self-Improvement Memory (SIM) & Interactive Setup GUI

This specification covers three integrated upgrades to **Locira**:

1. **Ferro-Inspired Attention Layer ("Pokes") & Multi-Agent Autonomous Dispatch**
2. **Self-Improvement Memory (SIM)** — adapted from *Self-Improvement Memory Enables Continual Recursive Self-Improvement* (`arXiv:2611.18856v2`)
3. **Interactive Local Setup & Install GUI** (`./scripts/setup-locira.sh` → `scripts/setup-gui.py` + `scripts/setup_gui.html`)

---

## 1. Attention Layer ("Pokes") & 4-Channel Multi-Agent Dispatch

### 1.1 Deterministic Scoring & Anti-Spam Rules
All scoring runs **purely locally on CPU** with zero LLM cost:

$$\text{score} = \text{clamp}_{[0,1]}(0.55 \cdot u + 0.28 \cdot i + 0.17 \cdot r)$$

- **Urgency ($u$):** `1.0` when overdue or due within 24h; birthdays ramp up inside 3 days (`0.5..1.0`); deadlines decay gracefully (`0.7` within 7d, `0.4` within 30d, `0.1` beyond 30d); time-independent signals (`project_stall`, `unresolved_sim`, `stale_anchor`, `probationary_lesson`) compute intrinsic urgency from stall duration / missed predictions.
- **Importance ($i$):** Weighted from `pinned`, `explicit_reminder`, `source_salience`, and SIM impact.
- **Recency ($r$):** Exponential decay since `last_accessed` / `created_at`.
- **Anti-Spam Guardrails:**
  - `dedupe_key` unique constraint (`kind:store:entity_key`) ensures one inbox item per underlying entity/event.
  - `cadence_hours` (default `20.0`): items are not re-poked inside the cooldown window unless reopened.
  - `quiet_hours` (default `22`–`8`): suppresses non-urgent alerts overnight while allowing truly overdue/due-today (`due_at <= now + 86400` or `urgency >= 0.99`) pokes through.

### 1.2 Seven Poke Kinds
| Kind | Brain Region | Source |
| :--- | :--- | :--- |
| `deadline` | `pfc` | Comets or memories with dates/deadlines (`YYYY-MM-DD`, `today`, `tomorrow`, weekdays, `in N days`) |
| `reminder` | `pfc` | Explicit reminder language (`remind`, `remember to`, `don't forget`) |
| `birthday` | `pfc` | Birthday items (ramps urgency 3 days prior) |
| `project_stall` | `pfc` | Registered projects inactive longer than `project.stall_days` |
| `unresolved_sim` | `hippocampus` | Open SIM problem records with non-empty `missed_json` predictions |
| `probationary_lesson` | `hippocampus` | 2/3 probationary lessons needing one more distinct-session win to graduate |
| `stale_anchor` | `neocortex` | Playbooks/memories whose anchored source file SHA-256 changed on disk |

### 1.3 SQLite Schema (`attention_items` in Permanent Brain)
```sql
CREATE TABLE IF NOT EXISTS attention_items (
    id                   INTEGER PRIMARY KEY AUTOINCREMENT,
    dedupe_key           TEXT NOT NULL UNIQUE,
    kind                 TEXT NOT NULL,
    brain_region         TEXT NOT NULL DEFAULT 'pfc',
    title                TEXT NOT NULL,
    body                 TEXT NOT NULL,
    project_uid          TEXT,
    project_root         TEXT,
    source_store         TEXT,
    source_item_id       INTEGER,
    due_at               INTEGER,
    score                REAL NOT NULL DEFAULT 0.5,
    status               TEXT NOT NULL DEFAULT 'open', -- open | in_flight | snoozed | done
    autonomy             TEXT,                         -- optional per-item override
    last_poked_at        INTEGER,
    snoozed_until        INTEGER,
    attempt_count        INTEGER NOT NULL DEFAULT 0,
    last_dispatch_result TEXT,
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL
);
```

### 1.4 4 Delivery Channels Across 10 Agents
1. **MCP Piggyback + Resource (`locira://attention/pending`):** `locira_recall` returns `attention_pokes[]`; agents resolve pokes cross-client via `locira_poke_resolve`.
2. **SessionStart Hooks (`claude-code`, `gemini-cli`):** Idempotent hook running `<locira> poke prompt --quiet` injects overdue pokes at session launch.
3. **Autonomous Headless CLI / HTTP Executor Adapters (`[attention]` ticker in `locira ui`):**
   - `claude-code` (`claude -p <prompt>`), `codex` (`codex exec <prompt>`), `gemini-cli` (`gemini -p <prompt>`), `opencode` (`opencode run <prompt>`), `hermes` (`hermes run <prompt>`), `antigravity`, `webhook` (`POST` JSON), `custom`.
   - Protected by **3 Autonomy Tiers** (`notify`, `propose` read-only plan, `auto_act` opt-in), atomic `in_flight` lock, `max_attempts`, and `cadence_hours` cooldown.
4. **3D Brain UI + Desktop Alerts:** `TelemetryEvent::AttentionPoke` pulses the Prefrontal Cortex in connected 3D Brain viewers and optionally fires `notify-send`.

---

## 2. Self-Improvement Memory (SIM)

### 2.1 Core Data Model (`sim_problems`, `sim_attempts`, `sim_aliases`)
- **`sim_problems`:** `id`, `code` (`P1`, `P2`, ...), `root_cause`, `normalized_cause` (normalized deduplication key), `status` (`open` | `resolved` | `superseded`), `opened_session`, `opened_project`, `created_at`, `updated_at`.
- **`sim_attempts`:** `id`, `problem_id`, `lesson_id`, `session_id`, `model_id`, `provider`, `domain`, `project_uid`, `what` (selected edit/playbook summary), `rationale`, `files_json`, `predicted_json`, `fixed_json`, `missed_json`, `passed`, `total`, `accepted`, `created_at`.
- **`sim_aliases`:** `alias_code`, `canonical_problem_id`, `merged_at` — populated by `locira sleep` / `locira sim merge` so duplicate root causes merge into one canonical record without losing any attempt history or predictions.

### 2.2 Verification & Recall Flow
- `locira sim open` / MCP `locira_sim_open`: reuses an existing problem if `normalized_cause` matches or allocates the next `P{n}` code.
- `locira sim attempt` / MCP `locira_sim_attempt`: logs `(what, rationale, predicted[], model_id, provider, domain)` **before** verification.
- `locira sim verify` / MCP `locira_sim_verify`: records actual `(fixed[], missed[], passed, total, accepted)`. When `missed` is non-empty, the problem stays `open` and automatically surfaces an `unresolved_sim` poke so future sessions inspect both what was tried and what remained unresolved.
- `locira_recall` populates `brief.sim_context[]` alongside playbooks and memories so cross-model and cross-project transitions inherit *why* each intervention exists.

---

## 3. Interactive Setup & Install GUI (`./scripts/setup-locira.sh`)
- Launches a clean local web dashboard (`scripts/setup-gui.py` + `scripts/setup_gui.html`) on `http://127.0.0.1:8789..8809` (with `--cli` fallback for headless SSH terminals):
  1. **Tab 1 — Agents & Hooks:** Auto-detect all 10 AI agents, select checkboxes individually or via *Select Detected* / *Select All*, install/uninstall MCP (`<locira> mcp --auto-init`), and toggle `SessionStart` hooks.
  2. **Tab 2 — Sleep & Learning Models:** Pick provider (`Switchyard`, `Local / Ollama`, `OpenAI`, `Anthropic`, `Gemini`, `OpenRouter`, `CPU Default`), fetch live models, mask API keys (`env:VAR` supported), test live connectivity, and save to `~/.locira/config.toml`.
  3. **Tab 3 — Attention & Autonomous Pokes:** Configure quiet hours, cadence, threshold, `notify` / `propose` / `auto_act` autonomy, autonomous executor (`claude-code`, `codex`, `gemini-cli`, `opencode`, `hermes`, `antigravity`, `webhook`, `custom`, `none`), and run an instant safe **Dry-Run Poke Test** showing the exact wake command/payload.
  4. **Tab 4 — Services & Health:** Enable/disable autostart, start/stop the 3D Living Brain UI and Learning Lab, import Ferro memories (`~/.ferro/memory.db`), and run `locira doctor`.
