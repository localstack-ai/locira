# Lab Changes & Default Setting Notes

Short summary of lab harness fixes and recommended `config.rs` defaults (core defaults were not auto-edited).

## Lab Fixes Applied
- **10-min timeouts:** raised exam/study limits from `90s → 600s` (eliminated shared-GPU timeouts from Runs #3–#7).
- **Locira-only & GPU serialization:** added `--control-memory skip` and defaulted `--serialize-llm` to on.
- **Exam memory & reasoning:** project-scoped methodology-only writes; `reasoning = max` default.
- **Sleep & 4× parallel attention:** sleep every cycle, live per-task UI updates, up to 4 concurrent pokes, and 4-pass end-of-run sleep/dream/RSI/backup.
- **Clean hygiene:** fixed project routing, stopped raw prompt dumps (`sync_turn` skip markers), unique `session_id`s per run for Mastery graduation, and `.lab_cursor.json` task/seed rotation.
- **Live logs & UI:** streaming terminal logs for pokes/sleep, pinned run view, clean process-group stop, and auto-hosted `:8791` viewer when idle.

## Recommended Core Defaults (`crates/locira-core/src/config.rs`)
- `sleep.timeout_secs`: `45 → 300` (local LLM sleeps ran `53–212 s`).
- `sleep.max_items_per_run`: `24 → 100` (active runs add `25–70+` items).
- `[mastery]`: keep strict (`min_successes = 3`, `min_distinct_sessions = 2–3`, `min_trust = 0.75`).
- Dedup/cap `Self curious_about:` items during sleep, and raise `sleep_llm.rs` `max_tokens` above `4096` for thinking models.
