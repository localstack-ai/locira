#!/usr/bin/env python3
"""Closed-book A/B evaluation for the overnight-trained Locira Food sub-brain.

Evaluates 9 independent base-model stumper questions (plus 1 diagnostic Maillard
sanity probe) across three strictly closed-book conditions using the same local
model (`Qwen4-35B-A3B-Unbound` at `http://127.0.0.1:8000/v1`, temp=0.1):
  1. `control`:     Base model with zero memory context.
  2. `main_brain`:  Main Brain (`~/.locira`) `locira recall --json --budget 1500`
                    with automatic tag-based cross-project routing.
  3. `direct_food`: Direct sub-brain (`~/.locira/sub-brains/food`) recall.

Also audits overnight trainer telemetry (`state.json`, `trainer.log`,
`food.meta.json`) and performs a read-only SQLite knowledge-coverage audit of
`/home/ai/.locira/sub-brains/food/.locira/brain.db`.
"""

from __future__ import annotations

import json
import os
import re
import sqlite3
import statistics
import subprocess
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
LOCIRA_BIN = os.environ.get("LOCIRA_BIN", "/home/ai/.local/bin/locira")
MAIN_HOME = os.environ.get("LOCIRA_HOME", "/home/ai/.locira")
FOOD_SUBBRAIN = os.environ.get("FOOD_SUBBRAIN", "/home/ai/.locira/sub-brains/food")
FOOD_DB_PATH = Path(FOOD_SUBBRAIN) / ".locira" / "memory.db"
LLM_URL = os.environ.get("LLM_URL", "http://127.0.0.1:8000/v1/chat/completions")
MODEL_ID = os.environ.get("LLM_MODEL", "Qwen4-35B-A3B-Unbound")
TEMPERATURE = 0.1
MAX_TOKENS = 4096
RECALL_BUDGET = 1500
MAX_PLAYBOOK_CHARS = 900
MAX_ITEM_CHARS = 600
SCORECARD_PATH = REPO_ROOT / "benchmarks" / "food_brain_ab_scorecard.json"

STATE_PATH = REPO_ROOT / "trainer" / "brains" / "food" / "state.json"
LOG_PATH = REPO_ROOT / "trainer" / "brains" / "food" / "trainer.log"
META_PATH = REPO_ROOT / "trainer" / "packs" / "food.meta.json"


@dataclass(frozen=True)
class QuestionSpec:
    qid: str
    domain: str
    primary: bool
    question: str
    ground_truth: str
    coverage_terms: tuple[str, ...]


