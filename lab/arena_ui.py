#!/usr/bin/env python3
"""Persistent Arena Control Center web server (Live Leaderboard, H2H Stats, Start/Stop, Sleep)."""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import unquote

from dashboard import render_dashboard_html

LAB_DIR = Path(__file__).resolve().parent
TRACKS_DIR = LAB_DIR / "tracks"
RUNS_DIR = LAB_DIR / "runs"
BRAINS_DIR = LAB_DIR / "brains"


def list_tracks() -> list[dict[str, Any]]:
    out = []
    if not TRACKS_DIR.is_dir():
        return out
    for td in sorted(TRACKS_DIR.iterdir()):
        tj = td / "track.json"
        if td.is_dir() and tj.is_file():
            try:
                meta = json.loads(tj.read_text(encoding="utf-8"))
                out.append({"id": meta.get("id", td.name), "name": meta.get("name", td.name)})
            except Exception:
                out.append({"id": td.name, "name": td.name})
    return out


def list_brains() -> list[str]:
    names = {"main", "fresh"}
    if BRAINS_DIR.is_dir():
        for bd in sorted(BRAINS_DIR.iterdir()):
            if bd.is_dir() and not bd.name.startswith("."):
                names.add(bd.name)
    ordered = ["main", "fresh"] + sorted(n for n in names if n not in ("main", "fresh"))
    return ordered


_EVAL_LINE_RE = re.compile(
    r"\[eval\s+R\d+\s+C(\d+)\s+(locira|control)\s+\d+/\d+\]\s+(\S+)\s+->\s+(PASS|COMP|FAIL)\s+\(([0-9.]+)s,\s*(\d+)t\)"
)


def _summarize_partial_arm(tasks: list[dict[str, Any]]) -> dict[str, Any]:
    total = len(tasks)
    passed = sum(1 for t in tasks if t.get("passed"))
    compiled = sum(1 for t in tasks if t.get("compile_ok"))
    turns = sum(int(t.get("turns", 0)) for t in tasks)
    elapsed_s = sum(float(t.get("elapsed_s", 0.0)) for t in tasks)
    return {
        "passed": passed,
        "compiled": compiled,
        "total": total,
        "pass_rate": round((passed / total) * 100.0, 1) if total else 0.0,
        "by_tier": {},
        "input_tokens": 0,
        "output_tokens": 0,
        "cache_read_tokens": 0,
        "reasoning_tokens": 0,
        "total_tokens": 0,
        "avg_tokens_per_task": 0.0,
        "total_turns": turns,
        "avg_turns": round(turns / total, 2) if total else 0.0,
        "total_tool_calls": 0,
        "avg_tool_calls": 0.0,
        "total_elapsed_s": round(elapsed_s, 2),
        "avg_elapsed_s": round(elapsed_s / total, 2) if total else 0.0,
        "avg_output_tps": 0.0,
        "peak_output_tps": 0.0,
        "tasks": tasks,
    }


def build_live_metric_from_state_or_log(
    state: dict[str, Any],
    metrics: list[dict[str, Any]],
    log_lines: list[str],
) -> dict[str, Any] | None:
    done_cycles = {int(m.get("cycle", -1)) for m in metrics}
    live_exam = state.get("live_exam")
    if isinstance(live_exam, dict) and int(live_exam.get("cycle", -1)) not in done_cycles:
        arms = live_exam.get("arms") or {}
        if ((arms.get("locira") or {}).get("tasks")) or ((arms.get("control") or {}).get("tasks")):
            rec = dict(live_exam)
            rec["in_progress"] = True
            return rec

    by_cycle: dict[int, dict[str, list[dict[str, Any]]]] = {}
    for ln in log_lines:
        m = _EVAL_LINE_RE.search(ln)
        if not m:
            continue
        cyc = int(m.group(1))
        if cyc in done_cycles:
            continue
        arm = m.group(2)
        tid = m.group(3)
        status = m.group(4)
        elapsed_s = float(m.group(5))
        turns = int(m.group(6))
        bucket = by_cycle.setdefault(cyc, {"locira": [], "control": []})
        bucket[arm].append(
            {
                "arm": arm,
                "task_id": tid,
                "tier": 0,
                "passed": status == "PASS",
                "compile_ok": status in ("PASS", "COMP"),
                "elapsed_s": elapsed_s,
                "turns": turns,
                "input_tokens": 0,
                "output_tokens": 0,
                "output_tps": 0.0,
            }
        )

    if not by_cycle:
        return None
    latest_cyc = max(by_cycle.keys())
    loc_arm = _summarize_partial_arm(by_cycle[latest_cyc]["locira"])
    ctl_arm = _summarize_partial_arm(by_cycle[latest_cyc]["control"])
    skip_ctl = state.get("control_memory") == "skip"
    if skip_ctl:
        h2h = {
            "winner": "locira",
            "winner_reason": f"Live exam in progress ({loc_arm['passed']}/{loc_arm['total']} tasks finished)",
            "delta_pp": 0.0,
            "task_record": {"locira_wins": loc_arm["passed"], "control_wins": 0, "both_pass": 0, "both_fail": 0, "ties": 0},
            "per_task_winner": {},
        }
    else:
        loc_map = {t["task_id"]: t for t in loc_arm["tasks"]}
        ctl_map = {t["task_id"]: t for t in ctl_arm["tasks"]}
        lw = sum(1 for tid, lt in loc_map.items() if tid in ctl_map and lt["passed"] and not ctl_map[tid]["passed"])
        cw = sum(1 for tid, ct in ctl_map.items() if tid in loc_map and ct["passed"] and not loc_map[tid]["passed"])
        bp = sum(1 for tid, lt in loc_map.items() if tid in ctl_map and lt["passed"] and ctl_map[tid]["passed"])
        bf = sum(1 for tid, lt in loc_map.items() if tid in ctl_map and not lt["passed"] and not ctl_map[tid]["passed"])
        delta_pp = round(loc_arm["pass_rate"] - ctl_arm["pass_rate"], 1)
        winner = "locira" if delta_pp > 0 else ("control" if delta_pp < 0 else "tie")
        h2h = {
            "winner": winner,
            "winner_reason": f"Live exam in progress (Locira {loc_arm['passed']}/{loc_arm['total']}, Control {ctl_arm['passed']}/{ctl_arm['total']})",
            "delta_pp": delta_pp,
            "delta_turns": round(loc_arm["avg_turns"] - ctl_arm["avg_turns"], 2),
            "delta_tokens": 0,
            "delta_tps": 0.0,
            "task_record": {"locira_wins": lw, "control_wins": cw, "both_pass": bp, "both_fail": bf, "ties": bp + bf},
            "per_task_winner": {},
        }
    return {
        "cycle": latest_cyc,
        "in_progress": True,
        "timestamp_utc": state.get("updated_at", ""),
        "arms": {"locira": loc_arm, "control": ctl_arm},
        "h2h": h2h,
    }


