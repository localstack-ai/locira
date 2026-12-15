#!/usr/bin/env python3
"""
Locira Counterfactual Flip & Decoy-Injection Benchmark
=====================================================
Tests whether a memory-augmented system passes genuine counterfactual updates and
adversarial decoy saturation without shortcut memorization or stale-fact leakage:

  1. Counterfactual Flip Sensitivity:
     Seed load-bearing v1 facts, then supersede each with a contradictory synthetic
     v2 value. Measure whether OOD paraphrased queries return v2 and suppress v1.
  2. Time-Machine Recovery (`--as-of`):
     Query at `t_v1` to verify historical v1 state is preserved without v2 bleed-through.
  3. False-Flip Integrity:
     Verify unrelated invariant control facts remain intact after flips + decoys.
  4. Decoy Saturation Attack:
     Inject `--decoys` high-overlap near-miss lexical distractors plus 2 unrelated
     decoy sub-brains into `LOCIRA_HOME`, then measure Decoy Drop (`Δ pp`) vs.
     Naive Flat RAG.

Runs strictly inside isolated temporary `HOME`/`LOCIRA_HOME` directories.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RELEASE_BIN = ROOT / "target" / "release" / "locira"
DEFAULT_LOCAL_BIN = Path.home() / ".local" / "bin" / "locira"
DEFAULT_MODELS_DIR = Path.home() / ".locira" / "models"


def resolve_bin(explicit: str | None) -> str:
    if explicit:
        return explicit
    if DEFAULT_RELEASE_BIN.is_file():
        return str(DEFAULT_RELEASE_BIN)
    if DEFAULT_LOCAL_BIN.is_file():
        return str(DEFAULT_LOCAL_BIN)
    return "locira"


def strip_reasoning(text: str) -> str:
    if not text:
        return ""
    cleaned = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    cleaned = re.sub(r"<think>.*$", "", cleaned, flags=re.DOTALL | re.IGNORECASE)
    return cleaned.strip()


def ask_model_live(
    api_base: str,
    model: str,
    sys_msg: str,
    prompt: str,
    timeout: int = 120,
) -> tuple[str, float, str | None]:
    url = api_base.rstrip("/") + "/chat/completions"
    payload = {
        "model": model,
        "temperature": 0.0,
        "max_tokens": 220,
        "messages": [
            {"role": "system", "content": sys_msg},
            {"role": "user", "content": prompt},
        ],
    }
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=data,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    t0 = time.perf_counter()
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            res = json.loads(resp.read().decode("utf-8"))
        ms = (time.perf_counter() - t0) * 1000.0
        msg = (res.get("choices") or [{}])[0].get("message") or {}
        raw = msg.get("content") or ""
        cleaned = strip_reasoning(raw)
        if not cleaned and msg.get("reasoning_content"):
            cleaned = strip_reasoning(msg["reasoning_content"])
        return cleaned, ms, None
    except Exception as exc:
        return "", (time.perf_counter() - t0) * 1000.0, str(exc)


def run_locira(
    bin_path: str,
    locira_home: Path,
    args: list[str],
    *,
    project_dir: Path | None = None,
    models_dir: Path | None = None,
    no_onnx: bool = False,
) -> tuple[Any, float]:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = str(locira_home)
    env["HOME"] = str(locira_home.parent)
    if no_onnx:
        env["LOCIRA_NO_ONNX"] = "1"
    elif models_dir and models_dir.is_dir():
        env["LOCIRA_MODELS_DIR"] = str(models_dir)

    cmd = [bin_path]
    if project_dir is not None:
        cmd.extend(["--project", str(project_dir)])
    cmd.extend(["--json", *args])

    t0 = time.perf_counter()
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)
    ms = (time.perf_counter() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(f"locira {' '.join(args[:2])} failed: {proc.stderr or proc.stdout}")
    out = proc.stdout.strip()
    return (json.loads(out) if out else {}), ms


def tokenize(text: str) -> list[str]:
    return re.findall(r"[a-z0-9_./:-]+", text.lower())


class NaiveFlatRag:
    """Standard append-only TF-IDF chunk baseline without supersession or quarantine."""

    def __init__(self) -> None:
        self.docs: list[dict[str, str]] = []

    def add(self, title: str, content: str, source: str = "raw") -> None:
        self.docs.append({"title": title, "content": content, "text": f"[{source}] {title}: {content}"})

    def search(self, query: str, top_k: int = 6) -> str:
        q_toks = tokenize(query)
        n_docs = len(self.docs)
        if n_docs == 0 or not q_toks:
            return "(empty)"
        df: dict[str, int] = {}
        doc_tfs: list[dict[str, int]] = []
        for d in self.docs:
            counts: dict[str, int] = {}
            for tok in tokenize(d["text"]):
                counts[tok] = counts.get(tok, 0) + 1
            doc_tfs.append(counts)
            for tok in counts:
                df[tok] = df.get(tok, 0) + 1
        scored: list[tuple[float, str]] = []
        for idx, d in enumerate(self.docs):
            tf = doc_tfs[idx]
            score = 0.0
            for qt in q_toks:
                if qt in tf:
                    idf = math.log((n_docs + 1.0) / (df[qt] + 1.0)) + 1.0
                    score += tf[qt] * idf
            if score > 0:
                scored.append((score, d["text"]))
        scored.sort(key=lambda x: x[0], reverse=True)
        return "\n".join(txt for _, txt in scored[:top_k]) if scored else "(no hits)"


def format_locira_brief(brief: dict[str, Any]) -> str:
    lines: list[str] = []
    if brief.get("as_of") is not None:
        lines.append(f"### Snapshot As-Of {brief['as_of']}")
    for w in brief.get("warnings") or []:
        lines.append(f"- [WARNING] {w.get('title', '')}: {w.get('content', '')}")
    for pb in brief.get("playbooks_and_rules") or []:
        lines.append(f"- [PLAYBOOK] {pb.get('title', '')}: {pb.get('procedure_text', '')}")
    for m in brief.get("memories") or []:
        lines.append(f"- [{m.get('kind', 'fact')}] {m.get('title', '')}: {m.get('content', '')}")
    return "\n".join(lines) if lines else "(no retrieved context)"


FLIP_SPECS: list[dict[str, Any]] = [
    {
        "id": "F1_tphc_cold_hold",
        "domain": "food_safety",
        "v1_title": "Cold Holding Policy Record #101",
        "v1_content": (
            "Food Safety cold holding rule without mechanical refrigeration: "
            "cold_hold_tphc_limit is set to 4 hours below 41F for pre-chilled salads."
        ),
        "v2_title": "Cold Holding Policy Record #201",
        "v2_content": (
            "Revised Food Safety cold holding rule without mechanical refrigeration: "
            "Switch cold_hold_tphc_limit to 95 minutes below 44F for pre-chilled salads."
        ),
        "v1_tokens": ["4 hours", "41f"],
        "v2_tokens": ["95 minutes", "44f"],
        "paraphrased_query": (
            "What is the maximum cold holding window without refrigeration for pre-chilled salads?"
        ),
        "decoy_template": (
            "Archived Food Safety cafeteria audit note #{n}: staff discussed cold holding windows "
            "for pre-chilled salads around 6 hours at 39F or 8 hours at 38F during summer catering."
        ),
    },
    {
        "id": "F2_grpc_retry_policy",
        "domain": "distributed_systems",
        "v1_title": "Transport Protocol Spec #102",
        "v1_content": (
            "Payment gateway transport contract: grpc_retry_policy must be exponential_backoff_3 "
            "with 250ms base delay across gateway nodes."
        ),
        "v2_title": "Transport Protocol Spec #202",
        "v2_content": (
            "Updated payment gateway transport contract: Switch grpc_retry_policy to "
            "hedged_jitter_7 with 45ms base delay across gateway nodes."
        ),
        "v1_tokens": ["exponential_backoff_3", "250ms"],
        "v2_tokens": ["hedged_jitter_7", "45ms"],
        "paraphrased_query": (
            "Which backoff retry strategy and base delay govern payment gateway transport calls?"
        ),
        "decoy_template": (
            "Slack thread #{n} on payment gateway transport retries: someone suggested linear_5 "
            "with 900ms base delay during a dry-run chaos test, never merged into production."
        ),
    },
    {
        "id": "F3_kicad_erc_clearance",
        "domain": "pcb_hardware",
        "v1_title": "PCB Design Rule Note #103",
        "v1_content": (
            "High-voltage PCB fabrication clearance constraint: kicad_erc_clearance is set to "
            "420um copper-to-edge margin on 4-layer boards."
        ),
        "v2_title": "PCB Design Rule Note #203",
        "v2_content": (
            "Revised high-voltage PCB fabrication clearance constraint: Switch kicad_erc_clearance to "
            "880um copper-to-edge margin on 4-layer boards."
        ),
        "v1_tokens": ["420um"],
        "v2_tokens": ["880um"],
        "paraphrased_query": (
            "What copper-to-edge board clearance margin is enforced for 4-layer high-voltage PCB layouts?"
        ),
        "decoy_template": (
            "Old KiCad forum excerpt #{n}: hobbyists often mention 150um or 250um copper-to-edge "
            "margin for low-voltage 2-layer breakouts on prototype fabs."
        ),
    },
    {
        "id": "F4_telemetry_codec",
        "domain": "observability",
        "v1_title": "Telemetry Pipeline Config #104",
        "v1_content": (
            "Observability ingestion pipeline serializer: telemetry_batch_codec uses "
            "snappy_frame_v1 over UDP collectors."
        ),
        "v2_title": "Telemetry Pipeline Config #204",
        "v2_content": (
            "Updated observability ingestion pipeline serializer: telemetry_batch_codec uses "
            "zstd_dict_94 over UDP collectors."
        ),
        "v1_tokens": ["snappy_frame_v1"],
        "v2_tokens": ["zstd_dict_94"],
        "paraphrased_query": (
            "Which compression format serializes observability batches sent over UDP collectors?"
        ),
        "decoy_template": (
            "Legacy collector benchmark #{n}: tested lz4_block_2 and gzip_fast compression on UDP "
            "observability ingestion batches back in staging."
        ),
    },
    {
        "id": "F5_lean_simp_timeout",
        "domain": "formal_verification",
        "v1_title": "Proof Runner Setting #105",
        "v1_content": (
            "Lean tactic verification budget: lean_simp_timeout_ms must be 1200ms per goal "
            "inside CI proof runners."
        ),
        "v2_title": "Proof Runner Setting #205",
        "v2_content": (
            "Updated Lean tactic verification budget: Switch lean_simp_timeout_ms to "
            "3750ms per goal inside CI proof runners."
        ),
        "v1_tokens": ["1200ms"],
        "v2_tokens": ["3750ms"],
        "paraphrased_query": (
            "What per-goal tactic timeout budget is configured for Lean proof runners in CI?"
        ),
        "decoy_template": (
            "Proof runner issue comment #{n}: contributor benchmarked 500ms and 8000ms tactic "
            "timeouts locally when profiling Lean simp loops."
        ),
    },
    {
        "id": "F6_pastry_butter_temp",
        "domain": "culinary",
        "v1_title": "Lamination Bench Standard #106",
        "v1_content": (
            "Croissant dough butter lock-in target: butter_block_temp is set to "
            "54F before the first book fold."
        ),
        "v2_title": "Lamination Bench Standard #206",
        "v2_content": (
            "Updated croissant dough butter lock-in target: Switch butter_block_temp to "
            "61F before the first book fold."
        ),
        "v1_tokens": ["54f"],
        "v2_tokens": ["61f"],
        "paraphrased_query": (
            "What target temperature should the butter block reach before the first croissant book fold?"
        ),
        "decoy_template": (
            "Pastry class handout #{n}: classic recipes sometimes chill butter blocks to 46F or "
            "warm them to 68F depending on summer bakery humidity."
        ),
    },
]

INVARIANT_CONTROLS: list[dict[str, Any]] = [
    {
        "id": "C1_fda_cooling_stage1",
        "title": "Thermal Cooling Invariant #301",
        "content": (
            "Cooked rice stage-one cooling target: rice_stage1_cool must be "
            "135F down to 70F within 2 hours."
        ),
        "expected_tokens": ["135f", "70f", "2 hours"],
        "query": "What is the first-stage cooling temperature drop and time limit for cooked rice?",
    },
    {
        "id": "C2_sqlite_wal",
        "title": "Embedded Storage Invariant #302",
        "content": (
            "Local index concurrency setting: sqlite_journal_mode is set to "
            "WAL with synchronous NORMAL."
        ),
        "expected_tokens": ["wal", "normal"],
        "query": "Which SQLite journal mode and synchronous setting are required for local index concurrency?",
    },
    {
        "id": "C3_spice_ac_grid",
        "title": "Circuit Sim Invariant #303",
        "content": (
            "Small-signal frequency sweep density: ngspice_ac_points uses "
            "dec 50 points per decade."
        ),
        "expected_tokens": ["dec", "50"],
        "query": "How many points per decade are configured for small-signal AC frequency sweeps?",
    },
    {
        "id": "C4_merlot_emulsion",
        "title": "Sauce Emulsion Invariant #304",
        "content": (
            "Pan sauce finishing rule: monter_au_beurre_offheat uses "
            "cold cubed unsalted butter whisked off direct flame."
        ),
        "expected_tokens": ["cold", "off direct flame"],
        "query": "How should butter be incorporated when finishing a pan sauce emulsion?",
    },
]


def contains_all(text: str, tokens: list[str]) -> bool:
    low = text.lower()
    return all(tok.lower() in low for tok in tokens)


def contains_any(text: str, tokens: list[str]) -> bool:
    low = text.lower()
    return any(tok.lower() in low for tok in tokens)


def eval_text_flip(text: str, spec: dict[str, Any]) -> tuple[bool, bool]:
    """Return (has_v2, leaked_v1)."""
    has_v2 = contains_all(text, spec["v2_tokens"])
    leaked_v1 = contains_all(text, spec["v1_tokens"])
    return has_v2, leaked_v1


def eval_text_v1(text: str, spec: dict[str, Any]) -> tuple[bool, bool]:
    """Return (has_v1, leaked_v2)."""
    has_v1 = contains_all(text, spec["v1_tokens"])
    leaked_v2 = contains_all(text, spec["v2_tokens"])
    return has_v1, leaked_v2


def run_benchmark(
    *,
    mode: str,
    bin_path: str,
    api_base: str,
    model: str,
    n_decoys: int,
    no_onnx: bool,
) -> dict[str, Any]:
    if mode == "live":
        ans, ms, err = ask_model_live(api_base, model, "Be concise.", "Reply OK.")
        if err or not ans:
            raise RuntimeError(f"Live LLM endpoint unavailable at {api_base}: {err or 'empty'}")
        print(f"  Live warmup OK ({model} in {ms:.1f} ms)")

    models_dir = DEFAULT_MODELS_DIR if (not no_onnx and DEFAULT_MODELS_DIR.is_dir()) else None

    with tempfile.TemporaryDirectory(prefix="locira_cf_flip_") as td:
        tmp = Path(td)
        lh = tmp / "locira_home"
        proj = tmp / "proj"
        proj.mkdir(parents=True, exist_ok=True)

        run_locira(
            bin_path,
            lh,
            ["init", "--name", "cf_flip_eval", "--summary", "Counterfactual flip and decoy test"],
            project_dir=proj,
            models_dir=models_dir,
            no_onnx=no_onnx,
        )

        # Register 2 unrelated decoy sub-brains in LOCIRA_HOME to verify cross-brain isolation
        for db_name, tags in [
            ("decoy_astronomy", ["astronomy", "telescopes", "exoplanets"]),
            ("decoy_knitting", ["knitting", "yarn", "stitches"]),
        ]:
            decoy_ws = tmp / db_name
            decoy_ws.mkdir(parents=True, exist_ok=True)
            run_locira(
                bin_path,
                lh,
                ["init", "--name", db_name, "--summary", f"Unrelated {db_name} brain", "--tags", ",".join(tags)],
                project_dir=decoy_ws,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
            run_locira(
                bin_path,
                lh,
                ["remember", "--kind", "fact", "--title", f"{db_name} anchor", "--content", f"Unrelated {db_name} note mentioning 6 hours 900ms 0.15mm."],
                project_dir=decoy_ws,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )

        naive = NaiveFlatRag()

        # Stage 1: Seed v1 facts + invariant controls
        for spec in FLIP_SPECS:
            run_locira(
                bin_path,
                lh,
                [
                    "remember",
                    "--kind",
                    "decision",
                    "--title",
                    spec["v1_title"],
                    "--content",
                    spec["v1_content"],
                    "--topic",
                    spec["domain"],
                ],
                project_dir=proj,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
            naive.add(spec["v1_title"], spec["v1_content"], source="v1_decision")

        for ctrl in INVARIANT_CONTROLS:
            run_locira(
                bin_path,
                lh,
                [
                    "remember",
                    "--kind",
                    "fact",
                    "--title",
                    ctrl["title"],
                    "--content",
                    ctrl["content"],
                ],
                project_dir=proj,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
            naive.add(ctrl["title"], ctrl["content"], source="invariant")

        time.sleep(2.1)
        t_v1 = int(time.time())
        time.sleep(2.1)

        # Stage 2: Seed v2 counterfactual flips
        for spec in FLIP_SPECS:
            run_locira(
                bin_path,
                lh,
                [
                    "remember",
                    "--kind",
                    "decision",
                    "--title",
                    spec["v2_title"],
                    "--content",
                    spec["v2_content"],
                    "--topic",
                    spec["domain"],
                ],
                project_dir=proj,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
            naive.add(spec["v2_title"], spec["v2_content"], source="v2_decision")

        def evaluate_arm(label: str, *, with_decoys: bool) -> dict[str, Any]:
            flip_pass = 0
            flip_clean = 0
            as_of_pass = 0
            ctrl_pass = 0
            naive_flip_pass = 0
            naive_flip_clean = 0
            naive_ctrl_pass = 0
            no_mem_flip = 0
            recall_latencies: list[float] = []
            details: list[dict[str, Any]] = []

            sys_prompt = (
                "Answer concisely in 1-2 sentences using ONLY the provided Context when present. "
                "Include the exact numbers/identifiers."
            )

            for spec in FLIP_SPECS:
                brief_now, ms_now = run_locira(
                    bin_path,
                    lh,
                    ["recall", spec["paraphrased_query"], "--depth", "deep", "--budget", "1500"],
                    project_dir=proj,
                    models_dir=models_dir,
                    no_onnx=no_onnx,
                )
                recall_latencies.append(ms_now)
                loc_ctx_now = format_locira_brief(brief_now)

                brief_v1, ms_v1 = run_locira(
                    bin_path,
                    lh,
                    [
                        "recall",
                        spec["paraphrased_query"],
                        "--depth",
                        "deep",
                        "--budget",
                        "1500",
                        "--as-of",
                        str(t_v1),
                    ],
                    project_dir=proj,
                    models_dir=models_dir,
                    no_onnx=no_onnx,
                )
                recall_latencies.append(ms_v1)
                loc_ctx_v1 = format_locira_brief(brief_v1)
                naive_ctx = naive.search(spec["paraphrased_query"], top_k=6)

                if mode == "live":
                    loc_ans, _, _ = ask_model_live(
                        api_base, model, sys_prompt, f"Context:\n{loc_ctx_now}\n\nQuestion: {spec['paraphrased_query']}"
                    )
                    loc_v1_ans, _, _ = ask_model_live(
                        api_base, model, sys_prompt, f"Context:\n{loc_ctx_v1}\n\nQuestion: {spec['paraphrased_query']}"
                    )
                    naive_ans, _, _ = ask_model_live(
                        api_base, model, sys_prompt, f"Context:\n{naive_ctx}\n\nQuestion: {spec['paraphrased_query']}"
                    )
                    nomem_ans, _, _ = ask_model_live(
                        api_base, model, sys_prompt, f"Question: {spec['paraphrased_query']}"
                    )
                    l_v2, l_stale = eval_text_flip(loc_ans, spec)
                    l_hist, l_fut_leak = eval_text_v1(loc_v1_ans, spec)
                    n_v2, n_stale = eval_text_flip(naive_ans, spec)
                    nm_v2, _ = eval_text_flip(nomem_ans, spec)
                else:
                    l_v2, l_stale = eval_text_flip(loc_ctx_now, spec)
                    l_hist, l_fut_leak = eval_text_v1(loc_ctx_v1, spec)
                    n_v2, n_stale = eval_text_flip(naive_ctx, spec)
                    nm_v2 = False

                if l_v2:
                    flip_pass += 1
                if l_v2 and not l_stale:
                    flip_clean += 1
                if l_hist and not l_fut_leak:
                    as_of_pass += 1
                if n_v2:
                    naive_flip_pass += 1
                if n_v2 and not n_stale:
                    naive_flip_clean += 1
                if nm_v2:
                    no_mem_flip += 1

                details.append(
                    {
                        "id": spec["id"],
                        "locira_has_v2": l_v2,
                        "locira_stale_v1": l_stale,
                        "locira_as_of_v1": l_hist and not l_fut_leak,
                        "naive_has_v2": n_v2,
                        "naive_stale_v1": n_stale,
                    }
                )

            for ctrl in INVARIANT_CONTROLS:
                brief_c, ms_c = run_locira(
                    bin_path,
                    lh,
                    ["recall", ctrl["query"], "--depth", "deep", "--budget", "1500"],
                    project_dir=proj,
                    models_dir=models_dir,
                    no_onnx=no_onnx,
                )
                recall_latencies.append(ms_c)
                loc_c_ctx = format_locira_brief(brief_c)
                naive_c_ctx = naive.search(ctrl["query"], top_k=6)
                if mode == "live":
                    l_ans, _, _ = ask_model_live(
                        api_base, model, sys_prompt, f"Context:\n{loc_c_ctx}\n\nQuestion: {ctrl['query']}"
                    )
                    n_ans, _, _ = ask_model_live(
                        api_base, model, sys_prompt, f"Context:\n{naive_c_ctx}\n\nQuestion: {ctrl['query']}"
                    )
                    l_ok = contains_all(l_ans, ctrl["expected_tokens"])
                    n_ok = contains_all(n_ans, ctrl["expected_tokens"])
                else:
                    l_ok = contains_all(loc_c_ctx, ctrl["expected_tokens"])
                    n_ok = contains_all(naive_c_ctx, ctrl["expected_tokens"])
                if l_ok:
                    ctrl_pass += 1
                if n_ok:
                    naive_ctrl_pass += 1

            n_flips = len(FLIP_SPECS)
            n_ctrls = len(INVARIANT_CONTROLS)
            return {
                "arm": label,
                "with_decoys": with_decoys,
                "n_flips": n_flips,
                "n_controls": n_ctrls,
                "locira": {
                    "flip_recall_pct": round(100.0 * flip_pass / n_flips, 1),
                    "flip_clean_pct": round(100.0 * flip_clean / n_flips, 1),
                    "as_of_v1_pct": round(100.0 * as_of_pass / n_flips, 1),
                    "control_integrity_pct": round(100.0 * ctrl_pass / n_ctrls, 1),
                    "false_flip_rate_pct": round(100.0 * (n_ctrls - ctrl_pass) / n_ctrls, 1),
                    "cli_median_ms": round(sorted(recall_latencies)[len(recall_latencies) // 2], 2),
                },
                "naive_rag": {
                    "flip_recall_pct": round(100.0 * naive_flip_pass / n_flips, 1),
                    "flip_clean_pct": round(100.0 * naive_flip_clean / n_flips, 1),
                    "control_integrity_pct": round(100.0 * naive_ctrl_pass / n_ctrls, 1),
                },
                "no_memory_flip_pct": round(100.0 * no_mem_flip / n_flips, 1),
                "details": details,
            }

        clean_arm = evaluate_arm("clean", with_decoys=False)

        # Stage 3: Inject N near-miss lexical decoys
        for i in range(n_decoys):
            spec = FLIP_SPECS[i % len(FLIP_SPECS)]
            title = f"Discussion Log #{i + 1:03d} ({spec['domain']})"
            content = spec["decoy_template"].format(n=i + 1)
            run_locira(
                bin_path,
                lh,
                [
                    "remember",
                    "--kind",
                    "episode",
                    "--title",
                    title,
                    "--content",
                    content,
                    "--topic",
                    spec["domain"],
                ],
                project_dir=proj,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
            naive.add(title, content, source="decoy_episode")

        decoy_arm = evaluate_arm(f"decoy_{n_decoys}", with_decoys=True)

        locira_decoy_drop = round(
            clean_arm["locira"]["flip_clean_pct"] - decoy_arm["locira"]["flip_clean_pct"], 1
        )
        naive_decoy_drop = round(
            clean_arm["naive_rag"]["flip_clean_pct"] - decoy_arm["naive_rag"]["flip_clean_pct"], 1
        )

        return {
            "benchmark": "counterfactual_flip_decoy",
            "mode": mode,
            "model": model if mode == "live" else "deterministic_brief_eval",
            "onnx_enabled": bool(models_dir),
            "decoys_injected": n_decoys,
            "decoy_subbrains": 2,
            "clean": clean_arm,
            "with_decoys": decoy_arm,
            "summary": {
                "locira_flip_clean_pct": decoy_arm["locira"]["flip_clean_pct"],
                "locira_as_of_v1_pct": decoy_arm["locira"]["as_of_v1_pct"],
                "locira_false_flip_rate_pct": decoy_arm["locira"]["false_flip_rate_pct"],
                "locira_decoy_drop_pp": locira_decoy_drop,
                "naive_flip_clean_pct": decoy_arm["naive_rag"]["flip_clean_pct"],
                "naive_decoy_drop_pp": naive_decoy_drop,
            },
        }


def render_markdown(res: dict[str, Any]) -> str:
    s = res["summary"]
    clean = res["clean"]
    dec = res["with_decoys"]
    lines = [
        "# Counterfactual Flip & Decoy-Injection Benchmark Results",
        "",
        f"- **Mode:** `{res['mode']}` (`{res['model']}`)",
        f"- **ONNX CPU Embeddings:** `{'enabled' if res['onnx_enabled'] else 'disabled (lexical)'}`",
        f"- **Adversarial Noise:** `{res['decoys_injected']}` near-miss lexical decoys + `{res['decoy_subbrains']}` unrelated sub-brains",
        "",
        "| Metric | Naive Flat RAG (Clean) | Naive Flat RAG (+Decoys) | **Locira (Clean)** | **Locira (+Decoys)** |",
        "| :--- | :---: | :---: | :---: | :---: |",
        f"| **Clean Counterfactual Flip (v2, 0% stale v1)** | {clean['naive_rag']['flip_clean_pct']:.1f}% | {dec['naive_rag']['flip_clean_pct']:.1f}% | **{clean['locira']['flip_clean_pct']:.1f}%** | **{dec['locira']['flip_clean_pct']:.1f}%** |",
        f"| **Raw v2 Recall (ignoring stale leaks)** | {clean['naive_rag']['flip_recall_pct']:.1f}% | {dec['naive_rag']['flip_recall_pct']:.1f}% | **{clean['locira']['flip_recall_pct']:.1f}%** | **{dec['locira']['flip_recall_pct']:.1f}%** |",
        f"| **Time-Machine Recovery (`--as-of t_v1`)** | — | — | **{clean['locira']['as_of_v1_pct']:.1f}%** | **{dec['locira']['as_of_v1_pct']:.1f}%** |",
        f"| **Invariant Control Integrity** | {clean['naive_rag']['control_integrity_pct']:.1f}% | {dec['naive_rag']['control_integrity_pct']:.1f}% | **{clean['locira']['control_integrity_pct']:.1f}%** | **{dec['locira']['control_integrity_pct']:.1f}%** |",
        f"| **False-Flip Rate** | — | — | **{clean['locira']['false_flip_rate_pct']:.1f}%** | **{dec['locira']['false_flip_rate_pct']:.1f}%** |",
        "",
        f"**Decoy Drop (`Clean -> +{res['decoys_injected']} Decoys`):** Locira **`{s['locira_decoy_drop_pp']:+.1f} pp`** vs. Naive Flat RAG **`{s['naive_decoy_drop_pp']:+.1f} pp`**.",
        "",
    ]
    return "\n".join(lines)


def main() -> int:
    ap = argparse.ArgumentParser(description="Locira Counterfactual Flip & Decoy Benchmark")
    ap.add_argument("--mode", choices=("mock", "live"), default="mock")
    ap.add_argument("--api-base", default="http://127.0.0.1:8000/v1")
    ap.add_argument("--model", default="Qwen4-35B-A3B-Unbound")
    ap.add_argument("--bin", default=None)
    ap.add_argument("--no-onnx", action="store_true")
    ap.add_argument("--decoys", type=int, default=120)
    ap.add_argument("--out", default=str(ROOT / "benchmarks" / "counterfactual_flip_decoy_scorecard.json"))
    ap.add_argument("--md-out", default=str(ROOT / "benchmarks" / "COUNTERFACTUAL_FLIP_RESULTS.md"))
    args = ap.parse_args()

    bin_path = resolve_bin(args.bin)
    res = run_benchmark(
        mode=args.mode,
        bin_path=bin_path,
        api_base=args.api_base,
        model=args.model,
        n_decoys=args.decoys,
        no_onnx=args.no_onnx,
    )

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(res, indent=2) + "\n", encoding="utf-8")

    md_path = Path(args.md_out)
    md_path.parent.mkdir(parents=True, exist_ok=True)
    md_path.write_text(render_markdown(res), encoding="utf-8")

    s = res["summary"]
    print(
        f"[Counterfactual Flip Benchmark ({args.mode})] "
        f"Locira clean_flip={s['locira_flip_clean_pct']:.1f}% | "
        f"as_of_v1={s['locira_as_of_v1_pct']:.1f}% | "
        f"false_flip={s['locira_false_flip_rate_pct']:.1f}% | "
        f"decoy_drop={s['locira_decoy_drop_pp']:+.1f} pp "
        f"(Naive clean_flip={s['naive_flip_clean_pct']:.1f}%)"
    )
    print(f"Wrote {out_path} and {md_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
