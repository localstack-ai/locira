#!/usr/bin/env python3
"""Deterministic Zig task verifier using zig test with std.testing.allocator."""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--workdir", required=True)
    args = ap.parse_args()

    workdir = Path(args.workdir)
    task = json.loads(sys.stdin.read())
    sol_name = task.get("solution_file", "solution.zig")
    sol_path = workdir / sol_name
    harness_path = workdir / "harness_verify.zig"

    if not sol_path.exists():
        print(
            json.dumps(
                {
                    "passed": False,
                    "compile_ok": False,
                    "leak_free": False,
                    "error_summary": f"Missing {sol_name} in {workdir}",
                }
            )
        )
        return 0

    harness_path.write_text(task["harness"], encoding="utf-8")

    try:
        p = subprocess.run(
            ["zig", "test", harness_path.name],
            cwd=str(workdir),
            capture_output=True,
            text=True,
            timeout=30,
        )
    except subprocess.TimeoutExpired:
        print(
            json.dumps(
                {
                    "passed": False,
                    "compile_ok": False,
                    "leak_free": False,
                    "error_summary": "zig test timed out after 30s",
                }
            )
        )
        return 0
    finally:
        if harness_path.exists():
            harness_path.unlink()

    combined = (p.stderr + "\n" + p.stdout).strip()
    passed = p.returncode == 0
    leak_free = passed and ("memory leak" not in combined.lower())
    # If zig failed before running tests (compile error), stderr has "error:" before "tests"
    compile_ok = passed or ("failed" in combined.lower() and "0/" not in combined and "error:" not in combined.split("\n")[0].lower())
    if not passed and "All " not in combined and "passed;" not in combined and "Test [" not in combined:
        compile_ok = False

    err_lines = [ln for ln in combined.splitlines() if ln.strip()]
    err_summary = "\n".join(err_lines[:18])[:1000] if not passed else ""

    print(
        json.dumps(
            {
                "passed": bool(passed and leak_free),
                "compile_ok": bool(compile_ok),
                "leak_free": bool(leak_free),
                "error_summary": err_summary,
            }
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
