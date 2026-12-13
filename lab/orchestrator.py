#!/usr/bin/env python3
"""Host orchestrator running side-by-side sandboxed Hermes containers (Locira vs. Opponent)."""
from __future__ import annotations

import argparse
import concurrent.futures
import errno
import json
import os
import re
import signal
import subprocess
import sys
import threading
import time
import urllib.request
from pathlib import Path
from typing import Any

from dashboard import render_dashboard_html, start_dashboard_server

LAB_DIR = Path(__file__).resolve().parent
REPO_DIR = LAB_DIR.parent
RUNS_DIR = LAB_DIR / "runs"
BRAINS_DIR = LAB_DIR / "brains"


def utc_now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def next_run_number() -> int:
    max_num = 0
    if RUNS_DIR.is_dir():
        for rd in RUNS_DIR.iterdir():
            if not rd.is_dir() or rd.name.startswith("."):
                continue
            sf = rd / "state.json"
            if sf.is_file():
                try:
                    st = json.loads(sf.read_text(encoding="utf-8"))
                    max_num = max(max_num, int(st.get("run_number", 0)))
                except Exception:
                    pass
                max_num = max(max_num, 1)
    return max_num + 1


def docker_exec_json(
    container: str,
    worker_args: list[str],
    *,
    stdin_obj: Any = None,
    timeout: int = 900,
) -> dict[str, Any]:
    cmd = ["docker", "exec"]
    if stdin_obj is not None:
        cmd.append("-i")
    cmd.extend([container, "python3", "/opt/lab/worker.py", *worker_args])
    p = subprocess.run(
        cmd,
        input=json.dumps(stdin_obj) if stdin_obj is not None else None,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if p.returncode != 0:
        raise RuntimeError(
            f"docker exec {' '.join(worker_args)} on {container} failed ({p.returncode}): "
            f"{p.stderr.strip() or p.stdout.strip()}"
        )
    lines = [ln for ln in p.stdout.strip().splitlines() if ln.strip()]
    if not lines:
        raise RuntimeError(f"Empty JSON output from {container} for {worker_args}")
    return json.loads(lines[-1])


def summarize_exam(task_results: list[dict[str, Any]]) -> dict[str, Any]:
    total = len(task_results)
    passed = sum(1 for r in task_results if r.get("passed"))
    compiled = sum(1 for r in task_results if r.get("compile_ok"))
    by_tier: dict[str, dict[str, int]] = {}
    in_tok = 0
    out_tok = 0
    cache_tok = 0
    reason_tok = 0
    tot_tok = 0
    turns = 0
    tool_calls = 0
    elapsed_s = 0.0
    llm_dur_s = 0.0
    peak_tps = 0.0
    for r in task_results:
        tk = str(r.get("tier", 1))
        entry = by_tier.setdefault(tk, {"passed": 0, "total": 0})
        entry["total"] += 1
        if r.get("passed"):
            entry["passed"] += 1
        in_tok += int(r.get("input_tokens", 0))
        out_tok += int(r.get("output_tokens", 0))
        cache_tok += int(r.get("cache_read_tokens", 0))
        reason_tok += int(r.get("reasoning_tokens", 0))
        tot_tok += int(r.get("total_tokens", 0))
        turns += int(r.get("turns", 0))
        tool_calls += int(r.get("tool_calls", 0))
        elapsed_s += float(r.get("elapsed_s", 0.0))
        llm_dur_s += float(r.get("llm_duration_s", r.get("elapsed_s", 0.0)))
        peak_tps = max(peak_tps, float(r.get("output_tps", 0.0)))

    avg_tps = round(out_tok / max(0.01, llm_dur_s), 1) if out_tok > 0 else 0.0
    return {
        "passed": passed,
        "compiled": compiled,
        "total": total,
        "pass_rate": round((passed / total) * 100.0, 1) if total else 0.0,
        "by_tier": by_tier,
        "input_tokens": in_tok,
        "output_tokens": out_tok,
        "cache_read_tokens": cache_tok,
        "reasoning_tokens": reason_tok,
        "total_tokens": tot_tok,
        "avg_tokens_per_task": round(tot_tok / total, 1) if total else 0.0,
        "total_turns": turns,
        "avg_turns": round(turns / total, 2) if total else 0.0,
        "total_tool_calls": tool_calls,
        "avg_tool_calls": round(tool_calls / total, 2) if total else 0.0,
        "total_elapsed_s": round(elapsed_s, 2),
        "avg_elapsed_s": round(elapsed_s / total, 2) if total else 0.0,
        "avg_output_tps": avg_tps,
        "peak_output_tps": round(peak_tps, 1),
        "tasks": task_results,
    }


def compute_h2h(loc: dict[str, Any], ctl: dict[str, Any], *, skip_control: bool = False) -> dict[str, Any]:
    loc_tasks = {t["task_id"]: t for t in (loc.get("tasks") or [])}
    if skip_control:
        loc_wins = sum(1 for t in loc_tasks.values() if t.get("passed"))
        return {
            "winner": "locira",
            "winner_reason": "Locira-only run (control skipped)",
            "delta_pp": 0.0,
            "delta_turns": 0.0,
            "delta_tokens": 0,
            "delta_tps": 0.0,
            "task_record": {
                "locira_wins": loc_wins,
                "control_wins": 0,
                "both_pass": 0,
                "both_fail": 0,
                "ties": 0,
            },
            "per_task_winner": {tid: ("locira" if t.get("passed") else "tie") for tid, t in loc_tasks.items()},
        }
    ctl_tasks = {t["task_id"]: t for t in (ctl.get("tasks") or [])}
    loc_wins = 0
    ctl_wins = 0
    both_pass = 0
    both_fail = 0
    ties = 0
    per_task: dict[str, str] = {}

    for tid in loc_tasks:
        lt = loc_tasks.get(tid) or {}
        ct = ctl_tasks.get(tid) or {}
        lp, cp = bool(lt.get("passed")), bool(ct.get("passed"))
        if lp and not cp:
            loc_wins += 1
            per_task[tid] = "locira"
        elif cp and not lp:
            ctl_wins += 1
            per_task[tid] = "control"
        else:
            if lp:
                both_pass += 1
            else:
                both_fail += 1
            ties += 1
            per_task[tid] = "tie"

    delta_pp = round(float(loc.get("pass_rate", 0.0)) - float(ctl.get("pass_rate", 0.0)), 1)
    delta_turns = round(float(loc.get("avg_turns", 0.0)) - float(ctl.get("avg_turns", 0.0)), 2)
    delta_tokens = int(loc.get("total_tokens", 0)) - int(ctl.get("total_tokens", 0))
    delta_tps = round(float(loc.get("avg_output_tps", 0.0)) - float(ctl.get("avg_output_tps", 0.0)), 1)

    if delta_pp > 0:
        winner, reason = "locira", f"+{delta_pp:.1f} pp higher pass rate"
    elif delta_pp < 0:
        winner, reason = "control", f"+{abs(delta_pp):.1f} pp higher pass rate"
    elif int(loc.get("compiled", 0)) != int(ctl.get("compiled", 0)):
        if int(loc.get("compiled", 0)) > int(ctl.get("compiled", 0)):
            winner = "locira"
            reason = f"Tied on pass rate, won on compile rate ({loc.get('compiled')}/{loc.get('total')} vs {ctl.get('compiled')}/{ctl.get('total')})"
        else:
            winner = "control"
            reason = f"Tied on pass rate, won on compile rate ({ctl.get('compiled')}/{ctl.get('total')} vs {loc.get('compiled')}/{loc.get('total')})"
    elif float(loc.get("avg_turns", 0.0)) != float(ctl.get("avg_turns", 0.0)):
        if float(loc.get("avg_turns", 0.0)) < float(ctl.get("avg_turns", 0.0)):
            winner = "locira"
            reason = f"Tied on pass rate, won on fewer turns ({loc.get('avg_turns')} vs {ctl.get('avg_turns')})"
        else:
            winner = "control"
            reason = f"Tied on pass rate, won on fewer turns ({ctl.get('avg_turns')} vs {loc.get('avg_turns')})"
    elif float(loc.get("avg_elapsed_s", 0.0)) != float(ctl.get("avg_elapsed_s", 0.0)):
        if float(loc.get("avg_elapsed_s", 0.0)) < float(ctl.get("avg_elapsed_s", 0.0)):
            winner = "locira"
            reason = f"Tied on pass rate & turns, faster ({loc.get('avg_elapsed_s')}s vs {ctl.get('avg_elapsed_s')}s)"
        else:
            winner = "control"
            reason = f"Tied on pass rate & turns, faster ({ctl.get('avg_elapsed_s')}s vs {loc.get('avg_elapsed_s')}s)"
    else:
        winner, reason = "tie", "Exact tie across pass rate, compiles, turns, and speed"

    return {
        "winner": winner,
        "winner_reason": reason,
        "delta_pp": delta_pp,
        "delta_turns": delta_turns,
        "delta_tokens": delta_tokens,
        "delta_tps": delta_tps,
        "task_record": {
            "locira_wins": loc_wins,
            "control_wins": ctl_wins,
            "both_pass": both_pass,
            "both_fail": both_fail,
            "ties": ties,
        },
        "per_task_winner": per_task,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Side-by-side Hermes vs. Locira Hermes container lab")
    ap.add_argument("--track", default="zig-latest")
    ap.add_argument("--agent", choices=["hermes", "pi"], default="hermes", help="Agent harness to evaluate")
    ap.add_argument("--model", default="Inkling-2-Mini-IQ4R")
    ap.add_argument("--control-model", default=None, help="Optional model override for control container")
    ap.add_argument("--locira-model", default=None, help="Optional model override for locira container")
    ap.add_argument("--endpoint", default="http://host.docker.internal:8000/v1")
    ap.add_argument("--control-endpoint", default=None, help="Optional endpoint override for control container (e.g. GPU 0)")
    ap.add_argument("--locira-endpoint", default=None, help="Optional endpoint override for locira container (e.g. GPU 1)")
    ap.add_argument("--brain-profile", default="main", help="Persistent brain profile name under lab/brains/ or 'fresh'")
    ap.add_argument("--control-memory", choices=["hermes-stock", "none", "skip"], default="hermes-stock", help="Opponent memory backend ('skip' runs Locira only)")
    ap.add_argument("--locira-memory", choices=["locira"], default="locira")
    ap.add_argument("--repeat-runs", type=int, default=1, help="Number of chronological runs to chain (0 = infinite until stopped)")
    ap.add_argument("--base-brain-config", default=str(Path.home() / ".locira" / "config.toml"), help="Host Locira config.toml to inherit brain settings from")
    ap.add_argument("--host-check-url", default=None, help="Optional explicit host /models check URL; empty string skips check")
    ap.add_argument("--reasoning", default="max")
    ap.add_argument("--eval-every", type=int, default=2)
    ap.add_argument("--sleep-every", type=int, default=1)
    ap.add_argument("--exam-web", choices=["off", "on"], default="off")
    ap.add_argument("--exam-time-limit", type=int, default=600, help="Wall-clock seconds allowed per exam task")
    ap.add_argument("--study-time-limit", type=int, default=600, help="Wall-clock seconds allowed per study task")
    ap.add_argument("--max-turns", type=int, default=60, help="Maximum Hermes tool-calling turns per task")
    ap.add_argument("--exam-subset", type=int, default=0, help="0 = all exam tasks; >0 = first N tasks")
    ap.add_argument("--max-cycles", type=int, default=4, help="Cycles per run (0 = single non-stop run)")
    ap.add_argument("--serialize-llm", action="store_true", help="Run control and locira turns sequentially")
    ap.add_argument("--no-seeds", action="store_true", help="Disable pre-written track seeds.json (organic curiosity only)")
    ap.add_argument("--web-min-interval", type=float, default=20.0)
    ap.add_argument("--web-max-per-hour", type=int, default=30)
    ap.add_argument("--web-max-per-session", type=int, default=4)
    ap.add_argument("--dashboard-port", type=int, default=8790)
    ap.add_argument("--brain-ui-port", type=int, default=8791)
    ap.add_argument("--no-dashboard-server", action="store_true", help="Do not bind dashboard HTTP server (when managed by arena_ui.py)")
    ap.add_argument("--run-id", default=None, help="Optional explicit run_id for the first run")
    args = ap.parse_args()

    skip_control = args.control_memory == "skip"
    active_arms = ("locira",) if skip_control else ("control", "locira")
    arm_endpoints = {arm: (args.control_endpoint or args.endpoint if arm == "control" else args.locira_endpoint or args.endpoint) for arm in active_arms}
    arm_models = {arm: (args.control_model or args.model if arm == "control" else args.locira_model or args.model) for arm in active_arms}
    arm_backends = {arm: (args.control_memory if arm == "control" else args.locira_memory) for arm in active_arms}
    if skip_control:
        control_label = "Skipped (Locira Only)"
    elif args.agent == "pi":
        control_label = "Pi Stock Memory" if args.control_memory == "hermes-stock" else "Pi (No Memory)"
    else:
        control_label = "Hermes Stock Brain" if args.control_memory == "hermes-stock" else "Control (No Memory)"

    track_dir = LAB_DIR / "tracks" / args.track
    if not track_dir.is_dir():
        print(f"Error: track '{args.track}' not found at {track_dir}", file=sys.stderr)
        return 2

    image_tag = f"locira-hermes-lab-{args.track}:latest"
    if subprocess.run(["docker", "image", "inspect", image_tag], capture_output=True).returncode != 0:
        print(f"Error: Docker image {image_tag} not found. Run ./lab/build.sh {args.track} first.", file=sys.stderr)
        return 2

    if args.host_check_url != "":
        checks = []
        if args.host_check_url:
            checks.append((args.host_check_url, list(set(arm_models.values()))))
        else:
            seen_ep: dict[str, set[str]] = {}
            for arm, ep in arm_endpoints.items():
                check_url = ep.rstrip("/").replace("host.docker.internal", "127.0.0.1") + "/models"
                seen_ep.setdefault(check_url, set()).add(arm_models[arm])
            checks = [(u, sorted(ms)) for u, ms in seen_ep.items()]

        for check_url, expected_models in checks:
            try:
                with urllib.request.urlopen(check_url, timeout=5) as r:
                    models_payload = json.loads(r.read().decode("utf-8"))
                avail_ids = [m.get("id") for m in models_payload.get("data", [])]
                for em in expected_models:
                    if em not in avail_ids:
                        print(f"[warn] Model '{em}' not in {avail_ids} at {check_url}; continuing anyway.", file=sys.stderr)
            except Exception as exc:
                print(f"Error: Local LLM server unreachable at {check_url}: {exc}", file=sys.stderr)
                return 2

    track_meta = json.loads((track_dir / "track.json").read_text(encoding="utf-8"))
    exam_tasks = json.loads((track_dir / "exam_tasks.json").read_text(encoding="utf-8"))
    if args.exam_subset > 0:
        exam_tasks = exam_tasks[: args.exam_subset]

    RUNS_DIR.mkdir(parents=True, exist_ok=True)
    (RUNS_DIR / "current.pid").write_text(f"{os.getpid()}\n", encoding="utf-8")

    models_dir = Path.home() / ".locira" / "models"
    stop_event = threading.Event()
    lock = threading.Lock()
    shared_view: dict[str, Any] = {
        "state": {"status": "initializing", "phase": "starting"},
        "metrics": [],
    }

    def get_snapshot() -> tuple[dict[str, Any], list[dict[str, Any]]]:
        with lock:
            return json.loads(json.dumps(shared_view["state"])), json.loads(json.dumps(shared_view["metrics"]))

    def handle_sig(signum: int, _frame: Any) -> None:
        print(f"\n[lab] Received signal {signum}; shutting down cleanly after current step...", flush=True)
        stop_event.set()

    signal.signal(signal.SIGINT, handle_sig)
    signal.signal(signal.SIGTERM, handle_sig)

    dash_srv = None
    if not args.no_dashboard_server:
        try:
            dash_srv, _dash_thread = start_dashboard_server(
                port=args.dashboard_port,
                get_snapshot=get_snapshot,
                on_stop=lambda: stop_event.set(),
            )
            print(f"[lab] Live Scientific Dashboard: http://127.0.0.1:{args.dashboard_port}/", flush=True)
        except OSError as exc:
            if exc.errno == errno.EADDRINUSE:
                print(
                    f"[lab] Arena UI already running on http://127.0.0.1:{args.dashboard_port}/ — reusing existing server.",
                    flush=True,
                )
            else:
                raise

    def run_single(run_id: str, run_number: int) -> None:
        run_dir = RUNS_DIR / run_id
        ratelimit_dir = run_dir / ".ratelimit"
        ratelimit_dir.mkdir(parents=True, exist_ok=True)
        for arm in active_arms:
            (run_dir / arm).mkdir(parents=True, exist_ok=True)
        (RUNS_DIR / "current_run.txt").write_text(f"{run_dir}\n", encoding="utf-8")

        def rlog(msg: str) -> None:
            print(msg, flush=True)
            with (run_dir / "run.log").open("a", encoding="utf-8") as lf:
                lf.write(msg + "\n")

        # Persistent brain directories (unless --brain-profile fresh)
        persistent_brain = args.brain_profile.strip().lower() != "fresh"
        locira_brain_home: Path | None = None
        locira_proj_ws: Path | None = None
        ctl_stock_dir: Path | None = None
        if persistent_brain:
            safe_prof = re.sub(r"[^a-zA-Z0-9._-]", "_", args.brain_profile.strip()) or "main"
            brain_root = BRAINS_DIR / safe_prof
            locira_brain_home = brain_root / "locira_home"
            locira_proj_ws = brain_root / "projects" / args.track
            locira_brain_home.mkdir(parents=True, exist_ok=True)
            locira_proj_ws.mkdir(parents=True, exist_ok=True)
            if args.control_memory == "hermes-stock":
                ctl_stock_dir = brain_root / "control_hermes_stock"
                ctl_stock_dir.mkdir(parents=True, exist_ok=True)

        # Stage sanitized user Locira brain settings into locira container state
        if args.base_brain_config:
            base_cfg_path = Path(args.base_brain_config).expanduser()
            if base_cfg_path.is_file():
                raw_cfg = base_cfg_path.read_text(encoding="utf-8")
                raw_cfg = re.sub(r"(?ms)^\[project\][ \t]*\n.*?(?=^\[|\Z)", "", raw_cfg)
                raw_cfg = re.sub(r'(?m)^(api_key\s*=\s*).*$', r'\1""', raw_cfg)
                (run_dir / "locira" / "base_config.toml").write_text(raw_cfg.lstrip(), encoding="utf-8")

        containers = {arm: f"locira-lab-{run_id}-{arm}" for arm in active_arms}
        state: dict[str, Any] = {
            "run_id": run_id,
            "run_number": run_number,
            "agent": args.agent,
            "brain_profile": args.brain_profile,
            "persistent_brain": persistent_brain,
            "control_memory": args.control_memory,
            "locira_memory": args.locira_memory,
            "control_label": control_label,
            "track": args.track,
            "track_name": track_meta["name"],
            "model": args.model,
            "reasoning": args.reasoning,
            "max_turns": args.max_turns,
            "no_seeds": bool(args.no_seeds),
            "arm_models": arm_models,
            "endpoint": args.endpoint,
            "arm_endpoints": arm_endpoints,
            "exam_web": args.exam_web,
            "exam_time_limit": args.exam_time_limit,
            "study_time_limit": args.study_time_limit,
            "repeat_runs": args.repeat_runs,
            "status": "initializing",
            "phase": f"Run #{run_number}: starting containers",
            "current_cycle": 0,
            "brain_ui_port": args.brain_ui_port,
            "dashboard_port": args.dashboard_port,
            "locira_telemetry": {},
            "study_history": [],
            "study_totals": {
                "locira": {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0, "turns": 0, "tool_calls": 0, "llm_duration_s": 0.0},
                "control": {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0, "turns": 0, "tool_calls": 0, "llm_duration_s": 0.0},
            },
            "updated_at": utc_now(),
        }
        metrics: list[dict[str, Any]] = []

        def persist_snapshot() -> None:
            with lock:
                state["updated_at"] = utc_now()
                shared_view["state"] = state
                shared_view["metrics"] = metrics
                (run_dir / "state.json").write_text(json.dumps(state, indent=2) + "\n", encoding="utf-8")
                (run_dir / "dashboard.html").write_text(render_dashboard_html(state, metrics), encoding="utf-8")

        def cleanup_containers() -> None:
            for name in containers.values():
                subprocess.run(["docker", "rm", "-f", name], capture_output=True)

        rlog(f"[lab] === Starting Run #{run_number}: {run_id} (agent={args.agent}, brain={args.brain_profile}, opponent={args.control_memory}) ===")
        rlog(f"[lab] Locira 3D Brain Visualizer: http://127.0.0.1:{args.brain_ui_port}/")
        persist_snapshot()

        try:
            subprocess.run(["docker", "rm", "-f", "locira-lab-brain-ui"], capture_output=True)
            for arm, cname in containers.items():
                subprocess.run(["docker", "rm", "-f", cname], capture_output=True)
                dcmd = [
                    "docker",
                    "run",
                    "-d",
                    "--name",
                    cname,
                    "--label",
                    "locira-lab=true",
                    "--label",
                    f"locira-lab-run={run_id}",
                    "--label",
                    f"locira-lab-arm={arm}",
                    "--cap-drop=ALL",
                    "--security-opt=no-new-privileges:true",
                    "--memory=6g",
                    "--cpus=4",
                    "--add-host=host.docker.internal:host-gateway",
                    "-v",
                    f"{(run_dir / arm).resolve()}:/lab/state:rw",
                    "-v",
                    f"{ratelimit_dir.resolve()}:/lab/ratelimit:rw",
                    "-e",
                    "LAB_WEB_RATELIMIT_DIR=/lab/ratelimit",
                    "-e",
                    f"LAB_WEB_MIN_INTERVAL_S={args.web_min_interval}",
                    "-e",
                    f"LAB_WEB_MAX_PER_HOUR={args.web_max_per_hour}",
                    "-e",
                    f"LAB_WEB_MAX_PER_SESSION={args.web_max_per_session}",
                ]
                if arm == "locira" and locira_brain_home and locira_proj_ws:
                    dcmd.extend([
                        "-v", f"{locira_brain_home.resolve()}:/lab/brain/locira_home:rw",
                        "-v", f"{locira_proj_ws.resolve()}:/lab/brain/workspace:rw",
                    ])
                if arm == "control" and ctl_stock_dir is not None:
                    dcmd.extend(["-v", f"{ctl_stock_dir.resolve()}:/lab/brain/hermes_stock:rw"])
                if (models_dir / "manifest.json").exists():
                    dcmd.extend(["-v", f"{models_dir.resolve()}:/opt/locira-models:ro"])
                if arm == "locira":
                    dcmd.extend(["-p", f"127.0.0.1:{args.brain_ui_port}:8777"])
                dcmd.extend([image_tag, "sleep", "infinity"])
                subprocess.run(dcmd, check=True, capture_output=True, text=True)

            def run_both(fn_map: dict[str, Any]) -> dict[str, Any]:
                if args.serialize_llm:
                    return {arm: fn() for arm, fn in fn_map.items()}
                with concurrent.futures.ThreadPoolExecutor(max_workers=2) as ex:
                    futs = {arm: ex.submit(fn) for arm, fn in fn_map.items()}
                    return {arm: futs[arm].result() for arm in fn_map}

            init_res = run_both(
                {
                    arm: (
                        lambda a=arm: docker_exec_json(
                            containers[a],
                            [
                                "init",
                                "--agent",
                                args.agent,
                                "--arm",
                                a,
                                "--memory-backend",
                                arm_backends[a],
                                "--endpoint",
                                arm_endpoints[a],
                                "--model",
                                arm_models[a],
                                "--reasoning",
                                args.reasoning,
                                "--max-turns",
                                str(args.max_turns),
                            ],
                            timeout=180,
                        )
                    )
                    for arm in active_arms
                }
            )
            with lock:
                state["init"] = init_res
                state["locira_telemetry"] = init_res["locira"].get("telemetry", {})
                state["status"] = "running"
                state["phase"] = f"Run #{run_number}: baseline exam (cycle 0)"
            persist_snapshot()
            opp_info = (
                "skipped (Locira only)"
                if skip_control
                else f"{arm_backends['control']} (persistent={(init_res.get('control') or {}).get('persistent_stock')})"
            )
            rlog(
                f"[lab] Initialized Run #{run_number}: compiler={init_res['locira'].get('compiler_version')} | "
                f"onnx={init_res['locira'].get('locira', {}).get('onnx_active')} | "
                f"brain_items={state['locira_telemetry'].get('items', 0)} | "
                f"opponent={opp_info}"
            )

            def run_exam(cycle: int) -> None:
                live_tasks: dict[str, list[dict[str, Any]]] = {"locira": [], "control": []}
                with lock:
                    state["phase"] = f"Run #{run_number}: held-out exam (cycle {cycle})"
                    state["live_exam"] = None
                persist_snapshot()

                def eval_arm(arm: str) -> dict[str, Any]:
                    res_list = []
                    for idx, task in enumerate(exam_tasks, start=1):
                        if stop_event.is_set():
                            break
                        try:
                            r = docker_exec_json(
                                containers[arm],
                                [
                                    "eval-task",
                                    "--agent",
                                    args.agent,
                                    "--arm",
                                    arm,
                                    "--memory-backend",
                                    arm_backends[arm],
                                    "--exam-web",
                                    args.exam_web,
                                    "--exam-time-limit",
                                    str(args.exam_time_limit),
                                    "--max-turns",
                                    str(args.max_turns),
                                ],
                                stdin_obj=task,
                                timeout=max(240, args.exam_time_limit + 120),
                            )
                        except Exception as exc:
                            r = {
                                "arm": arm,
                                "task_id": task["id"],
                                "tier": task["tier"],
                                "topic": task["topic"],
                                "passed": False,
                                "compile_ok": False,
                                "leak_free": False,
                                "elapsed_s": 0.0,
                                "timed_out": True,
                                "input_tokens": 0,
                                "output_tokens": 0,
                                "cache_read_tokens": 0,
                                "reasoning_tokens": 0,
                                "total_tokens": 0,
                                "turns": 0,
                                "tool_calls": 0,
                                "output_tps": 0.0,
                                "error_summary": str(exc)[:400],
                            }
                        res_list.append(r)
                        rlog(
                            f"  [eval R{run_number} C{cycle} {arm:7s} {idx:2d}/{len(exam_tasks)}] "
                            f"{task['id']:20s} -> {'PASS' if r['passed'] else ('COMP' if r['compile_ok'] else 'FAIL')} "
                            f"({r['elapsed_s']}s, {r.get('turns', 0)}t)"
                        )
                        with lock:
                            live_tasks[arm].append(r)
                            live_loc = summarize_exam(list(live_tasks["locira"]))
                            live_ctl = summarize_exam(list(live_tasks["control"]))
                            state["live_exam"] = {
                                "cycle": cycle,
                                "in_progress": True,
                                "timestamp_utc": utc_now(),
                                "arms": {"locira": live_loc, "control": live_ctl},
                                "h2h": compute_h2h(live_loc, live_ctl, skip_control=skip_control),
                            }
                        persist_snapshot()
                    return summarize_exam(res_list)

                if skip_control:
                    exam_arms = {"locira": eval_arm("locira"), "control": summarize_exam([])}
                else:
                    exam_arms = run_both({"control": lambda: eval_arm("control"), "locira": lambda: eval_arm("locira")})
                if stop_event.is_set() and (
                    len(exam_arms["locira"]["tasks"]) < len(exam_tasks)
                    or (not skip_control and len(exam_arms["control"]["tasks"]) < len(exam_tasks))
                ):
                    rlog(f"[lab] Run #{run_number} C{cycle} exam interrupted early by stop signal; skipping partial scoreboard.")
                    return

                tel = docker_exec_json(containers["locira"], ["telemetry", "--arm", "locira"], timeout=60)
                h2h = compute_h2h(exam_arms["locira"], exam_arms["control"], skip_control=skip_control)

                record = {
                    "cycle": cycle,
                    "timestamp_utc": utc_now(),
                    "arms": exam_arms,
                    "h2h": h2h,
                    "locira_telemetry": tel,
                }
                with lock:
                    metrics.append(record)
                    state["live_exam"] = None
                    state["locira_telemetry"] = tel
                    with (run_dir / "metrics.jsonl").open("a", encoding="utf-8") as mf:
                        mf.write(json.dumps(record) + "\n")
                persist_snapshot()

                lp = exam_arms["locira"]["pass_rate"]
                cp = exam_arms["control"]["pass_rate"]
                if skip_control:
                    rlog(
                        f"\n[lab] === RUN #{run_number} CYCLE {cycle} SCOREBOARD (LOCIRA ONLY) === "
                        f"Locira: {lp:.1f}% ({exam_arms['locira']['passed']}/{exam_arms['locira']['total']}, "
                        f"{exam_arms['locira']['avg_turns']} turns, {exam_arms['locira']['avg_output_tps']} tok/s) ===\n"
                    )
                else:
                    rlog(
                        f"\n[lab] === RUN #{run_number} CYCLE {cycle} SCOREBOARD === Winner: {h2h['winner'].upper()} ({h2h['winner_reason']}) | "
                        f"Locira: {lp:.1f}% ({exam_arms['locira']['passed']}/{exam_arms['locira']['total']}, "
                        f"{exam_arms['locira']['avg_turns']} turns, {exam_arms['locira']['avg_output_tps']} tok/s) | "
                        f"{control_label}: {cp:.1f}% ({exam_arms['control']['passed']}/{exam_arms['control']['total']}, "
                        f"{exam_arms['control']['avg_turns']} turns, {exam_arms['control']['avg_output_tps']} tok/s) | "
                        f"Delta: {lp - cp:+.1f} pp ===\n"
                    )

            run_exam(0)

            cycle = 1
            while not stop_event.is_set() and (args.max_cycles == 0 or cycle <= args.max_cycles):
                with lock:
                    state["current_cycle"] = cycle
                    state["phase"] = f"Run #{run_number}: study cycle {cycle}"
                persist_snapshot()

                rlog(f"[lab] Starting Run #{run_number} Study Cycle {cycle} ({'Locira only' if skip_control else 'side-by-side'})...")

                def do_study(a: str) -> dict[str, Any]:
                    try:
                        study_cmd = [
                            "study-cycle",
                            "--agent",
                            args.agent,
                            "--arm",
                            a,
                            "--memory-backend",
                            arm_backends[a],
                            "--cycle",
                            str(cycle),
                            "--sleep-every",
                            str(args.sleep_every),
                            "--study-time-limit",
                            str(args.study_time_limit),
                            "--max-turns",
                            str(args.max_turns),
                            "--attention-concurrency",
                            "4",
                            "--run-id",
                            run_id,
                        ]
                        if args.no_seeds:
                            study_cmd.append("--no-seeds")
                        return docker_exec_json(
                            containers[a],
                            study_cmd,
                            timeout=max(1500, args.study_time_limit + 900),
                        )
                    except Exception as exc:
                        return {
                            "arm": a,
                            "cycle": cycle,
                            "practice_task_id": "error",
                            "practice_passed": False,
                            "practice_error": str(exc)[:400],
                            "total_usage": {},
                        }

                study_res = run_both({arm: (lambda a=arm: do_study(a)) for arm in active_arms})
                loc_s = study_res["locira"]
                ctl_s = study_res.get("control") or {}
                with lock:
                    if loc_s.get("telemetry"):
                        state["locira_telemetry"] = loc_s["telemetry"]
                    for arm_k in active_arms:
                        s_res = study_res[arm_k]
                        u = s_res.get("total_usage") or s_res.get("practice_usage") or {}
                        tot = state["study_totals"][arm_k]
                        tot["input_tokens"] += int(u.get("input_tokens", 0))
                        tot["output_tokens"] += int(u.get("output_tokens", 0))
                        tot["total_tokens"] += int(u.get("total_tokens", 0))
                        tot["turns"] += int(u.get("turns", 0))
                        tot["tool_calls"] += int(u.get("tool_calls", 0))
                        tot["llm_duration_s"] = round(float(tot["llm_duration_s"]) + float(u.get("llm_duration_s", 0.0)), 2)
                    state["study_history"].append(
                        {
                            "cycle": cycle,
                            "global_cycle": loc_s.get("global_cycle", cycle),
                            "task_id": loc_s.get("practice_task_id"),
                            "locira_passed": loc_s.get("practice_passed"),
                            "control_passed": None if skip_control else ctl_s.get("practice_passed"),
                            "locira_tokens": (loc_s.get("total_usage") or {}).get("total_tokens", 0),
                            "control_tokens": (ctl_s.get("total_usage") or {}).get("total_tokens", 0),
                            "locira_turns": (loc_s.get("total_usage") or {}).get("turns", 0),
                            "control_turns": (ctl_s.get("total_usage") or {}).get("turns", 0),
                            "locira_action": (loc_s.get("feedback") or {}).get("action", ""),
                            "sleep_ran": bool((loc_s.get("sleep") or {}).get("ran")),
                        }
                    )
                persist_snapshot()
                opp_study_str = "" if skip_control else f" | {control_label}={'PASS' if ctl_s.get('practice_passed') else 'FAIL'}"
                rlog(
                    f"[lab] Study R{run_number} C{cycle} (gc={loc_s.get('global_cycle', cycle)}) done ({loc_s.get('practice_task_id')}): "
                    f"Locira={'PASS' if loc_s.get('practice_passed') else 'FAIL'} "
                    f"(feedback={(loc_s.get('feedback') or {}).get('action')}, "
                    f"discoveries={state['locira_telemetry'].get('discoveries_count', 0)}){opp_study_str}"
                )

                if stop_event.is_set():
                    break

                if args.eval_every > 0 and (cycle % args.eval_every == 0):
                    run_exam(cycle)

                cycle += 1

            # End-of-Run Deep Sleep + Dreaming + CRSI + Backup
            with lock:
                state["phase"] = f"Run #{run_number}: end-of-run sleep, dreaming & backup"
            persist_snapshot()
            rlog(f"[lab] Running end-of-run sleep, dreaming, RSI & backup for Run #{run_number}...")
            try:
                sb = docker_exec_json(containers["locira"], ["sleep-and-backup", "--agent", args.agent, "--arm", "locira"], timeout=1200)
                with lock:
                    state["end_sleep"] = sb
                    if sb.get("telemetry"):
                        state["locira_telemetry"] = sb["telemetry"]
                dream_n = (sb.get("dream_pokes") or {}).get("dispatched_count", 0)
                rlog(f"[lab] End-of-run sleep complete: items={state['locira_telemetry'].get('items', 0)}, discoveries={state['locira_telemetry'].get('discoveries_count', 0)}, dream_pokes_researched={dream_n}")
            except Exception as exc:
                rlog(f"[lab] End-of-run sleep warning: {exc}")

            with lock:
                state["status"] = "stopped" if stop_event.is_set() else "completed"
                state["phase"] = f"Run #{run_number}: finished"
            persist_snapshot()
        finally:
            cleanup_containers()

    try:
        run_idx = 1
        base_num = next_run_number()
        while not stop_event.is_set() and (args.repeat_runs == 0 or run_idx <= args.repeat_runs):
            rid = args.run_id if (run_idx == 1 and args.run_id) else f"{args.track}_{time.strftime('%Y%m%d_%H%M%S')}"
            if (RUNS_DIR / rid).exists() and not (run_idx == 1 and args.run_id):
                rid = f"{rid}_{run_idx}"
            run_single(rid, base_num + run_idx - 1)
            run_idx += 1
            if not stop_event.is_set() and (args.repeat_runs == 0 or run_idx <= args.repeat_runs):
                time.sleep(2)
    finally:
        pid_file = RUNS_DIR / "current.pid"
        if pid_file.exists():
            try:
                if pid_file.read_text().strip() == str(os.getpid()):
                    pid_file.unlink()
            except OSError:
                pass
        if dash_srv is not None:
            dash_srv.shutdown()

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
