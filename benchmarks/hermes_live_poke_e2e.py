#!/usr/bin/env python3
"""
Isolated Real Hermes CLI Autonomous Poke Dispatch E2E Verification.

Runs an end-to-end unattended poke dispatch using `attention.executor = "hermes"`
(`hermes chat -Q --oneshot -q ...`) inside an isolated temporary HOME/HERMES_HOME/LOCIRA_HOME
(never touching ~/.hermes or ~/.locira):
  1. Installs Locira MCP into isolated HERMES_HOME via `scripts/install-agents.py --agents hermes`.
  2. Points isolated Hermes `config.yaml` at the live local OpenAI-compatible model endpoint.
  3. Initializes a Locira project, enables Proactive Curiosity, seeds a culinary curiosity question,
     and configures `executor = "hermes"` + `default_autonomy = "propose"`.
  4. Runs non-dry-run `locira poke dispatch --id <id>` which spawns `hermes chat -Q --oneshot`.
  5. Records execution status, MCP tool results (`discoveries`, resolved poke status, queued
     `discovery_share`), and wall latency into a scorecard + markdown report.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Dict


def main() -> int:
    ap = argparse.ArgumentParser(description="Real Hermes CLI unattended poke dispatch E2E")
    ap.add_argument("--bin", default="target/release/locira")
    ap.add_argument("--endpoint", default="http://127.0.0.1:8000/v1")
    ap.add_argument("--model", default="Qwen4-35B-A3B-Unbound")
    ap.add_argument("--models-dir", default=None)
    ap.add_argument("--no-onnx", action="store_true")
    ap.add_argument("--out", default="benchmarks/hermes_live_poke_scorecard.json")
    ap.add_argument("--md-out", default="benchmarks/HERMES_LIVE_POKE_RESULTS.md")
    args = ap.parse_args()

    if not shutil.which("hermes"):
        print("Error: hermes CLI not found in PATH", file=sys.stderr)
        return 2

    bin_path = str(Path(args.bin).resolve())
    install_agents_script = str(Path(__file__).resolve().parent.parent / "scripts" / "install-agents.py")

    with tempfile.TemporaryDirectory(prefix="locira_hermes_e2e_", ignore_cleanup_errors=True) as td:
        root = Path(td)
        locira_home = root / ".locira"
        hermes_home = root / ".hermes"
        proj_dir = root / "culinary_notes"
        locira_home.mkdir(parents=True, exist_ok=True)
        hermes_home.mkdir(parents=True, exist_ok=True)
        proj_dir.mkdir(parents=True, exist_ok=True)

        env = os.environ.copy()
        env["HOME"] = str(root)
        env["HERMES_HOME"] = str(hermes_home)
        env["LOCIRA_HOME"] = str(locira_home)
        env["OPENAI_API_KEY"] = "local"
        if args.no_onnx:
            env["LOCIRA_DISABLE_ONNX"] = "1"
            env.pop("LOCIRA_MODELS_DIR", None)
        else:
            mdir = Path(args.models_dir).expanduser() if args.models_dir else (Path.home() / ".locira" / "models")
            if (mdir / "manifest.json").exists():
                env["LOCIRA_MODELS_DIR"] = str(mdir)

        def cli_json(cargs: list[str], use_proj: bool = True) -> Any:
            cmd = [bin_path]
            if use_proj:
                cmd.extend(["--project", str(proj_dir)])
            cmd.extend(["--json", *cargs])
            p = subprocess.run(cmd, env=env, capture_output=True, text=True, check=True)
            out = p.stdout.strip()
            return json.loads(out) if out else {}

        # 1. Install Locira MCP into isolated HERMES_HOME & configure local custom model
        subprocess.run(
            [sys.executable, install_agents_script, "--agents", "hermes", "--home", str(root), "--bin", bin_path],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        hermes_cfg_path = hermes_home / "config.yaml"
        (hermes_home / ".env").write_text("OPENAI_API_KEY=local\n", encoding="utf-8")

        import yaml  # bundled in Hermes / system python environment

        hcfg = yaml.safe_load(hermes_cfg_path.read_text(encoding="utf-8")) or {}
        if not isinstance(hcfg, dict):
            hcfg = {}
        hcfg["model"] = {
            "default": args.model,
            "provider": "custom",
            "base_url": args.endpoint,
        }
        hcfg["tools"] = {
            "tool_search": {
                "enabled": "off",
            }
        }
        hcfg["agent"] = {
            "max_turns": 20,
            "reasoning_effort": "none",
            "disabled_toolsets": [
                "a2a",
                "browser",
                "code_execution",
                "computer_use",
                "connections",
                "context_engine",
                "discord_admin",
                "file",
                "image_gen",
                "kanban",
                "stt",
                "terminal",
                "video",
                "video_gen",
                "web",
                "x_search",
            ],
        }
        # Ensure LOCIRA_HOME & LOCIRA_MODELS_DIR propagate cleanly to locira mcp inside Hermes
        mcp_locira = hcfg.setdefault("mcp_servers", {}).setdefault("locira", {})
        mcp_env = mcp_locira.setdefault("env", {})
        mcp_env["LOCIRA_HOME"] = str(locira_home)
        if "LOCIRA_MODELS_DIR" in env:
            mcp_env["LOCIRA_MODELS_DIR"] = env["LOCIRA_MODELS_DIR"]
        hermes_cfg_path.write_text(yaml.safe_dump(hcfg, sort_keys=False), encoding="utf-8")

        # 2. Initialize isolated project & Locira curiosity settings
        doc = cli_json(["doctor"], use_proj=False)
        onnx_active = bool(doc.get("inference", {}).get("onnx_active"))

        cli_json(["init", "--name", "culinary-e2e", "--summary", "Cooking chemistry curiosity sandbox"])
        cli_json(["curiosity", "enable"])
        cli_json(["curiosity", "proactivity", "0.75"])
        cli_json([
            "curiosity",
            "seed",
            "Why do white miso and browned butter create stronger umami depth in roasted vegetables?",
            "--topic",
            "cooking/chemistry",
            "--permanent",
        ])

        cfg_path = locira_home / "config.toml"
        cfg_txt = cfg_path.read_text(encoding="utf-8")
        cfg_txt = re.sub(r'(?m)^default_autonomy\s*=.*$', 'default_autonomy = "propose"', cfg_txt)
        cfg_txt = re.sub(r'(?m)^executor\s*=.*$', 'executor = "hermes"', cfg_txt)
        cfg_path.write_text(cfg_txt, encoding="utf-8")

        cli_json(["poke", "scan"])
        open_pokes = cli_json(["poke", "list"])
        cur_poke = next((p for p in open_pokes if p.get("kind") == "curiosity_gap"), None)
        assert cur_poke is not None, open_pokes
        poke_id = int(cur_poke["id"])

        # 3. Real non-dry-run Hermes CLI poke dispatch
        t0 = time.perf_counter()
        dispatch_res = cli_json(["poke", "dispatch", "--id", str(poke_id)])
        dispatch_ms = (time.perf_counter() - t0) * 1000.0

        after_all = cli_json(["poke", "list", "--status", "all"])
        resolved_poke = next((p for p in after_all if p.get("id") == poke_id), {})
        share_poke = next((p for p in after_all if p.get("kind") == "discovery_share"), None)
        discoveries = cli_json(["curiosity", "discoveries"])

        checks = {
            "doctor_onnx_active_ok": onnx_active,
            "hermes_mcp_config_ok": "locira" in (hcfg.get("mcp_servers") or {}),
            "hermes_dispatch_launched_ok": bool(dispatch_res.get("launched")) and not dispatch_res.get("dry_run"),
            "hermes_process_exit_clean_ok": dispatch_res.get("error") is None,
            "hermes_command_shape_ok": "hermes chat -Q --oneshot -q" in str(dispatch_res.get("command_preview", "")),
            "hermes_saved_discovery_ok": len(discoveries) >= 1,
            "hermes_resolved_poke_done_ok": resolved_poke.get("status") == "done",
        }
        scorecard: Dict[str, Any] = {
            "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "model": args.model,
            "endpoint": args.endpoint,
            "onnx_active": onnx_active,
            "dispatch_ms": round(dispatch_ms, 1),
            "dispatch_result": dispatch_res,
            "resolved_poke_status": resolved_poke.get("status"),
            "resolved_poke": resolved_poke,
            "discoveries": discoveries,
            "share_poke": share_poke,
            "checks": checks,
            "passed": all(checks.values()),
        }
        Path(args.out).write_text(json.dumps(scorecard, indent=2) + "\n", encoding="utf-8")
        md = [
            "# Locira Real Hermes CLI Autonomous Poke Dispatch E2E",
            "",
            f"- **Timestamp:** `{scorecard['timestamp_utc']}`",
            f"- **Model:** `{args.model}` (`{args.endpoint}`)",
            f"- **ONNX Active:** `{onnx_active}`",
            f"- **Dispatch Wall Time:** `{scorecard['dispatch_ms']} ms`",
            f"- **Overall Passed:** `{scorecard['passed']}` (`{sum(checks.values())}/{len(checks)}`)",
            "",
            "| Check | Result |",
            "| :--- | :---: |",
            *[f"| `{k}` | `{v}` |" for k, v in checks.items()],
            "",
            f"- **Command Preview:** `{dispatch_res.get('command_preview', '')}`",
            f"- **Resolved Poke Status:** `{resolved_poke.get('status')}`",
            f"- **Discoveries Count:** `{len(discoveries)}`",
        ]
        Path(args.md_out).write_text("\n".join(md) + "\n", encoding="utf-8")
        print(json.dumps(scorecard, indent=2))
        return 0 if scorecard["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