QUESTIONS: list[QuestionSpec] = [
    QuestionSpec(
        qid="Q1_fda_cooling",
        domain="Food Safety (FDA Code)",
        primary=True,
        question=(
            "Under the FDA Food Code, what are the exact two-stage cooling time and "
            "temperature windows for cooked rice or other TCS foods?"
        ),
        ground_truth=(
            "Stage 1: 135°F (57°C) to 70°F (21°C) within 2 hours. "
            "Stage 2: 70°F (21°C) to 41°F (5°C) within 4 additional hours "
            "(6 hours total maximum cooling time)."
        ),
        coverage_terms=("two-stage cooling", "135", "70", "41", "3-501.14", "fda food code"),
    ),
    QuestionSpec(
        qid="Q2_fda_tphc",
        domain="Food Safety (FDA Code)",
        primary=True,
        question=(
            "Under FDA Food Code Time as a Public Health Control (TPHC), what are the exact "
            "maximum time and temperature limits for hot food vs. cold food held without "
            "temperature control?"
        ),
        ground_truth=(
            "Hot food starting at >=135°F (57°C): 4 hours maximum (no 6-hour option). "
            "Cold food starting at <=41°F (5°C): up to 6 hours maximum ONLY if temperature "
            "never exceeds 70°F (21°C); otherwise 4 hours maximum."
        ),
        coverage_terms=("public health control", "tphc", "3-501.19", "6 hours", "70", "135"),
    ),
    QuestionSpec(
        qid="Q3_usda_sous_vide_chicken",
        domain="Culinary / Pasteurization",
        primary=True,
        question=(
            "According to USDA FSIS Appendix A poultry pasteurization tables "
            "(chicken, ~5% fat), what are the exact minimum hold times in minutes at "
            "145°F (62.8°C) and at 150°F (65.6°C) for a 7-log Salmonella reduction?"
        ),
        ground_truth=(
            "Approximately 9.2 minutes at 145°F (62.8°C) (range 8.4–10.8 min across 1%–12% fat) "
            "and approximately 3.0 minutes at 150°F (65.6°C) (range 2.7–3.7 min across fat levels)."
        ),
        coverage_terms=("appendix a", "salmonella", "145", "150", "9.2", "pasteurization"),
    ),
    QuestionSpec(
        qid="Q4_hall_2019_upf",
        domain="Clinical Nutrition / Weight Loss",
        primary=True,
        question=(
            "In Kevin Hall's 2019 NIH inpatient crossover trial comparing ultra-processed vs. "
            "minimally processed diets matched for presented calories and macros, how many more "
            "kcal/day did participants eat on the ultra-processed diet, what were their weight "
            "changes on each diet, and what were they instructed about eating?"
        ),
        ground_truth=(
            "Participants were instructed to eat ad libitum (as much or as little as desired, "
            "NOT told to lose weight). On the ultra-processed diet they ate ~+508 kcal/day more "
            "and gained ~0.9 kg; on the minimally processed diet they lost ~0.9 kg "
            "(~1.8 kg swing over 2 weeks per diet)."
        ),
        coverage_terms=("kevin hall", "508", "ultra-processed", "0.9 kg", "ad libitum", "minimally processed"),
    ),
    QuestionSpec(
        qid="Q5_holt_1995_satiety",
        domain="Satiety Science",
        primary=True,
        question=(
            "In Holt et al.'s (1995) Satiety Index of 38 common foods (white bread = 100%), "
            "what were the top 3 most satiating foods with approximate scores, and which food "
            "scored the lowest?"
        ),
        ground_truth=(
            "Top 3 most satiating: boiled potatoes (~323%), ling fish (~225%), "
            "porridge/oatmeal (~209%). Lowest scoring food: croissant (~47%), "
            "followed by cake (~65%) and doughnuts (~68%); multiple foods scored below 100%."
        ),
        coverage_terms=("satiety index", "holt", "323", "ling", "225", "croissant", "47"),
    ),
    QuestionSpec(
        qid="Q6_trommelen_2023_protein",
        domain="Protein Metabolism",
        primary=True,
        question=(
            "What did the December 2023 Trommelen et al. (Cell Reports Medicine) tracer study "
            "find when comparing 25g vs. 100g of milk protein in a single meal regarding the "
            "anabolic ceiling and duration of muscle protein synthesis?"
        ),
        ground_truth=(
            "Refuted the 25–30g per-meal anabolic ceiling: 100g milk protein produced a larger "
            "and much more sustained muscle protein synthesis response lasting >12 hours "
            "(vs. ~4 hours for 25g), with negligible increase in whole-body amino acid oxidation."
        ),
        coverage_terms=("trommelen", "100g", "100 g", "cell reports medicine", "12 hours", "anabolic"),
    ),
    QuestionSpec(
        qid="Q7_cacio_e_pepe_2025",
        domain="Culinary Physics / Sauce Emulsion",
        primary=True,
        question=(
            "In the 2025 Physics of Fluids paper on Cacio e Pepe phase separation, below what "
            "starch-to-cheese mass percentage does the sauce clump into the 'mozzarella phase,' "
            "and what starch-to-cheese percentage range is optimal?"
        ),
        ground_truth=(
            "Below <1% starch-to-cheese mass percentage the sauce clumps into the 'mozzarella phase'; "
            "2–3% starch-to-cheese mass is optimal (~4–5g starch in ~40–50g water per 200g Pecorino)."
        ),
        coverage_terms=("cacio e pepe", "physics of fluids", "mozzarella phase", "starch", "pecorino"),
    ),
    QuestionSpec(
        qid="Q8_dgac_2025_protein",
        domain="Public Health / Dietetics",
        primary=True,
        question=(
            "In the December 2024 Scientific Report of the 2025–2030 Dietary Guidelines Advisory "
            "Committee (DGAC), what major structural change did the committee recommend for the "
            "Protein Foods group regarding beans, peas, and lentils?"
        ),
        ground_truth=(
            "Move beans, peas, and lentils from Vegetables into the Protein Foods group and "
            "reorder Protein Foods to list plant-based proteins (beans, peas, lentils, nuts, "
            "seeds, soy) first ahead of seafood, meats, poultry, and eggs."
        ),
        coverage_terms=("dgac", "2025-2030", "2025–2030", "lentils", "protein foods", "reorder"),
    ),
    QuestionSpec(
        qid="Q9_baking_powder_acids",
        domain="Baking Chemistry",
        primary=True,
        question=(
            "In aluminum-free double-acting baking powders, what exact acid salt(s) does Rumford "
            "use compared to brands like Bob's Red Mill or Argo Aluminum-Free?"
        ),
        ground_truth=(
            "Rumford uses only monocalcium phosphate (MCP) (no SAPP). Brands like Bob's Red Mill "
            "and Argo Aluminum-Free pair MCP with sodium acid pyrophosphate (SAPP) for the "
            "heat-activated second rise."
        ),
        coverage_terms=("rumford", "monocalcium phosphate", "sapp", "sodium acid pyrophosphate", "baking powder"),
    ),
    QuestionSpec(
        qid="Q_sanity_maillard",
        domain="Diagnostic Sanity Probe (Heavily Studied Seed)",
        primary=False,
        question=(
            "What is the exact chemical mechanism by which alkaline pH accelerates the Maillard "
            "reaction, and what practical culinary precaution applies when using baking soda?"
        ),
        ground_truth=(
            "Higher (alkaline) pH deprotonates amino groups (-NH3+ -> nucleophilic -NH2) and favors "
            "open-chain/enolizable reducing sugars, accelerating Amadori/Strecker browning reactions. "
            "Culinary precaution: baking soda must be tightly dosed (e.g., ~1/4 tsp per lb onions/meat) "
            "because excess causes soapy/metallic off-flavors, mushy pectin breakdown, or rapid scorching."
        ),
        coverage_terms=("maillard", "deprotonat", "nucleophil", "baking soda", "alkaline"),
    ),
]


