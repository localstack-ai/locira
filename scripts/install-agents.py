#!/usr/bin/env python3
"""
Locira Multi-Agent MCP Auto-Installer.

Configures standard AI coding agents and IDEs to use Locira's dual-brain
memory (`<locira> mcp --auto-init`), creating timestamped backups before modifying
existing config files and preserving all existing MCP servers.
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import shutil
import sys
from pathlib import Path
from typing import Any

try:
    import tomllib  # Python 3.11+
except ImportError:  # pragma: no cover
    tomllib = None  # type: ignore

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_DIR = SCRIPT_DIR.parent
MANAGED_START = "# >>> locira-mcp >>>"
MANAGED_END = "# <<< locira-mcp <<<"
HOOK_SUPPORTED_AGENTS = ("claude-code", "gemini-cli")
HEADLESS_EXECUTOR_BINS = {
    "claude-code": "claude",
    "codex": "codex",
    "gemini-cli": "gemini",
    "opencode": "opencode",
    "pi": "pi",
    "hermes": "hermes",
    "antigravity": "agy",
}


def default_bin_path() -> str:
    release_bin = REPO_DIR / "target" / "release" / "locira"
    if release_bin.exists():
        return str(release_bin)
    found = shutil.which("locira")
    return found or str(release_bin)


def agent_catalog(home: Path) -> list[dict[str, Any]]:
    return [
        {
            "id": "claude-code",
            "name": "Claude Code",
            "format": "json_mcpServers",
            "config": home / ".claude.json",
            "detect": [home / ".claude.json", home / ".claude", shutil.which("claude") is not None],
        },
        {
            "id": "claude-desktop",
            "name": "Claude Desktop",
            "format": "json_mcpServers",
            "config": home / ".config" / "Claude" / "claude_desktop_config.json",
            "detect": [home / ".config" / "Claude"],
        },
        {
            "id": "cursor",
            "name": "Cursor",
            "format": "json_mcpServers",
            "config": home / ".cursor" / "mcp.json",
            "detect": [home / ".cursor", shutil.which("cursor") is not None],
        },
        {
            "id": "windsurf",
            "name": "Windsurf",
            "format": "json_mcpServers",
            "config": home / ".codeium" / "windsurf" / "mcp_config.json",
            "detect": [home / ".codeium" / "windsurf", shutil.which("windsurf") is not None],
        },
        {
            "id": "codex",
            "name": "Codex CLI",
            "format": "toml_mcp_servers",
            "config": home / ".codex" / "config.toml",
            "detect": [home / ".codex", shutil.which("codex") is not None],
        },
        {
            "id": "gemini-cli",
            "name": "Gemini CLI",
            "format": "json_mcpServers",
            "config": home / ".gemini" / "settings.json",
            "detect": [home / ".gemini" / "settings.json", shutil.which("gemini") is not None],
        },
        {
            "id": "antigravity",
            "name": "Antigravity (AGY)",
            "format": "json_mcpServers",
            "config": home / ".gemini" / "antigravity" / "mcp_config.json",
            "detect": [home / ".gemini" / "antigravity"],
        },
        {
            "id": "opencode",
            "name": "OpenCode",
            "format": "json_opencode",
            "config": home / ".config" / "opencode" / "opencode.json",
            "detect": [home / ".config" / "opencode", shutil.which("opencode") is not None],
        },
        {
            "id": "pi",
            "name": "Pi Coding Agent",
            "format": "json_mcpServers",
            "config": home / ".pi" / "agent" / "mcp.json",
            "detect": [home / ".pi", home / ".pi" / "agent", shutil.which("pi") is not None],
        },
        {
            "id": "vscode",
            "name": "VS Code",
            "format": "json_vscode",
            "config": home / ".config" / "Code" / "User" / "mcp.json",
            "detect": [home / ".config" / "Code", shutil.which("code") is not None],
        },
        {
            "id": "hermes",
            "name": "Hermes Agent",
            "format": "yaml_hermes",
            "config": home / ".hermes" / "config.yaml",
            "detect": [home / ".hermes", shutil.which("hermes") is not None],
        },
    ]


def is_agent_detected(agent: dict[str, Any]) -> bool:
    for item in agent["detect"]:
        if isinstance(item, bool):
            if item:
                return True
        elif isinstance(item, Path) and item.exists():
            return True
    return False


def is_locira_installed(agent: dict[str, Any]) -> bool:
    cfg_path: Path = agent["config"]
    if not cfg_path.exists():
        return False
    raw = cfg_path.read_text(encoding="utf-8", errors="replace")
    fmt = agent["format"]
    try:
        if fmt == "json_mcpServers":
            return "locira" in (json.loads(raw).get("mcpServers") or {})
        if fmt == "json_opencode":
            return "locira" in (json.loads(raw).get("mcp") or {})
        if fmt == "json_vscode":
            return "locira" in (json.loads(raw).get("servers") or {})
        if fmt == "toml_mcp_servers":
            if tomllib:
                return "locira" in (tomllib.loads(raw).get("mcp_servers") or {})
            return "[mcp_servers.locira]" in raw
        if fmt == "yaml_hermes":
            return bool(re.search(r"^\s+locira:\s*$", raw, flags=re.MULTILINE))
    except Exception:
        return False
    return False


def hook_config_path(agent_id: str, home: Path) -> Path | None:
    if agent_id == "claude-code":
        return home / ".claude" / "settings.json"
    if agent_id == "gemini-cli":
        return home / ".gemini" / "settings.json"
    return None


def _is_locira_hook_entry(entry: Any) -> bool:
    if not isinstance(entry, dict):
        return False
    hooks_list = entry.get("hooks")
    if isinstance(hooks_list, list):
        for h in hooks_list:
            if isinstance(h, dict):
                cmd = str(h.get("command") or "").lower()
                if "locira" in cmd and "poke prompt" in cmd:
                    return True
    cmd = str(entry.get("command") or "").lower()
    return ("locira" in cmd) and ("poke prompt" in cmd)


def is_hook_installed(agent_id: str, home: Path) -> bool:
    path = hook_config_path(agent_id, home)
    if path is None or not path.exists():
        return False
    try:
        data = load_json_dict(path)
        hooks = data.get("hooks")
        if not isinstance(hooks, dict):
            return False
        ss = hooks.get("SessionStart")
        if not isinstance(ss, list):
            return False
        return any(_is_locira_hook_entry(e) for e in ss)
    except Exception:
        return False


def apply_session_hook(
    agent_id: str,
    bin_path: str,
    home: Path,
    uninstall: bool = False,
    dry_run: bool = False,
) -> tuple[str, str]:
    path = hook_config_path(agent_id, home)
    if path is None:
        return ("skipped", "hooks not supported for this agent")
    if uninstall and not path.exists():
        return ("skipped", "settings absent")

    data = load_json_dict(path) if path.exists() else {}
    hooks = data.get("hooks")
    if not isinstance(hooks, dict):
        hooks = {}
        if not uninstall:
            data["hooks"] = hooks
    ss = hooks.get("SessionStart")
    if not isinstance(ss, list):
        ss = []

    kept = [e for e in ss if not _is_locira_hook_entry(e)]
    hook_cmd = f'"{bin_path}" poke prompt --quiet'
    if uninstall:
        if len(kept) == len(ss):
            return ("skipped", "hook not present")
        hooks["SessionStart"] = kept
        action_lbl = "hook-removed"
    else:
        entry = {"hooks": [{"type": "command", "command": hook_cmd}]}
        if len(kept) != len(ss):
            # Refresh command in place cleanly
            hooks["SessionStart"] = kept + [entry]
            action_lbl = "hook-updated"
        else:
            hooks["SessionStart"] = kept + [entry]
            action_lbl = "hook-installed"
        data["hooks"] = hooks

    if dry_run:
        return (f"dry-run:{action_lbl}", str(path))

    bak = backup_file(path)
    write_atomic(path, json.dumps(data, indent=2) + "\n")
    msg = str(path) + (f" (backup: {bak.name})" if bak else "")
    return (action_lbl, msg)


def backup_file(path: Path) -> Path | None:
    if not path.exists():
        return None
    ts = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    bak = path.with_name(f"{path.name}.bak.{ts}")
    shutil.copy2(path, bak)
    return bak


def write_atomic(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f"{path.name}.tmp")
    tmp.write_text(content, encoding="utf-8")
    tmp.replace(path)


def strip_jsonc_comments(text: str) -> str:
    # Minimal trailing-comma / line-comment strip if JSON fails raw parse
    out_lines = [ln for ln in text.splitlines() if not ln.lstrip().startswith("//")]
    return re.sub(r",(\s*[}\]])", r"\1", "\n".join(out_lines))


def load_json_dict(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {}
    raw = path.read_text(encoding="utf-8").strip()
    if not raw:
        return {}
    try:
        obj = json.loads(raw)
    except json.JSONDecodeError:
        obj = json.loads(strip_jsonc_comments(raw))
    if not isinstance(obj, dict):
        raise ValueError(f"Expected JSON object in {path}")
    return obj


def update_toml(raw: str, bin_path: str, install: bool) -> str:
    # Remove any prior managed block
    cleaned = re.sub(
        rf"(?ms)^{re.escape(MANAGED_START)}.*?^{re.escape(MANAGED_END)}\s*",
        "",
        raw,
    )
    # Remove any unmanaged [mcp_servers.locira] section
    cleaned = re.sub(
        r"(?ms)^\[mcp_servers\.locira\]\s*(?:^(?!\[).*$\n?)*",
        "",
        cleaned,
    ).rstrip()

    if install:
        escaped_bin = bin_path.replace("\\", "\\\\").replace('"', '\\"')
        block = (
            f"{MANAGED_START}\n"
            f"[mcp_servers.locira]\n"
            f'command = "{escaped_bin}"\n'
            f'args = ["mcp", "--auto-init"]\n'
            f"{MANAGED_END}\n"
        )
        new_text = (cleaned + "\n\n" + block) if cleaned else block
    else:
        new_text = (cleaned + "\n") if cleaned else ""

    if tomllib and new_text.strip():
        tomllib.loads(new_text)
    return new_text


def update_yaml_hermes(raw: str, bin_path: str, install: bool) -> str:
    # Remove prior managed MCP block cleanly without consuming next-line indentation
    cleaned = re.sub(
        rf"(?ms)^[ \t]*{re.escape(MANAGED_START)}.*?^[ \t]*{re.escape(MANAGED_END)}[ \t]*\n?",
        "",
        raw,
    )
    # Remove any unmanaged `  locira:` child block under mcp_servers
    cleaned = re.sub(
        r"(?ms)^  locira:[ \t]*\n(?:^    .*$\n?)*",
        "",
        cleaned,
    )
    # Remove prior locira-managed memory.provider line
    cleaned = re.sub(
        r"(?m)^[ \t]+provider:[ \t]*\"?locira\"?[ \t]*# locira-managed-memory-provider[ \t]*\n?",
        "",
        cleaned,
    )

    if not install:
        return cleaned

    escaped_bin = bin_path.replace("\\", "\\\\").replace('"', '\\"')
    block = (
        f"  {MANAGED_START}\n"
        f"  locira:\n"
        f'    command: "{escaped_bin}"\n'
        f"    args:\n"
        f'      - "mcp"\n'
        f'      - "--auto-init"\n'
        f"  {MANAGED_END}\n"
    )

    # Case 1: `mcp_servers: {}` on a single line
    if re.search(r"^mcp_servers:[ \t]*\{[ \t]*\}[ \t]*$", cleaned, flags=re.MULTILINE):
        out = re.sub(
            r"^mcp_servers:[ \t]*\{[ \t]*\}[ \t]*$",
            "mcp_servers:\n" + block.rstrip("\n"),
            cleaned,
            count=1,
            flags=re.MULTILINE,
        ) + "\n"
    else:
        # Case 2: Existing `mcp_servers:` section header
        m = re.search(r"^mcp_servers:[ \t]*(?:#.*)?$", cleaned, flags=re.MULTILINE)
        if m:
            insert_pos = m.end()
            prefix = cleaned[:insert_pos].rstrip("\r\n") + "\n"
            suffix = cleaned[insert_pos:].lstrip("\r\n")
            out = prefix + block + suffix
        else:
            # Case 3: No mcp_servers key yet
            base = cleaned.rstrip()
            header = "mcp_servers:\n" + block
            out = (base + "\n\n" + header) if base else header

    # Ensure Hermes memory.provider = "locira"
    mem_hdr = re.search(r"^memory:[ \t]*(?:#.*)?$", out, flags=re.MULTILINE)
    if mem_hdr:
        sec_start = mem_hdr.end()
        next_top = re.search(r"^[A-Za-z0-9_.-]+:", out[sec_start:], flags=re.MULTILINE)
        sec_end = sec_start + next_top.start() if next_top else len(out)
        sec_body = out[sec_start:sec_end]
        prov_match = re.search(r"^[ \t]+provider:[ \t]*.*$", sec_body, flags=re.MULTILINE)
        if prov_match:
            new_sec = (
                sec_body[: prov_match.start()]
                + '  provider: "locira"  # locira-managed-memory-provider'
                + sec_body[prov_match.end() :]
            )
            out = out[:sec_start] + new_sec + out[sec_end:]
        else:
            prefix = out[:sec_start].rstrip("\r\n") + "\n"
            suffix = out[sec_start:].lstrip("\r\n")
            out = prefix + '  provider: "locira"  # locira-managed-memory-provider\n' + suffix
    else:
        base = out.rstrip()
        mem_block = 'memory:\n  provider: "locira"  # locira-managed-memory-provider\n'
        out = (base + "\n\n" + mem_block) if base else mem_block

    return out


def check_pi_mcp_extension(home: Path) -> bool:
    """Return True if Pi settings.json references an MCP extension such as pi-mcp-adapter."""
    for candidate in (home / ".pi" / "agent" / "settings.json", home / ".pi" / "settings.json"):
        if not candidate.exists():
            continue
        try:
            raw = candidate.read_text(encoding="utf-8", errors="replace").lower()
            if "mcp" in raw:
                return True
        except Exception:
            pass
    return False


def sync_hermes_memory_plugin(home: Path, uninstall: bool, dry_run: bool) -> str | None:
    src = REPO_DIR / "plugins" / "hermes" / "locira" / "__init__.py"
    dst_dir = home / ".hermes" / "plugins" / "locira"
    dst = dst_dir / "__init__.py"
    if uninstall:
        if dst_dir.exists():
            if not dry_run:
                shutil.rmtree(dst_dir, ignore_errors=True)
            return f"plugin removed ({dst_dir})"
        return None
    if not src.exists():
        return None
    if not dry_run:
        dst_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
    return f"plugin synced ({dst})"


def apply_agent(agent: dict[str, Any], bin_path: str, uninstall: bool, dry_run: bool) -> tuple[str, str]:
    path: Path = agent["config"]
    fmt: str = agent["format"]

    if fmt in ("json_mcpServers", "json_opencode", "json_vscode"):
        if uninstall and not path.exists():
            return ("skipped", "config absent")
        data = load_json_dict(path)
        if fmt == "json_mcpServers":
            root_key = "mcpServers"
            entry = {"command": bin_path, "args": ["mcp", "--auto-init"]}
        elif fmt == "json_opencode":
            root_key = "mcp"
            entry = {"type": "local", "command": [bin_path, "mcp", "--auto-init"], "enabled": True}
        else:
            root_key = "servers"
            entry = {"type": "stdio", "command": bin_path, "args": ["mcp", "--auto-init"]}

        if uninstall:
            container = data.get(root_key)
            if not isinstance(container, dict) or "locira" not in container:
                return ("skipped", "locira entry not present")
            del container["locira"]
            new_content = json.dumps(data, indent=2) + "\n"
            action_lbl = "removed"
        else:
            container = data.get(root_key)
            if not isinstance(container, dict):
                container = {}
                data[root_key] = container
            container["locira"] = entry
            new_content = json.dumps(data, indent=2) + "\n"
            action_lbl = "installed"
    elif fmt == "toml_mcp_servers":
        if uninstall and not path.exists():
            return ("skipped", "config absent")
        raw = path.read_text(encoding="utf-8") if path.exists() else ""
        new_content = update_toml(raw, bin_path, install=not uninstall)
        if new_content == raw:
            return ("skipped", "already clean" if uninstall else "already up-to-date")
        action_lbl = "removed" if uninstall else "installed"
    elif fmt == "yaml_hermes":
        if uninstall and not path.exists():
            plug_note = sync_hermes_memory_plugin(path.parent.parent, uninstall=True, dry_run=dry_run)
            return ("skipped", plug_note or "config absent")
        raw = path.read_text(encoding="utf-8") if path.exists() else ""
        new_content = update_yaml_hermes(raw, bin_path, install=not uninstall)
        plug_note = sync_hermes_memory_plugin(path.parent.parent, uninstall=uninstall, dry_run=dry_run)
        if new_content == raw and not plug_note:
            return ("skipped", "already clean" if uninstall else "already up-to-date")
        action_lbl = "removed" if uninstall else "installed"
    else:
        raise ValueError(f"Unknown config format {fmt}")

    if dry_run:
        return (f"dry-run:{action_lbl}", str(path))

    if new_content != (path.read_text(encoding="utf-8") if path.exists() else ""):
        bak = backup_file(path)
        write_atomic(path, new_content)
        msg = str(path) + (f" (backup: {bak.name})" if bak else "")
    else:
        msg = str(path)
    if fmt == "yaml_hermes" and locals().get("plug_note"):
        msg = f"{msg}; {plug_note}"
    if agent["id"] == "pi" and not uninstall and not check_pi_mcp_extension(path.parents[2]):
        msg = f"{msg}; hint: run 'pi install npm:pi-mcp-adapter' to enable MCP loading in Pi"
    return (action_lbl, msg)


def interactive_select(catalog: list[dict[str, Any]], uninstall: bool) -> list[dict[str, Any]]:
    print("\n=== Locira Multi-Agent MCP Installer ===")
    print("Detected / supported AI coding agents:\n")
    default_indices: list[int] = []
    for idx, ag in enumerate(catalog, start=1):
        det = is_agent_detected(ag)
        inst = is_locira_installed(ag)
        tags = []
        if det:
            tags.append("DETECTED")
        if inst:
            tags.append("INSTALLED")
        tag_str = f" [{' | '.join(tags)}]" if tags else ""
        print(f"  {idx:2d}. {ag['name']:<20} ({ag['id']}) -> {ag['config']}{tag_str}")
        if (uninstall and inst) or (not uninstall and det):
            default_indices.append(idx)

    default_str = ",".join(str(i) for i in default_indices) if default_indices else "none"
    verb = "uninstall from" if uninstall else "install into"
    print(f"\nEnter numbers to {verb} (comma-separated), 'all', 'detected', or Enter for [{default_str}]:")
    choice = input("> ").strip().lower()
    if choice in ("q", "quit", "exit", "none"):
        return []
    if choice == "all":
        return list(catalog)
    if choice == "detected":
        return [ag for ag in catalog if is_agent_detected(ag)]
    if choice == "":
        return [catalog[i - 1] for i in default_indices]

    selected: list[dict[str, Any]] = []
    by_id = {ag["id"]: ag for ag in catalog}
    for tok in choice.split(","):
        tok = tok.strip()
        if not tok:
            continue
        if tok.isdigit() and 1 <= int(tok) <= len(catalog):
            ag = catalog[int(tok) - 1]
            if ag not in selected:
                selected.append(ag)
        elif tok in by_id and by_id[tok] not in selected:
            selected.append(by_id[tok])
    return selected


def main() -> int:
    parser = argparse.ArgumentParser(description="Install Locira MCP memory into standard AI agents & IDEs")
    parser.add_argument("--list", action="store_true", help="List supported agents and detection/install status")
    parser.add_argument("--agents", default=None, help="Comma-separated list of agent IDs (e.g. claude-code,cursor,codex)")
    parser.add_argument("--detected", action="store_true", help="Automatically target all detected agents on this machine")
    parser.add_argument("--all", action="store_true", help="Target all 11 supported agents")
    parser.add_argument("--uninstall", action="store_true", help="Remove Locira MCP entries cleanly")
    parser.add_argument("--hooks", action="store_true", help="Also install/remove SessionStart Attention Poke hooks where supported")
    parser.add_argument("--dry-run", action="store_true", help="Preview changes without writing files")
    parser.add_argument("--bin", default=None, help="Path to locira binary")
    parser.add_argument("--home", default=None, help="Override $HOME directory (for isolated testing)")
    args = parser.parse_args()

    home = Path(args.home).expanduser() if args.home else Path.home()
    bin_path = args.bin or default_bin_path()
    catalog = agent_catalog(home)

    if args.list:
        for ag in catalog:
            det = "detected" if is_agent_detected(ag) else "not-found"
            inst = "installed" if is_locira_installed(ag) else "not-installed"
            print(f"{ag['id']:<16} {ag['name']:<20} [{det:<9} | {inst:<13}] {ag['config']}")
        return 0

    if args.agents:
        wanted = [t.strip() for t in args.agents.split(",") if t.strip()]
        by_id = {ag["id"]: ag for ag in catalog}
        unknown = [w for w in wanted if w not in by_id]
        if unknown:
            print(f"ERROR: Unknown agent IDs: {', '.join(unknown)}", file=sys.stderr)
            print("Valid IDs:", ", ".join(by_id.keys()), file=sys.stderr)
            return 2
        targets = [by_id[w] for w in wanted]
    elif args.all:
        targets = list(catalog)
    elif args.detected:
        targets = [ag for ag in catalog if is_agent_detected(ag) or (args.uninstall and is_locira_installed(ag))]
    else:
        if not sys.stdin.isatty():
            targets = [ag for ag in catalog if is_agent_detected(ag)]
        else:
            targets = interactive_select(catalog, args.uninstall)

    if not targets:
        print("No agents selected.")
        return 0

    print(f"Using Locira binary: {bin_path}")
    for ag in targets:
        status, detail = apply_agent(ag, bin_path, args.uninstall, args.dry_run)
        print(f"  [{status:<17}] {ag['name']:<20} -> {detail}")
        if args.hooks and ag["id"] in HOOK_SUPPORTED_AGENTS:
            h_status, h_detail = apply_session_hook(ag["id"], bin_path, home, args.uninstall, args.dry_run)
            print(f"  [{h_status:<17}] {ag['name']:<20} (SessionStart hook) -> {h_detail}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
