#!/usr/bin/env python3
"""Configure an isolated single-agent Hermes environment inside a lab container."""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from typing import Any

import yaml

HERMES_HOME = Path("/home/labuser/.hermes")
PI_HOME = Path("/home/labuser/.pi/agent")
STATE_DIR = Path("/lab/state")
BRAIN_DIR = Path("/lab/brain")
LOCIRA_HOME = (BRAIN_DIR / "locira_home") if (BRAIN_DIR / "locira_home").is_dir() else (STATE_DIR / "locira_home")
WORKSPACE_DIR = (BRAIN_DIR / "workspace") if (BRAIN_DIR / "workspace").is_dir() else (STATE_DIR / "workspace")
HERMES_STOCK_DIR = BRAIN_DIR / "hermes_stock"
MODELS_DIR = Path("/opt/locira-models")
LOCIRA_BIN = "/usr/local/bin/locira"
PLUGIN_SRC = Path("/opt/locira/plugins/hermes/locira/__init__.py")
PI_PLUGIN_SRC = Path("/opt/locira/plugins/pi/locira.ts")


def map_reasoning_to_pi_thinking(reasoning: str) -> str:
    norm = (reasoning or "low").strip().lower()
    if norm == "none":
        return "off"
    if norm == "max":
        return "xhigh"
    if norm in ("off", "minimal", "low", "medium", "high", "xhigh"):
        return norm
    return "low"


def setup_pi_agent(
    *,
    arm: str,
    memory_backend: str,
    endpoint: str,
    model: str,
    reasoning: str,
    max_turns: int,
) -> bool:
    """Configure /home/labuser/.pi/agent for local LLM and optional Locira extension or MEMORY.md."""
    PI_HOME.mkdir(parents=True, exist_ok=True)
    mapped_thinking = map_reasoning_to_pi_thinking(reasoning)

    models_cfg = {
        "providers": {
            "local": {
                "baseUrl": endpoint,
                "api": "openai-completions",
                "apiKey": "local",
                "models": [
                    {
                        "id": model,
                        "name": model,
                        "contextWindow": 200000,
                        "maxTokens": 16384,
                        "reasoning": True,
                    }
                ],
            }
        }
    }
    (PI_HOME / "models.json").write_text(json.dumps(models_cfg, indent=2) + "\n", encoding="utf-8")

    settings_cfg = {
        "defaultProvider": "local",
        "defaultModel": model,
        "defaultThinkingLevel": mapped_thinking,
    }
    (PI_HOME / "settings.json").write_text(json.dumps(settings_cfg, indent=2) + "\n", encoding="utf-8")

    ext_dir = PI_HOME / "extensions"
    ext_dir.mkdir(parents=True, exist_ok=True)
    ext_dst = ext_dir / "locira.ts"
    if memory_backend == "locira":
        shutil.copy2(PI_PLUGIN_SRC, ext_dst)
    elif ext_dst.exists() or ext_dst.is_symlink():
        ext_dst.unlink()

    pi_mem_link = PI_HOME / "MEMORY.md"
    persistent_stock = False
    if memory_backend == "hermes-stock":
        if HERMES_STOCK_DIR.is_dir():
            persistent_stock = True
            mem_dir = HERMES_STOCK_DIR / "memories"
            mem_dir.mkdir(parents=True, exist_ok=True)
            target_mem = mem_dir / "MEMORY.md"
            if not target_mem.exists():
                target_mem.write_text("# Engineering Memory & Pitfalls\n", encoding="utf-8")
            if pi_mem_link.is_symlink():
                if pi_mem_link.resolve() != target_mem.resolve():
                    pi_mem_link.unlink()
                    pi_mem_link.symlink_to(target_mem)
            else:
                if pi_mem_link.exists():
                    pi_mem_link.unlink()
                pi_mem_link.symlink_to(target_mem)
        else:
            if pi_mem_link.is_symlink():
                pi_mem_link.unlink()
            if not pi_mem_link.exists():
                pi_mem_link.write_text("# Engineering Memory & Pitfalls\n", encoding="utf-8")
    else:
        if pi_mem_link.is_symlink() or pi_mem_link.exists():
            pi_mem_link.unlink()

    return persistent_stock


