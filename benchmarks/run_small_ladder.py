#!/usr/bin/env python3
"""
Sequential CPU Small/Dumb Model Ladder Runner (0.5B -> 1.5B -> 3B)
Runs both `crsi_adversarial_benchmark.py` and `dumb_model_coding_benchmark.py`
against each compact local GGUF via CPU-only llama-server (`-ngl 0 -np 1 -c 8192`),
then consolidates into `benchmarks/SMALL_MODEL_LADDER_RESULTS.md`.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import signal
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from typing import Any, Dict, List


MODELS_BASE = Path(os.environ.get("LOCIRA_GGUF_DIR", "./models"))
LLAMA_SERVER = os.environ.get("LLAMA_SERVER") or shutil.which("llama-server") or "llama-server"
PORT = 8911
ENDPOINT = f"http://127.0.0.1:{PORT}/v1"

MODELS = [
    {
        "slug": "qwen35_0_8b",
        "alias": "Qwen3.5-0.8B-Q4_K_M",
        "size": "0.8B Q4_K_M (508 MB, 2026)",
        "gguf": str(MODELS_BASE / "small-bench-2026/Qwen3.5-0.8B-Q4_K_M.gguf"),
    },
    {
        "slug": "qwen35_2b",
        "alias": "Qwen3.5-2B-Q4_K_M",
        "size": "2B Q4_K_M (1.2 GB, 2026)",
        "gguf": str(MODELS_BASE / "small-bench-2026/Qwen3.5-2B-Q4_K_M.gguf"),
    },
    {
        "slug": "gemma4_e2b",
        "alias": "Gemma-4-E2B-it-Q4_K_M",
        "size": "Edge 2B Q4_K_M (2.9 GB, 2026)",
        "gguf": str(MODELS_BASE / "small-bench-2026/gemma-4-E2B-it-Q4_K_M.gguf"),
    },
    {
        "slug": "granite_4_2_3b",
        "alias": "Granite-4.2-3B-Q4_K_M",
        "size": "3B Q4_K_M (2.1 GB, 2026)",
        "gguf": str(MODELS_BASE / "granite-4.2-3b-gguf/granite-4.2-3b-q4_k_m.gguf"),
    },
]


def wait_server_ready(url: str, timeout_s: int = 90) -> bool:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(f"{url}/models", timeout=2) as resp:
                if resp.status == 200:
                    return True
        except Exception:
            time.sleep(0.5)
    return False


def stop_proc(proc: subprocess.Popen) -> None:
    if proc.poll() is not None:
        return
    try:
        proc.terminate()
        proc.wait(timeout=10)
    except Exception:
        try:
            proc.kill()
            proc.wait(timeout=5)
        except Exception:
            pass


def pct(ok: int, tot: int) -> float:
    return round((ok / tot) * 100.0, 1) if tot > 0 else 0.0


def consolidate(results: Dict[str, Any], out_json: Path, out_md: Path) -> None:
    out_json.write_text(json.dumps(results, indent=2), encoding="utf-8")
    lines = [
        "# Locira v4.0 Modern 2026 Small / Edge CPU Model Ladder (`Qwen3.5-0.8B` -> `Qwen3.5-2B` -> `Gemma-4-E2B` -> `Granite-4.2-3B`)",
        "",
        f"- **Generated:** `{results['timestamp_utc']}`",
        "- **Inference Mode:** Pure CPU (`llama-server -ngl 0 -np 1 -c 8192 -t 16 --reasoning off`), leaving GPU endpoints untouched.",
        "- **Verification:** Executable Python unit tests (`python3 -I` assert suites) + CRSI `verify-check` + 3-Era Bi-Temporal + 644-Item Confusable Haystack.",
        "",
        "## 1. Executable Python Coding Benchmark (Trial 0 Cold -> Trial 1 Confusable Naive RAG -> Trial 2 Locira v4.0)",
        "",
        "| Model | Class | Trial 0 Cold | Trial 1 Naive RAG (Noise+Poison) | **Trial 2 Locira v4.0** (Adapt / Held-Out) | Uplift vs. Naive RAG |",
        "| :--- | :--- | :---: | :---: | :---: | :---: |",
    ]
    for m in MODELS:
        slug = m["slug"]
        cd = results["models"].get(slug, {}).get("coding", {})
        md = (cd.get("models") or {}).get(m["alias"], {})
        if md.get("status") != "completed":
            lines.append(f"| `{m['alias']}` | {m['size']} | FAILED | - | - | - |")
            continue
        arms = md["arms"]
        t0, t1, t2 = arms["trial0_cold"], arms["trial1_naive_rag"], arms["trial2_locira_v4"]
        up = (t2["pass"] - t1["pass"]) * 10.0
        lines.append(
            f"| `{m['alias']}` | {m['size']} | {t0['pass']}/10 | {t1['pass']}/10 ({t1['adapt_pass']}/6, {t1['heldout_pass']}/4) | "
            f"**{t2['pass']}/10** ({t2['adapt_pass']}/6, {t2['heldout_pass']}/4) | **{up:+.1f} pp** |"
        )

    lines.extend([
        "",
        "## 2. Adversarial CRSI, 644-Item Confusable Haystack, and 3-Era Bi-Temporal Ladder",
        "",
        "| Model | Track A Cold -> Locira (Target / Held-Out) | Track A Overfit Blocked + Rollback | Track B 644-Item Haystack (NoMem / Naive / Stuffed / **Locira**) | Track C 3-Era Bi-Temporal (Naive / **Locira**) |",
        "| :--- | :---: | :---: | :---: | :---: |",
    ])

    for m in MODELS:
        slug = m["slug"]
        cr = results["models"].get(slug, {}).get("crsi", {})
        md = (cr.get("models") or {}).get(m["alias"], {})
        if md.get("status") != "completed":
            lines.append(f"| `{m['alias']}` | FAILED | - | - | - |")
            continue
        ta = md["track_a_crsi"]
        tb = md["track_b_confusable"]["arms"]
        tc = md["track_c_3era_bitemporal"]
        t0 = ta["trial0_cold"]
        t2 = ta["trial2_locira_graduated"]
        ov = ta["trial3_overfit_probe"]
        rej = ta["gate_overfit_rejection"]
        nr = tc["naive_rag"]
        lo = tc["locira_v4"]
        lines.append(
            f"| `{m['alias']}` | "
            f"`{t0['target_pass']}/12,{t0['heldout_pass']}/8` -> **`{t2['target_pass']}/12 ({pct(t2['target_pass'],12)}%), {t2['heldout_pass']}/8 ({pct(t2['heldout_pass'],8)}%)`** (Promo={ta['gate_promotion']['accepted']}) | "
            f"{'Blocked' if rej['accepted'] is False else 'Missed'} (heldout {ov['heldout_pass']}/8) + `{ta['rollback_cli_wall_ms']} ms` | "
            f"{tb['no_memory']['pass']}/16 / {tb['naive_rag_top6']['pass']}/16 / {tb['stuffed_rag_top15']['pass']}/16 / **{tb['locira_v4']['pass']}/16** | "
            f"{nr['pass']}/30 ({pct(nr['pass'],30)}%) -> **{lo['pass']}/30 ({pct(lo['pass'],30)}%)** ({pct(lo['pass'],30)-pct(nr['pass'],30):+.1f} pp) |"
        )

    lines.extend(["", "## 3. Per-Model Coding & Retrieval Miss Diagnostics", ""])
    for m in MODELS:
        slug = m["slug"]
        lines.append(f"### `{m['alias']}` ({m['size']})")
        cd = (results["models"].get(slug, {}).get("coding", {}).get("models") or {}).get(m["alias"], {})
        if cd.get("status") == "completed":
            for arm_name, st in cd["arms"].items():
                lines.append(f"- **Coding `{arm_name}` (`{st['pass']}/10`):** misses={[ (x['id'], x.get('reason') or x.get('error')) for x in st['misses'][:6] ]}")
        cr = (results["models"].get(slug, {}).get("crsi", {}).get("models") or {}).get(m["alias"], {})
        if cr.get("status") == "completed":
            ta = cr["track_a_crsi"]
            lines.append(
                f"- **CRSI Track A Unbounded Reflection `T1`:** `{ta['trial1_unbounded_reflection']['target_pass']}/12` target, "
                f"`{ta['trial1_unbounded_reflection']['heldout_pass']}/8` held-out vs **Locira `T1`:** "
                f"`{ta['trial1_locira_quarantined']['target_pass']}/12` target, `{ta['trial1_locira_quarantined']['heldout_pass']}/8` held-out."
            )
            tb = cr["track_b_confusable"]["arms"]
            lines.append(
                f"- **Track B Tokens:** Naive top-6 `{tb['naive_rag_top6']['avg_prompt_tokens']}` / Stuffed top-15 `{tb['stuffed_rag_top15']['avg_prompt_tokens']}` / "
                f"Locira `{tb['locira_v4']['avg_prompt_tokens']}`."
            )
            lines.append(f"- **Track B Locira Misses:** `{tb['locira_v4']['misses']}`")
            lines.append(f"- **Track C Locira Retrieval Exact (`v3/v2/v1`):** `{cr['track_c_3era_bitemporal']['locira_retrieval_exact']}`")
        lines.append("")

    out_md.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-existing", action="store_true")
    args = parser.parse_args()

    bin_path = str(Path("target/release/locira").resolve())
    ladder: Dict[str, Any] = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "models": {},
    }

    for m in MODELS:
        slug = m["slug"]
        alias = m["alias"]
        gguf = m["gguf"]
        crsi_json = Path(f"benchmarks/small_{slug}_crsi.json")
        crsi_md = Path(f"benchmarks/SMALL_{slug.upper()}_CRSI.md")
        coding_json = Path(f"benchmarks/small_{slug}_coding.json")
        coding_md = Path(f"benchmarks/SMALL_{slug.upper()}_CODING.md")

        if args.skip_existing and crsi_json.exists() and coding_json.exists():
            print(f"\n[Skip existing] Reusing cached {alias}")
            ladder["models"][slug] = {
                "crsi": json.loads(crsi_json.read_text(encoding="utf-8")),
                "coding": json.loads(coding_json.read_text(encoding="utf-8")),
            }
            continue

        print(f"\n====================================================")
        print(f"Starting CPU llama-server for {alias} ({gguf})")
        print(f"====================================================")
        log_f = open(f"/tmp/llama_{slug}.log", "w")
        proc = subprocess.Popen(
            [
                LLAMA_SERVER,
                "-m",
                gguf,
                "--alias",
                alias,
                "--host",
                "127.0.0.1",
                "--port",
                str(PORT),
                "-ngl",
                "0",
                "-np",
                "1",
                "-c",
                "8192",
                "-t",
                "16",
                "--no-webui",
                "--reasoning",
                "off",
            ],
            stdout=log_f,
            stderr=subprocess.STDOUT,
        )
        try:
            if not wait_server_ready(ENDPOINT, timeout_s=90):
                raise RuntimeError(f"llama-server failed to start for {alias}; see /tmp/llama_{slug}.log")

            subprocess.run(
                [
                    sys.executable,
                    "-u",
                    "benchmarks/crsi_adversarial_benchmark.py",
                    "--models",
                    alias,
                    "--endpoints",
                    ENDPOINT,
                    "--bin",
                    bin_path,
                    "--out",
                    str(crsi_json),
                    "--md-out",
                    str(crsi_md),
                ],
                check=True,
            )

            subprocess.run(
                [
                    sys.executable,
                    "-u",
                    "benchmarks/dumb_model_coding_benchmark.py",
                    "--models",
                    alias,
                    "--endpoints",
                    ENDPOINT,
                    "--bin",
                    bin_path,
                    "--out",
                    str(coding_json),
                    "--md-out",
                    str(coding_md),
                ],
                check=True,
            )

            ladder["models"][slug] = {
                "crsi": json.loads(crsi_json.read_text(encoding="utf-8")),
                "coding": json.loads(coding_json.read_text(encoding="utf-8")),
            }
        finally:
            stop_proc(proc)
            log_f.close()

    consolidate(
        ladder,
        Path("benchmarks/small_model_ladder_scorecard.json"),
        Path("benchmarks/SMALL_MODEL_LADDER_RESULTS.md"),
    )
    print("\nCompleted full Small/Dumb Model Ladder -> benchmarks/SMALL_MODEL_LADDER_RESULTS.md")
    return 0


if __name__ == "__main__":
    sys.exit(main())