def format_brief(brief: dict[str, Any]) -> tuple[str, int]:
    """Mirror plugins/hermes/locira/__init__.py::_format_brief exactly."""
    lines: list[str] = []
    count = 0

    for pb in brief.get("playbooks_and_rules") or []:
        count += 1
        title = pb.get("title") or "Playbook"
        proc = str(pb.get("procedure_text") or "")[:MAX_PLAYBOOK_CHARS]
        anti = pb.get("anti_pattern")
        verify = pb.get("verification_check")
        suffix = f" | Avoid: {anti}" if anti else ""
        if verify:
            suffix += f" | Verify: {verify}"
        lines.append(f"- [PLAYBOOK {pb.get('stage', '')}] {title}: {proc}{suffix}")

    for w in brief.get("warnings") or []:
        count += 1
        lines.append(
            f"- [WARNING] {w.get('title', '')}: {str(w.get('content') or '')[:MAX_ITEM_CHARS]}"
        )

    for m in brief.get("memories") or []:
        count += 1
        lines.append(
            f"- [{m.get('brain_region', 'memory')}] {m.get('title', '')}: "
            f"{str(m.get('content') or '')[:MAX_ITEM_CHARS]}"
        )

    return "\n".join(lines).strip(), count


def run_recall(query: str, project: str | None) -> dict[str, Any]:
    """Invoke `locira recall --json` from cwd=/tmp so repo .locira never leaks."""
    cmd = [LOCIRA_BIN]
    if project:
        cmd.extend(["--project", project])
    cmd.extend(["recall", query, "--json", "--budget", str(RECALL_BUDGET)])

    env = dict(os.environ)
    env["LOCIRA_HOME"] = MAIN_HOME

    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        cwd="/tmp",
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    elapsed_ms = (time.monotonic() - t0) * 1000.0
    if proc.returncode != 0:
        err = (proc.stderr or proc.stdout or "").strip()
        raise RuntimeError(f"locira recall failed (rc={proc.returncode}, project={project}): {err}")

    brief = json.loads(proc.stdout)
    formatted, count = format_brief(brief)
    playbooks = brief.get("playbooks_and_rules") or []
    warnings = brief.get("warnings") or []
    memories = brief.get("memories") or []

    returned_titles: list[str] = []
    returned_uids: list[str] = []
    for bucket in (playbooks, warnings, memories):
        for entry in bucket:
            if isinstance(entry, dict):
                if entry.get("title"):
                    returned_titles.append(str(entry["title"]))
                if entry.get("uid"):
                    returned_uids.append(str(entry["uid"]))

    timing = brief.get("timing_ms") or {}
    return {
        "ok": True,
        "cli_wall_ms": round(elapsed_ms, 2),
        "recall_total_ms": timing.get("total_ms"),
        "intent": brief.get("intent"),
        "playbooks_count": len(playbooks),
        "warnings_count": len(warnings),
        "memories_count": len(memories),
        "total_items_packed": count,
        "formatted_chars": len(formatted),
        "approx_tokens": round(len(formatted) / 4.0, 1),
        "returned_titles": returned_titles,
        "returned_uids": returned_uids,
        "formatted_context": formatted,
    }