def build_hermes_config(
    *,
    arm: str,
    memory_backend: str,
    endpoint: str,
    model: str,
    reasoning: str,
    web_enabled: bool,
    sync_turns: bool,
    read_only: bool = False,
    max_turns: int = 60,
) -> dict[str, Any]:
    disabled_toolsets = [
        "a2a",
        "browser",
        "clarify",
        "computer_use",
        "connections",
        "context_engine",
        "cronjob",
        "delegation",
        "discord",
        "discord_admin",
        "image_gen",
        "kanban",
        "session_search",
        "stt",
        "tts",
        "video",
        "video_gen",
        "vision",
        "x_search",
    ]
    cli_toolsets = ["file", "terminal", "todo"]
    if web_enabled:
        cli_toolsets.append("web")
    else:
        disabled_toolsets.append("web")

    skills_nudge = 999999
    if memory_backend == "locira":
        cli_toolsets.append("memory")
        memory_cfg: dict[str, Any] = {
            "memory_enabled": True,
            "user_profile_enabled": True,
            "prefetch_spill_enabled": False,
            "memory_char_limit": 10000,
            "user_char_limit": 20000,
            "nudge_interval": 20,
            "provider": "locira",
            "locira_home": str(LOCIRA_HOME),
            "locira_project_root": str(WORKSPACE_DIR),
            "locira_sync_turns": sync_turns,
            "locira_read_only": read_only,
        }
    elif memory_backend == "hermes-stock":
        cli_toolsets.extend(["memory", "skills"])
        skills_nudge = 15
        memory_cfg = {
            "memory_enabled": True,
            "user_profile_enabled": True,
            "memory_char_limit": 10000,
            "user_char_limit": 20000,
            "nudge_interval": 10,
        }
    else:
        disabled_toolsets.extend(["memory", "skills"])
        memory_cfg = {
            "memory_enabled": False,
            "user_profile_enabled": False,
        }

    cfg: dict[str, Any] = {
        "model": {
            "default": model,
            "provider": "custom",
            "base_url": endpoint,
            "context_length": 200000,
            "api_mode": "chat_completions",
        },
        "terminal": {
            "backend": "local",
            "cwd": ".",
            "timeout": 120,
        },
        "web": {
            "backend": "ddgs",
        },
        "tools": {
            "tool_search": {
                "enabled": "off",
            }
        },
        "tool_loop_guardrails": {
            "warnings_enabled": True,
            "hard_stop_enabled": False,
            "non_interactive_hard_stop_enabled": True,
            "warn_after": {
                "exact_failure": 2,
                "same_tool_failure": 3,
                "idempotent_no_progress": 2,
            },
            "hard_stop_after": {
                "exact_failure": 5,
                "same_tool_failure": 8,
                "idempotent_no_progress": 5,
            },
        },
        "compression": {
            "enabled": True,
            "checkpoint_required": False,
            "progress_notices": False,
            "threshold": 0.5,
        },
        "display": {
            "compact": False,
            "streaming": False,
            "personality": "technical",
            "in_app_tours": False,
            "in_app_tips": False,
        },
        "agent": {
            "max_turns": max_turns,
            "reasoning_effort": reasoning,
            "disabled_toolsets": sorted(set(disabled_toolsets)),
        },
        "memory": memory_cfg,
        "platform_toolsets": {
            "cli": cli_toolsets,
        },
        "skills": {
            "creation_nudge_interval": skills_nudge,
        },
        "auxiliary": {
            "compression": {
                "timeout": 180,
                "provider": "custom",
                "model": model,
                "base_url": endpoint,
                "reasoning_effort": "none",
            }
        },
        "onboarding": {
            "run": False,
            "seen": {
                "profile_build_offered": True,
                "busy_input_prompt": True,
                "tool_progress_prompt": True,
            },
        },
        "approvals": {
            "destructive_slash_confirm": False,
        },
        "telemetry": {
            "shared_metrics": {
                "enabled": False,
                "send": False,
            }
        },
    }

    if memory_backend == "locira" and not read_only:
        mcp_env = {"LOCIRA_HOME": str(LOCIRA_HOME)}
        if (MODELS_DIR / "manifest.json").exists():
            mcp_env["LOCIRA_MODELS_DIR"] = str(MODELS_DIR)
        cfg["mcp_servers"] = {
            "locira": {
                "command": LOCIRA_BIN,
                "args": ["mcp", "--auto-init", "--project", str(WORKSPACE_DIR)],
                "env": mcp_env,
            }
        }

    return cfg


