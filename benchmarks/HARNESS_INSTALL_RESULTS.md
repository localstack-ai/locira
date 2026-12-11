# Locira Fresh Multi-Harness Installation & Discovery Verification

- **Generated:** `2026-12-11T16:05:28Z`
- **Container Environment:** Clean ephemeral `ubuntu:26.04` (`Node v22.22.1`, `npm 9.2.0`, `Python 3.14`), non-root user `tester`
- **Locira Binary:** `locira 0.1.0` (`locira --json doctor` -> `ok=true`, `due_pokes_count=0`)
- **Result:** **11 / 11 harnesses passed** config generation, sibling server preservation (`dummy-existing`), timestamped `.bak.*` backups, idempotent re-runs, and clean `--uninstall`; **6 / 6 fresh-installed CLI/agent harnesses** (`Hermes Agent`, `OpenCode`, `Pi Coding Agent`, `Codex CLI`, `Claude Code`, `Gemini CLI`) verified natively inside Docker.

## Per-Harness Verification Matrix

| Harness ID | Name | Config Format & Path | Fresh CLI Installed & Version | Native CLI / Plugin Discovery | Backup + Preserve + Uninstall | Attention Poke Preview |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `hermes` | Hermes Agent | `yaml_hermes` (`~/.hermes/config.yaml` + `~/.hermes/plugins/locira/`) | `Hermes Agent v1.0.2 (2026.9.24)` | Native `plugins.memory.load_memory_provider("locira")` -> `LociraMemoryProvider` + `memory.provider: "locira"` + `20` MCP tools / `4` resources | Passed | `hermes run "..."` |
| `opencode` | OpenCode | `json_opencode` (`~/.config/opencode/opencode.json`) | `1.19.6` (`opencode-ai`) | `opencode mcp list` (`rc=0`) -> `✓ locira connected` (live stdio handshake) | Passed | `opencode run "..."` |
| `pi` | Pi Coding Agent | `json_mcpServers` (`~/.pi/agent/mcp.json`) | `0.73.1` (`@mariozechner/pi-coding-agent`) | `pi --help` (`rc=0`, extension-based MCP via `pi-mcp-adapter` reading `~/.pi/agent/mcp.json`) | Passed | `pi -p "..."` |
| `codex` | Codex CLI | `toml_mcp_servers` (`~/.codex/config.toml`) | `codex-cli 0.177.1` (`@openai/codex`) | `codex mcp list` (`rc=0`) -> `locira ... enabled` | Passed | `codex exec -C ... "..."` |
| `claude-code` | Claude Code | `json_mcpServers` (`~/.claude.json` + `~/.claude/settings.json` hook) | `2.1.341 (Claude Code)` (`@anthropic-ai/claude-code`) | `claude mcp list` (`rc=0`) -> `locira: .../locira mcp --auto-init` + `SessionStart` hook | Passed | `claude -p "..."` |
| `gemini-cli` | Gemini CLI | `json_mcpServers` (`~/.gemini/settings.json` + hook) | `0.73.0` (`@google/gemini-cli`) | `gemini mcp list` (`rc=0`) -> `○ locira: .../locira mcp --auto-init (stdio)` + `SessionStart` hook | Passed | `gemini -p "..."` |
| `claude-desktop` | Claude Desktop | `json_mcpServers` (`~/.config/Claude/claude_desktop_config.json`) | Config schema roundtrip | Schema + sibling preservation + `.bak.*` + clean uninstall | Passed | MCP passive |
| `cursor` | Cursor | `json_mcpServers` (`~/.cursor/mcp.json`) | Config schema roundtrip | Schema + sibling preservation + `.bak.*` + clean uninstall | Passed | MCP passive |
| `windsurf` | Windsurf | `json_mcpServers` (`~/.codeium/windsurf/mcp_config.json`) | Config schema roundtrip | Schema + sibling preservation + `.bak.*` + clean uninstall | Passed | MCP passive |
| `antigravity` | Antigravity (AGY) | `json_mcpServers` (`~/.gemini/antigravity/mcp_config.json`) | Config schema roundtrip | Schema + sibling preservation + `.bak.*` + clean uninstall | Passed | `agy chat "..."` |
| `vscode` | VS Code | `json_vscode` (`~/.config/Code/User/mcp.json`) | Config schema roundtrip | Schema + `servers` schema + sibling preservation + `.bak.*` + clean uninstall | Passed | MCP passive |

## Setup Bug Caught & Fixed During Container Testing
- **Issue:** On the first 11-harness Docker run, `update_yaml_hermes` in `scripts/install-agents.py` used multiline `\s*` when matching `^mcp_servers:` and `# <<< locira-mcp <<<`, stripping the 2-space indentation of pre-existing sibling keys (`  dummy-existing:`).
- **Fix:** Tightened `update_yaml_hermes` whitespace matching to horizontal `[ \t]*` and `\r\n`-only trimming, verified immediately with a full passing 11-harness Docker run (`task-756`, exit `0`).