def query_llm(question: str, memory_context: str | None) -> dict[str, Any]:
    """Query local Qwen4-35B-A3B-Unbound closed-book via OpenAI-compatible API."""
    if memory_context:
        sys_msg = (
            "You are an expert chef and registered clinical dietitian answering a technical exam "
            "closed-book (no web search). Use both your general knowledge and any relevant verified "
            "facts in <locira-memory>. Be concise, accurate, and give exact numbers when known.\n\n"
            f"<locira-memory>\n{memory_context}\n</locira-memory>"
        )
    else:
        sys_msg = (
            "You are an expert chef and registered clinical dietitian answering a technical exam "
            "closed-book (no web search). Be concise, accurate, and give exact numbers when known."
        )

    payload = {
        "model": MODEL_ID,
        "temperature": TEMPERATURE,
        "max_tokens": MAX_TOKENS,
        "messages": [
            {"role": "system", "content": sys_msg},
            {"role": "user", "content": question},
        ],
    }
    req = urllib.request.Request(
        LLM_URL,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    t0 = time.monotonic()
    with urllib.request.urlopen(req, timeout=240) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    latency_s = time.monotonic() - t0

    choice = (data.get("choices") or [{}])[0]
    msg = choice.get("message") or {}
    usage = data.get("usage") or {}
    content = (msg.get("content") or "").strip()
    reasoning = (msg.get("reasoning_content") or "").strip()
    return {
        "content": content,
        "reasoning_preview": reasoning[:500],
        "reasoning_chars": len(reasoning),
        "finish_reason": choice.get("finish_reason"),
        "latency_s": round(latency_s, 2),
        "prompt_tokens": usage.get("prompt_tokens"),
        "completion_tokens": usage.get("completion_tokens"),
        "total_tokens": usage.get("total_tokens"),
    }


def parse_training_telemetry() -> dict[str, Any]:
    """Parse exact overnight run stats from state.json, meta.json, and trainer.log."""
    state = json.loads(STATE_PATH.read_text(encoding="utf-8")) if STATE_PATH.is_file() else {}
    meta = json.loads(META_PATH.read_text(encoding="utf-8")) if META_PATH.is_file() else {}
    log_text = LOG_PATH.read_text(encoding="utf-8", errors="replace") if LOG_PATH.is_file() else ""

    starts = re.findall(r"\[([^\]]+)\] \[food\] Cycle #(\d+) START \(([^)]+)\): (.+)", log_text)
    studies = re.findall(
        r"\[([^\]]+)\] \[food\] Cycle #(\d+) STUDY DONE in ([0-9.]+)s "
        r"\(rc=(\d+), timed_out=(\w+), turns=(\d+), tools=(\d+), out_tok=(\d+), reason_tok=(\d+)\)",
        log_text,
    )
    sleeps = re.findall(
        r"\[([^\]]+)\] \[food\] Cycle #(\d+) SLEEP DONE in ([0-9.]+)s: "
        r"llm_items=(\d+), llm_lessons=(\d+), llm_facts=(\d+), graduated=(\d+), links_created=(\d+), dupes=(\d+)",
        log_text,
    )
    syncs = re.findall(
        r"\[([^\]]+)\] \[food\] Cycle #(\d+) SYNCED TO MAIN BRAIN.*?: \+(\d+) new, (\d+) skipped, (\d+) embedded",
        log_text,
    )
    poke_warnings = len(re.findall(r"Warning resolving poke #1:", log_text))

    wall_start = starts[0][0] if starts else None
    wall_end = studies[-1][0] if studies else None
    wall_hours = None
    if wall_start and wall_end:
        t_a = datetime.fromisoformat(wall_start.replace("Z", "+00:00"))
        t_b = datetime.fromisoformat(wall_end.replace("Z", "+00:00"))
        wall_hours = round((t_b - t_a).total_seconds() / 3600.0, 2)

    curiosity_starts = sum(1 for _, _, kind, _ in starts if kind == "curiosity")
    module_starts = sum(1 for _, _, kind, _ in starts if kind == "module")
    unique_curiosity = sorted({focus for _, _, kind, focus in starts if kind == "curiosity"})

    return {
        "completed_cycles": state.get("cycle"),
        "covered_modules": state.get("covered_modules") or [],
        "covered_modules_count": len(state.get("covered_modules") or []),
        "wall_start_utc": wall_start,
        "wall_end_utc": wall_end,
        "wall_hours": wall_hours,
        "start_events": len(starts),
        "module_start_events": module_starts,
        "curiosity_start_events": curiosity_starts,
        "unique_curiosity_focuses": unique_curiosity,
        "poke_resolve_warnings": poke_warnings,
        "study_runs": len(studies),
        "study_timeouts": sum(1 for s in studies if s[4] == "True"),
        "study_total_s": round(sum(float(s[2]) for s in studies), 1),
        "study_total_turns": sum(int(s[5]) for s in studies),
        "study_total_tool_calls": sum(int(s[6]) for s in studies),
        "study_total_output_tokens": sum(int(s[7]) for s in studies),
        "study_total_reasoning_tokens": sum(int(s[8]) for s in studies),
        "sleep_runs": len(sleeps),
        "sleep_total_s": round(sum(float(s[2]) for s in sleeps), 1),
        "sleep_llm_items": sum(int(s[3]) for s in sleeps),
        "sleep_llm_lessons": sum(int(s[4]) for s in sleeps),
        "sleep_llm_facts": sum(int(s[5]) for s in sleeps),
        "sleep_graduated": sum(int(s[6]) for s in sleeps),
        "sleep_dupes": sum(int(s[8]) for s in sleeps),
        "sync_runs": len(syncs),
        "pack_item_count": meta.get("item_count"),
        "pack_sha256": meta.get("sha256"),
        "pack_size_bytes": Path(meta["pack_path"]).stat().st_size if meta.get("pack_path") and Path(meta["pack_path"]).is_file() else None,
        "last_stats": state.get("last_stats"),
        "trigger_tags": (state.get("last_plug") or {}).get("tags") or [],
    }


def audit_food_subbrain_db() -> tuple[dict[str, Any], set[str], set[str]]:
    """Read-only SQLite audit of the Food sub-brain DB plus per-question coverage."""
    uri = f"file:{FOOD_DB_PATH}?mode=ro"
    conn = sqlite3.connect(uri, uri=True)
    conn.row_factory = sqlite3.Row
    try:
        cur = conn.cursor()
        cols = {row["name"] for row in cur.execute("PRAGMA table_info(items)").fetchall()}
        where_active = "deleted_at IS NULL" if "deleted_at" in cols else "1=1"
        has_project_uid = "project_uid" in cols

        rows = cur.execute(
            f"SELECT uid, kind, brain_region, title, content"
            f"{', project_uid' if has_project_uid else ''} "
            f"FROM items WHERE {where_active}"
        ).fetchall()

        by_region: dict[str, int] = {}
        by_kind: dict[str, int] = {}
        active_uids: set[str] = set()
        active_titles: set[str] = set()
        maillard_count = 0
        docs: list[tuple[str, str, str, str]] = []

        for r in rows:
            uid = str(r["uid"] or "")
            kind = str(r["kind"] or "")
            region = str(r["brain_region"] or "")
            title = str(r["title"] or "")
            content = str(r["content"] or "")
            active_uids.add(uid)
            if title:
                active_titles.add(title)
            by_region[region] = by_region.get(region, 0) + 1
            by_kind[kind] = by_kind.get(kind, 0) + 1
            blob = f"{title}\n{content}".lower()
            if "maillard" in blob or "alkaline" in blob:
                maillard_count += 1
            docs.append((uid, kind, title, content))

        graduated_playbooks = []
        tables = {
            r["name"] for r in cur.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
        }
        if "lessons" in tables:
            lcols = {r["name"] for r in cur.execute("PRAGMA table_info(lessons)").fetchall()}
            stage_col = "stage" if "stage" in lcols else "graduation_stage"
            if stage_col in lcols:
                grows = cur.execute(
                    f"SELECT i.title, l.{stage_col} AS stage FROM lessons l "
                    f"JOIN items i ON i.id = l.item_id WHERE {where_active.replace('deleted_at', 'i.deleted_at')}"
                ).fetchall()
                for gr in grows:
                    if str(gr["stage"] or "").lower() == "graduated":
                        graduated_playbooks.append(str(gr["title"] or ""))

        coverage: dict[str, Any] = {}
        for q in QUESTIONS:
            term_hits: dict[str, int] = {}
            matched_items: list[dict[str, str]] = []
            scored_matches: list[tuple[int, str, str, str]] = []
            for term in q.coverage_terms:
                tl = term.lower()
                term_hits[term] = sum(1 for _, _, t, c in docs if tl in t.lower() or tl in c.lower())
            for uid, kind, title, content in docs:
                blob = f"{title}\n{content}".lower()
                hits = sum(1 for term in q.coverage_terms if term.lower() in blob)
                if hits >= 2:
                    scored_matches.append((hits, uid, kind, f"{title} :: {content[:200]}"))
            scored_matches.sort(key=lambda x: x[0], reverse=True)
            for hits, uid, kind, snippet in scored_matches[:5]:
                matched_items.append({"term_hits": str(hits), "uid": uid, "kind": kind, "snippet": snippet})
            coverage[q.qid] = {
                "term_hits": term_hits,
                "multi_term_matches": len(scored_matches),
                "top_matches": matched_items,
            }

        summary = {
            "db_path": str(FOOD_DB_PATH),
            "active_items": len(rows),
            "by_region": by_region,
            "by_kind": by_kind,
            "maillard_or_alkaline_items": maillard_count,
            "maillard_share_pct": round((maillard_count / max(len(rows), 1)) * 100.0, 1),
            "graduated_playbooks_count": len(graduated_playbooks),
            "graduated_playbooks_sample": graduated_playbooks[:20],
            "question_coverage": coverage,
        }
        return summary, active_uids, active_titles
    finally:
        conn.close()


def check_food_summoned(recall_info: dict[str, Any], food_uids: set[str], food_titles: set[str]) -> dict[str, Any]:
    uids = recall_info.get("returned_uids") or []
    titles = recall_info.get("returned_titles") or []
    matched_uids = [u for u in uids if u in food_uids]
    matched_titles = [t for t in titles if t in food_titles]
    return {
        "food_uid_hits": len(matched_uids),
        "food_title_hits": len(matched_titles),
        "summoned": bool(matched_uids or matched_titles),
    }


def main() -> int:
    print(f"Starting closed-book A/B evaluation against {MODEL_ID} at {LLM_URL}")
    print(f"Main home: {MAIN_HOME}")
    print(f"Food sub-brain: {FOOD_SUBBRAIN}")

    telemetry = parse_training_telemetry()
    db_audit, food_uids, food_titles = audit_food_subbrain_db()
    print(
        f"Food DB active items={db_audit['active_items']}, "
        f"Maillard/alkaline share={db_audit['maillard_share_pct']}%, "
        f"graduated={db_audit['graduated_playbooks_count']}"
    )

    results: list[dict[str, Any]] = []
    for idx, q in enumerate(QUESTIONS, start=1):
        print(f"\n[{idx}/{len(QUESTIONS)}] {q.qid} ({'PRIMARY' if q.primary else 'SANITY'})")
        rec_main = run_recall(q.question, project=None)
        rec_food = run_recall(q.question, project=FOOD_SUBBRAIN)
        main_summon = check_food_summoned(rec_main, food_uids, food_titles)
        food_summon = check_food_summoned(rec_food, food_uids, food_titles)

        print(
            f"  main_brain recall: {rec_main.get('total_items_packed', 0)} items "
            f"({rec_main.get('approx_tokens', 0)} tok, {rec_main.get('recall_total_ms')} ms, "
            f"food_summoned={main_summon['summoned']} [{main_summon['food_title_hits']} titles/{main_summon['food_uid_hits']} uids])"
        )
        print(
            f"  direct_food recall: {rec_food.get('total_items_packed', 0)} items "
            f"({rec_food.get('approx_tokens', 0)} tok, {rec_food.get('recall_total_ms')} ms)"
        )

        ans_ctrl = query_llm(q.question, None)
        print(f"  control llm: {ans_ctrl['latency_s']}s, finish={ans_ctrl['finish_reason']}, chars={len(ans_ctrl['content'])}")

        ans_main = query_llm(q.question, rec_main.get("formatted_context") or None)
        print(f"  main_brain llm: {ans_main['latency_s']}s, finish={ans_main['finish_reason']}, chars={len(ans_main['content'])}")

        ans_food = query_llm(q.question, rec_food.get("formatted_context") or None)
        print(f"  direct_food llm: {ans_food['latency_s']}s, finish={ans_food['finish_reason']}, chars={len(ans_food['content'])}")

        results.append(
            {
                "qid": q.qid,
                "domain": q.domain,
                "primary": q.primary,
                "question": q.question,
                "ground_truth": q.ground_truth,
                "db_coverage": db_audit["question_coverage"][q.qid],
                "conditions": {
                    "control": {
                        "recall": None,
                        "llm": ans_ctrl,
                    },
                    "main_brain": {
                        "recall": rec_main,
                        "food_summon": main_summon,
                        "llm": ans_main,
                    },
                    "direct_food": {
                        "recall": rec_food,
                        "food_summon": food_summon,
                        "llm": ans_food,
                    },
                },
            }
        )

    def summarize_recall(cond_key: str) -> dict[str, Any]:
        times = [
            float(r["conditions"][cond_key]["recall"]["recall_total_ms"])
            for r in results
            if r["primary"] and r["conditions"][cond_key]["recall"].get("recall_total_ms") is not None
        ]
        toks = [
            float(r["conditions"][cond_key]["recall"]["approx_tokens"])
            for r in results
            if r["primary"]
        ]
        summoned = sum(
            1
            for r in results
            if r["primary"] and r["conditions"][cond_key]["food_summon"]["summoned"]
        )
        return {
            "recall_ms_mean": round(statistics.mean(times), 2) if times else None,
            "recall_ms_p50": round(statistics.median(times), 2) if times else None,
            "approx_tokens_mean": round(statistics.mean(toks), 1) if toks else None,
            "food_subbrain_summoned_primary": summoned,
            "primary_total": sum(1 for r in results if r["primary"]),
        }

    scorecard = {
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "config": {
            "model": MODEL_ID,
            "llm_url": LLM_URL,
            "temperature": TEMPERATURE,
            "max_tokens": MAX_TOKENS,
            "recall_budget": RECALL_BUDGET,
            "main_home": MAIN_HOME,
            "food_subbrain": FOOD_SUBBRAIN,
            "closed_book": True,
        },
        "training_telemetry": telemetry,
        "food_db_summary": {k: v for k, v in db_audit.items() if k != "question_coverage"},
        "recall_metrics": {
            "main_brain": summarize_recall("main_brain"),
            "direct_food": summarize_recall("direct_food"),
        },
        "results": results,
    }

    SCORECARD_PATH.write_text(json.dumps(scorecard, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"\nSaved raw scorecard to {SCORECARD_PATH}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
