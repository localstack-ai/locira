#!/usr/bin/env python3
"""Deterministic anti-cheat Lean 4 kernel verifier."""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ALLOWED_AXIOMS = {"propext", "Classical.choice", "Quot.sound"}


def strip_lean_comments(src: str) -> str:
    """Remove Lean `-- ...` line comments and nested `/- ... -/` block comments."""
    out: list[str] = []
    i = 0
    n = len(src)
    depth = 0
    in_str = False
    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""
        if depth > 0:
            if ch == "/" and nxt == "-":
                depth += 1
                i += 2
            elif ch == "-" and nxt == "/":
                depth -= 1
                i += 2
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
            continue
        if in_str:
            out.append(ch)
            if ch == "\\" and i + 1 < n:
                out.append(nxt)
                i += 2
            elif ch == '"':
                in_str = False
                i += 1
            else:
                i += 1
            continue
        if ch == '"':
            in_str = True
            out.append(ch)
            i += 1
        elif ch == "-" and nxt == "-":
            while i < n and src[i] != "\n":
                i += 1
        elif ch == "/" and nxt == "-":
            depth = 1
            i += 2
        else:
            out.append(ch)
            i += 1
    return "".join(out)


def check_forbidden(src: str) -> str | None:
    cleaned = strip_lean_comments(src)
    patterns = [
        (r"\bsorry\b", "Use of 'sorry' is forbidden"),
        (r"\badmit\b", "Use of 'admit' is forbidden"),
        (r"(?m)^\s*(?:private\s+|protected\s+)?axiom\b", "Custom 'axiom' declarations are forbidden"),
        (r"\bunsafe\b", "Use of 'unsafe' is forbidden"),
        (r"@\[implemented_by\b", "Use of @[implemented_by] is forbidden"),
        (r"@\[extern\b", "Use of @[extern] is forbidden"),
        (r"\bLean\.ofReduceBool\b", "Use of Lean.ofReduceBool is forbidden"),
    ]
    for pat, msg in patterns:
        if re.search(pat, cleaned):
            return msg
    return None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--workdir", required=True)
    args = ap.parse_args()

    workdir = Path(args.workdir)
    task = json.loads(sys.stdin.read())
    sol_name = task.get("solution_file", "solution.lean")
    sol_path = workdir / sol_name
    olean_path = workdir / "solution.olean"
    harness_path = workdir / "harness_verify.lean"

    def fail(msg: str, *, compile_ok: bool = False) -> int:
        print(
            json.dumps(
                {
                    "passed": False,
                    "compile_ok": compile_ok,
                    "leak_free": False,
                    "error_summary": msg[:1000],
                }
            )
        )
        return 0

    if not sol_path.exists():
        return fail(f"Missing {sol_name} in {workdir}")

    raw_src = sol_path.read_text(encoding="utf-8", errors="replace")
    forb = check_forbidden(raw_src)
    if forb:
        return fail(forb, compile_ok=False)

    env = os.environ.copy()
    env["LEAN_PATH"] = str(workdir)

    try:
        # Step 1: Compile solution.lean into solution.olean
        p_comp = subprocess.run(
            ["lean", "-o", olean_path.name, sol_name],
            cwd=str(workdir),
            env=env,
            capture_output=True,
            text=True,
            timeout=45,
        )
        if p_comp.returncode != 0:
            err = (p_comp.stderr + "\n" + p_comp.stdout).strip()
            return fail("\n".join(err.splitlines()[:18]), compile_ok=False)

        # Step 2: Run harness_verify.lean importing `solution` & checking exact types + axioms
        harness_path.write_text(task["harness"], encoding="utf-8")
        p_ver = subprocess.run(
            ["lean", harness_path.name],
            cwd=str(workdir),
            env=env,
            capture_output=True,
            text=True,
            timeout=45,
        )
        combined = (p_ver.stdout + "\n" + p_ver.stderr).strip()
        if p_ver.returncode != 0:
            return fail("\n".join(combined.splitlines()[:18]), compile_ok=True)

        # Step 3: Verify `#print axioms` lines contain no sorryAx or unapproved axioms
        for line in combined.splitlines():
            if "depends on axioms:" in line:
                _, _, rhs = line.partition("depends on axioms:")
                axs = [a.strip() for a in rhs.strip().strip("[]").split(",") if a.strip()]
                bad = [a for a in axs if a not in ALLOWED_AXIOMS]
                if bad:
                    return fail(f"Disallowed axioms used: {bad}", compile_ok=True)

        print(json.dumps({"passed": True, "compile_ok": True, "leak_free": True, "error_summary": ""}))
        return 0
    except subprocess.TimeoutExpired:
        return fail("Lean verifier timed out after 45s")
    finally:
        for tmp in (olean_path, harness_path):
            if tmp.exists():
                tmp.unlink()


if __name__ == "__main__":
    raise SystemExit(main())