def read_run_data(run_dir: Path, *, is_live: bool = False) -> tuple[dict[str, Any], list[dict[str, Any]], str]:
    state: dict[str, Any] = {}
    metrics: list[dict[str, Any]] = []
    log_lines: list[str] = []
    log_tail = ""
    sf = run_dir / "state.json"
    if sf.is_file():
        try:
            state = json.loads(sf.read_text(encoding="utf-8"))
        except Exception:
            state = {}
    if state:
        state["is_live"] = bool(is_live)
        if not is_live and state.get("status") in ("running", "initializing"):
            state["status"] = "stopped" if state.get("phase") == "stopped by user" else "interrupted"
            state.pop("live_exam", None)
    mf = run_dir / "metrics.jsonl"
    if mf.is_file():
        for ln in mf.read_text(encoding="utf-8").splitlines():
            if ln.strip():
                try:
                    metrics.append(json.loads(ln))
                except Exception:
                    pass
    for lname in ("run.log", "orchestrator.log"):
        lf = run_dir / lname
        if lf.is_file():
            log_lines = lf.read_text(encoding="utf-8", errors="replace").splitlines()
            log_tail = "\n".join(log_lines[-80:])
            break
    if is_live and state.get("status") in ("running", "initializing"):
        live_rec = build_live_metric_from_state_or_log(state, metrics, log_lines)
        if live_rec is not None:
            metrics.append(live_rec)
    return state, metrics, log_tail


