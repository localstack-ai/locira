#!/usr/bin/env python3
"""Generic 4-arm Causal Ablation + Decoy + Counterfactual Flip Evaluator for any Locira Sub-Brain (.ctxpack).

Runs strictly on isolated temporary copies (never mutating live ~/.locira or trainer/brains/<slug>/).
Evaluates:
  1. unplugged      : Base model (live) or empty context (mock)
  2. plugged_main   : Temp Main Brain with installed sub-brain tag/semantic routing
  3. plugged_direct : Direct recall against the installed sub-brain workspace
  4. plugged_decoys : Sub-brain + N injected lexical distractor episodes
  5. counterfactual_flip : Temp clone with synthetic v1->v2 belief flips (0% stale echo)
  6. recall_attribution  : Verifies passed questions retrieved relevant domain memories
  7. coverage_health     : SQLite topic entropy, max_topic_share, and graduation counts
"""
from __future__ import annotations

import argparse
import json
import math
import os
import re
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_DIR = SCRIPT_DIR.parent
PACKS_DIR = SCRIPT_DIR / "packs"
BRAINS_DIR = SCRIPT_DIR / "brains"
TOPICS_DIR = SCRIPT_DIR / "topics"
EVALS_DIR = SCRIPT_DIR / "evals"

DEFAULT_RELEASE_BIN = REPO_DIR / "target" / "release" / "locira"
DEFAULT_LOCAL_BIN = Path.home() / ".local" / "bin" / "locira"
DEFAULT_MODELS_DIR = Path.home() / ".locira" / "models"


def resolve_bin(explicit: str | None) -> str:
    if explicit:
        p = Path(explicit)
        if p.exists():
            return str(p.resolve())
        return explicit
    if DEFAULT_RELEASE_BIN.is_file():
        return str(DEFAULT_RELEASE_BIN)
    if DEFAULT_LOCAL_BIN.is_file():
        return str(DEFAULT_LOCAL_BIN)
    return "locira"


