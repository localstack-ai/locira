# Locira Operator Guide

Short reference for running, connecting, and maintaining **Locira**.

## Brain Layout
- **Permanent Brain (`~/.locira/permanent/`):** always-on rules, preferences, graduated playbooks (`permanent.jsonl` + `brain.db`).
- **Project Brain (`<project>/.locira/`):** project notes & decisions (`memories.jsonl` + `memory.db`).
- **Active Scope:** Sleep/Dream Lab run on **Active Brains** only. Domain brains can block unrelated system noise (`Contamination Guard`).
- **7 Regions:** `pfc` (rules/goals), `hippocampus` (episodes & `1/3`–`2/3` lessons), `neocortex` (facts), `basal_ganglia` (proven `3/3+` playbooks), `occipital` (images/video), `temporal` (audio/docs), `amygdala` (warnings/quarantined items).
- **Mastery Gate:** `1/3` candidate → `2/3` probationary → `3/3+` graduated (across `>= 2` sessions, `trust >= 0.75`). Trust `< 0.35` quarantines to `amygdala`.

## Everyday Commands

```bash
# Start 3D viewer (http://127.0.0.1:8777) & auto-start on login
locira ui --port 8777
./scripts/install-autostart.sh --enable

# Setup wizard & connect coding agents (Claude Code, Codex, Hermes, Cursor, etc.)
./scripts/setup-locira.sh

# Memory & media
locira remember --kind decision --title "..." --content "..."
locira recall "your question" --json
locira ingest ./diagram.png --topic architecture
locira link <src_id> <dst_id> --rel relates_to --weight 0.8

# Sleep & Dream Lab
locira sleep
locira dream status
locira dream proposals
locira dream approve <id|--all>
locira dream reject <id|--all>
locira dream rollback <run_id>

# Curiosity, SIM & health
locira curiosity enable
locira curiosity seed "Why...?" --topic cooking
locira poke list
locira doctor
```

## Sleep LLM & Defaults
- Configure in **Settings → Sleep LLM** (`Switchgear`, `Ollama`, `llama-server`, `vLLM`, `OpenAI`, `Anthropic`, `Gemini`, `OpenRouter`, or offline `cpu_default`).
- Click **`⚡ Detect Local`** to auto-scan local servers and test connections.
- Click **`✓ Save as Default`** to persist templates to `~/.locira/defaults/config.toml` (keys stay in `0600` `secrets.toml`).

## Core HTTP Endpoints
- `GET /v1/dream/runs`, `POST /v1/dream/run-active`, `GET /v1/dream/proposals`, `POST /v1/dream/runs/{id}/rollback`
- `POST /v1/models/discover` · `/probe` · `/test`
- `GET/POST /v1/settings`, `POST /v1/settings/save-default`, `POST /v1/settings/reset`
- `DELETE /v1/memory/{id}` (`?hard=true` to erase), `POST /v1/memory/{id}/restore`
- `PUT /v1/brains/active`, `POST /v1/brains/merge`, `POST /v1/brains/{id}/scan-noise`

## `[dream]` Defaults (`config.toml`)
`enabled = true`, `sandbox_backend = "auto"`, `project_write_mode = "auto_untracked"`, `max_consolidations_per_run = 15`, `collision_audit_enabled = true`, `collision_cluster_size = 10`, `max_inline_collision_tokens = 90`.

## Eval Suite
```bash
python3 tests/eval_small_model_learning.py --mode mock-http --serve --port 8788
```

For screenshots of every button, see [HELP_GUIDE.md](./HELP_GUIDE.md).