def main() -> int:
    ap = argparse.ArgumentParser(description="Persistent Arena Control Center UI")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8790)
    args = ap.parse_args()

    RUNS_DIR.mkdir(parents=True, exist_ok=True)
    BRAINS_DIR.mkdir(parents=True, exist_ok=True)
    SLEEP_LOG_PATH = RUNS_DIR / "sleep_live.log"
    BRAIN_UI_CONTAINER = "locira-lab-brain-ui"
    lock = threading.Lock()
    brain_lock = threading.RLock()
    active_proc: dict[str, Any] = {"proc": None}
    brain_ui_state: dict[str, Any] = {
        "proc": None,
        "container": None,
        "profile": None,
        "track": None,
        "port": 8791,
    }
    sleep_state: dict[str, Any] = {
        "proc": None,
        "running": False,
        "result": None,
        "error": None,
        "brain_profile": None,
        "track": None,
    }

    def find_locira_bin() -> str | None:
        candidates = [
            Path.home() / ".local" / "bin" / "locira",
            LAB_DIR.parent / "target" / "release" / "locira",
        ]
        for c in candidates:
            if c.is_file() and os.access(c, os.X_OK):
                return str(c)
        return shutil.which("locira")

    def wait_port_open(host: str, port: int, timeout: float = 4.0) -> bool:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                with socket.create_connection((host, port), timeout=0.25):
                    return True
            except OSError:
                time.sleep(0.1)
        return False

    def wait_http_ready(url: str, timeout: float = 12.0) -> bool:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                with urllib.request.urlopen(url, timeout=1.0) as resp:
                    if 200 <= resp.status < 300:
                        return True
            except Exception:
                pass
            time.sleep(0.2)
        return False

    def _read_brain_llm_settings(locira_home: Path) -> tuple[str, str]:
        default_model = "Inkling-2-Mini-IQ4R"
        default_ep = "http://host.docker.internal:8000/v1"
        cfg_path = locira_home / "config.toml"
        if not cfg_path.is_file():
            return default_model, default_ep
        try:
            import tomllib

            data = tomllib.loads(cfg_path.read_text(encoding="utf-8"))
            sleep_sec = data.get("sleep") if isinstance(data, dict) else None
            if isinstance(sleep_sec, dict):
                m = str(sleep_sec.get("model") or "").strip() or default_model
                ep = str(sleep_sec.get("api_base") or "").strip() or default_ep
                return m, ep
        except Exception:
            pass
        return default_model, default_ep

    def stop_host_brain_ui() -> None:
        with brain_lock:
            try:
                subprocess.run(
                    ["docker", "rm", "-f", BRAIN_UI_CONTAINER],
                    capture_output=True,
                    timeout=15,
                )
            except Exception:
                pass
            p = brain_ui_state.get("proc")
            if p is not None and p.poll() is None:
                try:
                    os.killpg(os.getpgid(p.pid), signal.SIGTERM)
                except OSError:
                    try:
                        p.terminate()
                    except OSError:
                        pass
                try:
                    p.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    try:
                        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
                    except OSError:
                        try:
                            p.kill()
                        except OSError:
                            pass
            brain_ui_state["container"] = None
            brain_ui_state["proc"] = None
            brain_ui_state["profile"] = None
            brain_ui_state["track"] = None

    def pick_persistent_brain(requested: str | None) -> str:
        clean = re.sub(r"[^a-zA-Z0-9._-]", "_", str(requested or "").strip())
        if clean and clean != "fresh" and (BRAINS_DIR / clean).is_dir():
            return clean
        for fallback in ("lean4-v2", "main"):
            if (BRAINS_DIR / fallback).is_dir():
                return fallback
        if clean and clean != "fresh":
            return clean
        return "main"

    def ensure_host_brain_ui(
        brain_profile: str | None,
        track: str | None,
        *,
        model: str | None = None,
        endpoint: str | None = None,
        reasoning: str | None = None,
    ) -> tuple[bool, str]:
        with brain_lock:
            live, _pid, _rid = check_active_pid()
            if live:
                return True, "Live test container is serving :8791"

            eff_profile = pick_persistent_brain(brain_profile)
            eff_track = re.sub(r"[^a-zA-Z0-9._-]", "_", str(track or "").strip()) or "lean4"
            if (
                brain_ui_state.get("container") == BRAIN_UI_CONTAINER
                and brain_ui_state.get("profile") == eff_profile
                and brain_ui_state.get("track") == eff_track
            ):
                try:
                    insp = subprocess.run(
                        ["docker", "inspect", "-f", "{{.State.Running}}", BRAIN_UI_CONTAINER],
                        capture_output=True,
                        text=True,
                        timeout=5,
                    )
                    if insp.returncode == 0 and insp.stdout.strip() == "true" and wait_http_ready("http://127.0.0.1:8791/v1/projects", timeout=1.0):
                        return True, f"Brain Viewer container ready ({eff_profile}/{eff_track})"
                except Exception:
                    pass

            p = brain_ui_state.get("proc")
            if (
                p is not None
                and p.poll() is None
                and brain_ui_state.get("profile") == eff_profile
                and brain_ui_state.get("track") == eff_track
                and wait_port_open("127.0.0.1", 8791, timeout=0.3)
            ):
                return True, f"Brain Viewer ready ({eff_profile}/{eff_track})"

            stop_host_brain_ui()

            locira_home = BRAINS_DIR / eff_profile / "locira_home"
            proj_ws = BRAINS_DIR / eff_profile / "projects" / eff_track
            locira_home.mkdir(parents=True, exist_ok=True)
            proj_ws.mkdir(parents=True, exist_ok=True)
            models_dir = Path.home() / ".locira" / "models"

            image_tag = f"locira-hermes-lab-{eff_track}:latest"
            has_docker_image = False
            try:
                has_docker_image = subprocess.run(
                    ["docker", "image", "inspect", image_tag],
                    capture_output=True,
                    timeout=10,
                ).returncode == 0
            except Exception:
                has_docker_image = False

            if has_docker_image:
                cfg_model, cfg_ep = _read_brain_llm_settings(locira_home)
                eff_model = str(model or cfg_model).strip() or "Inkling-2-Mini-IQ4R"
                eff_ep = str(endpoint or cfg_ep).strip() or "http://host.docker.internal:8000/v1"
                eff_reasoning = str(reasoning or "max").strip() or "max"

                bootstrap_py = (
                    "import os, shutil, sys; from pathlib import Path; import yaml; "
                    "sys.path.insert(0, '/opt/lab'); import setup_hermes; "
                    "hh = Path('/home/labuser/.hermes'); "
                    "(hh / 'plugins' / 'locira').mkdir(parents=True, exist_ok=True); "
                    "shutil.copy2('/opt/locira/plugins/hermes/locira/__init__.py', hh / 'plugins' / 'locira' / '__init__.py'); "
                    "env_lines = ['OPENAI_API_KEY=local', 'WEB_TOOLS_DEBUG=0', 'LOCIRA_HOME=/lab/brain/locira_home']; "
                    "env_lines.extend(['LOCIRA_MODELS_DIR=/opt/locira-models'] if Path('/opt/locira-models/manifest.json').is_file() else []); "
                    "(hh / '.env').write_text('\\n'.join(env_lines) + '\\n', encoding='utf-8'); "
                    "cfg = setup_hermes.build_hermes_config("
                    "arm='locira', memory_backend='locira', "
                    "endpoint=os.environ['BRAIN_UI_ENDPOINT'], "
                    "model=os.environ['BRAIN_UI_MODEL'], "
                    "reasoning=os.environ['BRAIN_UI_REASONING'], "
                    "web_enabled=True, sync_turns=False, read_only=False); "
                    "(hh / 'config.yaml').write_text(yaml.safe_dump(cfg, sort_keys=False), encoding='utf-8')"
                )
                dcmd = [
                    "docker", "run", "-d",
                    "--name", BRAIN_UI_CONTAINER,
                    "--label", "locira-lab-brain-ui=true",
                    "--cap-drop=ALL",
                    "--security-opt=no-new-privileges:true",
                    "--memory=6g",
                    "--cpus=4",
                    "--add-host=host.docker.internal:host-gateway",
                    "-p", "127.0.0.1:8791:8777",
                    "-e", "HOME=/home/labuser",
                    "-e", "HERMES_HOME=/home/labuser/.hermes",
                    "-e", "LOCIRA_HOME=/lab/brain/locira_home",
                    "-e", "LOCIRA_HERMES_YOLO=1",
                    "-e", "OPENAI_API_KEY=local",
                    "-e", f"BRAIN_UI_ENDPOINT={eff_ep}",
                    "-e", f"BRAIN_UI_MODEL={eff_model}",
                    "-e", f"BRAIN_UI_REASONING={eff_reasoning}",
                    "-v", f"{locira_home.resolve()}:/lab/brain/locira_home:rw",
                    "-v", f"{proj_ws.resolve()}:/lab/brain/workspace:rw",
                ]
                if (models_dir / "manifest.json").is_file():
                    dcmd.extend([
                        "-e", "LOCIRA_MODELS_DIR=/opt/locira-models",
                        "-v", f"{models_dir.resolve()}:/opt/locira-models:ro",
                    ])
                dcmd.extend([
                    image_tag,
                    "sh", "-c",
                    f'python3 -c "{bootstrap_py}" && exec /usr/local/bin/locira ui --host 0.0.0.0 --port 8777 --project /lab/brain/workspace',
                ])
                try:
                    subprocess.run(dcmd, check=True, capture_output=True, text=True, timeout=30)
                except subprocess.CalledProcessError as exc:
                    err_txt = (exc.stderr or exc.stdout or str(exc)).strip()
                    stop_host_brain_ui()
                    return False, f"Failed to launch Brain Viewer container: {err_txt[:300]}"
                except Exception as exc:
                    stop_host_brain_ui()
                    return False, f"Failed to launch Brain Viewer container: {exc}"

                if not wait_http_ready("http://127.0.0.1:8791/v1/projects", timeout=15.0):
                    logs_tail = ""
                    try:
                        lp = subprocess.run(
                            ["docker", "logs", "--tail", "40", BRAIN_UI_CONTAINER],
                            capture_output=True,
                            text=True,
                            timeout=5,
                        )
                        logs_tail = (lp.stderr or lp.stdout or "").strip()
                    except Exception:
                        pass
                    stop_host_brain_ui()
                    return False, f"Containerized Brain Viewer failed to start: {logs_tail[:300]}"

                brain_ui_state["container"] = BRAIN_UI_CONTAINER
                brain_ui_state["profile"] = eff_profile
                brain_ui_state["track"] = eff_track
                return True, f"Brain Viewer container ready for {eff_profile} ({eff_track}) [YOLO sandbox]"

            locira_bin = find_locira_bin()
            if not locira_bin:
                return False, "locira binary not found on PATH or in ~/.local/bin"

            env = os.environ.copy()
            env["LOCIRA_HOME"] = str(locira_home.resolve())
            if (models_dir / "manifest.json").is_file():
                env["LOCIRA_MODELS_DIR"] = str(models_dir.resolve())

            proc = subprocess.Popen(
                [
                    locira_bin,
                    "ui",
                    "--host",
                    "127.0.0.1",
                    "--port",
                    "8791",
                    "--project",
                    str(proj_ws.resolve()),
                ],
                cwd=str(proj_ws.resolve()),
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            if not wait_port_open("127.0.0.1", 8791, timeout=4.0):
                brain_ui_state["proc"] = proc
                stop_host_brain_ui()
                return False, "Brain Viewer failed to listen on 127.0.0.1:8791"

            brain_ui_state["proc"] = proc
            brain_ui_state["profile"] = eff_profile
            brain_ui_state["track"] = eff_track
            return True, f"Brain Viewer started for {eff_profile} ({eff_track})"

    def check_active_pid() -> tuple[bool, int | None, str | None]:
        cur_run_file = RUNS_DIR / "current_run.txt"
        cur_rid = None
        if cur_run_file.is_file():
            try:
                cur_rid = Path(cur_run_file.read_text().strip()).name
            except Exception:
                cur_rid = None

        with lock:
            p = active_proc.get("proc")
            if p is not None and p.poll() is None:
                return True, p.pid, cur_rid
            active_proc["proc"] = None

        pid_file = RUNS_DIR / "current.pid"
        if pid_file.is_file():
            try:
                pid = int(pid_file.read_text().strip())
                os.kill(pid, 0)
                return True, pid, cur_rid
            except Exception:
                pass
        return False, None, None

    def summarize_runs() -> tuple[list[dict[str, Any]], str | None]:
        live, _pid, active_rid = check_active_pid()
        summaries = []
        raw_dirs = [rd for rd in RUNS_DIR.iterdir() if rd.is_dir() and not rd.name.startswith(".")]
        raw_dirs.sort(key=lambda d: d.name)
        for idx, rd in enumerate(raw_dirs, start=1):
            is_live = bool(live and active_rid == rd.name)
            st, metrics, _ = read_run_data(rd, is_live=is_live)
            if not st and not metrics:
                continue
            latest = metrics[-1] if metrics else None
            loc = ((latest or {}).get("arms") or {}).get("locira") or {}
            ctl = ((latest or {}).get("arms") or {}).get("control") or {}
            h2h = (latest or {}).get("h2h") or {}
            rec = h2h.get("task_record") or {}
            lp = float(loc.get("pass_rate", 0.0))
            cp = float(ctl.get("pass_rate", 0.0))
            winner = h2h.get("winner") or ("locira" if lp > cp else ("control" if cp > lp else "tie"))
            st_val = st.get("status", "unknown")
            if not is_live and st_val in ("initializing", "running"):
                st_val = "interrupted"
            run_num = int(st.get("run_number") or idx)
            ctl_mem = st.get("control_memory", "none")
            is_skip = ctl_mem == "skip"

            loc_passed = int(loc.get("passed", 0) or 0)
            loc_total = int(loc.get("total", 0) or 0)
            ctl_passed = 0 if is_skip else int(ctl.get("passed", 0) or 0)
            ctl_total = 0 if is_skip else int(ctl.get("total", 0) or 0)

            loc_time = round(float(loc.get("total_elapsed_s", 0.0) or 0.0), 2)
            ctl_time = 0.0 if is_skip else round(float(ctl.get("total_elapsed_s", 0.0) or 0.0), 2)

            loc_tok = int(loc.get("total_tokens", 0) or 0)
            ctl_tok = 0 if is_skip else int(ctl.get("total_tokens", 0) or 0)

            loc_tasks = loc.get("tasks") or []
            ctl_tasks = [] if is_skip else (ctl.get("tasks") or [])
            loc_timeouts = sum(1 for t in loc_tasks if isinstance(t, dict) and t.get("timed_out"))
            ctl_timeouts = 0 if is_skip else sum(1 for t in ctl_tasks if isinstance(t, dict) and t.get("timed_out"))

            study_totals = st.get("study_totals") or {}
            study_loc = study_totals.get("locira") or {}
            study_ctl = study_totals.get("control") or {}

            summaries.append(
                {
                    "run_id": rd.name,
                    "run_number": run_num,
                    "agent": st.get("agent", "hermes"),
                    "track": st.get("track", "-"),
                    "model": st.get("model", "-"),
                    "brain_profile": st.get("brain_profile", "fresh"),
                    "control_memory": ctl_mem,
                    "control_label": st.get("control_label", "Control"),
                    "status": "running" if is_live else st_val,
                    "is_live": is_live,
                    "latest_cycle": latest["cycle"] if latest else st.get("current_cycle", 0),
                    "locira_pass_rate": lp,
                    "control_pass_rate": 0.0 if is_skip else cp,
                    "delta_pp": 0.0 if is_skip else round(lp - cp, 1),
                    "winner": "locira" if is_skip else winner,
                    "h2h_record": "Locira only" if is_skip else f"{rec.get('locira_wins', 0)}-{rec.get('control_wins', 0)}-{rec.get('ties', 0)}",
                    "locira_tps": loc.get("avg_output_tps", 0.0),
                    "control_tps": 0.0 if is_skip else ctl.get("avg_output_tps", 0.0),
                    "locira_avg_turns": loc.get("avg_turns", 0.0),
                    "control_avg_turns": 0.0 if is_skip else ctl.get("avg_turns", 0.0),
                    "locira_avg_time": loc.get("avg_elapsed_s", 0.0),
                    "control_avg_time": 0.0 if is_skip else ctl.get("avg_elapsed_s", 0.0),
                    "locira_passed": loc_passed,
                    "locira_total": loc_total,
                    "control_passed": ctl_passed,
                    "control_total": ctl_total,
                    "locira_total_time": loc_time,
                    "control_total_time": ctl_time,
                    "locira_total_tokens": loc_tok,
                    "control_total_tokens": ctl_tok,
                    "locira_input_tokens": int(loc.get("input_tokens", 0) or 0),
                    "control_input_tokens": 0 if is_skip else int(ctl.get("input_tokens", 0) or 0),
                    "locira_output_tokens": int(loc.get("output_tokens", 0) or 0),
                    "control_output_tokens": 0 if is_skip else int(ctl.get("output_tokens", 0) or 0),
                    "locira_reasoning_tokens": int(loc.get("reasoning_tokens", 0) or 0),
                    "control_reasoning_tokens": 0 if is_skip else int(ctl.get("reasoning_tokens", 0) or 0),
                    "locira_cache_read_tokens": int(loc.get("cache_read_tokens", 0) or 0),
                    "control_cache_read_tokens": 0 if is_skip else int(ctl.get("cache_read_tokens", 0) or 0),
                    "locira_avg_tokens": float(loc.get("avg_tokens_per_task", 0.0) or 0.0),
                    "control_avg_tokens": 0.0 if is_skip else float(ctl.get("avg_tokens_per_task", 0.0) or 0.0),
                    "locira_total_turns": int(loc.get("total_turns", 0) or 0),
                    "control_total_turns": 0 if is_skip else int(ctl.get("total_turns", 0) or 0),
                    "locira_total_tool_calls": int(loc.get("total_tool_calls", 0) or 0),
                    "control_total_tool_calls": 0 if is_skip else int(ctl.get("total_tool_calls", 0) or 0),
                    "locira_timeouts": loc_timeouts,
                    "control_timeouts": ctl_timeouts,
                    "locira_tokens_per_solved": round(loc_tok / loc_passed, 1) if loc_passed > 0 else 0.0,
                    "control_tokens_per_solved": round(ctl_tok / ctl_passed, 1) if ctl_passed > 0 else 0.0,
                    "locira_time_per_solved": round(loc_time / loc_passed, 2) if loc_passed > 0 else 0.0,
                    "control_time_per_solved": round(ctl_time / ctl_passed, 2) if ctl_passed > 0 else 0.0,
                    "study_locira_tokens": int(study_loc.get("total_tokens", 0) or 0),
                    "study_control_tokens": 0 if is_skip else int(study_ctl.get("total_tokens", 0) or 0),
                    "brain_items": (st.get("locira_telemetry") or {}).get("items", 0),
                }
            )
        summaries.sort(key=lambda x: (x["run_number"], x["run_id"]))
        return summaries, active_rid

    def find_stock_baseline_arm(track: str) -> dict[str, Any] | None:
        candidates: list[tuple[int, str, dict[str, Any]]] = []
        raw_dirs = [rd for rd in RUNS_DIR.iterdir() if rd.is_dir() and not rd.name.startswith(".")]
        for idx, rd in enumerate(raw_dirs, start=1):
            st, metrics, _ = read_run_data(rd, is_live=False)
            if not st or not metrics:
                continue
            if st.get("control_memory") == "skip":
                continue
            if track and st.get("track") != track:
                continue
            latest = metrics[-1]
            ctl_arm = ((latest or {}).get("arms") or {}).get("control") or {}
            if not (ctl_arm.get("tasks") or []):
                continue
            run_num = int(st.get("run_number") or idx)
            candidates.append(
                (
                    run_num,
                    rd.name,
                    {
                        "run_number": run_num,
                        "run_id": rd.name,
                        "label": st.get("control_label", "Hermes Stock Brain"),
                        "arm": ctl_arm,
                    },
                )
            )
        if not candidates:
            return None
        candidates.sort(key=lambda x: (x[0], x[1]))
        return candidates[-1][2]

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, fmt: str, *args: Any) -> None:
            return

        def _send_json(self, code: int, obj: Any) -> None:
            body = json.dumps(obj).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def _read_json_body(self) -> dict[str, Any]:
            length = int(self.headers.get("Content-Length", "0") or "0")
            raw = self.rfile.read(length) if length > 0 else b"{}"
            return json.loads(raw.decode("utf-8")) if raw.strip() else {}

        def do_GET(self) -> None:
            path = self.path.split("?", 1)[0]
            if path == "/api/tracks":
                return self._send_json(200, {"tracks": list_tracks()})
            if path == "/api/brains":
                return self._send_json(200, {"brains": list_brains()})
            if path == "/api/runs":
                runs, active_rid = summarize_runs()
                return self._send_json(
                    200,
                    {
                        "runs": runs,
                        "active_run_id": active_rid,
                        "brains": list_brains(),
                        "sleep_running": bool(sleep_state.get("running")),
                    },
                )
            if path == "/api/sleep/log":
                log_text = ""
                if SLEEP_LOG_PATH.is_file():
                    try:
                        lines = SLEEP_LOG_PATH.read_text(encoding="utf-8", errors="replace").splitlines()
                        log_text = "\n".join(lines[-200:])
                    except Exception:
                        log_text = ""
                return self._send_json(
                    200,
                    {
                        "running": bool(sleep_state.get("running")),
                        "brain_profile": sleep_state.get("brain_profile"),
                        "track": sleep_state.get("track"),
                        "log": log_text,
                        "result": sleep_state.get("result"),
                        "error": sleep_state.get("error"),
                    },
                )
            if path.startswith("/api/run/"):
                rid = Path(unquote(path[len("/api/run/") :])).name
                rdir = RUNS_DIR / rid
                if not rdir.is_dir():
                    return self._send_json(404, {"error": f"Run '{rid}' not found"})
                live, _pid, active_rid = check_active_pid()
                st, metrics, log_tail = read_run_data(rdir, is_live=bool(live and active_rid == rid))
                stock_ref = find_stock_baseline_arm(st.get("track", "")) if st.get("control_memory") == "skip" else None
                return self._send_json(200, {"state": st, "metrics": metrics, "log_tail": log_tail, "stock_baseline_ref": stock_ref})

            runs, active_rid = summarize_runs()
            pick_id = active_rid or (runs[-1]["run_id"] if runs else "")
            if pick_id and (RUNS_DIR / pick_id).is_dir():
                is_live_pick = any(r["run_id"] == pick_id and r.get("is_live") for r in runs)
                st, metrics, log_tail = read_run_data(RUNS_DIR / pick_id, is_live=is_live_pick)
            else:
                st, metrics, log_tail = {"status": "idle", "phase": "ready"}, [], ""
            stock_ref = find_stock_baseline_arm(st.get("track", "")) if st.get("control_memory") == "skip" else None

            html_bytes = render_dashboard_html(
                st,
                metrics,
                control_enabled=True,
                tracks=list_tracks(),
                brains=list_brains(),
                runs=runs,
                log_tail=log_tail,
                stock_baseline_ref=stock_ref,
            ).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(html_bytes)))
            self.end_headers()
            self.wfile.write(html_bytes)

        def do_POST(self) -> None:
            path = self.path.split("?", 1)[0]
            if path == "/api/start":
                live, pid, rid = check_active_pid()
                if live:
                    return self._send_json(409, {"ok": False, "error": f"Test already running (PID {pid}, run {rid})"})
                if sleep_state.get("running"):
                    return self._send_json(409, {"ok": False, "error": "Sleep & Dream is currently running — wait for it to finish first."})
                try:
                    req = self._read_json_body()
                except Exception as exc:
                    return self._send_json(400, {"ok": False, "error": f"Invalid JSON: {exc}"})

                track = str(req.get("track") or "zig-latest").strip()
                if not (TRACKS_DIR / track).is_dir():
                    return self._send_json(400, {"ok": False, "error": f"Unknown track: {track}"})

                agent = str(req.get("agent") or "hermes").strip().lower()
                if agent not in ("hermes", "pi"):
                    agent = "hermes"

                run_id = f"{track}_{time.strftime('%Y%m%d_%H%M%S')}"
                run_dir = RUNS_DIR / run_id
                run_dir.mkdir(parents=True, exist_ok=True)
                log_f = (RUNS_DIR / "arena_campaign.log").open("a", encoding="utf-8")

                model = str(req.get("model") or "Inkling-2-Mini-IQ4R").strip()
                ctl_ep = str(req.get("control_endpoint") or "http://host.docker.internal:8000/v1").strip()
                loc_ep = str(req.get("locira_endpoint") or "http://host.docker.internal:8000/v1").strip()
                brain_profile = str(req.get("brain_profile") or "main").strip() or "main"
                control_memory = str(req.get("control_memory") or "hermes-stock").strip()
                if control_memory not in ("hermes-stock", "none", "skip"):
                    control_memory = "hermes-stock"
                reasoning = str(req.get("reasoning") or "max").strip().lower()
                if reasoning not in ("none", "minimal", "low", "medium", "high", "xhigh", "max"):
                    reasoning = "max"

                cmd = [
                    sys.executable,
                    "-u",
                    str(LAB_DIR / "orchestrator.py"),
                    "--no-dashboard-server",
                    "--run-id",
                    run_id,
                    "--track",
                    track,
                    "--agent",
                    agent,
                    "--model",
                    model,
                    "--reasoning",
                    reasoning,
                    "--control-endpoint",
                    ctl_ep,
                    "--locira-endpoint",
                    loc_ep,
                    "--brain-profile",
                    brain_profile,
                    "--control-memory",
                    control_memory,
                    "--repeat-runs",
                    str(int(req.get("repeat_runs", 0))),
                    "--eval-every",
                    str(int(req.get("eval_every", 2))),
                    "--sleep-every",
                    str(int(req.get("sleep_every", 1))),
                    "--exam-web",
                    "on" if req.get("exam_web") == "on" else "off",
                    "--exam-time-limit",
                    str(int(req.get("exam_time_limit", 600))),
                    "--study-time-limit",
                    str(int(req.get("study_time_limit", 600))),
                    "--max-turns",
                    str(max(5, int(req.get("max_turns", 60)))),
                    "--max-cycles",
                    str(int(req.get("max_cycles", 4))),
                    "--exam-subset",
                    str(int(req.get("exam_subset", 0))),
                    "--web-min-interval",
                    str(float(req.get("web_min_interval", 25.0))),
                    "--web-max-per-hour",
                    str(int(req.get("web_max_per_hour", 24))),
                    "--web-max-per-session",
                    str(int(req.get("web_max_per_session", 3))),
                ]
                if req.get("serialize_llm"):
                    cmd.append("--serialize-llm")
                if req.get("no_seeds"):
                    cmd.append("--no-seeds")

                stop_host_brain_ui()
                proc = subprocess.Popen(
                    cmd,
                    cwd=str(LAB_DIR.parent),
                    stdout=log_f,
                    stderr=subprocess.STDOUT,
                    start_new_session=True,
                )
                with lock:
                    active_proc["proc"] = proc
                return self._send_json(200, {"ok": True, "pid": proc.pid, "run_id": run_id})

            if path == "/api/brain-ui/open":
                try:
                    req = self._read_json_body()
                except Exception:
                    req = {}
                ok, msg = ensure_host_brain_ui(
                    req.get("brain_profile"),
                    req.get("track"),
                    model=req.get("model"),
                    endpoint=req.get("locira_endpoint"),
                    reasoning=req.get("reasoning"),
                )
                return self._send_json(
                    200 if ok else 500,
                    {
                        "ok": ok,
                        "url": "http://127.0.0.1:8791/",
                        "brain_profile": brain_ui_state.get("profile") or req.get("brain_profile"),
                        "track": brain_ui_state.get("track") or req.get("track"),
                        "message": msg,
                    },
                )

            if path == "/api/stop":
                live, pid, rid = check_active_pid()
                if live and pid is not None:
                    try:
                        os.killpg(os.getpgid(pid), signal.SIGTERM)
                    except OSError:
                        try:
                            os.kill(pid, signal.SIGTERM)
                        except OSError:
                            pass
                subprocess.run([str(LAB_DIR / "stop.sh")], capture_output=True, timeout=60)
                for fname in ("current.pid", "current_run.txt"):
                    try:
                        (RUNS_DIR / fname).unlink(missing_ok=True)
                    except OSError:
                        pass
                stopped_profile = None
                stopped_track = None
                if RUNS_DIR.is_dir():
                    for rdir in RUNS_DIR.iterdir():
                        if not rdir.is_dir() or rdir.name.startswith("."):
                            continue
                        sf = rdir / "state.json"
                        if not sf.is_file():
                            continue
                        try:
                            sdata = json.loads(sf.read_text(encoding="utf-8"))
                            if sdata.get("status") in ("running", "initializing") or (rid and rdir.name == rid):
                                if rid and rdir.name == rid:
                                    stopped_profile = sdata.get("brain_profile")
                                    stopped_track = sdata.get("track")
                                if sdata.get("status") in ("running", "initializing"):
                                    sdata["status"] = "stopped"
                                    sdata["phase"] = "stopped by user"
                                sdata.pop("live_exam", None)
                                sdata["is_live"] = False
                                sf.write_text(json.dumps(sdata, indent=2), encoding="utf-8")
                        except Exception:
                            pass
                with lock:
                    active_proc["proc"] = None
                ensure_host_brain_ui(stopped_profile, stopped_track)
                return self._send_json(200, {"ok": True, "stopped": True, "run_id": rid})

            if path == "/api/sleep":
                live, pid, rid = check_active_pid()
                if live:
                    return self._send_json(409, {"ok": False, "error": f"Cannot run manual sleep while run {rid} (PID {pid}) is active."})
                if sleep_state.get("running"):
                    return self._send_json(409, {"ok": False, "error": "Sleep & Dream is already running."})
                try:
                    req = self._read_json_body()
                except Exception:
                    req = {}
                track = str(req.get("track") or "zig-latest").strip()
                agent = str(req.get("agent") or "hermes").strip().lower()
                if agent not in ("hermes", "pi"):
                    agent = "hermes"
                brain_profile = re.sub(r"[^a-zA-Z0-9._-]", "_", str(req.get("brain_profile") or "main").strip()) or "main"
                if brain_profile == "fresh":
                    return self._send_json(400, {"ok": False, "error": "Select a persistent brain profile (not 'fresh') to sleep & consolidate."})
                model = str(req.get("model") or "Inkling-2-Mini-IQ4R").strip()
                loc_ep = str(req.get("locira_endpoint") or "http://host.docker.internal:8000/v1").strip()

                brain_root = BRAINS_DIR / brain_profile
                locira_home = brain_root / "locira_home"
                proj_ws = brain_root / "projects" / track
                locira_home.mkdir(parents=True, exist_ok=True)
                proj_ws.mkdir(parents=True, exist_ok=True)

                image_tag = f"locira-hermes-lab-{track}:latest"
                models_dir = Path.home() / ".locira" / "models"
                stop_host_brain_ui()

                sleep_state["running"] = True
                sleep_state["result"] = None
                sleep_state["error"] = None
                sleep_state["brain_profile"] = brain_profile
                sleep_state["track"] = track

                SLEEP_LOG_PATH.write_text(
                    f"[sleep] Starting 4-pass Sleep, Dreaming & RSI on brain='{brain_profile}' track='{track}' model='{model}'...\n",
                    encoding="utf-8",
                )

                td_path = Path(tempfile.mkdtemp(prefix="locira_sleep_"))
                base_cfg = Path.home() / ".locira" / "config.toml"
                if base_cfg.is_file():
                    raw_cfg = base_cfg.read_text(encoding="utf-8")
                    raw_cfg = re.sub(r"(?ms)^\[project\][ \t]*\n.*?(?=^\[|\Z)", "", raw_cfg)
                    raw_cfg = re.sub(r'(?m)^(api_key\s*=\s*).*$', r'\1""', raw_cfg)
                    (td_path / "base_config.toml").write_text(raw_cfg.lstrip(), encoding="utf-8")

                dcmd = [
                    "docker", "run", "--rm",
                    "--cap-drop=ALL", "--security-opt=no-new-privileges:true",
                    "--add-host=host.docker.internal:host-gateway",
                    "-p", "127.0.0.1:8791:8777",
                    "-v", f"{td_path.resolve()}:/lab/state:rw",
                    "-v", f"{locira_home.resolve()}:/lab/brain/locira_home:rw",
                    "-v", f"{proj_ws.resolve()}:/lab/brain/workspace:rw",
                ]
                if (models_dir / "manifest.json").exists():
                    dcmd.extend(["-v", f"{models_dir.resolve()}:/opt/locira-models:ro"])
                dcmd.extend([
                    image_tag, "sh", "-c",
                    f"python3 -u /opt/lab/worker.py init --agent '{agent}' --arm locira --memory-backend locira --endpoint '{loc_ep}' --model '{model}' >/dev/null && "
                    "(locira ui --host 0.0.0.0 --port 8777 --project /lab/brain/workspace </dev/null >/dev/null 2>&1 &) && "
                    f"python3 -u /opt/lab/worker.py sleep-and-backup --agent '{agent}' --arm locira"
                ])

                def _sleep_worker() -> None:
                    last_nonempty = ""
                    try:
                        proc = subprocess.Popen(
                            dcmd,
                            stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT,
                            text=True,
                            bufsize=1,
                        )
                        sleep_state["proc"] = proc
                        with SLEEP_LOG_PATH.open("a", encoding="utf-8", errors="replace") as lf:
                            if proc.stdout is not None:
                                for line in proc.stdout:
                                    lf.write(line)
                                    lf.flush()
                                    if line.strip():
                                        last_nonempty = line.strip()
                        rc = proc.wait(timeout=1200)
                        if rc != 0:
                            sleep_state["error"] = f"Sleep container exited {rc}: {last_nonempty[:240]}"
                        else:
                            try:
                                sleep_state["result"] = json.loads(last_nonempty) if last_nonempty.startswith("{") else {"ok": True}
                            except Exception:
                                sleep_state["result"] = {"ok": True}
                    except Exception as exc:
                        sleep_state["error"] = str(exc)
                        try:
                            with SLEEP_LOG_PATH.open("a", encoding="utf-8") as lf:
                                lf.write(f"\n[sleep] Error: {exc}\n")
                        except Exception:
                            pass
                    finally:
                        sleep_state["proc"] = None
                        sleep_state["running"] = False
                        shutil.rmtree(td_path, ignore_errors=True)
                        ensure_host_brain_ui(brain_profile, track)

                threading.Thread(target=_sleep_worker, daemon=True).start()
                return self._send_json(
                    200,
                    {"ok": True, "started": True, "brain_profile": brain_profile, "track": track},
                )

            return self._send_json(404, {"error": "Not found"})

    init_runs, _ = summarize_runs()
    if not check_active_pid()[0]:
        latest_r = init_runs[-1] if init_runs else {}
        ensure_host_brain_ui(latest_r.get("brain_profile"), latest_r.get("track"))

    srv = ThreadingHTTPServer((args.host, args.port), Handler)
    print(f"[arena-ui] Persistent Leaderboard & Control Center listening on http://{args.host}:{args.port}/", flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        stop_host_brain_ui()
        srv.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
