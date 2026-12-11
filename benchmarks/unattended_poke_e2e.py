#!/usr/bin/env python3
"""
Unattended Live Proactive Curiosity Poke E2E Verification.

Exercises the complete non-dry-run autonomous dispatch loop:
  1. Initializes an isolated temporary LOCIRA_HOME (with ONNX enabled when ~/.locira/models exists).
  2. Enables Proactive Curiosity and configures `attention.executor = "custom"` + `propose`.
  3. Seeds a curiosity research question and triggers `locira poke dispatch --id <id>` (NO --dry-run).
  4. The dispatched child runner reads `LOCIRA_POKE_ID` & `LOCIRA_POKE_PROMPT`, invokes `locira mcp`
     (`locira_recall`), queries the live local LLM (`Qwen4-35B-A3B-Unbound`), saves the researched
     insight via `locira_remember(origin="self_researched", ...)`, and resolves the poke via
     `locira_poke_resolve`.
  5. Verifies post-dispatch state: poke resolved `done`, `self_researched` discovery created at
     provisional trust `0.65`, and `discovery_share` poke queued for the user.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Dict


RUNNER_CODE = r'''
import json, os, re, subprocess, sys, urllib.request

bin_path = os.environ["LOCIRA_BIN_FOR_RUNNER"]
endpoint = os.environ["LOCIRA_LLM_ENDPOINT"]
model = os.environ["LOCIRA_LLM_MODEL"]
poke_id = int(os.environ["LOCIRA_POKE_ID"])
prompt = os.environ["LOCIRA_POKE_PROMPT"]

def mcp_call(reqs):
    inp = "\n".join(json.dumps(r) for r in reqs) + "\n"
    proc = subprocess.run([bin_path, "mcp"], input=inp, text=True, capture_output=True, check=True)
    out = [json.loads(ln) for ln in proc.stdout.strip().splitlines() if ln.strip()]
    return out

# 1. Recall existing context & self taste over stdio MCP
rec_res = mcp_call([
    {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
    {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
        "name": "locira_recall",
        "arguments": {"query": "baking soda onion caramelization maillard"}
    }},
])
rec_payload = json.loads(rec_res[1]["result"]["content"][0]["text"])

# 2. Query live local LLM to research the curiosity question
chat_req = urllib.request.Request(
    f"{endpoint.rstrip('/')}/chat/completions",
    data=json.dumps({
        "model": model,
        "messages": [
            {"role": "system", "content": "You are an autonomous researcher executing a read-only Locira curiosity poke. Provide a concise 3-sentence mechanistic explanation (WHY + trade-offs + failure mode)."},
            {"role": "user", "content": prompt},
        ],
        "max_tokens": 512,
        "temperature": 0.2,
        "chat_template_kwargs": {"enable_thinking": False},
    }).encode("utf-8"),
    headers={"Content-Type": "application/json"},
)
with urllib.request.urlopen(chat_req, timeout=120) as resp:
    cdata = json.loads(resp.read().decode("utf-8"))
msg = cdata["choices"][0]["message"]
raw = (msg.get("content") or msg.get("reasoning_content") or "").strip()
ans = re.sub(r"<think>.*?</think>", "", raw, flags=re.DOTALL).strip()
assert len(ans) >= 40, f"LLM synthesis too short: {ans!r}"

# 3. Persist provisional self_researched discovery & resolve the poke over stdio MCP
save_res = mcp_call([
    {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
    {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
        "name": "locira_remember",
        "arguments": {
            "kind": "fact",
            "origin": "self_researched",
            "title": "Alkaline pH speeds onion Maillard browning at the cost of mushiness",
            "content": ans,
            "topic_path": "cooking/chemistry",
            "permanent": True,
            "novelty_score": 0.92,
            "relevance_score": 0.92,
            "cross_topic_bridge": True,
            "sources": ["unattended-live-llm-mcp-runner"]
        }
    }},
    {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
        "name": "locira_poke_resolve",
        "arguments": {
            "id": poke_id,
            "status": "done",
            "note": "Researched via live MCP loop and stored provisional discovery."
        }
    }},
])
rem_json = json.loads(save_res[1]["result"]["content"][0]["text"])
res_json = json.loads(save_res[2]["result"]["content"][0]["text"])
print(json.dumps({
    "recalled_self_count": len(rec_payload.get("self_context", [])),
    "remembered_id": rem_json.get("id"),
    "resolved_status": res_json.get("status"),
}))
'''


def main() -> int:
    ap = argparse.ArgumentParser(description="Unattended live curiosity poke dispatch -> MCP -> LLM E2E")
    ap.add_argument("--bin", default="target/release/locira")
    ap.add_argument("--endpoint", default="http://127.0.0.1:8000/v1")
    ap.add_argument("--model", default="Qwen4-35B-A3B-Unbound")
    ap.add_argument("--models-dir", default=None)
    ap.add_argument("--no-onnx", action="store_true")
    ap.add_argument("--out", default="benchmarks/unattended_poke_e2e_scorecard.json")
    ap.add_argument("--md-out", default="benchmarks/UNATTENDED_POKE_E2E_RESULTS.md")
    args = ap.parse_args()

    bin_path = str(Path(args.bin).resolve())
    with tempfile.TemporaryDirectory(prefix="locira_unattended_poke_") as td:
        root = Path(td)
        locira_home = root / ".locira"
        locira_home.mkdir(parents=True, exist_ok=True)
        runner_path = root / "runner.py"
        runner_path.write_text(RUNNER_CODE, encoding="utf-8")

        env = os.environ.copy()
        env["HOME"] = str(root)
        env["LOCIRA_HOME"] = str(locira_home)
        env["LOCIRA_BIN_FOR_RUNNER"] = bin_path
        env["LOCIRA_LLM_ENDPOINT"] = args.endpoint
        env["LOCIRA_LLM_MODEL"] = args.model
        if args.no_onnx:
            env["LOCIRA_DISABLE_ONNX"] = "1"
            env.pop("LOCIRA_MODELS_DIR", None)
        else:
            mdir = Path(args.models_dir).expanduser() if args.models_dir else (Path.home() / ".locira" / "models")
            if (mdir / "manifest.json").exists():
                env["LOCIRA_MODELS_DIR"] = str(mdir)

        def cli_json(cargs: list[str]) -> Any:
            p = subprocess.run([bin_path, "--json", *cargs], env=env, capture_output=True, text=True, check=True)
            out = p.stdout.strip()
            return json.loads(out) if out else {}

        doc = cli_json(["doctor"])
        onnx_active = bool(doc.get("inference", {}).get("onnx_active"))

        cli_json(["curiosity", "enable"])
        cli_json(["curiosity", "proactivity", "0.75"])
        seed = cli_json(["curiosity", "seed", "Why does adding baking soda accelerate onion caramelization?", "--topic", "cooking/chemistry", "--permanent"])

        # Configure custom unattended runner in config.toml
        cfg_path = locira_home / "config.toml"
        cfg_txt = cfg_path.read_text(encoding="utf-8")
        # Update [attention] section cleanly via TOML lines replacement
        import re
        cfg_txt = re.sub(r'(?m)^default_autonomy\s*=.*$', 'default_autonomy = "propose"', cfg_txt)
        cfg_txt = re.sub(r'(?m)^executor\s*=.*$', 'executor = "custom"', cfg_txt)
        cfg_txt = re.sub(r'(?m)^executor_cmd\s*=.*$', f'executor_cmd = "{sys.executable} {runner_path}"', cfg_txt)
        cfg_path.write_text(cfg_txt, encoding="utf-8")

        cli_json(["poke", "scan"])
        open_pokes = cli_json(["poke", "list"])
        cur_poke = next((p for p in open_pokes if p.get("kind") == "curiosity_gap"), None)
        assert cur_poke is not None, open_pokes
        poke_id = int(cur_poke["id"])

        t0 = time.perf_counter()
        dispatch_res = cli_json(["poke", "dispatch", "--id", str(poke_id)])
        dispatch_ms = (time.perf_counter() - t0) * 1000.0

        after_all = cli_json(["poke", "list", "--status", "all"])
        resolved_poke = next((p for p in after_all if p.get("id") == poke_id), {})
        share_poke = next((p for p in after_all if p.get("kind") == "discovery_share"), None)
        discoveries = cli_json(["curiosity", "discoveries"])

        checks = {
            "doctor_onnx_active_ok": onnx_active,
            "dispatch_launched_ok": bool(dispatch_res.get("launched")) and not dispatch_res.get("dry_run"),
            "runner_mcp_roundtrip_ok": bool(dispatch_res.get("error") is None),
            "poke_resolved_done_ok": resolved_poke.get("status") == "done",
            "discovery_created_at_provisional_trust_ok": bool(discoveries) and abs(float(discoveries[0].get("trust_score", 0.0)) - 0.65) < 1e-6,
            "discovery_share_queued_ok": share_poke is not None,
        }
        scorecard: Dict[str, Any] = {
            "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "model": args.model,
            "endpoint": args.endpoint,
            "onnx_active": onnx_active,
            "dispatch_ms": round(dispatch_ms, 1),
            "dispatch_result": dispatch_res,
            "discoveries": discoveries,
            "share_poke": share_poke,
            "checks": checks,
            "passed": all(checks.values()),
        }
        Path(args.out).write_text(json.dumps(scorecard, indent=2) + "\n", encoding="utf-8")
        md = [
            "# Locira Unattended Live Curiosity Poke E2E Results",
            "",
            f"- **Timestamp:** `{scorecard['timestamp_utc']}`",
            f"- **Model:** `{args.model}` (`{args.endpoint}`)",
            f"- **ONNX Active:** `{onnx_active}`",
            f"- **End-to-End Dispatch Wall Time:** `{scorecard['dispatch_ms']} ms`",
            f"- **Overall Passed:** `{scorecard['passed']}` (`{sum(checks.values())}/{len(checks)}`)",
            "",
            "| Check | Result |",
            "| :--- | :---: |",
            *[f"| `{k}` | `{v}` |" for k, v in checks.items()],
            "",
            f"- **Discovery Created:** `{discoveries[0].get('title', '') if discoveries else ''}` (`trust={discoveries[0].get('trust_score', '') if discoveries else ''}`)",
            f"- **Discovery Share Queued:** `{(share_poke or {}).get('title', '')}` (`score={(share_poke or {}).get('score', '')}`)",
        ]
        Path(args.md_out).write_text("\n".join(md) + "\n", encoding="utf-8")
        print(json.dumps(scorecard, indent=2))
        return 0 if scorecard["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
