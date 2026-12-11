#!/usr/bin/env python3
"""
Measure warm persistent ONNX recall latency vs cold CLI ONNX recall latency
in an isolated temporary LOCIRA_HOME with 500 seeded items.
"""
from __future__ import annotations

import argparse
import json
import os
import socket
import statistics
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def main() -> int:
    ap = argparse.ArgumentParser(description="Benchmark warm HTTP/MCP server ONNX recall latency vs cold CLI")
    ap.add_argument("--bin", default="target/release/locira")
    ap.add_argument("--items", type=int, default=500)
    ap.add_argument("--queries", type=int, default=50)
    ap.add_argument("--out", default="benchmarks/warm_onnx_latency.json")
    args = ap.parse_args()

    bin_path = str(Path(args.bin).resolve())
    with tempfile.TemporaryDirectory(prefix="locira_warm_onnx_") as td:
        root = Path(td)
        locira_home = root / ".locira"
        proj_dir = root / "bench_proj"
        locira_home.mkdir(parents=True, exist_ok=True)
        proj_dir.mkdir(parents=True, exist_ok=True)

        env = os.environ.copy()
        env["HOME"] = str(root)
        env["LOCIRA_HOME"] = str(locira_home)
        mdir = Path.home() / ".locira" / "models"
        if (mdir / "manifest.json").exists():
            env["LOCIRA_MODELS_DIR"] = str(mdir)

        def run_cli(cargs: list[str]) -> dict:
            p = subprocess.run([bin_path, "--project", str(proj_dir), "--json", *cargs], env=env, capture_output=True, text=True, check=True)
            return json.loads(p.stdout)

        doc = run_cli(["doctor"])
        onnx_active = bool(doc.get("inference", {}).get("onnx_active"))
        run_cli(["init", "--name", "WarmOnnxBench", "--summary", "500-item ONNX latency test"])

        queries = [
            "bounded retry backoff module-3 atomic lease locks",
            "subsystem rule 42 lease locking behavior",
            "module-9 retry latency policy",
        ]

        # Warm persistent HTTP server (`locira ui --port ...`)
        port = free_port()
        srv = subprocess.Popen(
            [bin_path, "--project", str(proj_dir), "ui", "--host", "127.0.0.1", "--port", str(port)],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            ready = False
            for _ in range(100):
                if srv.poll() is not None:
                    break
                try:
                    with urllib.request.urlopen(f"http://127.0.0.1:{port}/v1/viewer/regions", timeout=1) as r:
                        if r.status == 200:
                            ready = True
                            break
                except Exception:
                    time.sleep(0.05)
            if not ready:
                err_out = srv.stderr.read() if srv.stderr else ""
                raise RuntimeError(f"locira ui server failed to start (code={srv.poll()}): {err_out}")

            # Batch-seed 500 items with real warm ONNX embeddings in chunks of 100
            items_batch = [
                {
                    "kind": "decision" if i % 4 == 0 else "episode",
                    "title": f"Subsystem rule #{i}",
                    "content": f"Service module-{i % 17} uses bounded retry backoff {100 + i}ms and atomic lease locks.",
                }
                for i in range(args.items)
            ]
            for start in range(0, len(items_batch), 100):
                req = urllib.request.Request(
                    f"http://127.0.0.1:{port}/v1/remember/batch",
                    data=json.dumps({"items": items_batch[start : start + 100]}).encode("utf-8"),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                with urllib.request.urlopen(req, timeout=30) as r:
                    assert r.status == 200

            url = f"http://127.0.0.1:{port}/v1/recall"

            def post_recall(q: str) -> dict:
                req = urllib.request.Request(
                    url,
                    data=json.dumps({"query": q, "depth": "fast"}).encode("utf-8"),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                with urllib.request.urlopen(req, timeout=15) as r:
                    return json.loads(r.read().decode("utf-8"))

            for i in range(3):
                post_recall(queries[i % len(queries)])

            warm_ms = []
            warm_internal_ms = []
            for idx in range(args.queries):
                q = queries[idx % len(queries)]
                t0 = time.perf_counter()
                res = post_recall(q)
                warm_ms.append((time.perf_counter() - t0) * 1000.0)
                t_int = float(res.get("timing_ms", {}).get("total_ms", 0.0))
                if t_int > 0:
                    warm_internal_ms.append(t_int)
        finally:
            srv.terminate()
            try:
                srv.wait(timeout=5)
            except subprocess.TimeoutExpired:
                srv.kill()

        # Cold CLI timing (N=10)
        cold_ms = []
        for idx in range(10):
            q = queries[idx % len(queries)]
            t0 = time.perf_counter()
            run_cli(["recall", q, "--depth", "fast"])
            cold_ms.append((time.perf_counter() - t0) * 1000.0)

        warm_sorted = sorted(warm_ms)
        warm_int_sorted = sorted(warm_internal_ms)
        cold_sorted = sorted(cold_ms)
        report = {
            "items": args.items,
            "onnx_active": onnx_active,
            "cold_cli_wall_ms": {
                "count": len(cold_sorted),
                "p50": round(statistics.median(cold_sorted), 2),
                "p95": round(cold_sorted[min(len(cold_sorted) - 1, int(0.95 * len(cold_sorted)))], 2),
            },
            "warm_http_wall_ms": {
                "count": len(warm_sorted),
                "p50": round(statistics.median(warm_sorted), 2),
                "p95": round(warm_sorted[min(len(warm_sorted) - 1, int(0.95 * len(warm_sorted)))], 2),
                "p99": round(warm_sorted[min(len(warm_sorted) - 1, int(0.99 * len(warm_sorted)))], 2),
            },
            "warm_engine_ms": {
                "count": len(warm_int_sorted),
                "p50": round(statistics.median(warm_int_sorted), 2) if warm_int_sorted else 0.0,
                "p95": round(warm_int_sorted[min(len(warm_int_sorted) - 1, int(0.95 * len(warm_int_sorted)))], 2) if warm_int_sorted else 0.0,
            },
        }
        Path(args.out).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(report, indent=2))
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
