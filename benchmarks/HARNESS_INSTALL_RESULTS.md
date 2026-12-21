# 11-Harness Install Verification

Tested in a clean `ubuntu:26.04` Docker container (`2026-12-11`).

**Result:** **`11/11` passed** config write, `.bak.*` backup, sibling preservation, idempotent re-run, and `--uninstall`.

| Group | Harnesses Verified |
| :--- | :--- |
| **Live CLI discovery (`6/6`)** | Hermes Agent `v1.0.2`, OpenCode `1.19.6`, Pi `0.73.1`, Codex CLI `0.177.1`, Claude Code `2.1.341`, Gemini CLI `0.73.0` |
| **Config round-trip (`5/5`)** | Claude Desktop, Cursor, Windsurf, Antigravity (AGY), VS Code |

Fixed a YAML indentation trim bug in `scripts/install-agents.py` caught during the first Docker pass.
