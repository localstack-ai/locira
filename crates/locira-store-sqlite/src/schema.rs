pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    uid          TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    root_path    TEXT NOT NULL UNIQUE,
    summary      TEXT,
    tags_json    TEXT NOT NULL DEFAULT '[]',
    created_at   INTEGER NOT NULL,
    last_active  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS topics (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id  INTEGER REFERENCES topics(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    path       TEXT NOT NULL UNIQUE,
    agent_id   TEXT DEFAULT 'shared',
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_topics_parent ON topics(parent_id);

CREATE TABLE IF NOT EXISTS items (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    uid              TEXT NOT NULL UNIQUE,
    kind             TEXT NOT NULL,
    modality         TEXT NOT NULL,
    origin           TEXT NOT NULL DEFAULT 'agent_inferred',
    title            TEXT NOT NULL,
    content          TEXT,
    summary_l0       TEXT,
    summary_l1       TEXT,
    content_hash     TEXT NOT NULL,
    topic_id         INTEGER REFERENCES topics(id) ON DELETE SET NULL,
    brain_region     TEXT NOT NULL DEFAULT 'hippocampus',
    project_uid      TEXT,
    agent_id         TEXT DEFAULT 'shared',
    branch           TEXT,
    tier             TEXT NOT NULL DEFAULT 'active',
    compression      TEXT NOT NULL DEFAULT 'L2',
    pinned           INTEGER NOT NULL DEFAULT 0,
    ephemeral        INTEGER NOT NULL DEFAULT 0,
    event_time       INTEGER,
    expires_at       INTEGER,
    sensitivity      TEXT NOT NULL DEFAULT 'normal',
    freshness        TEXT NOT NULL DEFAULT 'fresh',
    superseded_by    INTEGER REFERENCES items(id) ON DELETE SET NULL,
    valid_from       INTEGER NOT NULL,
    valid_until      INTEGER,
    trust_score      REAL NOT NULL DEFAULT 1.0,
    quarantined      INTEGER NOT NULL DEFAULT 0,
    access_count     INTEGER NOT NULL DEFAULT 0,
    salience_score   REAL NOT NULL DEFAULT 0.5,
    decay_score      REAL NOT NULL DEFAULT 0.0,
    deleted_at       INTEGER,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    last_accessed    INTEGER NOT NULL,
    metadata_json    TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX IF NOT EXISTS idx_items_kind      ON items(kind);
CREATE INDEX IF NOT EXISTS idx_items_modality  ON items(modality);
CREATE INDEX IF NOT EXISTS idx_items_topic     ON items(topic_id);
CREATE INDEX IF NOT EXISTS idx_items_region    ON items(brain_region);
CREATE INDEX IF NOT EXISTS idx_items_tier      ON items(tier);
CREATE INDEX IF NOT EXISTS idx_items_freshness ON items(freshness, quarantined, deleted_at);
CREATE INDEX IF NOT EXISTS idx_items_ephemeral ON items(ephemeral, event_time);
CREATE INDEX IF NOT EXISTS idx_items_valid     ON items(valid_from, valid_until);
CREATE INDEX IF NOT EXISTS idx_items_project   ON items(project_uid);
CREATE INDEX IF NOT EXISTS idx_items_hash      ON items(content_hash);

CREATE TABLE IF NOT EXISTS lessons (
    item_id            INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    scope              TEXT NOT NULL,
    stage              TEXT NOT NULL DEFAULT 'candidate',
    trigger_pattern    TEXT NOT NULL,
    procedure_text     TEXT NOT NULL,
    anti_pattern       TEXT,
    verification_check TEXT,
    success_count      INTEGER NOT NULL DEFAULT 0,
    failure_count      INTEGER NOT NULL DEFAULT 0,
    partial_count      INTEGER NOT NULL DEFAULT 0,
    distinct_sessions  INTEGER NOT NULL DEFAULT 0,
    distinct_projects  INTEGER NOT NULL DEFAULT 0,
    graduated_at       INTEGER,
    last_verified_at   INTEGER,
    last_decay_at      INTEGER
);
CREATE INDEX IF NOT EXISTS idx_lessons_stage ON lessons(stage, scope);

CREATE TABLE IF NOT EXISTS evidence_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    lesson_id   INTEGER NOT NULL REFERENCES lessons(item_id) ON DELETE CASCADE,
    project_uid TEXT,
    session_id  TEXT NOT NULL,
    outcome     TEXT NOT NULL,
    note        TEXT,
    created_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_evidence_lesson ON evidence_log(lesson_id, session_id);

CREATE TABLE IF NOT EXISTS file_anchors (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id         INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    file_path       TEXT NOT NULL,
    sha256          TEXT NOT NULL,
    last_checked_at INTEGER NOT NULL,
    status          TEXT NOT NULL DEFAULT 'fresh'
);
CREATE INDEX IF NOT EXISTS idx_anchors_item ON file_anchors(item_id);

CREATE TABLE IF NOT EXISTS media_assets (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id          INTEGER NOT NULL UNIQUE REFERENCES items(id) ON DELETE CASCADE,
    kind             TEXT NOT NULL,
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
CREATE INDEX IF NOT EXISTS idx_media_sha   ON media_assets(sha256);
CREATE INDEX IF NOT EXISTS idx_media_phash ON media_assets(phash);

CREATE TABLE IF NOT EXISTS edges (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    src_id       INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    dst_id       INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    rel          TEXT NOT NULL,
    weight       REAL NOT NULL DEFAULT 1.0,
    origin       TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    valid_until  INTEGER,
    UNIQUE(src_id, dst_id, rel)
);
CREATE INDEX IF NOT EXISTS idx_edges_src ON edges(src_id, rel);
CREATE INDEX IF NOT EXISTS idx_edges_dst ON edges(dst_id, rel);

CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(
    title,
    content,
    summary_l1,
    ocr_text,
    transcript_text,
    tokenize = "unicode61 tokenchars '_.:/-'"
);

CREATE TABLE IF NOT EXISTS vec_text (
    item_id   INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    embedding BLOB NOT NULL,
    model_id  TEXT NOT NULL DEFAULT 'legacy-384',
    dims      INTEGER NOT NULL DEFAULT 384
);

CREATE TABLE IF NOT EXISTS vec_text_bin (
    item_id   INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    embedding BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS vec_visual (
    item_id   INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    embedding BLOB NOT NULL,
    model_id  TEXT NOT NULL DEFAULT 'color-layout-512-v1',
    dims      INTEGER NOT NULL DEFAULT 512
);

CREATE TABLE IF NOT EXISTS sessions (
    session_id   TEXT PRIMARY KEY,
    agent_id     TEXT,
    project_uid  TEXT,
    created_at   INTEGER NOT NULL,
    last_seen    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS session_deliveries (
    session_id        TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    item_id           INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    content_hash      TEXT NOT NULL,
    compression_level TEXT NOT NULL,
    delivered_at      INTEGER NOT NULL,
    PRIMARY KEY (session_id, item_id)
);

CREATE TABLE IF NOT EXISTS feedback_events (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    query_hash          TEXT NOT NULL,
    intent              TEXT NOT NULL,
    item_id             INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    signal              TEXT NOT NULL,
    intern_sources_json TEXT NOT NULL,
    created_at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_feedback_item ON feedback_events(item_id, signal);

CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);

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
    status               TEXT NOT NULL DEFAULT 'open',
    autonomy             TEXT,
    last_poked_at        INTEGER,
    snoozed_until        INTEGER,
    attempt_count        INTEGER NOT NULL DEFAULT 0,
    last_dispatch_result TEXT,
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_attention_status ON attention_items(status, score DESC);
CREATE INDEX IF NOT EXISTS idx_attention_due    ON attention_items(due_at);

CREATE TABLE IF NOT EXISTS sim_problems (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    code             TEXT NOT NULL UNIQUE,
    root_cause       TEXT NOT NULL,
    normalized_cause TEXT NOT NULL,
    status           TEXT NOT NULL DEFAULT 'open',
    failure_class    TEXT NOT NULL DEFAULT 'unknown',
    capability_tier  TEXT,
    opened_session   TEXT,
    opened_project   TEXT,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sim_problems_norm ON sim_problems(normalized_cause);
CREATE INDEX IF NOT EXISTS idx_sim_problems_stat ON sim_problems(status);

CREATE TABLE IF NOT EXISTS sim_attempts (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    problem_id      INTEGER NOT NULL REFERENCES sim_problems(id) ON DELETE CASCADE,
    lesson_id       INTEGER,
    session_id      TEXT,
    model_id        TEXT,
    provider        TEXT,
    domain          TEXT,
    project_uid     TEXT,
    what            TEXT NOT NULL,
    rationale       TEXT NOT NULL,
    files_json      TEXT NOT NULL DEFAULT '[]',
    predicted_json  TEXT NOT NULL DEFAULT '[]',
    fixed_json      TEXT NOT NULL DEFAULT '[]',
    missed_json     TEXT NOT NULL DEFAULT '[]',
    passed          INTEGER NOT NULL DEFAULT 0,
    total           INTEGER NOT NULL DEFAULT 0,
    accepted        INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sim_attempts_prob ON sim_attempts(problem_id, created_at ASC);

CREATE TABLE IF NOT EXISTS sim_aliases (
    alias_code           TEXT PRIMARY KEY,
    canonical_problem_id INTEGER NOT NULL REFERENCES sim_problems(id) ON DELETE CASCADE,
    merged_at            INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS belief_triples (
    id                    INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id               INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    subject               TEXT NOT NULL,
    predicate             TEXT NOT NULL,
    object_val            TEXT NOT NULL,
    normalized_key        TEXT NOT NULL,
    confidence            REAL NOT NULL DEFAULT 0.85,
    valid_from            INTEGER NOT NULL,
    valid_until           INTEGER,
    superseded_by_item_id INTEGER REFERENCES items(id) ON DELETE SET NULL,
    created_at            INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_belief_key ON belief_triples(normalized_key, valid_until);
CREATE INDEX IF NOT EXISTS idx_belief_item ON belief_triples(item_id);

CREATE TABLE IF NOT EXISTS harness_profiles (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_key     TEXT NOT NULL,
    capability_tier TEXT NOT NULL,
    model_family    TEXT,
    weights_json    TEXT NOT NULL,
    template_json   TEXT NOT NULL,
    active          INTEGER NOT NULL DEFAULT 0,
    parent_id       INTEGER REFERENCES harness_profiles(id) ON DELETE SET NULL,
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_harness_active ON harness_profiles(capability_tier, active);

CREATE TABLE IF NOT EXISTS rsi_runs (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    mode                TEXT NOT NULL,
    suite_name          TEXT NOT NULL,
    heldout_suite_name  TEXT,
    target_model_id     TEXT NOT NULL,
    base_profile_id     INTEGER REFERENCES harness_profiles(id),
    promoted_profile_id INTEGER REFERENCES harness_profiles(id),
    rounds_planned      INTEGER NOT NULL,
    rounds_completed    INTEGER NOT NULL DEFAULT 0,
    baseline_score      REAL NOT NULL,
    final_score         REAL NOT NULL,
    baseline_heldout    REAL,
    final_heldout       REAL,
    status              TEXT NOT NULL DEFAULT 'running',
    summary_json        TEXT NOT NULL DEFAULT '{}',
    created_at          INTEGER NOT NULL,
    finished_at         INTEGER
);

CREATE TABLE IF NOT EXISTS rsi_candidates (
    id                   INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id               INTEGER NOT NULL REFERENCES rsi_runs(id) ON DELETE CASCADE,
    round_num            INTEGER NOT NULL,
    candidate_idx        INTEGER NOT NULL,
    sim_attempt_id       INTEGER REFERENCES sim_attempts(id) ON DELETE SET NULL,
    surface              TEXT NOT NULL,
    mutation_diff_json   TEXT NOT NULL,
    predicted_fixes_json TEXT NOT NULL DEFAULT '[]',
    actual_fixed_json    TEXT NOT NULL DEFAULT '[]',
    actual_missed_json   TEXT NOT NULL DEFAULT '[]',
    target_score         REAL NOT NULL,
    heldout_score        REAL,
    recall_p95_ms        REAL NOT NULL,
    accepted             INTEGER NOT NULL DEFAULT 0,
    reject_reason        TEXT,
    created_at           INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_rsi_cand_run ON rsi_candidates(run_id, round_num);

CREATE TABLE IF NOT EXISTS ambient_cursors (
    file_path   TEXT PRIMARY KEY,
    agent_id    TEXT NOT NULL,
    byte_offset INTEGER NOT NULL DEFAULT 0,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS recall_traces (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    recall_id      TEXT NOT NULL UNIQUE,
    query          TEXT NOT NULL,
    intent         TEXT NOT NULL,
    source         TEXT NOT NULL DEFAULT 'unknown',
    total_ms       REAL NOT NULL DEFAULT 0.0,
    item_count     INTEGER NOT NULL DEFAULT 0,
    trace_json     TEXT NOT NULL,
    created_at     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_recall_traces_created ON recall_traces(created_at DESC, id DESC);

CREATE TABLE IF NOT EXISTS dream_runs (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at    INTEGER NOT NULL,
    finished_at   INTEGER,
    model         TEXT NOT NULL,
    store_target  TEXT NOT NULL,
    ops_count     INTEGER NOT NULL DEFAULT 0,
    status        TEXT NOT NULL DEFAULT 'running'
);

CREATE TABLE IF NOT EXISTS dream_proposals (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    dream_run_id       INTEGER NOT NULL REFERENCES dream_runs(id),
    kind               TEXT NOT NULL,
    target_store       TEXT NOT NULL,
    source_ids_json    TEXT NOT NULL DEFAULT '[]',
    proposed_item_json TEXT NOT NULL DEFAULT '{}',
    repo_path          TEXT,
    diff_patch         TEXT,
    test_cmd           TEXT,
    test_passed        INTEGER,
    test_output        TEXT,
    reason             TEXT NOT NULL,
    status             TEXT NOT NULL DEFAULT 'pending',
    created_at         INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_edges_active_rel
    ON edges(rel, valid_until) WHERE valid_until IS NULL;
CREATE INDEX IF NOT EXISTS idx_dream_proposals_status
    ON dream_proposals(status, created_at DESC);
"#;
