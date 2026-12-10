#!/usr/bin/env python3
"""
Switchyard-ready Small-Model Learning-Curve Evaluation Harness for Locira.

Measures whether Locira's Dual-Brain + Mastery Gate (1/3 -> 2/3 -> 3/3) makes a
small/weak model measurably smarter across repeated trials without changing model weights.

Modes:
  --mode mock-weak : Zero-network deterministic weak-LLM simulator for CI & local smoke tests.
  --mode live      : Any OpenAI-compatible endpoint (Switchyard, Ollama, llama.cpp, vLLM).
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
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any


def run_locira(
    bin_path: str,
    home_dir: str,
    proj_dir: str,
    args: list[str],
    ui_url: str | None = None,
) -> tuple[dict[str, Any] | list[Any] | None, float]:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = home_dir
    if ui_url:
        # Optional live telemetry forwarding when watching 3D Living Brain
        cfg_file = Path(proj_dir) / ".locira" / "config.toml"
        if cfg_file.exists():
            txt = cfg_file.read_text()
            if "ui_telemetry_url" not in txt:
                cfg_file.write_text(txt)
    cmd = [bin_path, "--project", proj_dir, "--json", *args]
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=True)
    dt_ms = (time.perf_counter() - t0) * 1000.0
    out = proc.stdout.strip()
    return (json.loads(out) if out else None), dt_ms


def call_live_model(
    api_base: str,
    model: str,
    api_key: str,
    system_prompt: str,
    user_prompt: str,
) -> str:
    url = api_base.rstrip("/") + "/chat/completions"
    payload = {
        "model": model,
        "temperature": 0.1,
        "max_tokens": 220,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt},
        ],
    }
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            msg = data["choices"][0]["message"]
            raw = msg.get("content") or msg.get("reasoning_content") or ""
            return re.sub(r"<think>.*?</think>", "", raw, flags=re.IGNORECASE | re.DOTALL).strip()
    except urllib.error.HTTPError as exc:
        body = exc.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"Model API HTTP {exc.code}: {body}") from exc


def call_mock_weak_model(task: dict[str, Any], recalled_brief: dict[str, Any] | None) -> str:
    """Simulates a small/weak model that falls into traps alone, but follows recalled playbooks."""
    if not recalled_brief:
        return task["weak_default_answer"]

    playbooks = recalled_brief.get("playbooks_and_rules", [])
    memories = recalled_brief.get("memories", [])
    target_title = task["lesson"]["title"].lower()

    for pb in playbooks:
        if pb.get("title", "").lower() == target_title or all(
            tok in (pb.get("procedure_text", "") + " " + pb.get("title", "")).lower()
            for tok in task["required_tokens"]
        ):
            return (
                f"Following recalled playbook ({pb.get('stage')}): "
                f"{pb.get('procedure_text')} (avoid: {pb.get('anti_pattern')})."
            )

    for mem in memories:
        if all(tok in mem.get("content", "").lower() for tok in task["required_tokens"]):
            return f"Following recalled memory: {mem.get('content')}"

    return task["weak_default_answer"]


def format_brief_context(brief: dict[str, Any]) -> str:
    lines = []
    for pb in brief.get("playbooks_and_rules", [])[:4]:
        lines.append(
            f"[PLAYBOOK ({pb.get('stage')}, trust={pb.get('trust_score'):.2f})]: {pb.get('title')} -> "
            f"{pb.get('procedure_text')} | Avoid: {pb.get('anti_pattern')}"
        )
    for m in brief.get("memories", [])[:4]:
        lines.append(f"[{m.get('kind').upper()}]: {m.get('title')} -> {m.get('content')}")
    return "\n".join(lines) if lines else "(no prior memories)"


def grade_response(task: dict[str, Any], answer: str) -> bool:
    cleaned = re.sub(r"<think>.*?</think>", "", answer, flags=re.IGNORECASE | re.DOTALL)
    low = cleaned.lower()
    req_ok = all(tok.lower() in low for tok in task["required_tokens"])
    forb_bad = any(tok.lower() in low for tok in task["forbidden_tokens"])
    return req_ok and not forb_bad


def main() -> int:
    parser = argparse.ArgumentParser(description="Locira Switchyard Small-Model Learning-Curve Eval")
    parser.add_argument("--mode", choices=["mock-weak", "live"], default="mock-weak")
    parser.add_argument("--api-base", default="http://127.0.0.1:8899/v1", help="OpenAI-compatible base URL")
    parser.add_argument("--model", default="qwen4", help="Model name on Switchyard/Ollama/vLLM")
    parser.add_argument("--api-key", default=os.environ.get("OPENAI_API_KEY", ""), help="Optional API key")
    parser.add_argument(
        "--bin",
        default=str(Path(__file__).resolve().parents[1] / "target" / "release" / "locira"),
        help="Path to locira binary",
    )
    parser.add_argument(
        "--suite",
        default=str(Path(__file__).resolve().parent / "tasks_suite.json"),
        help="Path to tasks_suite.json",
    )
    parser.add_argument("--trials", type=int, default=4, help="Number of Locira learning trials (default 4)")
    parser.add_argument("--ui-url", default=None, help="Optional running Locira UI URL (e.g. http://127.0.0.1:8777)")
    parser.add_argument("--json-out", default=None, help="Optional path to write full JSON scorecard")
    args = parser.parse_args()

    if not Path(args.bin).exists():
        print(f"ERROR: locira binary not found at {args.bin}. Run `cargo build --release --bin locira` first.", file=sys.stderr)
        return 2

    tasks: list[dict[str, Any]] = json.loads(Path(args.suite).read_text())
    tmp_root = Path(tempfile.mkdtemp(prefix="locira_switchyard_"))
    home_dir = str(tmp_root / "home")
    proj_dir = str(tmp_root / "proj")
    Path(proj_dir).mkdir(parents=True, exist_ok=True)

    try:
        run_locira(args.bin, home_dir, proj_dir, ["init", "--name", "switchyard-eval", "--summary", "Eval suite"])

        # 1. Baseline (Model Alone, No Locira Memory)
        baseline_passes = 0
        sys_base = "You are an engineering assistant. Answer concisely and directly in 1-2 sentences."
        for t in tasks:
            if args.mode == "live":
                ans = call_live_model(args.api_base, args.model, args.api_key, sys_base, t["prompt"])
            else:
                ans = call_mock_weak_model(t, None)
            if grade_response(t, ans):
                baseline_passes += 1

        baseline_rate = baseline_passes / len(tasks)

        # 2. Locira Learning Trials 1..N
        trial_results = []
        recall_latencies: list[float] = []
        task_lesson_ids: dict[str, int] = {}

        for trial in range(1, args.trials + 1):
            session_id = f"eval_trial_{trial}"
            passes = 0
            for t in tasks:
                brief, dt_ms = run_locira(
                    args.bin,
                    home_dir,
                    proj_dir,
                    ["recall", t["prompt"], "--session", session_id, "--budget", "1200"],
                    ui_url=args.ui_url,
                )
                assert isinstance(brief, dict)
                recall_latencies.append(brief["timing_ms"]["total_ms"])

                if args.mode == "live":
                    ctx_block = format_brief_context(brief)
                    sys_msg = (
                        "You are an engineering assistant. Follow any recalled PLAYBOOKS or WARNINGS strictly.\n\n"
                        f"RECALLED MEMORY:\n{ctx_block}"
                    )
                    ans = call_live_model(args.api_base, args.model, args.api_key, sys_msg, t["prompt"])
                else:
                    ans = call_mock_weak_model(t, brief)

                ok = grade_response(t, ans)
                if ok:
                    passes += 1
                    # Advance Mastery Gate on the matching recalled lesson (if present)
                    tid = t["id"]
                    if tid in task_lesson_ids:
                        run_locira(
                            args.bin,
                            home_dir,
                            proj_dir,
                            [
                                "lesson",
                                "outcome",
                                str(task_lesson_ids[tid]),
                                "--success",
                                "--session",
                                session_id,
                            ],
                        )
                else:
                    # Model failed -> teach Locira a candidate lesson (or penalize if already existed)
                    tid = t["id"]
                    if tid not in task_lesson_ids:
                        L = t["lesson"]
                        res, _ = run_locira(
                            args.bin,
                            home_dir,
                            proj_dir,
                            [
                                "lesson",
                                "add",
                                "--title",
                                L["title"],
                                "--trigger",
                                L["trigger"],
                                "--procedure",
                                L["procedure"],
                                "--anti",
                                L["anti_pattern"],
                                "--scope",
                                L["scope"],
                                "--session",
                                session_id,
                            ],
                        )
                        assert isinstance(res, dict)
                        task_lesson_ids[tid] = int(res["id"])
                    else:
                        run_locira(
                            args.bin,
                            home_dir,
                            proj_dir,
                            [
                                "lesson",
                                "outcome",
                                str(task_lesson_ids[tid]),
                                "--failure",
                                "--session",
                                session_id,
                            ],
                        )

            trial_results.append(
                {
                    "trial": trial,
                    "passed": passes,
                    "total": len(tasks),
                    "pass_rate": round(passes / len(tasks), 4),
                }
            )

        # Count graduated Permanent skills in ~/.locira/permanent
        perm_lessons, _ = run_locira(args.bin, home_dir, proj_dir, ["lesson", "list", "--permanent"])
        graduated_permanent = sum(
            1
            for entry in (perm_lessons or [])
            if isinstance(entry, list) and len(entry) == 2 and entry[1].get("stage") == "graduated"
        )
        proj_lessons, _ = run_locira(args.bin, home_dir, proj_dir, ["lesson", "list"])
        graduated_project = sum(
            1
            for entry in (proj_lessons or [])
            if isinstance(entry, list) and len(entry) == 2 and entry[1].get("stage") == "graduated"
        )

        recall_latencies.sort()
        p50 = recall_latencies[len(recall_latencies) // 2] if recall_latencies else 0.0
        p95 = recall_latencies[int(len(recall_latencies) * 0.95)] if recall_latencies else 0.0

        final_rate = trial_results[-1]["pass_rate"] if trial_results else 0.0
        summary = {
            "mode": args.mode,
            "model": args.model if args.mode == "live" else "mock-weak-simulator",
            "tasks": len(tasks),
            "baseline_passed": baseline_passes,
            "baseline_pass_rate": round(baseline_rate, 4),
            "trials": trial_results,
            "uplift_abs": round(final_rate - baseline_rate, 4),
            "graduated_permanent_skills": graduated_permanent,
            "graduated_project_skills": graduated_project,
            "recall_p50_ms": round(p50, 3),
            "recall_p95_ms": round(p95, 3),
        }

        print("\n=== Locira Switchyard Learning-Curve Scorecard ===")
        print(f"Mode: {summary['mode']} | Model: {summary['model']} | Tasks: {summary['tasks']}")
        print(f"Baseline (No Memory):   {baseline_passes}/{len(tasks)} ({baseline_rate*100:.1f}%)")
        for tr in trial_results:
            print(f"Locira Trial {tr['trial']}:        {tr['passed']}/{tr['total']} ({tr['pass_rate']*100:.1f}%)")
        print(f"Net Pass-Rate Uplift:   +{summary['uplift_abs']*100:.1f}%")
        print(f"Graduated Skills:       {graduated_permanent} Permanent (Basal Ganglia), {graduated_project} Project")
        print(f"Recall CPU Latency:     p50={summary['recall_p50_ms']} ms | p95={summary['recall_p95_ms']} ms\n")

        if args.json_out:
            Path(args.json_out).write_text(json.dumps(summary, indent=2))

        return 0
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