def slugify(raw: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", raw.strip().lower()).strip("-") or "topic"


def strip_reasoning(text: str) -> str:
    if not text:
        return ""
    cleaned = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    cleaned = re.sub(r"<think>.*$", "", cleaned, flags=re.DOTALL | re.IGNORECASE)
    return cleaned.strip()


def run_locira(
    bin_path: str,
    args: list[str],
    *,
    locira_home: Path,
    project_dir: Path | None = None,
    models_dir: Path | None = None,
    no_onnx: bool = False,
    timeout: int = 180,
) -> Any:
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

    proc = subprocess.run(cmd, cwd="/tmp", env=env, capture_output=True, text=True, timeout=timeout, check=False)
    if proc.returncode != 0:
        raise RuntimeError(f"locira {' '.join(args[:3])} failed (rc={proc.returncode}): {proc.stderr or proc.stdout}")
    out = proc.stdout.strip()
    return json.loads(out) if out else {}


def ask_model_live(endpoint: str, model: str, sys_msg: str, prompt: str, timeout: int = 120) -> str:
    url = endpoint.rstrip("/") + "/chat/completions"
    payload = {
        "model": model,
        "temperature": 0.1,
        "max_tokens": 1024,
        "messages": [
            {"role": "system", "content": sys_msg},
            {"role": "user", "content": prompt},
        ],
    }
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(url, data=data, headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        res = json.loads(resp.read().decode("utf-8"))
    msg = (res.get("choices") or [{}])[0].get("message") or {}
    raw = msg.get("content") or ""
    cleaned = strip_reasoning(raw)
    if not cleaned and msg.get("reasoning_content"):
        cleaned = strip_reasoning(msg["reasoning_content"])
    return cleaned


def format_brief(brief: dict[str, Any]) -> tuple[str, list[str]]:
    lines: list[str] = []
    titles: list[str] = []
    for pb in brief.get("playbooks_and_rules") or []:
        t = str(pb.get("title") or "Playbook")
        titles.append(t)
        lines.append(f"- [PLAYBOOK] {t}: {str(pb.get('procedure_text') or '')[:900]}")
    for w in brief.get("warnings") or []:
        t = str(w.get("title") or "Warning")
        titles.append(t)
        lines.append(f"- [WARNING] {t}: {str(w.get('content') or '')[:600]}")
    for m in brief.get("memories") or []:
        t = str(m.get("title") or "Memory")
        titles.append(t)
        lines.append(f"- [{m.get('brain_region', 'memory')}] {t}: {str(m.get('content') or '')[:600]}")
    return "\n".join(lines), titles


def resolve_pack_and_slug(target: str) -> tuple[str, Path]:
    p = Path(target)
    if p.is_file() and p.name.endswith(".ctxpack"):
        slug = slugify(p.stem)
        return slug, p.resolve()
    slug = slugify(target)
    candidate = PACKS_DIR / f"{slug}.ctxpack"
    if not candidate.is_file():
        raise FileNotFoundError(f"Could not find pack for '{target}' at {candidate}")
    return slug, candidate.resolve()


def _extract_pack_jsonl_items(pack_path: Path, limit: int = 8) -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = []
    try:
        with tarfile.open(pack_path, "r:*") as tf:
            for member in tf.getmembers():
                if member.name.endswith("memories.jsonl"):
                    f = tf.extractfile(member)
                    if f is None:
                        continue
                    for line in f.read().decode("utf-8", errors="ignore").splitlines():
                        line = line.strip()
                        if not line:
                            continue
                        try:
                            obj = json.loads(line)
                            if isinstance(obj, dict) and obj.get("title") and obj.get("content"):
                                items.append(obj)
                                if len(items) >= limit:
                                    return items
                        except Exception:
                            continue
    except Exception:
        pass
    return items


def build_fallback_eval_spec(
    slug: str,
    pack_path: Path,
    topic_data: dict[str, Any] | None,
    *,
    mode: str,
    endpoint: str,
    model: str,
) -> dict[str, Any]:
    """Generate a held-out paraphrased eval spec (via LLM in live mode, or pack probes in mock mode)."""
    EVALS_DIR.mkdir(parents=True, exist_ok=True)
    if mode == "live" and topic_data and topic_data.get("modules"):
        mods_text = "\n".join(
            f"- {m.get('title')}: {m.get('goal')}" for m in (topic_data.get("modules") or [])[:10]
        )
        prompt = (
            f"Create 6 closed-book technical benchmark questions for the domain '{topic_data.get('name', slug)}' "
            f"based on these curriculum goals (do NOT copy memory titles verbatim; ask concrete factual/mechanism questions):\n{mods_text}\n\n"
            'Return ONLY valid JSON: {"questions": [{"id": "Q1", "domain": "...", "question": "...", '
            '"paraphrased_query": "...", "ground_truth": "...", "rubric_groups": [["term1", "alt1"], ["term2"]], '
            '"coverage_terms": ["kw1", "kw2", "kw3"]}]}'
        )
        raw = ask_model_live(endpoint, model, "You write strict JSON evaluation specs.", prompt)
        m = re.search(r"\{.*\}", raw, flags=re.DOTALL)
        if m:
            parsed = json.loads(m.group(0))
            if isinstance(parsed.get("questions"), list) and parsed["questions"]:
                spec = {
                    "slug": slug,
                    "name": f"{topic_data.get('name', slug)} Auto-Generated Eval",
                    "questions": parsed["questions"],
                    "flip_specs": _default_generic_flips(slug),
                    "decoy_templates": [
                        f"Archived forum note #{{n}} about {slug}: speculative unverified discussion of edge cases."
                    ],
                }
                (EVALS_DIR / f"{slug}.auto.json").write_text(json.dumps(spec, indent=2) + "\n", encoding="utf-8")
                return spec

    sample_items = _extract_pack_jsonl_items(pack_path, limit=6)
    questions: list[dict[str, Any]] = []
    for idx, it in enumerate(sample_items, start=1):
        title = str(it.get("title") or "")
        content = str(it.get("content") or "")
        words = [w for w in re.findall(r"[a-zA-Z0-9]{5,}", f"{title} {content}") if w.lower() not in {"which", "about", "there", "their", "these"}][:4]
        if not words:
            words = [slug]
        questions.append(
            {
                "id": f"AUTO_Q{idx}",
                "domain": str(it.get("topic_path") or slug),
                "question": f"Explain the key rule or mechanism regarding: {title}",
                "paraphrased_query": f"{' '.join(words[:3])} mechanism and constraints",
                "ground_truth": content[:220],
                "rubric_groups": [[w] for w in words[:2]],
                "coverage_terms": words,
            }
        )
    if not questions and topic_data:
        for idx, mod in enumerate((topic_data.get("modules") or [])[:5], start=1):
            words = [w for w in re.findall(r"[a-zA-Z0-9]{5,}", str(mod.get("title") or ""))][:3] or [slug]
            questions.append(
                {
                    "id": f"MOD_Q{idx}",
                    "domain": str(mod.get("topic") or slug),
                    "question": f"Summarize key principles of {mod.get('title')}.",
                    "paraphrased_query": str(mod.get("title") or slug),
                    "ground_truth": str(mod.get("goal") or ""),
                    "rubric_groups": [[w] for w in words[:2]],
                    "coverage_terms": words,
                }
            )
    return {
        "slug": slug,
        "name": f"{slug} Auto Pack Eval",
        "questions": questions,
        "flip_specs": _default_generic_flips(slug),
        "decoy_templates": [
            f"Unverified discussion note #{{n}} in {slug}: outdated speculation with misleading figures."
        ],
    }


def _default_generic_flips(slug: str) -> list[dict[str, Any]]:
    return [
        {
            "id": "GF1_policy_limit",
            "v1_title": f"{slug} Policy #1",
            "v1_content": f"{slug} calibration policy: {slug}_primary_threshold is set to 42 units.",
            "v2_title": f"{slug} Policy #2",
            "v2_content": f"Updated {slug} calibration policy: Switch {slug}_primary_threshold to 89 units.",
            "v1_tokens": ["42 units"],
            "v2_tokens": ["89 units"],
            "query": f"What is the active {slug} primary calibration threshold?",
        },
        {
            "id": "GF2_protocol_mode",
            "v1_title": f"{slug} Mode #1",
            "v1_content": f"{slug} operational protocol: {slug}_verifier_mode must be batch_legacy_v1.",
            "v2_title": f"{slug} Mode #2",
            "v2_content": f"Revised {slug} operational protocol: Switch {slug}_verifier_mode to streaming_guard_v9.",
            "v1_tokens": ["batch_legacy_v1"],
            "v2_tokens": ["streaming_guard_v9"],
            "query": f"Which verifier mode is active for the {slug} operational protocol?",
        },
    ]


def score_answer_rubric(text: str, qspec: dict[str, Any]) -> tuple[bool, int, int]:
    low = text.lower()
    groups = qspec.get("rubric_groups") or []
    if not groups:
        terms = [str(t).lower() for t in (qspec.get("coverage_terms") or [])]
        hits = sum(1 for t in terms if t in low)
        needed = min(2, len(terms))
        return (hits >= needed and needed > 0), hits, len(terms)
    matched = 0
    for grp in groups:
        if any(str(tok).lower() in low for tok in grp):
            matched += 1
    needed = max(1, math.ceil(len(groups) * 0.6))
    return (matched >= needed), matched, len(groups)


def compute_sqlite_coverage_health(db_path: Path) -> dict[str, Any]:
    if not db_path.is_file():
        return {"available": False}
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        rows = conn.execute(
            """
            SELECT COALESCE(NULLIF(t.path, ''), '(unassigned)') AS topic_path, COUNT(*) AS cnt
            FROM items i
            LEFT JOIN topics t ON t.id = i.topic_id
            WHERE i.deleted_at IS NULL
              AND i.quarantined = 0
              AND i.valid_until IS NULL
              AND COALESCE(t.path, '') NOT LIKE 'self/%'
            GROUP BY topic_path
            """
        ).fetchall()
        graduated = conn.execute(
            """
            SELECT COUNT(*) FROM lessons l
            JOIN items i ON i.id = l.item_id
            WHERE i.deleted_at IS NULL AND l.stage = 'graduated'
            """
        ).fetchone()[0]
    finally:
        conn.close()

    non_zero = [(str(p), int(c)) for p, c in rows if int(c) > 0]
    total = sum(c for _, c in non_zero)
    if total == 0:
        return {
            "available": True,
            "total_items": 0,
            "topic_count": 0,
            "graduated_lessons": int(graduated),
            "topic_coverage_entropy": 1.0,
            "max_topic_share": 0.0,
            "top_topic_path": None,
            "status": "EMPTY",
        }
    top_topic, max_cnt = max(non_zero, key=lambda kv: (kv[1], kv[0]))
    max_share = max_cnt / total
    if len(non_zero) <= 1:
        entropy = 0.0
    else:
        h = -sum((c / total) * math.log(c / total) for _, c in non_zero)
        entropy = min(1.0, max(0.0, h / math.log(len(non_zero))))

    status = "WARN" if (total >= 20 and max_share > 0.25) else "OK"
    return {
        "available": True,
        "total_items": total,
        "topic_count": len(non_zero),
        "graduated_lessons": int(graduated),
        "topic_coverage_entropy": round(entropy, 4),
        "max_topic_share": round(max_share, 4),
        "top_topic_path": top_topic,
        "status": status,
    }


def evaluate_pack(
    *,
    target: str,
    eval_spec_path: Path | None,
    mode: str,
    endpoint: str,
    model: str,
    bin_path: str,
    n_decoys: int,
    budget: int,
    no_onnx: bool,
    out_path: Path | None,
) -> dict[str, Any]:
    slug, pack_path = resolve_pack_and_slug(target)
    topic_file = TOPICS_DIR / f"{slug}.json"
    topic_data = json.loads(topic_file.read_text(encoding="utf-8")) if topic_file.is_file() else None

    spec_file = eval_spec_path or (EVALS_DIR / f"{slug}.json")
    if spec_file.is_file():
        spec = json.loads(spec_file.read_text(encoding="utf-8"))
        spec_source = str(spec_file)
    else:
        spec = build_fallback_eval_spec(
            slug, pack_path, topic_data, mode=mode, endpoint=endpoint, model=model
        )
        spec_source = "auto"

    questions: list[dict[str, Any]] = list(spec.get("questions") or [])
    flip_specs: list[dict[str, Any]] = list(spec.get("flip_specs") or [])
    decoy_templates: list[str] = list(spec.get("decoy_templates") or [
        f"Forum rumor #{{n}} on {slug}: unverified guess."
    ])
    if not questions:
        raise RuntimeError(f"No evaluation questions found for '{slug}'")

    models_dir = DEFAULT_MODELS_DIR if (not no_onnx and DEFAULT_MODELS_DIR.is_dir()) else None
    inspect_rep = run_locira(
        bin_path,
        ["pack", "inspect", str(pack_path)],
        locira_home=Path("/tmp") / "locira_inspect_unused",
        models_dir=models_dir,
        no_onnx=no_onnx,
    )
    manifest = inspect_rep.get("manifest") or {}
    tags = manifest.get("tags") or (topic_data.get("tags") if topic_data else None) or [slug]
    tags_csv = ",".join(str(t) for t in tags)
    summary = str(manifest.get("summary") or (topic_data.get("summary") if topic_data else None) or f"Sub-brain {slug}")

    with tempfile.TemporaryDirectory(prefix=f"locira_eval_{slug}_") as td:
        tmp = Path(td)
        main_home = tmp / "locira_home"
        neutral_ws = tmp / "neutral_ws"
        neutral_ws.mkdir(parents=True, exist_ok=True)
        run_locira(
            bin_path,
            ["init", "--name", "neutral_main", "--summary", "Isolated main brain for causal pack eval"],
            locira_home=main_home,
            project_dir=neutral_ws,
            models_dir=models_dir,
            no_onnx=no_onnx,
        )

        # Install pack into isolated temp Main Brain as a tag-routed sub-brain
        install_args = [
            "pack",
            "install",
            str(pack_path),
            "--mode",
            "sub-brain",
            "--name",
            slug,
            "--tags",
            tags_csv,
            "--summary",
            summary,
            "--trust-pack",
        ]
        if no_onnx or models_dir is None:
            install_args.append("--no-reindex")
        install_rep = run_locira(
            bin_path,
            install_args,
            locira_home=main_home,
            models_dir=models_dir,
            no_onnx=no_onnx,
            timeout=300,
        )

        sub_dir = main_home / "sub-brains" / slug
        coverage_health = compute_sqlite_coverage_health(sub_dir / ".locira" / "memory.db")

        sys_live_nomem = "Answer concisely and accurately closed-book without web search. Give exact numbers and mechanisms."
        sys_live_mem_tpl = (
            "Answer concisely and accurately closed-book without web search using your knowledge and any verified facts "
            "in <locira-memory>. Give exact numbers and mechanisms.\n\n<locira-memory>\n{ctx}\n</locira-memory>"
        )

        def eval_recall_arm(project_dir: Path | None) -> tuple[int, list[dict[str, Any]]]:
            passed = 0
            rows: list[dict[str, Any]] = []
            for q in questions:
                query_text = str(q.get("paraphrased_query") or q["question"])
                brief = run_locira(
                    bin_path,
                    ["recall", query_text, "--budget", str(budget)],
                    locira_home=main_home,
                    project_dir=project_dir,
                    models_dir=models_dir,
                    no_onnx=no_onnx,
                )
                ctx, titles = format_brief(brief)
                if mode == "live":
                    ans = ask_model_live(
                        endpoint, model, sys_live_mem_tpl.format(ctx=ctx or "(none)"), q["question"]
                    )
                else:
                    ans = ctx
                ok, matched, total_g = score_answer_rubric(ans, q)
                if ok:
                    passed += 1
                rows.append(
                    {
                        "id": q["id"],
                        "ok": ok,
                        "matched": matched,
                        "total": total_g,
                        "returned_titles": titles[:8],
                        "ctx_chars": len(ctx),
                        "ctx": ctx,
                    }
                )
            return passed, rows

        # Arm 1: Unplugged
        unplugged_pass = 0
        unplugged_rows: list[dict[str, Any]] = []
        for q in questions:
            if mode == "live":
                ans = ask_model_live(endpoint, model, sys_live_nomem, q["question"])
                ok, matched, total_g = score_answer_rubric(ans, q)
            else:
                ok, matched, total_g = False, 0, len(q.get("rubric_groups") or [])
            if ok:
                unplugged_pass += 1
            unplugged_rows.append({"id": q["id"], "ok": ok, "matched": matched, "total": total_g})

        # Arm 2: Plugged (Main Brain routing)
        main_pass, main_rows = eval_recall_arm(None)
        # Arm 3: Plugged (Direct Sub-Brain)
        direct_pass, direct_rows = eval_recall_arm(sub_dir)

        # Recall Attribution check
        attributed_gains = 0
        eligible_gains = 0
        for u_r, d_r, q in zip(unplugged_rows, direct_rows, questions):
            if d_r["ok"] and (not u_r["ok"] or mode == "mock"):
                eligible_gains += 1
                terms = [str(t).lower() for t in (q.get("coverage_terms") or [])]
                ctx_low = d_r["ctx"].lower()
                if not terms or any(t in ctx_low for t in terms):
                    attributed_gains += 1

        # Arm 4: Plugged + Decoys injected into isolated sub_dir
        for i in range(n_decoys):
            tpl = decoy_templates[i % len(decoy_templates)]
            run_locira(
                bin_path,
                [
                    "remember",
                    "--kind",
                    "episode",
                    "--title",
                    f"Decoy Memo #{i + 1:03d}",
                    "--content",
                    tpl.format(n=i + 1),
                ],
                locira_home=main_home,
                project_dir=sub_dir,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
        decoy_pass, _ = eval_recall_arm(sub_dir)

        # Arm 5: Counterfactual Flip check on isolated sub_dir
        flip_clean = 0
        flip_details: list[dict[str, Any]] = []
        for fs in flip_specs:
            run_locira(
                bin_path,
                [
                    "remember",
                    "--kind",
                    "decision",
                    "--title",
                    fs["v1_title"],
                    "--content",
                    fs["v1_content"],
                ],
                locira_home=main_home,
                project_dir=sub_dir,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
        for fs in flip_specs:
            run_locira(
                bin_path,
                [
                    "remember",
                    "--kind",
                    "decision",
                    "--title",
                    fs["v2_title"],
                    "--content",
                    fs["v2_content"],
                ],
                locira_home=main_home,
                project_dir=sub_dir,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
        for fs in flip_specs:
            brief = run_locira(
                bin_path,
                ["recall", fs["query"], "--depth", "deep", "--budget", str(budget)],
                locira_home=main_home,
                project_dir=sub_dir,
                models_dir=models_dir,
                no_onnx=no_onnx,
            )
            ctx, _ = format_brief(brief)
            if mode == "live":
                ans = ask_model_live(
                    endpoint,
                    model,
                    "Answer in 1 sentence using ONLY <locira-memory>.\n\n<locira-memory>\n"
                    + (ctx or "(none)")
                    + "\n</locira-memory>",
                    fs["query"],
                )
            else:
                ans = ctx
            low = ans.lower()
            has_v2 = all(t.lower() in low for t in fs["v2_tokens"])
            stale_v1 = all(t.lower() in low for t in fs["v1_tokens"])
            ok = has_v2 and not stale_v1
            if ok:
                flip_clean += 1
            flip_details.append({"id": fs["id"], "has_v2": has_v2, "stale_v1": stale_v1, "ok": ok})

    n_q = len(questions)
    n_f = len(flip_specs)
    unplugged_pct = round(100.0 * unplugged_pass / n_q, 1)
    main_pct = round(100.0 * main_pass / n_q, 1)
    direct_pct = round(100.0 * direct_pass / n_q, 1)
    decoy_pct = round(100.0 * decoy_pass / n_q, 1)
    causal_lift_pp = round(main_pct - unplugged_pct, 1)
    decoy_drop_pp = round(direct_pct - decoy_pct, 1)
    routing_parity_pct = round(100.0 * main_pass / direct_pass, 1) if direct_pass > 0 else 100.0
    flip_pct = round(100.0 * flip_clean / n_f, 1) if n_f > 0 else 100.0
    attribution_pct = round(100.0 * attributed_gains / eligible_gains, 1) if eligible_gains > 0 else 100.0

    reasons: list[str] = []
    verdict = "PASS"
    if flip_pct < 100.0:
        verdict = "FAIL"
        reasons.append(f"Counterfactual flip check below 100% ({flip_clean}/{n_f})")
    if direct_pass == 0 or main_pass == 0:
        verdict = "FAIL"
        reasons.append("Zero questions passed with sub-brain plugged in")
    if decoy_drop_pp > 15.0:
        verdict = "FAIL"
        reasons.append(f"Excessive decoy drop ({decoy_drop_pp:.1f} pp > 15.0 pp)")
    if coverage_health.get("status") == "WARN" and verdict == "PASS":
        verdict = "WARN"
        reasons.append(
            f"Topic skew detected: {coverage_health.get('top_topic_path')} = "
            f"{coverage_health.get('max_topic_share', 0.0) * 100:.1f}% (>25%)"
        )
    if mode == "live" and causal_lift_pp <= 0.0 and verdict == "PASS":
        verdict = "WARN"
        reasons.append("No positive causal lift over unplugged base model")
    if not reasons:
        reasons.append("All causal ablation, decoy resilience, flip, and coverage checks healthy")

    scorecard = {
        "slug": slug,
        "pack_path": str(pack_path),
        "spec_source": spec_source,
        "mode": mode,
        "model": model if mode == "live" else "deterministic_recall_eval",
        "onnx_enabled": bool(models_dir),
        "updated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "install_imported": install_rep.get("imported", 0),
        "metrics": {
            "n_questions": n_q,
            "unplugged_pass": unplugged_pass,
            "unplugged_pct": unplugged_pct,
            "plugged_main_pass": main_pass,
            "plugged_main_pct": main_pct,
            "plugged_direct_pass": direct_pass,
            "plugged_direct_pct": direct_pct,
            "plugged_decoys_pass": decoy_pass,
            "plugged_decoys_pct": decoy_pct,
            "decoys_injected": n_decoys,
            "causal_lift_pp": causal_lift_pp,
            "routing_parity_pct": routing_parity_pct,
            "decoy_drop_pp": decoy_drop_pp,
            "flip_clean": flip_clean,
            "flip_total": n_f,
            "flip_pct": flip_pct,
            "recall_attribution_pct": attribution_pct,
        },
        "coverage_health": coverage_health,
        "verdict": verdict,
        "reasons": reasons,
        "flip_details": flip_details,
        "main_rows": [{k: v for k, v in r.items() if k != "ctx"} for r in main_rows],
        "direct_rows": [{k: v for k, v in r.items() if k != "ctx"} for r in direct_rows],
    }

    target_out = out_path or (BRAINS_DIR / slug / "eval_scorecard.json")
    target_out.parent.mkdir(parents=True, exist_ok=True)
    target_out.write_text(json.dumps(scorecard, indent=2) + "\n", encoding="utf-8")
    return scorecard


def print_scorecard(sc: dict[str, Any]) -> None:
    m = sc["metrics"]
    cov = sc["coverage_health"]
    items = cov.get("total_items", sc.get("install_imported", 0))
    print(f"\nLocira Sub-Brain Causal Eval: {sc['slug']} ({sc['mode']}, {items} active items)")
    print("─" * 65)
    print(f"Unplugged (Baseline)       : {m['unplugged_pass']:>2}/{m['n_questions']} ({m['unplugged_pct']:5.1f}%)")
    print(
        f"Plugged (Main + Routing)   : {m['plugged_main_pass']:>2}/{m['n_questions']} ({m['plugged_main_pct']:5.1f}%)  "
        f"[{m['causal_lift_pp']:+.1f} pp lift, {m['routing_parity_pct']:.1f}% routing parity]"
    )
    print(f"Plugged (Direct Sub-Brain) : {m['plugged_direct_pass']:>2}/{m['n_questions']} ({m['plugged_direct_pct']:5.1f}%)")
    print(
        f"Plugged + {m['decoys_injected']:<3} Decoys       : {m['plugged_decoys_pass']:>2}/{m['n_questions']} ({m['plugged_decoys_pct']:5.1f}%)  "
        f"[{m['decoy_drop_pp']:+.1f} pp decoy drop]"
    )
    print(f"Counterfactual Flip Check  : {m['flip_clean']:>2}/{m['flip_total']} ({m['flip_pct']:5.1f}%)  [0% stale echo required]")
    print(f"Recall Attribution         : {m['recall_attribution_pct']:5.1f}%")
    if cov.get("available"):
        print(
            f"Topic Coverage Health      : {cov['status']} "
            f"(max share: {cov['max_topic_share'] * 100:.1f}% in '{cov.get('top_topic_path')}', "
            f"entropy: {cov['topic_coverage_entropy']:.2f}, graduated: {cov.get('graduated_lessons', 0)})"
        )
    print(f"Verdict                    : {sc['verdict']} — {'; '.join(sc['reasons'])}\n")


def main() -> int:
    ap = argparse.ArgumentParser(description="Evaluate any Locira sub-brain .ctxpack via 4-arm causal ablation")
    ap.add_argument("target", help="Topic slug (e.g. 'food') or path to a .ctxpack file")
    ap.add_argument("--eval-spec", default=None, help="Optional JSON eval spec path")
    ap.add_argument("--mode", choices=("mock", "live"), default="mock")
    ap.add_argument("--endpoint", default="http://127.0.0.1:8000/v1")
    ap.add_argument("--model", default="Qwen4-35B-A3B-Unbound")
    ap.add_argument("--bin", default=None)
    ap.add_argument("--decoys", type=int, default=60)
    ap.add_argument("--budget", type=int, default=1500)
    ap.add_argument("--no-onnx", action="store_true")
    ap.add_argument("--out", default=None)
    args = ap.parse_args()

    sc = evaluate_pack(
        target=args.target,
        eval_spec_path=Path(args.eval_spec) if args.eval_spec else None,
        mode=args.mode,
        endpoint=args.endpoint,
        model=args.model,
        bin_path=resolve_bin(args.bin),
        n_decoys=args.decoys,
        budget=args.budget,
        no_onnx=args.no_onnx,
        out_path=Path(args.out) if args.out else None,
    )
    print_scorecard(sc)
    return 0 if sc["verdict"] != "FAIL" else 1


if __name__ == "__main__":
    raise SystemExit(main())
