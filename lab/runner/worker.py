#!/usr/bin/env python3
"""In-container execution worker for Control vs. Locira self-improvement cycles."""
from __future__ import annotations

import argparse
import concurrent.futures
import contextlib
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

HERMES_HOME = Path("/home/labuser/.hermes")
PI_HOME = Path("/home/labuser/.pi/agent")
STATE_DIR = Path("/lab/state")
BRAIN_DIR = Path("/lab/brain")
LOCIRA_HOME = (BRAIN_DIR / "locira_home") if (BRAIN_DIR / "locira_home").is_dir() else (STATE_DIR / "locira_home")
WORKSPACE_DIR = (BRAIN_DIR / "workspace") if (BRAIN_DIR / "workspace").is_dir() else (STATE_DIR / "workspace")
HERMES_STOCK_DIR = BRAIN_DIR / "hermes_stock"
SCRATCH_DIR = WORKSPACE_DIR / "scratch"
MODELS_DIR = Path("/opt/locira-models")
TRACK_DIR = Path("/opt/track")
LOCIRA_BIN = "/usr/local/bin/locira"
HERMES_BIN = "/usr/local/bin/hermes"
PI_BIN = shutil.which("pi") or "/usr/local/bin/pi"
LOG_FILE = STATE_DIR / "worker.log"


def log(msg: str) -> None:
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    ts = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    with LOG_FILE.open("a", encoding="utf-8") as f:
        f.write(f"[{ts}] {msg}\n")


def base_env(arm: str) -> dict[str, str]:
    env = os.environ.copy()
    env["HOME"] = "/home/labuser"
    env["HERMES_HOME"] = str(HERMES_HOME)
    env["OPENAI_API_KEY"] = "local"
    env["PATH"] = "/usr/local/bin:/usr/bin:/bin"
    if arm == "locira":
        env["LOCIRA_HOME"] = str(LOCIRA_HOME)
        env["LOCIRA_PROJECT_ROOT"] = str(WORKSPACE_DIR)
        if (MODELS_DIR / "manifest.json").exists():
            env["LOCIRA_MODELS_DIR"] = str(MODELS_DIR)
    else:
        env.pop("LOCIRA_HOME", None)
        env.pop("LOCIRA_PROJECT_ROOT", None)
        env.pop("LOCIRA_MODELS_DIR", None)
    return env


def run_locira(args: list[str], *, use_project: bool = True, timeout: int = 420) -> Any:
    cmd = [LOCIRA_BIN]
    if use_project:
        cmd.extend(["--project", str(WORKSPACE_DIR)])
    cmd.extend(["--json", *args])
    p = subprocess.run(
        cmd,
        cwd=str(WORKSPACE_DIR),
        env=base_env("locira"),
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if p.returncode != 0:
        raise RuntimeError(f"locira {' '.join(args)} failed ({p.returncode}): {p.stderr.strip() or p.stdout.strip()}")
    out = p.stdout.strip()
    if not out:
        return {}
    try:
        return json.loads(out)
    except json.JSONDecodeError:
        return {"raw": out}


@contextlib.contextmanager
def use_hermes_config(variant: str):
    """Temporarily activate config_study.yaml | config_exam_closed.yaml | config_exam_open.yaml."""
    active = HERMES_HOME / "config.yaml"
    target = HERMES_HOME / f"config_{variant}.yaml"
    study = HERMES_HOME / "config_study.yaml"
    if target.exists():
        shutil.copy2(target, active)
    try:
        yield
    finally:
        if study.exists():
            shutil.copy2(study, active)


def get_hermes_max_rowid() -> int:
    db_path = HERMES_HOME / "state.db"
    if not db_path.exists():
        return 0
    try:
        con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=2.0)
        try:
            row = con.execute("SELECT COALESCE(MAX(rowid), 0) FROM sessions").fetchone()
            return int(row[0]) if row and row[0] is not None else 0
        finally:
            con.close()
    except Exception:
        return 0


def read_hermes_usage_since(before_rowid: int, fallback_elapsed_s: float = 0.0) -> dict[str, Any]:
    """Read aggregated token, turn, tool-call, and TPS telemetry from Hermes state.db."""
    db_path = HERMES_HOME / "state.db"
    empty = {
        "input_tokens": 0,
        "output_tokens": 0,
        "cache_read_tokens": 0,
        "cache_write_tokens": 0,
        "reasoning_tokens": 0,
        "total_tokens": 0,
        "turns": 0,
        "tool_calls": 0,
        "messages": 0,
        "llm_duration_s": round(fallback_elapsed_s, 2),
        "output_tps": 0.0,
    }
    if not db_path.exists():
        return empty
    try:
        con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=2.0)
        try:
            rows = con.execute(
                """
                SELECT
                    COALESCE(input_tokens, 0),
                    COALESCE(output_tokens, 0),
                    COALESCE(cache_read_tokens, 0),
                    COALESCE(cache_write_tokens, 0),
                    COALESCE(reasoning_tokens, 0),
                    COALESCE(api_call_count, 0),
                    COALESCE(tool_call_count, 0),
                    COALESCE(message_count, 0),
                    started_at,
                    ended_at
                FROM sessions
                WHERE rowid > ?
                ORDER BY rowid ASC
                """,
                (before_rowid,),
            ).fetchall()
        finally:
            con.close()
    except Exception:
        return empty

    if not rows:
        return empty

    in_tok = sum(int(r[0] or 0) for r in rows)
    out_tok = sum(int(r[1] or 0) for r in rows)
    cr_tok = sum(int(r[2] or 0) for r in rows)
    cw_tok = sum(int(r[3] or 0) for r in rows)
    rs_tok = sum(int(r[4] or 0) for r in rows)
    turns = sum(int(r[5] or 0) for r in rows)
    tool_calls = sum(int(r[6] or 0) for r in rows)
    messages = sum(int(r[7] or 0) for r in rows)
    dur_s = 0.0
    for r in rows:
        if r[8] is not None and r[9] is not None:
            dur_s += max(0.0, float(r[9]) - float(r[8]))
    if dur_s <= 0.01:
        dur_s = max(0.01, float(fallback_elapsed_s))

    return {
        "input_tokens": in_tok,
        "output_tokens": out_tok,
        "cache_read_tokens": cr_tok,
        "cache_write_tokens": cw_tok,
        "reasoning_tokens": rs_tok,
        "total_tokens": in_tok + out_tok,
        "turns": turns,
        "tool_calls": tool_calls,
        "messages": messages,
        "llm_duration_s": round(dur_s, 2),
        "output_tps": round(out_tok / max(0.01, dur_s), 1),
    }