def patch_toml_section(raw: str, section: str, updates: dict[str, str]) -> str:
    """Update key = value entries inside a TOML [section], creating keys if absent."""
    sec_re = re.compile(rf"(?ms)^\[{re.escape(section)}\][ \t]*\n(.*?)(?=^\[|\Z)")
    m = sec_re.search(raw)
    if not m:
        block_lines = [f"[{section}]"] + [f"{k} = {v}" for k, v in updates.items()]
        sep = "\n\n" if raw.strip() else ""
        return raw.rstrip() + sep + "\n".join(block_lines) + "\n"

    body = m.group(1)
    for key, val in updates.items():
        key_re = re.compile(rf"(?m)^{re.escape(key)}[ \t]*=.*$")
        if key_re.search(body):
            body = key_re.sub(f"{key} = {val}", body, count=1)
        else:
            if body and not body.endswith("\n"):
                body += "\n"
            body += f"{key} = {val}\n"

    header = f"[{section}]\n"
    return raw[: m.start()] + header + body + raw[m.end() :]


def locira_env() -> dict[str, str]:
    env = os.environ.copy()
    env["HOME"] = "/home/labuser"
    env["HERMES_HOME"] = str(HERMES_HOME)
    env["LOCIRA_HOME"] = str(LOCIRA_HOME)
    env["OPENAI_API_KEY"] = "local"
    if (MODELS_DIR / "manifest.json").exists():
        env["LOCIRA_MODELS_DIR"] = str(MODELS_DIR)
    return env


def run_locira(args: list[str], *, use_project: bool = True, check: bool = True) -> Any:
    cmd = [LOCIRA_BIN]
    if use_project:
        cmd.extend(["--project", str(WORKSPACE_DIR)])
    cmd.extend(["--json", *args])
    p = subprocess.run(cmd, env=locira_env(), capture_output=True, text=True, check=check)
    out = p.stdout.strip()
    if not out:
        return {}
    try:
        return json.loads(out)
    except json.JSONDecodeError:
        return {"raw": out, "stderr": p.stderr.strip()}