def run_hermes(
    *,
    arm: str,
    prompt: str,
    workdir: Path,
    max_turns: int = 60,
    timeout: int = 300,
    run_budget: int | None = None,
    reasoning: str | None = None,
) -> dict[str, Any]:
    workdir.mkdir(parents=True, exist_ok=True)
    qfile = workdir / ".hermes_prompt.txt"
    qfile.write_text(prompt, encoding="utf-8")
    cmd = [
        HERMES_BIN,
        "chat",
        "-Q",
        "--oneshot",
        "--yolo",
        "--in",
        str(workdir),
        "--max-turns",
        str(max_turns),
        "--query-file",
        str(qfile),
    ]
    if run_budget and run_budget > 0:
        cmd.extend(["--run-budget", str(run_budget)])
        timeout = max(timeout, run_budget + 30) if timeout is None else (run_budget + 30)
    if reasoning:
        cmd.extend(["--reasoning", reasoning])

    t0 = time.perf_counter()
    before_rowid = get_hermes_max_rowid()
    try:
        p = subprocess.run(
            cmd,
            cwd=str(workdir),
            env=base_env(arm),
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        elapsed_s = round(time.perf_counter() - t0, 2)
        return {
            "returncode": p.returncode,
            "timed_out": False,
            "elapsed_s": elapsed_s,
            "usage": read_hermes_usage_since(before_rowid, elapsed_s),
            "stdout_tail": p.stdout[-800:],
            "stderr_tail": p.stderr[-500:],
        }
    except subprocess.TimeoutExpired as exc:
        elapsed_s = round(time.perf_counter() - t0, 2)
        return {
            "returncode": -1,
            "timed_out": True,
            "elapsed_s": elapsed_s,
            "usage": read_hermes_usage_since(before_rowid, elapsed_s),
            "stdout_tail": (exc.stdout or "")[-400:] if isinstance(exc.stdout, str) else "",
            "stderr_tail": f"Timed out after {timeout}s",
        }
    finally:
        with contextlib.suppress(OSError):
            qfile.unlink()


def load_agent_meta() -> dict[str, Any]:
    meta_path = STATE_DIR / "agent_meta.json"
    if meta_path.is_file():
        try:
            data = json.loads(meta_path.read_text(encoding="utf-8"))
            if isinstance(data, dict):
                return data
        except Exception:
            pass
    return {"agent": "hermes", "model": "Inkling-2-Mini-IQ4R", "reasoning": "low", "max_turns": 60}


def _map_pi_thinking(reasoning: str | None) -> str:
    norm = (reasoning or "low").strip().lower()
    if norm == "none":
        return "off"
    if norm == "max":
        return "xhigh"
    if norm in ("off", "minimal", "low", "medium", "high", "xhigh"):
        return norm
    return "low"


def parse_pi_jsonl_usage(stdout: str, fallback_elapsed_s: float = 0.0) -> tuple[dict[str, Any], str]:
    """Parse Pi --mode json JSONL events into standard lab telemetry and last assistant text."""
    in_tok = 0
    out_tok = 0
    cr_tok = 0
    cw_tok = 0
    rs_tok = 0
    turns = 0
    tool_calls = 0
    messages = 0
    dur_ms = 0.0
    fallback_agent_msgs: list[dict[str, Any]] = []
    last_text = ""

    for raw_ln in (stdout or "").splitlines():
        ln = raw_ln.strip()
        if not ln.startswith("{"):
            continue
        try:
            ev = json.loads(ln)
        except json.JSONDecodeError:
            continue
        etype = ev.get("type")
        if etype == "tool_execution_start":
            tool_calls += 1
        elif etype == "message_end":
            messages += 1
            msg = ev.get("message") or {}
            if msg.get("role") == "assistant":
                turns += 1
                u = msg.get("usage") or {}
                in_tok += int(u.get("input", 0) or 0)
                out_tok += int(u.get("output", 0) or 0)
                cr_tok += int(u.get("cacheRead", 0) or 0)
                cw_tok += int(u.get("cacheWrite", 0) or 0)
                rs_tok += int(u.get("reasoning", 0) or 0)
                dur_ms += float(msg.get("durationMs", 0) or 0.0)
                for blk in msg.get("content") or []:
                    if isinstance(blk, dict) and blk.get("type") == "text" and blk.get("text"):
                        last_text = str(blk["text"])
        elif etype == "agent_end":
            msgs = ev.get("messages")
            if isinstance(msgs, list):
                fallback_agent_msgs = msgs

    if turns == 0 and fallback_agent_msgs:
        messages = len(fallback_agent_msgs)
        for msg in fallback_agent_msgs:
            if not isinstance(msg, dict):
                continue
            role = msg.get("role")
            if role == "toolResult":
                tool_calls += 1
            elif role == "assistant":
                turns += 1
                u = msg.get("usage") or {}
                in_tok += int(u.get("input", 0) or 0)
                out_tok += int(u.get("output", 0) or 0)
                cr_tok += int(u.get("cacheRead", 0) or 0)
                cw_tok += int(u.get("cacheWrite", 0) or 0)
                rs_tok += int(u.get("reasoning", 0) or 0)
                dur_ms += float(msg.get("durationMs", 0) or 0.0)

    dur_s = (dur_ms / 1000.0) if dur_ms > 10.0 else max(0.01, float(fallback_elapsed_s))
    usage = {
        "input_tokens": in_tok,
        "output_tokens": out_tok,
        "cache_read_tokens": cr_tok,
        "cache_write_tokens": cw_tok,
        "reasoning_tokens": rs_tok,
        "total_tokens": in_tok + out_tok,
        "turns": turns,
        "tool_calls": tool_calls,
        "messages": messages,
        "llm_duration_s": round(dur_s, 2),
        "output_tps": round(out_tok / max(0.01, dur_s), 1),
    }
    return usage, last_text


def run_pi(
    *,
    arm: str,
    prompt: str,
    workdir: Path,
    max_turns: int = 60,
    timeout: int = 300,
    run_budget: int | None = None,
    reasoning: str | None = None,
) -> dict[str, Any]:
    workdir.mkdir(parents=True, exist_ok=True)
    meta = load_agent_meta()
    model = str(meta.get("model") or "Inkling-2-Mini-IQ4R")
    eff_reasoning = reasoning if reasoning is not None else str(meta.get("reasoning") or "low")
    thinking = _map_pi_thinking(eff_reasoning)
    eff_timeout = int(run_budget) if (run_budget and run_budget > 0) else int(timeout)

    cmd = [
        PI_BIN,
        "--model",
        f"local/{model}",
        "--thinking",
        thinking,
        "--mode",
        "json",
        "--no-session",
        "--no-mcp",
    ]
    if arm != "locira":
        cmd.append("--no-extensions")
    cmd.extend(["-p", prompt])

    env = base_env(arm)
    env["PI_MAX_TURNS"] = str(max_turns)

    t0 = time.perf_counter()
    timed_out = False
    proc = subprocess.Popen(
        cmd,
        cwd=str(workdir),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        stdout, stderr = proc.communicate(timeout=eff_timeout)
        rc = proc.returncode
    except subprocess.TimeoutExpired:
        timed_out = True
        proc.terminate()
        try:
            stdout, stderr = proc.communicate(timeout=15)
        except subprocess.TimeoutExpired:
            proc.kill()
            stdout, stderr = proc.communicate()
        rc = -1

    elapsed_s = round(time.perf_counter() - t0, 2)
    usage, last_text = parse_pi_jsonl_usage(stdout or "", elapsed_s)
    return {
        "returncode": rc,
        "timed_out": timed_out,
        "elapsed_s": elapsed_s,
        "usage": usage,
        "stdout_tail": (last_text or stdout or "")[-800:],
        "stderr_tail": (f"Timed out after {eff_timeout}s\n" if timed_out else "") + (stderr or "")[-500:],
    }


def run_agent(
    *,
    agent: str,
    arm: str,
    prompt: str,
    workdir: Path,
    max_turns: int = 60,
    timeout: int = 300,
    run_budget: int | None = None,
    reasoning: str | None = None,
) -> dict[str, Any]:
    if agent == "pi":
        return run_pi(
            arm=arm,
            prompt=prompt,
            workdir=workdir,
            max_turns=max_turns,
            timeout=timeout,
            run_budget=run_budget,
            reasoning=reasoning,
        )
    return run_hermes(
        arm=arm,
        prompt=prompt,
        workdir=workdir,
        max_turns=max_turns,
        timeout=timeout,
        run_budget=run_budget,
        reasoning=reasoning,
    )


def verify_task(task: dict[str, Any], workdir: Path) -> dict[str, Any]:
    p = subprocess.run(
        [sys.executable, str(TRACK_DIR / "verify.py"), "--workdir", str(workdir)],
        input=json.dumps(task),
        capture_output=True,
        text=True,
        timeout=90,
    )
    if p.returncode != 0 and not p.stdout.strip():
        return {
            "passed": False,
            "compile_ok": False,
            "leak_free": False,
            "error_summary": p.stderr.strip()[:600] or f"verify.py exited {p.returncode}",
        }
    return json.loads(p.stdout)


def collect_locira_telemetry() -> dict[str, Any]:
    doc = run_locira(["doctor"], use_project=True)
    cur = run_locira(["curiosity", "status"], use_project=True)
    discoveries = run_locira(["curiosity", "discoveries"], use_project=True)
    lessons_raw = run_locira(["lesson", "list"], use_project=True)
    pokes_all = run_locira(["poke", "list", "--status", "all"], use_project=True)

    stage_counts = {"candidate": 0, "probationary": 0, "graduated": 0, "demoted": 0, "quarantined": 0}
    if isinstance(lessons_raw, list):
        for entry in lessons_raw:
            if isinstance(entry, list) and len(entry) == 2 and isinstance(entry[1], dict):
                st = str(entry[1].get("stage", "")).lower()
                if st in stage_counts:
                    stage_counts[st] += 1

    done_pokes = 0
    open_pokes = 0
    discovery_shares_open = 0
    if isinstance(pokes_all, list):
        for pk in pokes_all:
            if not isinstance(pk, dict):
                continue
            if pk.get("status") == "done":
                done_pokes += 1
            elif pk.get("status") == "open":
                if pk.get("kind") == "discovery_share":
                    discovery_shares_open += 1
                else:
                    open_pokes += 1

    stats = doc.get("stats") or {}
    by_region = stats.get("by_region") or {}
    recent_discoveries = []
    if isinstance(discoveries, list):
        for d in discoveries[-5:]:
            if isinstance(d, dict):
                recent_discoveries.append(
                    {
                        "id": d.get("id"),
                        "title": d.get("title", ""),
                        "topic": d.get("topic_path", ""),
                        "trust": d.get("trust_score"),
                    }
                )

    return {
        "onnx_active": bool((doc.get("inference") or {}).get("onnx_active")),
        "items": stats.get("items", 0),
        "links": stats.get("links", 0),
        "topics": stats.get("topics", 0),
        "warnings": by_region.get("amygdala", 0),
        "discoveries_count": cur.get("discoveries_count", len(discoveries) if isinstance(discoveries, list) else 0),
        "queued_seeds": cur.get("queued_seeds", 0),
        "pokes_done": done_pokes,
        "pokes_open": open_pokes,
        "discovery_shares_open": discovery_shares_open,
        "lessons": stage_counts,
        "recent_discoveries": recent_discoveries,
    }


def cmd_init(args: argparse.Namespace) -> int:
    agent = getattr(args, "agent", "hermes") or "hermes"
    memory_backend = args.memory_backend or ("locira" if args.arm == "locira" else "hermes-stock")
    setup_cmd = [
        sys.executable,
        "/opt/lab/setup_hermes.py",
        "--agent",
        agent,
        "--arm",
        args.arm,
        "--memory-backend",
        memory_backend,
        "--endpoint",
        args.endpoint,
        "--model",
        args.model,
        "--reasoning",
        args.reasoning,
        "--max-turns",
        str(args.max_turns),
        "--track-dir",
        str(TRACK_DIR),
    ]
    p = subprocess.run(setup_cmd, capture_output=True, text=True, check=True)
    setup_res = json.loads(p.stdout)

    track_meta = json.loads((TRACK_DIR / "track.json").read_text(encoding="utf-8"))
    ver_cmd = track_meta.get("compiler_version_cmd", ["true"])
    vp = subprocess.run(ver_cmd, capture_output=True, text=True)
    setup_res["compiler_version"] = (vp.stdout or vp.stderr).strip().splitlines()[0] if (vp.stdout or vp.stderr).strip() else ""
    if agent == "pi":
        pp = subprocess.run([PI_BIN, "--version"], env=base_env(args.arm), capture_output=True, text=True)
        setup_res["pi_version"] = (pp.stdout or pp.stderr).strip().splitlines()[0] if (pp.stdout or pp.stderr).strip() else ""
    else:
        hp = subprocess.run([HERMES_BIN, "--version"], env=base_env(args.arm), capture_output=True, text=True)
        setup_res["hermes_version"] = (hp.stdout or hp.stderr).strip().splitlines()[0] if (hp.stdout or hp.stderr).strip() else ""
    if memory_backend == "locira":
        setup_res["telemetry"] = collect_locira_telemetry()

    log(f"init agent={agent} arm={args.arm} backend={memory_backend} ok=True compiler={setup_res['compiler_version']}")
    print(json.dumps(setup_res))
    return 0


def _format_file_list(files: list[str]) -> str:
    quoted = [f"`{f}`" for f in files]
    if len(quoted) <= 1:
        return quoted[0] if quoted else ""
    if len(quoted) == 2:
        return f"{quoted[0]} and {quoted[1]}"
    return ", ".join(quoted[:-1]) + f", and {quoted[-1]}"


def build_practice_prompt(
    task: dict[str, Any],
    track_meta: dict[str, Any],
    arm: str,
    memory_backend: str,
    *,
    agent: str = "hermes",
) -> str:
    sol_file = task.get("solution_file", track_meta.get("solution_file", "solution.zig"))
    sol_files = task.get("solution_files") or track_meta.get("solution_files") or [sol_file]
    test_hint = track_meta.get("practice_test_hint", "zig test")
    mem_guide = ""
    if memory_backend == "locira":
        if agent == "pi":
            mem_guide = (
                "Before coding, check your recalled `<locira_memory>` context and optionally call `memory_recall` for relevant "
                "patterns, syntax rules, and Amygdala warnings on this topic.\n"
                "After verifying your solution with `bash`, save ONLY reusable methodology, tactics, tool/compiler rules, "
                "and pitfalls (**how** to derive solutions) back to Locira via `memory_remember` or `memory_lesson_add` — NEVER copy-paste full solutions "
                "or task-specific answers.\n"
            )
        else:
            mem_guide = (
                "Before coding, check your recalled Locira context and optionally call `memory_recall` / `locira_recall` for relevant "
                "patterns, syntax rules, and Amygdala warnings on this topic.\n"
                "After verifying your solution with the terminal, save ONLY reusable proof/coding methodology, tactics, compiler/API rules, "
                "and pitfalls (**how** to derive solutions) back to Locira via `memory_remember` / `locira_remember` — NEVER copy-paste full solutions "
                "or task-specific answers.\n"
            )
    elif memory_backend == "hermes-stock":
        if agent == "pi":
            mem_guide = (
                "Before coding, read `/home/labuser/.pi/agent/MEMORY.md` using `read` for any relevant patterns, tool syntax rules, or pitfalls you recorded earlier.\n"
                "After verifying your solution with `bash`, append ONLY reusable methodology, tactics, tool syntax rules, and pitfalls to "
                "`/home/labuser/.pi/agent/MEMORY.md` using `edit` or `write` — NEVER copy-paste full solutions or task-specific answers.\n"
            )
        else:
            mem_guide = (
                "Before coding, check your Hermes memory and saved skills (`memory` / `skill_view`) for relevant "
                "patterns, syntax rules, or pitfalls on this topic.\n"
                "After verifying your solution with the terminal, save ONLY reusable proof/coding methodology, tactics, compiler/API rules, "
                "and pitfalls (**how** to derive solutions) to your Hermes memory/skills (`memory` / `skill_manage`) — NEVER copy-paste full solutions "
                "or task-specific answers.\n"
            )
    if len(sol_files) > 1:
        files_fmt = _format_file_list(sol_files)
        write_req = f"- Write your implementation files ({files_fmt}) in the current working directory."
        keep_req = f"- Test your code in the current working directory using `{test_hint}` or a quick local test file (delete any temporary test files you create, keeping {files_fmt})."
    else:
        write_req = f"- Write your implementation to `{sol_file}` in the current working directory."
        keep_req = f"- Test your code in the current working directory using `{test_hint}` or a quick local test file (delete any temporary test files you create, keeping `{sol_file}`)."
    web_req = (
        "- Use terminal tools (`bash`, `read`, `write`, `edit`) directly; avoid modifying unrelated files outside the current working directory.\n"
        if agent == "pi"
        else "- Use web search (`web_search`) sparingly (at most 2-3 targeted queries) only if you are uncertain about exact current-version APIs, signatures, or idioms.\n"
    )
    return (
        f"You are solving a deliberate-practice programming task for {track_meta['name']}.\n"
        f"{mem_guide}"
        f"Task ID: {task['id']} ({task['topic']})\n"
        f"Goal:\n{task['prompt']}\n\n"
        f"Requirements:\n"
        f"{write_req}\n"
        f"{web_req}"
        f"{keep_req}\n"
        f"- Do not modify files outside the current working directory.\n"
    )


def build_exam_prompt(
    task: dict[str, Any],
    track_meta: dict[str, Any],
    arm: str,
    exam_web: str,
    memory_backend: str,
    exam_time_limit: int = 90,
    *,
    agent: str = "hermes",
) -> str:
    sol_file = task.get("solution_file", track_meta.get("solution_file", "solution.zig"))
    sol_files = task.get("solution_files") or track_meta.get("solution_files") or [sol_file]
    if exam_web == "on" and agent != "pi":
        web_line = "Web search is enabled if needed."
    else:
        if memory_backend == "locira":
            mem_note = " and Locira recalled memory/playbooks."
        elif memory_backend == "hermes-stock":
            mem_note = " and `/home/labuser/.pi/agent/MEMORY.md`." if agent == "pi" else " and your Hermes memory/skills."
        else:
            mem_note = "."
        web_line = f"This is a closed-book exam (web search is disabled). Rely on your own knowledge{mem_note}"

    if memory_backend == "locira":
        recall_tool = "`memory_recall`" if agent == "pi" else "`memory_recall` / `locira_recall`"
        recall_line = (
            f"\nFirst check any recalled Locira context (or call {recall_tool}) for verified methodology, "
            "signatures, and warnings. If you discover a genuinely reusable tactic, proof technique, or compiler pitfall, "
            "you may save ONLY the reusable methodology (how to derive the solution — never copy-paste full solutions)."
        )
    elif memory_backend == "hermes-stock":
        if agent == "pi":
            recall_line = (
                "\nFirst check `/home/labuser/.pi/agent/MEMORY.md` via `read` for any verified methodology and pitfalls. "
                "If you discover a genuinely reusable tactic or pitfall, you may save ONLY reusable methodology there (never copy-paste full solutions)."
            )
        else:
            recall_line = (
                "\nFirst check any Hermes memory or saved skills (`memory` / `skills_list` / `skill_view`) for verified "
                "methodology and pitfalls. If you discover a genuinely reusable tactic or pitfall, you may save ONLY reusable "
                "methodology (never copy-paste full solutions)."
            )
    else:
        recall_line = ""
    if len(sol_files) > 1:
        files_fmt = _format_file_list(sol_files)
        write_instr = f"Write the complete implementation strictly to {files_fmt} in the current working directory."
        verify_instr = f"You may run the verification tools via terminal to check your work in {files_fmt}, then clean up any extra files you made."
    else:
        write_instr = f"Write the complete implementation strictly to `{sol_file}` in the current working directory."
        verify_instr = f"You may run the compiler via terminal to check your work in `{sol_file}`, then clean up any extra files you made."
    return (
        f"Exam Task for {track_meta['name']} — `{task['id']}` (Tier {task['tier']}, topic: {task['topic']})\n"
        f"Wall-clock time limit: {exam_time_limit}s. Work efficiently and write your solution early so it can be checked before the timer ends.\n"
        f"{web_line}{recall_line}\n\n"
        f"Specification:\n{task['prompt']}\n\n"
        f"{write_instr}\n"
        f"{verify_instr}\n"
    )


def _cursor_path(arm: str) -> Path:
    if arm == "locira":
        return WORKSPACE_DIR / ".lab_cursor.json"
    if HERMES_STOCK_DIR.is_dir():
        return HERMES_STOCK_DIR / ".lab_cursor.json"
    return STATE_DIR / "lab_cursor.json"


def load_cursor(arm: str) -> dict[str, Any]:
    path = _cursor_path(arm)
    if path.is_file():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            if isinstance(data, dict):
                return data
        except Exception:
            pass
    return {"global_cycle": 0, "seeded_indices": []}


def save_cursor(arm: str, data: dict[str, Any]) -> None:
    path = _cursor_path(arm)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def feed_locira_practice_outcome(
    task: dict[str, Any],
    ver: dict[str, Any],
    cycle: int,
    track_meta: dict[str, Any],
    *,
    run_id: str = "",
    global_cycle: int = 0,
) -> dict[str, Any]:
    topic = task.get("topic", "general")
    title = f"Practice: {task['id']} ({topic})"
    eff_cycle = global_cycle or cycle
    session_id = f"{run_id}_gc{eff_cycle}" if run_id else f"gc{eff_cycle}_c{cycle}_{int(time.time())}"

    if ver.get("passed"):
        existing_id = None
        lessons = run_locira(["lesson", "list"], use_project=True)
        if isinstance(lessons, list):
            for entry in lessons:
                if isinstance(entry, list) and len(entry) == 2:
                    item, _les = entry
                    if item.get("title") == title:
                        existing_id = item.get("id")
                        break
        if existing_id is not None:
            out = run_locira(
                [
                    "lesson",
                    "outcome",
                    str(existing_id),
                    "--success",
                    "--session",
                    session_id,
                    "--note",
                    f"Passed deterministic verifier on {session_id}",
                ],
                use_project=True,
            )
            return {"action": "lesson_success", "lesson_id": existing_id, "session_id": session_id, "result": out}

        test_hint = track_meta.get("practice_test_hint", "compiler")
        proc = (
            f"Verified passing methodology for {task['id']} ({topic}) under {track_meta['name']}. "
            f"Apply generalizable proof/coding tactics, preserve exact public signatures, and verify cleanly with `{test_hint}`."
        )
        out = run_locira(
            [
                "lesson",
                "add",
                "--title",
                title,
                "--trigger",
                f"{task['topic']} {task['id']}",
                "--procedure",
                proc,
                "--verify",
                f"verify.py passes {task['id']} via {test_hint}",
                "--scope",
                "universal",
                "--session",
                session_id,
            ],
            use_project=True,
        )
        return {"action": "lesson_added", "session_id": session_id, "result": out}

    # Failure -> record Amygdala warning + targeted curiosity follow-up seed
    err_snip = str(ver.get("error_summary") or "Verification failed")[:500]
    warn_res = run_locira(
        [
            "remember",
            "--kind",
            "warning",
            "--title",
            f"Failure: {task['id']} ({session_id})",
            "--content",
            f"Topic: {topic}. Error observed:\n{err_snip}",
            "--topic",
            topic,
        ],
        use_project=True,
    )
    short_err = err_snip.splitlines()[0][:140] if err_snip else "compile/test failure"
    seed_q = (
        f"In {track_meta['name']}, why did '{short_err}' occur while implementing {topic} ({task['id']}), "
        f"and what are the exact current-version tool syntax, rules, and engineering idioms to fix it?"
    )
    seed_res = run_locira(
        ["curiosity", "seed", seed_q, "--topic", topic, "--permanent"],
        use_project=True,
    )
    return {"action": "warning_and_seed", "session_id": session_id, "warning": warn_res, "seed": seed_res}


def dispatch_pokes_parallel(
    pokes: list[dict[str, Any]],
    *,
    max_workers: int = 4,
    per_poke_timeout: int = 600,
    tag: str = "study",
) -> dict[str, Any]:
    if not pokes:
        return {
            "dispatched_count": 0,
            "launched_count": 0,
            "self_resolved_count": 0,
            "pokes": [],
            "elapsed_s": 0.0,
            "usage": {},
        }

    t0 = time.perf_counter()
    before_rowid = get_hermes_max_rowid()
    workers = max(1, min(max_workers, len(pokes)))

    def _run_one(pk: dict[str, Any]) -> dict[str, Any]:
        pid = int(pk["id"])
        log(f"[{tag}] dispatching poke #{pid} (parallel={workers}): {pk.get('title')}")
        pt0 = time.perf_counter()
        try:
            disp = run_locira(["poke", "dispatch", "--id", str(pid)], use_project=True, timeout=per_poke_timeout)
        except Exception as exc:
            disp = {"error": str(exc), "launched": False}
        return {
            "poke_id": pid,
            "title": pk.get("title"),
            "kind": pk.get("kind"),
            "launched": bool(disp.get("launched")),
            "elapsed_s": round(time.perf_counter() - pt0, 2),
            "error": disp.get("error"),
        }

    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as ex:
        results = list(ex.map(_run_one, pokes))

    disp_s = round(time.perf_counter() - t0, 2)
    usage = read_hermes_usage_since(before_rowid, disp_s)

    all_pokes = run_locira(["poke", "list", "--status", "all"], use_project=True)
    status_by_id = {
        int(p["id"]): p.get("status")
        for p in (all_pokes or [])
        if isinstance(p, dict) and p.get("id") is not None
    }
    self_resolved_count = 0
    for r in results:
        pid = r["poke_id"]
        is_done = status_by_id.get(pid) == "done"
        r["self_resolved"] = is_done
        if is_done:
            self_resolved_count += 1
        else:
            try:
                run_locira(
                    [
                        "poke",
                        "resolve",
                        str(pid),
                        "--status",
                        "done",
                        "--note",
                        f"Auto-resolved by lab worker ({tag}) after parallel dispatch",
                    ],
                    use_project=True,
                )
            except Exception as exc:
                log(f"[{tag}] poke #{pid} auto-resolve warning: {exc}")

    return {
        "dispatched_count": len(results),
        "launched_count": sum(1 for r in results if r["launched"]),
        "self_resolved_count": self_resolved_count,
        "poke_id": results[0]["poke_id"],
        "title": f"{len(results)} pokes ({results[0].get('title', '')[:60]})",
        "launched": any(r["launched"] for r in results),
        "self_resolved": self_resolved_count == len(results),
        "pokes": results,
        "elapsed_s": disp_s,
        "usage": usage,
    }


def cmd_study_cycle(args: argparse.Namespace) -> int:
    track_meta = json.loads((TRACK_DIR / "track.json").read_text(encoding="utf-8"))
    no_seeds = bool(getattr(args, "no_seeds", False))
    seeds = [] if no_seeds else json.loads((TRACK_DIR / "seeds.json").read_text(encoding="utf-8"))
    practice_tasks = json.loads((TRACK_DIR / "practice_tasks.json").read_text(encoding="utf-8"))

    cursor = load_cursor(args.arm)
    global_cycle = int(cursor.get("global_cycle", 0)) + 1
    cursor["global_cycle"] = global_cycle
    seeded_indices = [int(i) for i in (cursor.get("seeded_indices") or [])]
    save_cursor(args.arm, cursor)

    task = practice_tasks[(global_cycle - 1) % len(practice_tasks)]
    t_cycle = time.perf_counter()

    poke_report: dict[str, Any] = {}
    sleep_report: dict[str, Any] = {}
    feedback_report: dict[str, Any] = {}

    agent = getattr(args, "agent", "hermes") or "hermes"
    memory_backend = args.memory_backend or ("locira" if args.arm == "locira" else "hermes-stock")
    attention_slots = max(1, int(getattr(args, "attention_concurrency", 4)))
    cfg_ctx = use_hermes_config("study") if agent == "hermes" else contextlib.nullcontext()
    with cfg_ctx:
        if args.arm == "locira":
            try:
                # Step A: 4x Parallel Proactive Curiosity & Attention Pokes
                run_locira(["poke", "scan"], use_project=True)
                open_pokes = run_locira(["poke", "list", "--status", "open"], use_project=True)
                open_list = open_pokes if isinstance(open_pokes, list) else []
                existing_gaps = [p for p in open_list if p.get("kind") == "curiosity_gap"]

                unseeded = [i for i in range(len(seeds)) if i not in seeded_indices]
                target_snippets: list[str] = []
                if unseeded:
                    inject_n = max(1, attention_slots - len(existing_gaps))
                    for seed_idx in unseeded[:inject_n]:
                        seed = seeds[seed_idx]
                        target_snippets.append(seed["question"][:48])
                        run_locira(
                            ["curiosity", "seed", seed["question"], "--topic", seed["topic"], "--permanent"],
                            use_project=True,
                        )
                        seeded_indices.append(seed_idx)
                    cursor["seeded_indices"] = seeded_indices
                    save_cursor(args.arm, cursor)
                    run_locira(["poke", "scan"], use_project=True)
                    open_pokes = run_locira(["poke", "list", "--status", "open"], use_project=True)
                    open_list = open_pokes if isinstance(open_pokes, list) else []
                elif not existing_gaps and seeds:
                    for offset in range(min(attention_slots, len(seeds))):
                        seed = seeds[(global_cycle - 1 + offset) % len(seeds)]
                        target_snippets.append(seed["question"][:48])
                        run_locira(
                            ["curiosity", "seed", seed["question"], "--topic", seed["topic"], "--permanent"],
                            use_project=True,
                        )
                    run_locira(["poke", "scan"], use_project=True)
                    open_pokes = run_locira(["poke", "list", "--status", "open"], use_project=True)
                    open_list = open_pokes if isinstance(open_pokes, list) else []

                selected: list[dict[str, Any]] = []
                seen_ids: set[int] = set()
                gap_pokes = [p for p in open_list if p.get("kind") == "curiosity_gap"]
                other_pokes = [
                    p for p in open_list
                    if p.get("kind") not in ("curiosity_gap", "discovery_share")
                ]

                for snip in target_snippets:
                    match = next(
                        (
                            p for p in gap_pokes
                            if int(p["id"]) not in seen_ids
                            and (snip in (p.get("title") or "") or snip in (p.get("body") or ""))
                        ),
                        None,
                    )
                    if match is not None and len(selected) < attention_slots:
                        seen_ids.add(int(match["id"]))
                        selected.append(match)

                for p in gap_pokes + other_pokes:
                    if len(selected) >= attention_slots:
                        break
                    pid = int(p["id"])
                    if pid not in seen_ids:
                        seen_ids.add(pid)
                        selected.append(p)

                if selected:
                    poke_report = dispatch_pokes_parallel(
                        selected,
                        max_workers=attention_slots,
                        per_poke_timeout=600,
                        tag=f"cycle={args.cycle}",
                    )
            except Exception as exc:
                log(f"cycle={args.cycle} arm=locira poke error: {exc}")
                poke_report = {"error": str(exc)}

        # Step B: Deliberate Practice Task
        if args.arm == "locira":
            workdir = SCRATCH_DIR / f"practice_cycle_{args.cycle}"
        else:
            workdir = Path(f"/tmp/control_practice_cycle_{args.cycle}")

        if workdir.exists():
            shutil.rmtree(workdir, ignore_errors=True)
        workdir.mkdir(parents=True, exist_ok=True)

        prompt = build_practice_prompt(task, track_meta, args.arm, memory_backend, agent=agent)
        hermes_res = run_agent(
            agent=agent,
            arm=args.arm,
            prompt=prompt,
            workdir=workdir,
            max_turns=args.max_turns,
            run_budget=args.study_time_limit,
        )
        ver = verify_task(task, workdir)
        shutil.rmtree(workdir, ignore_errors=True)

        if args.arm == "locira":
            feedback_report = feed_locira_practice_outcome(
                task,
                ver,
                args.cycle,
                track_meta,
                run_id=args.run_id,
                global_cycle=global_cycle,
            )

            # Step C: Periodic Sleep Consolidation + Dreaming + CRSI
            if args.sleep_every > 0 and (args.cycle % args.sleep_every == 0):
                log(f"cycle={args.cycle} arm=locira running locira sleep")
                t_sl = time.perf_counter()
                try:
                    sl = run_locira(["sleep"], use_project=True, timeout=480)
                    sleep_report = {
                        "ran": True,
                        "elapsed_s": round(time.perf_counter() - t_sl, 2),
                        "report": sl,
                    }
                except Exception as exc:
                    sleep_report = {
                        "ran": True,
                        "elapsed_s": round(time.perf_counter() - t_sl, 2),
                        "error": str(exc),
                    }

    practice_usage = hermes_res.get("usage") or {}
    poke_u = poke_report.get("usage") or {}
    total_dur = max(0.01, float(practice_usage.get("llm_duration_s", 0)) + float(poke_u.get("llm_duration_s", 0)))
    total_in = int(practice_usage.get("input_tokens", 0)) + int(poke_u.get("input_tokens", 0))
    total_out = int(practice_usage.get("output_tokens", 0)) + int(poke_u.get("output_tokens", 0))
    total_usage = {
        "input_tokens": total_in,
        "output_tokens": total_out,
        "cache_read_tokens": int(practice_usage.get("cache_read_tokens", 0)) + int(poke_u.get("cache_read_tokens", 0)),
        "cache_write_tokens": int(practice_usage.get("cache_write_tokens", 0)) + int(poke_u.get("cache_write_tokens", 0)),
        "reasoning_tokens": int(practice_usage.get("reasoning_tokens", 0)) + int(poke_u.get("reasoning_tokens", 0)),
        "total_tokens": total_in + total_out,
        "turns": int(practice_usage.get("turns", 0)) + int(poke_u.get("turns", 0)),
        "tool_calls": int(practice_usage.get("tool_calls", 0)) + int(poke_u.get("tool_calls", 0)),
        "messages": int(practice_usage.get("messages", 0)) + int(poke_u.get("messages", 0)),
        "llm_duration_s": round(total_dur, 2),
        "output_tps": round(total_out / total_dur, 1),
    }

    out: dict[str, Any] = {
        "arm": args.arm,
        "cycle": args.cycle,
        "global_cycle": global_cycle,
        "practice_task_id": task["id"],
        "practice_topic": task["topic"],
        "practice_passed": bool(ver.get("passed")),
        "practice_compile_ok": bool(ver.get("compile_ok")),
        "practice_error": ver.get("error_summary", ""),
        "practice_elapsed_s": hermes_res["elapsed_s"],
        "practice_usage": practice_usage,
        "total_usage": total_usage,
        "cycle_elapsed_s": round(time.perf_counter() - t_cycle, 2),
    }
    if args.arm == "locira":
        out["poke"] = poke_report
        out["feedback"] = feedback_report
        out["sleep"] = sleep_report
        out["telemetry"] = collect_locira_telemetry()

    log(
        f"study-cycle cycle={args.cycle} arm={args.arm} task={task['id']} "
        f"passed={out['practice_passed']} elapsed={out['cycle_elapsed_s']}s"
    )
    print(json.dumps(out))
    return 0


def cmd_eval_task(args: argparse.Namespace) -> int:
    task = json.loads(sys.stdin.read())
    track_meta = json.loads((TRACK_DIR / "track.json").read_text(encoding="utf-8"))

    if args.arm == "locira":
        workdir = SCRATCH_DIR / f"exam_{task['id']}_{int(time.time())}"
    else:
        workdir = Path(f"/tmp/control_exam_{task['id']}_{int(time.time())}")

    if workdir.exists():
        shutil.rmtree(workdir, ignore_errors=True)
    workdir.mkdir(parents=True, exist_ok=True)

    agent = getattr(args, "agent", "hermes") or "hermes"
    memory_backend = args.memory_backend or ("locira" if args.arm == "locira" else "hermes-stock")
    cfg_variant = "exam_open" if args.exam_web == "on" else "exam_closed"
    prompt = build_exam_prompt(
        task,
        track_meta,
        args.arm,
        args.exam_web,
        memory_backend,
        args.exam_time_limit,
        agent=agent,
    )

    try:
        cfg_ctx = use_hermes_config(cfg_variant) if agent == "hermes" else contextlib.nullcontext()
        with cfg_ctx:
            hermes_res = run_agent(
                agent=agent,
                arm=args.arm,
                prompt=prompt,
                workdir=workdir,
                max_turns=args.max_turns,
                run_budget=args.exam_time_limit,
            )
        ver = verify_task(task, workdir)
    finally:
        shutil.rmtree(workdir, ignore_errors=True)

    usage = hermes_res.get("usage") or {}
    res = {
        "arm": args.arm,
        "task_id": task["id"],
        "tier": task["tier"],
        "topic": task["topic"],
        "passed": bool(ver.get("passed")),
        "compile_ok": bool(ver.get("compile_ok")),
        "leak_free": bool(ver.get("leak_free")),
        "elapsed_s": hermes_res["elapsed_s"],
        "timed_out": hermes_res["timed_out"],
        "input_tokens": usage.get("input_tokens", 0),
        "output_tokens": usage.get("output_tokens", 0),
        "cache_read_tokens": usage.get("cache_read_tokens", 0),
        "reasoning_tokens": usage.get("reasoning_tokens", 0),
        "total_tokens": usage.get("total_tokens", 0),
        "turns": usage.get("turns", 0),
        "tool_calls": usage.get("tool_calls", 0),
        "llm_duration_s": usage.get("llm_duration_s", hermes_res["elapsed_s"]),
        "output_tps": usage.get("output_tps", 0.0),
        "usage": usage,
        "error_summary": ver.get("error_summary", ""),
    }
    log(
        f"eval-task arm={args.arm} task={task['id']} tier={task['tier']} "
        f"passed={res['passed']} compile={res['compile_ok']} elapsed={res['elapsed_s']}s"
    )
    print(json.dumps(res))
    return 0


def cmd_telemetry(args: argparse.Namespace) -> int:
    if args.arm != "locira":
        print(json.dumps({"arm": args.arm}))
        return 0
    print(json.dumps(collect_locira_telemetry()))
    return 0


def cmd_sleep_and_backup(args: argparse.Namespace) -> int:
    if args.arm != "locira":
        print(json.dumps({"arm": args.arm, "skipped": True}))
        return 0

    t0 = time.perf_counter()
    log("running comprehensive sleep-and-backup (sleep+dream -> 4x dream research -> synthesis sleep -> rsi -> backup)")
    sleep_res: Any = {}
    dream_pokes_res: Any = {"dispatched_count": 0}
    sleep_synthesis_res: Any = {}
    rsi_res: Any = {}
    backup_res: Any = {}

    # Pass 1: Deep Sleep consolidation + dreaming (curiosity_questions + self_reflections)
    try:
        sleep_res = run_locira(["sleep"], use_project=True, timeout=480)
    except Exception as exc:
        sleep_res = {"error": str(exc)}

    agent = getattr(args, "agent", "hermes") or "hermes"
    # Pass 2: 4x Parallel research on dreamed curiosity pokes
    try:
        cfg_ctx = use_hermes_config("study") if agent == "hermes" else contextlib.nullcontext()
        with cfg_ctx:
            run_locira(["poke", "scan"], use_project=True)
            open_pokes = run_locira(["poke", "list", "--status", "open"], use_project=True)
            open_list = open_pokes if isinstance(open_pokes, list) else []
            dream_targets = [p for p in open_list if p.get("kind") == "curiosity_gap"][:4]
            if dream_targets:
                dream_pokes_res = dispatch_pokes_parallel(
                    dream_targets,
                    max_workers=4,
                    per_poke_timeout=600,
                    tag="dream-sleep",
                )
    except Exception as exc:
        dream_pokes_res = {"dispatched_count": 0, "error": str(exc)}

    # Pass 3: Synthesis Sleep to link & consolidate new dream discoveries
    if int(dream_pokes_res.get("dispatched_count", 0)) > 0:
        try:
            sleep_synthesis_res = run_locira(["sleep"], use_project=True, timeout=480)
        except Exception as exc:
            sleep_synthesis_res = {"error": str(exc)}

    # Pass 4: Bounded RSI recall tuning & snapshot backup
    try:
        rsi_res = run_locira(["rsi", "tune-recall", "--apply"], use_project=True, timeout=180)
    except Exception as exc:
        rsi_res = {"error": str(exc)}

    backup_out = Path(args.backup_out)
    backup_out.parent.mkdir(parents=True, exist_ok=True)
    try:
        backup_res = run_locira(["backup", "-o", str(backup_out)], use_project=True, timeout=180)
    except Exception as exc:
        backup_res = {"error": str(exc)}

    tel = collect_locira_telemetry()
    out = {
        "ok": True,
        "elapsed_s": round(time.perf_counter() - t0, 2),
        "sleep": sleep_res,
        "dream_pokes": dream_pokes_res,
        "sleep_synthesis": sleep_synthesis_res,
        "rsi": rsi_res,
        "backup": backup_res,
        "backup_path": str(backup_out) if backup_out.exists() else "",
        "telemetry": tel,
    }
    log(
        f"sleep-and-backup done elapsed={out['elapsed_s']}s "
        f"dream_dispatched={dream_pokes_res.get('dispatched_count', 0)} items={tel.get('items', 0)}"
    )
    print(json.dumps(out))
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_init = sub.add_parser("init")
    p_init.add_argument("--agent", choices=["hermes", "pi"], default="hermes")
    p_init.add_argument("--arm", choices=["control", "locira"], required=True)
    p_init.add_argument("--memory-backend", choices=["locira", "hermes-stock", "none"], default=None)
    p_init.add_argument("--endpoint", default="http://host.docker.internal:8000/v1")
    p_init.add_argument("--model", default="Inkling-2-Mini-IQ4R")
    p_init.add_argument("--reasoning", default="max")
    p_init.add_argument("--max-turns", type=int, default=60)

    p_study = sub.add_parser("study-cycle")
    p_study.add_argument("--agent", choices=["hermes", "pi"], default="hermes")
    p_study.add_argument("--arm", choices=["control", "locira"], required=True)
    p_study.add_argument("--memory-backend", choices=["locira", "hermes-stock", "none"], default=None)
    p_study.add_argument("--cycle", type=int, required=True)
    p_study.add_argument("--sleep-every", type=int, default=1)
    p_study.add_argument("--study-time-limit", type=int, default=600)
    p_study.add_argument("--max-turns", type=int, default=60)
    p_study.add_argument("--attention-concurrency", type=int, default=4)
    p_study.add_argument("--run-id", default="")
    p_study.add_argument("--no-seeds", action="store_true", help="Disable pre-written seeds.json; use organic failure & dream curiosity only")

    p_eval = sub.add_parser("eval-task")
    p_eval.add_argument("--agent", choices=["hermes", "pi"], default="hermes")
    p_eval.add_argument("--arm", choices=["control", "locira"], required=True)
    p_eval.add_argument("--memory-backend", choices=["locira", "hermes-stock", "none"], default=None)
    p_eval.add_argument("--exam-web", choices=["off", "on"], default="off")
    p_eval.add_argument("--exam-time-limit", type=int, default=600)
    p_eval.add_argument("--max-turns", type=int, default=60)

    p_tel = sub.add_parser("telemetry")
    p_tel.add_argument("--arm", choices=["control", "locira"], required=True)

    p_sb = sub.add_parser("sleep-and-backup")
    p_sb.add_argument("--agent", choices=["hermes", "pi"], default="hermes")
    p_sb.add_argument("--arm", choices=["control", "locira"], required=True)
    p_sb.add_argument("--backup-out", default="/lab/state/brain_checkpoint.tar.gz")

    args = ap.parse_args()
    if args.cmd == "init":
        return cmd_init(args)
    if args.cmd == "study-cycle":
        return cmd_study_cycle(args)
    if args.cmd == "eval-task":
        return cmd_eval_task(args)
    if args.cmd == "telemetry":
        return cmd_telemetry(args)
    if args.cmd == "sleep-and-backup":
        return cmd_sleep_and_backup(args)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