def ensure_locira_ui_running() -> dict[str, Any]:
    pid_file = STATE_DIR / "locira-ui.pid"
    if pid_file.exists():
        try:
            pid = int(pid_file.read_text(encoding="utf-8").strip())
            os.kill(pid, 0)
            with urllib.request.urlopen("http://127.0.0.1:8777/v1/viewer/stats", timeout=2) as r:
                if r.status == 200:
                    return {"running": True, "pid": pid, "already_running": True}
        except Exception:
            pass

    log_path = STATE_DIR / "locira-ui.log"
    log_f = log_path.open("a", encoding="utf-8")
    proc = subprocess.Popen(
        [
            LOCIRA_BIN,
            "ui",
            "--host",
            "0.0.0.0",
            "--port",
            "8777",
            "--project",
            str(WORKSPACE_DIR),
        ],
        env=locira_env(),
        stdout=log_f,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    pid_file.write_text(f"{proc.pid}\n", encoding="utf-8")

    healthy = False
    for _ in range(40):
        try:
            with urllib.request.urlopen("http://127.0.0.1:8777/", timeout=1) as r:
                if r.status == 200:
                    healthy = True
                    break
        except Exception:
            time.sleep(0.25)

    return {"running": healthy, "pid": proc.pid, "already_running": False}


def setup_locira_brain(
    *,
    endpoint: str,
    model: str,
    track_dir: Path,
    agent: str = "hermes",
    reasoning: str = "max",
) -> dict[str, Any]:
    LOCIRA_HOME.mkdir(parents=True, exist_ok=True)
    WORKSPACE_DIR.mkdir(parents=True, exist_ok=True)
    (WORKSPACE_DIR / "scratch").mkdir(parents=True, exist_ok=True)

    # Install native Hermes MemoryProvider plugin
    if PLUGIN_SRC.is_file():
        plugin_dst = HERMES_HOME / "plugins" / "locira" / "__init__.py"
        plugin_dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(PLUGIN_SRC, plugin_dst)

    track_meta = json.loads((track_dir / "track.json").read_text(encoding="utf-8"))
    track_id = track_meta.get("id", "lab")
    track_name = track_meta.get("name", track_id)

    if not (WORKSPACE_DIR / ".locira" / "memory.db").exists():
        run_locira(
            [
                "init",
                "--name",
                f"{track_id}-lab",
                "--summary",
                f"Autonomous self-improvement lab for {track_name}",
            ]
        )

    cfg_path = LOCIRA_HOME / "config.toml"
    init_toml = cfg_path.read_text(encoding="utf-8") if cfg_path.exists() else ""

    base_cfg_path = STATE_DIR / "base_config.toml"
    if base_cfg_path.is_file():
        proj_m = re.search(r"(?ms)^\[project\][ \t]*\n.*?(?=^\[|\Z)", init_toml)
        proj_block = proj_m.group(0).rstrip() + "\n\n" if proj_m else ""
        base_toml = re.sub(r"(?ms)^\[project\][ \t]*\n.*?(?=^\[|\Z)", "", base_cfg_path.read_text(encoding="utf-8"))
        raw_toml = proj_block + base_toml.lstrip()
    else:
        raw_toml = init_toml

    raw_toml = patch_toml_section(
        raw_toml,
        "runtime",
        {
            "ui_telemetry_url": '"http://127.0.0.1:8777/v1/telemetry/event"',
        },
    )
    raw_toml = patch_toml_section(
        raw_toml,
        "inference",
        {
            "provider": '"cpu_builtin"',
        },
    )
    raw_toml = patch_toml_section(
        raw_toml,
        "ambient",
        {
            "enabled": "false",
        },
    )
    if agent == "pi":
        mapped_thinking = map_reasoning_to_pi_thinking(reasoning)
        pi_bin = shutil.which("pi") or "/usr/local/bin/pi"
        attention_updates = {
            "enabled": "true",
            "default_autonomy": '"propose"',
            "executor": '"pi"',
            "executor_bin": json.dumps(pi_bin),
            "executor_model": json.dumps(f"local/{model}"),
            "executor_args": json.dumps(f"--thinking {mapped_thinking} --no-session --no-mcp"),
            "max_concurrent": "4",
            "idle_max_concurrent": "4",
            "ignore_quiet_hours": "true",
            "dispatch_timeout_secs": "1800",
            "desktop_notify": "false",
        }
    else:
        attention_updates = {
            "enabled": "true",
            "default_autonomy": '"propose"',
            "executor": '"hermes"',
            "executor_bin": '""',
            "executor_model": '""',
            "executor_args": '""',
            "hermes_profile": '""',
            "hermes_desktop": "false",
            "hermes_yolo": "true",
            "max_concurrent": "4",
            "idle_max_concurrent": "4",
            "ignore_quiet_hours": "true",
            "dispatch_timeout_secs": "1800",
            "desktop_notify": "false",
        }
    raw_toml = patch_toml_section(raw_toml, "attention", attention_updates)
    curiosity_updates = {
        "enabled": "true",
        "max_pokes_per_day": "9999",
        "idle_only": "false",
        "dream_in_sleep": "true",
        "self_model_enabled": "true",
        "autonomy": '"propose"',
    }
    if not base_cfg_path.is_file():
        curiosity_updates.update(
            {
                "proactivity": "0.65",
                "max_hop_depth": "8",
                "dream_in_sleep": "true",
                "base_temperament": '"curious"',
                "self_model_enabled": "true",
                "initial_research_trust": "0.65",
            }
        )
    raw_toml = patch_toml_section(raw_toml, "curiosity", curiosity_updates)

    sleep_updates = {
        "provider": '"openai_compatible"',
        "model": json.dumps(model),
        "api_base": json.dumps(endpoint),
        "api_key": '"local"',
    }
    if not base_cfg_path.is_file():
        sleep_updates.update(
            {
                "max_items_per_run": "200",
                "temperature": "0.3",
                "timeout_secs": "300",
            }
        )
    raw_toml = patch_toml_section(raw_toml, "sleep", sleep_updates)

    if not base_cfg_path.is_file():
        raw_toml = patch_toml_section(
            raw_toml,
            "rsi",
            {
                "enabled": "true",
                "auto_tune_recall_in_sleep": "true",
                "auto_apply_cpu_weights": "true",
            },
        )
    cfg_path.write_text(raw_toml, encoding="utf-8")

    # Sync project-level config too if present, preserving [project] identity (name/uid/stall_days)
    proj_cfg = WORKSPACE_DIR / ".locira" / "config.toml"
    if proj_cfg.exists():
        existing_proj = proj_cfg.read_text(encoding="utf-8")
        proj_m = re.search(r"(?ms)^\[project\][ \t]*\n.*?(?=^\[|\Z)", existing_proj)
        body_no_proj = re.sub(r"(?ms)^\[project\][ \t]*\n.*?(?=^\[|\Z)", "", raw_toml).lstrip()
        if proj_m:
            proj_cfg.write_text(proj_m.group(0).rstrip() + "\n\n" + body_no_proj, encoding="utf-8")
        else:
            proj_cfg.write_text(raw_toml, encoding="utf-8")

    seeded_count = 0

    ui_info = ensure_locira_ui_running()
    doc = run_locira(["doctor"], use_project=True)
    return {
        "onnx_active": bool(doc.get("inference", {}).get("onnx_active")),
        "models_ready": doc.get("inference", {}).get("models_ready", 0),
        "seeded_initial": seeded_count,
        "ui": ui_info,
    }


def link_hermes_stock_dirs() -> bool:
    if not HERMES_STOCK_DIR.is_dir():
        return False
    for sub in ("memories", "skills"):
        target = HERMES_STOCK_DIR / sub
        target.mkdir(parents=True, exist_ok=True)
        link_path = HERMES_HOME / sub
        if link_path.is_symlink():
            if link_path.resolve() == target.resolve():
                continue
            link_path.unlink()
        elif link_path.exists():
            shutil.rmtree(link_path, ignore_errors=True)
        link_path.symlink_to(target)
    return True


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--agent", choices=["hermes", "pi"], default="hermes")
    ap.add_argument("--arm", choices=["control", "locira"], required=True)
    ap.add_argument("--memory-backend", choices=["locira", "hermes-stock", "none"], default=None)
    ap.add_argument("--endpoint", default="http://host.docker.internal:8000/v1")
    ap.add_argument("--model", default="Inkling-2-Mini-IQ4R")
    ap.add_argument("--reasoning", default="max")
    ap.add_argument("--max-turns", type=int, default=60)
    ap.add_argument("--track-dir", default="/opt/track")
    args = ap.parse_args()

    memory_backend = args.memory_backend or ("locira" if args.arm == "locira" else "hermes-stock")

    HERMES_HOME.mkdir(parents=True, exist_ok=True)
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    (WORKSPACE_DIR / "scratch").mkdir(parents=True, exist_ok=True)

    persistent_stock = False
    if args.agent == "pi":
        persistent_stock = setup_pi_agent(
            arm=args.arm,
            memory_backend=memory_backend,
            endpoint=args.endpoint,
            model=args.model,
            reasoning=args.reasoning,
            max_turns=args.max_turns,
        )
    else:
        if memory_backend == "hermes-stock":
            persistent_stock = link_hermes_stock_dirs()

        env_lines = [
            "OPENAI_API_KEY=local",
            "WEB_TOOLS_DEBUG=0",
        ]
        if memory_backend == "locira":
            env_lines.append(f"LOCIRA_HOME={LOCIRA_HOME}")
            if (MODELS_DIR / "manifest.json").exists():
                env_lines.append(f"LOCIRA_MODELS_DIR={MODELS_DIR}")
        (HERMES_HOME / ".env").write_text("\n".join(env_lines) + "\n", encoding="utf-8")

        study_cfg = build_hermes_config(
            arm=args.arm,
            memory_backend=memory_backend,
            endpoint=args.endpoint,
            model=args.model,
            reasoning=args.reasoning,
            web_enabled=True,
            sync_turns=False,
            read_only=False,
            max_turns=args.max_turns,
        )
        exam_closed_cfg = build_hermes_config(
            arm=args.arm,
            memory_backend=memory_backend,
            endpoint=args.endpoint,
            model=args.model,
            reasoning=args.reasoning,
            web_enabled=False,
            sync_turns=False,
            read_only=False,
            max_turns=args.max_turns,
        )
        exam_open_cfg = build_hermes_config(
            arm=args.arm,
            memory_backend=memory_backend,
            endpoint=args.endpoint,
            model=args.model,
            reasoning=args.reasoning,
            web_enabled=True,
            sync_turns=False,
            read_only=False,
            max_turns=args.max_turns,
        )

        (HERMES_HOME / "config.yaml").write_text(yaml.safe_dump(study_cfg, sort_keys=False), encoding="utf-8")
        (HERMES_HOME / "config_study.yaml").write_text(yaml.safe_dump(study_cfg, sort_keys=False), encoding="utf-8")
        (HERMES_HOME / "config_exam_closed.yaml").write_text(
            yaml.safe_dump(exam_closed_cfg, sort_keys=False), encoding="utf-8"
        )
        (HERMES_HOME / "config_exam_open.yaml").write_text(
            yaml.safe_dump(exam_open_cfg, sort_keys=False), encoding="utf-8"
        )

    (STATE_DIR / "agent_meta.json").write_text(
        json.dumps(
            {
                "agent": args.agent,
                "arm": args.arm,
                "memory_backend": memory_backend,
                "endpoint": args.endpoint,
                "model": args.model,
                "reasoning": args.reasoning,
                "max_turns": args.max_turns,
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )

    locira_info: dict[str, Any] = {}
    if memory_backend == "locira":
        locira_info = setup_locira_brain(
            endpoint=args.endpoint,
            model=args.model,
            track_dir=Path(args.track_dir),
            agent=args.agent,
            reasoning=args.reasoning,
        )
        locira_info["persistent"] = (BRAIN_DIR / "locira_home").is_dir()

    out = {
        "ok": True,
        "agent": args.agent,
        "arm": args.arm,
        "memory_backend": memory_backend,
        "persistent_stock": persistent_stock,
        "endpoint": args.endpoint,
        "model": args.model,
        "reasoning": args.reasoning,
        "locira": locira_info,
    }
    print(json.dumps(out))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
